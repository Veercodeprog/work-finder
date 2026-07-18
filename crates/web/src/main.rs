use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{AppendHeaders, IntoResponse, Redirect};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use github_core::{
    run_contributors_pipeline, run_scan, verify_github_signature, AppConfig, ContribScanOptions,
    Database, InstallationAuth, ScanOptions,
};
use leptos::logging::log;
use leptos::prelude::*;
use leptos_axum::{file_and_error_handler, generate_route_list, LeptosRoutes};
use oauth2::basic::BasicClient;
use oauth2::reqwest::async_http_client;
use oauth2::{
    AuthorizationCode, AuthUrl, ClientId, ClientSecret, CsrfToken, RedirectUrl, Scope, TokenUrl,
    TokenResponse,
};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
use web::app::{shell, App};
use web::session::{parse_cookies, sign_session, verify_session, SESSION_COOKIE};
use web::state::Inner;

#[derive(Deserialize)]
struct ReposQuery {
    limit: Option<i64>,
}

fn api_limit(q: &ReposQuery, default: i64, max: i64) -> i64 {
    q.limit.unwrap_or(default).clamp(1, max)
}

#[derive(Deserialize)]
struct OAuthCallback {
    code: Option<String>,
    state: Option<String>,
}

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .with(tracing_subscriber::fmt::layer())
        .init();

    let _ = std::env::set_current_dir(PathBuf::from(env!("CARGO_MANIFEST_DIR")));

    dotenvy::dotenv().ok();

    let conf = leptos::config::get_configuration(Some("Cargo.toml"))
        .expect("failed to read Leptos config (Cargo.toml metadata)");
    let addr = conf.leptos_options.site_addr;
    let leptos_options = conf.leptos_options.clone();

    let app_config = AppConfig::from_env().expect("AppConfig::from_env");
    let db = Arc::new(
        Database::connect(&app_config.database_url)
            .await
            .expect("Database::connect"),
    );
    let installation_auth = Arc::new(
        InstallationAuth::from_app_config(&app_config).expect("InstallationAuth"),
    );

    let oauth_client = match (
        app_config.github_oauth_client_id.as_ref(),
        app_config.github_oauth_client_secret.as_ref(),
        app_config.oauth_callback_url.as_ref(),
    ) {
        (Some(cid), Some(csec), Some(redir)) => {
            let c = BasicClient::new(
                ClientId::new(cid.clone()),
                Some(ClientSecret::new(csec.clone())),
                AuthUrl::new("https://github.com/login/oauth/authorize".into()).unwrap(),
                Some(
                    TokenUrl::new("https://github.com/login/oauth/access_token".into()).unwrap(),
                ),
            )
            .set_redirect_uri(RedirectUrl::new(redir.clone()).unwrap());
            Some(Arc::new(c))
        }
        _ => None,
    };

    let session_secret = app_config
        .session_secret
        .as_ref()
        .map(|s| s.as_bytes().to_vec())
        .filter(|v| v.len() >= 32)
        .unwrap_or_else(|| {
            tracing::warn!("SESSION_SECRET missing or <32 chars; using fixed dev secret");
            (*b"01234567890123456789012345678901").into()
        });

    let inner = Arc::new(Inner {
        db,
        installation_auth: installation_auth.clone(),
        scan_options: ScanOptions {
            search_query: app_config.repo_search_query.clone(),
            enrich_limit: app_config.enrich_limit,
            ..Default::default()
        },
        scan_running: Arc::new(AtomicBool::new(false)),
        contrib_scan_options: ContribScanOptions {
            refresh_search_cache: app_config.contributors_refresh_search_cache,
            repo_scan_limit: app_config.contributors_repo_scan_limit,
            profile_refresh_limit: app_config.contributors_profile_refresh_limit,
            use_graphql_for_profiles: app_config.contributors_use_graphql,
        },
        contributors_running: Arc::new(AtomicBool::new(false)),
        webhook_secret: app_config.webhook_secret.clone(),
        oauth_client,
        oauth_redirect: app_config.oauth_callback_url.clone(),
        session_secret,
    });

    let sched = inner.clone();
    let interval = Duration::from_secs(app_config.scheduler_interval_secs.max(60));
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            if sched
                .scan_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                continue;
            }
            let s = sched.clone();
            tokio::spawn(async move {
                let r = run_scan(
                    s.installation_auth.as_ref(),
                    s.db.as_ref(),
                    &s.scan_options,
                )
                .await;
                s.scan_running.store(false, Ordering::SeqCst);
                match r {
                    Ok(sum) => tracing::info!(discovered = sum.discovered, enriched = sum.enriched, "scheduler"),
                    Err(e) => tracing::error!("scheduler scan: {e}"),
                }
            });
        }
    });

    let routes = generate_route_list(App);

    let site_root = PathBuf::from(leptos_options.site_root.as_ref());
    let pkg_dir = site_root.join(leptos_options.site_pkg_dir.as_ref());

    let app = Router::new()
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/repos", get(list_repos))
        .route("/api/discover/repos", get(list_discover_repos))
        .route("/api/contributors/aggregates", get(list_contributor_aggregates))
        .route("/api/profiles/candidates", get(list_candidate_profiles))
        .route(
            "/api/repos/:owner/:repo/contributors",
            get(api_repo_contributors_cached),
        )
        .route("/api/me", get(api_me))
        .route("/webhooks/github", post(github_webhook))
        .route("/tasks/scan", post(trigger_scan))
        .route("/tasks/contributors-sync", post(trigger_contributors_sync))
        .route("/oauth/github", get(oauth_github_start))
        .route("/oauth/github/callback", get(oauth_github_callback))
        .route("/oauth/logout", get(oauth_logout))
        .nest_service("/pkg", ServeDir::new(pkg_dir))
        .layer(Extension(inner.clone()))
        .leptos_routes(&leptos_options, routes, {
            let leptos_options = leptos_options.clone();
            let inner = inner.clone();
            move || {
                provide_context(inner.clone());
                shell(leptos_options.clone())
            }
        })
        .fallback(file_and_error_handler(shell))
        .layer(TraceLayer::new_for_http())
        .with_state(leptos_options);

    log!("listening on http://{}", addr);
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    axum::serve(listener, app.into_make_service())
        .await
        .expect("serve");
}

async fn list_discover_repos(
    Extension(inner): Extension<Arc<Inner>>,
    Query(q): Query<ReposQuery>,
) -> impl IntoResponse {
    let limit = api_limit(&q, 100, 500);
    match inner.db.list_search_repo_cache(limit).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::error!("list_discover_repos: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn list_contributor_aggregates(
    Extension(inner): Extension<Arc<Inner>>,
    Query(q): Query<ReposQuery>,
) -> impl IntoResponse {
    let limit = api_limit(&q, 100, 500);
    match inner.db.list_aggregated_contributors(limit).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::error!("list_contributor_aggregates: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn list_candidate_profiles(
    Extension(inner): Extension<Arc<Inner>>,
    Query(q): Query<ReposQuery>,
) -> impl IntoResponse {
    let limit = api_limit(&q, 50, 200);
    match inner.db.list_candidate_profiles(limit).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::error!("list_candidate_profiles: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn api_repo_contributors_cached(
    Extension(inner): Extension<Arc<Inner>>,
    Path((owner, repo)): Path<(String, String)>,
) -> impl IntoResponse {
    let full = format!("{owner}/{repo}");
    match inner.db.list_contributors_for_repo(&full).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::error!("api_repo_contributors_cached: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn list_repos(
    Extension(inner): Extension<Arc<Inner>>,
    Query(q): Query<ReposQuery>,
) -> impl IntoResponse {
    let limit = api_limit(&q, 100, 500);
    match inner.db.list_ranked(limit).await {
        Ok(rows) => Json(rows).into_response(),
        Err(e) => {
            tracing::error!("list_repos: {e}");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

async fn api_me(
    Extension(inner): Extension<Arc<Inner>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let cookie_hdr = headers
        .get(COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    for (k, v) in parse_cookies(cookie_hdr) {
        if k == SESSION_COOKIE {
            if let Some((login, github_id)) = verify_session(&inner.session_secret, v) {
                return Json(json!({ "user": { "login": login, "github_id": github_id } })).into_response();
            }
        }
    }
    Json(json!({ "user": serde_json::Value::Null })).into_response()
}

async fn github_webhook(
    Extension(inner): Extension<Arc<Inner>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    let Some(secret) = inner.webhook_secret.as_deref() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            "GITHUB_WEBHOOK_SECRET not set",
        )
            .into_response();
    };

    let sig = headers
        .get("x-hub-signature-256")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if verify_github_signature(secret, body.as_ref(), sig).is_err() {
        return StatusCode::UNAUTHORIZED.into_response();
    }

    let event = headers
        .get("x-github-event")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    if let Ok(v) = serde_json::from_slice::<Value>(body.as_ref()) {
        match event {
            "pull_request" | "issues" => {
                if let Some(repo) = v
                    .get("repository")
                    .and_then(|r| r.get("full_name"))
                    .and_then(|n| n.as_str())
                {
                    if let Err(e) = inner.db.bump_score(repo, 0.5).await {
                        tracing::warn!(repo, "bump_score: {e}");
                    }
                }
            }
            "installation" => tracing::info!("installation event"),
            _ => {}
        }
    }

    StatusCode::NO_CONTENT.into_response()
}

async fn trigger_scan(Extension(inner): Extension<Arc<Inner>>) -> impl IntoResponse {
    if inner
        .scan_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (StatusCode::CONFLICT, "scan already running").into_response();
    }

    let st = inner.clone();
    tokio::spawn(async move {
        let r = run_scan(
            st.installation_auth.as_ref(),
            st.db.as_ref(),
            &st.scan_options,
        )
        .await;
        st.scan_running.store(false, Ordering::SeqCst);
        match &r {
            Ok(s) => tracing::info!(discovered = s.discovered, enriched = s.enriched, "manual scan"),
            Err(e) => tracing::error!("manual scan: {e}"),
        }
    });

    (StatusCode::ACCEPTED, "scan started").into_response()
}

async fn trigger_contributors_sync(Extension(inner): Extension<Arc<Inner>>) -> impl IntoResponse {
    if inner
        .contributors_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return (StatusCode::CONFLICT, "contributors sync already running").into_response();
    }

    let opts = inner.contrib_scan_options.clone();
    let st = inner.clone();
    tokio::spawn(async move {
        let r = run_contributors_pipeline(
            st.installation_auth.as_ref(),
            st.db.as_ref(),
            &opts,
        )
        .await;
        st.contributors_running.store(false, Ordering::SeqCst);
        match &r {
            Ok(s) => tracing::info!(
                bands = s.search_bands_run,
                search_cached = s.search_repos_upserted,
                repos = s.repos_with_contributors_fetched,
                contrib_rows = s.contributor_upserts,
                profiles = s.profiles_upserted,
                "contributors pipeline"
            ),
            Err(e) => tracing::error!("contributors pipeline: {e}"),
        }
    });

    (StatusCode::ACCEPTED, "contributors sync started").into_response()
}

async fn oauth_github_start(Extension(inner): Extension<Arc<Inner>>) -> impl IntoResponse {
    let Some(client) = inner.oauth_client.as_ref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "OAuth not configured").into_response();
    };

    let (authorize_url, csrf) = client
        .authorize_url(|| CsrfToken::new_random_len(32))
        .add_scope(Scope::new("read:user".into()))
        .url();

    let url = authorize_url.to_string();
    let cookie = format!(
        "oauth_state={}; Path=/; HttpOnly; SameSite=Lax; Max-Age=600",
        csrf.secret()
    );
    let hv = HeaderValue::from_str(&cookie).unwrap_or_else(|_| HeaderValue::from_static(""));

    (
        AppendHeaders([(SET_COOKIE, hv)]),
        Redirect::temporary(&url),
    )
        .into_response()
}

async fn oauth_github_callback(
    Extension(inner): Extension<Arc<Inner>>,
    Query(q): Query<OAuthCallback>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let Some(client) = inner.oauth_client.as_ref() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "OAuth not configured").into_response();
    };

    let Some(code) = q.code.clone() else {
        return (StatusCode::BAD_REQUEST, "missing code").into_response();
    };
    let Some(state) = q.state.clone() else {
        return (StatusCode::BAD_REQUEST, "missing state").into_response();
    };

    let cookie_hdr = headers
        .get(COOKIE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let mut ok = false;
    for (k, v) in parse_cookies(cookie_hdr) {
        if k == "oauth_state" && v == state.as_str() {
            ok = true;
            break;
        }
    }
    if !ok {
        return (StatusCode::BAD_REQUEST, "invalid oauth state").into_response();
    }

    let token = match client
        .exchange_code(AuthorizationCode::new(code))
        .request_async(async_http_client)
        .await
    {
        Ok(t) => t,
        Err(e) => {
            tracing::error!("token exchange: {e}");
            return (StatusCode::BAD_GATEWAY, "token exchange failed").into_response();
        }
    };

    let access = token.access_token().secret();
    let user_resp = match reqwest::Client::new()
        .get("https://api.github.com/user")
        .header("Authorization", format!("Bearer {access}"))
        .header("User-Agent", concat!("rust-gh-hiring/", env!("CARGO_PKG_VERSION")))
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
    {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("github user: {e}");
            return (StatusCode::BAD_GATEWAY, "user fetch failed").into_response();
        }
    };

    if !user_resp.status().is_success() {
        return (StatusCode::BAD_GATEWAY, "user fetch failed").into_response();
    }

    let u: Value = match user_resp.json().await {
        Ok(v) => v,
        Err(_) => return (StatusCode::BAD_GATEWAY, "user json").into_response(),
    };

    let Some(login) = u["login"].as_str().map(str::to_string) else {
        return (StatusCode::BAD_GATEWAY, "no login").into_response();
    };
    let Some(gid) = u["id"].as_i64() else {
        return (StatusCode::BAD_GATEWAY, "no id").into_response();
    };
    let avatar = u["avatar_url"].as_str();

    if let Err(e) = inner.db.upsert_oauth_user(gid, &login, avatar).await {
        tracing::error!("upsert user: {e}");
        return (StatusCode::INTERNAL_SERVER_ERROR, "db").into_response();
    }

    let session_val = match sign_session(&inner.session_secret, &login, gid) {
        Ok(v) => v,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "session").into_response(),
    };

    let clear_state = "oauth_state=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0";
    let session_cookie = format!(
        "{SESSION_COOKIE}={session_val}; Path=/; HttpOnly; SameSite=Lax; Max-Age=2592000"
    );

    let h1 = HeaderValue::from_str(clear_state).unwrap();
    let h2 = HeaderValue::from_str(&session_cookie).unwrap();

    (
        AppendHeaders([(SET_COOKIE, h1), (SET_COOKIE, h2)]),
        Redirect::to("/"),
    )
        .into_response()
}

async fn oauth_logout() -> impl IntoResponse {
    let c1 = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    let c2 = "oauth_state=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0";
    let h1 = HeaderValue::from_str(&c1).unwrap();
    let h2 = HeaderValue::from_str(c2).unwrap();
    (
        AppendHeaders([(SET_COOKIE, h1), (SET_COOKIE, h2)]),
        Redirect::to("/"),
    )
        .into_response()
}
