use crate::error::{CoreError, Result};
use crate::github_api::DEFAULT_GITHUB_API_VERSION;

/// Loaded application configuration (GitHub App + optional tuning).
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub app_id: u64,
    /// Optional app **Client ID** for JWT `iss` (GitHub recommends this over numeric App ID).
    pub github_app_client_id: Option<String>,
    pub installation_id: u64,
    pub private_key_pem: String,
    pub webhook_secret: Option<String>,
    /// PostgreSQL URL, e.g. `postgres://user:pass@localhost:5432/rust_gh_hiring`
    pub database_url: String,
    pub repo_search_query: String,
    pub enrich_limit: usize,
    pub scheduler_interval_secs: u64,
    pub bind_addr: String,
    /// `X-GitHub-Api-Version` for REST and GraphQL.
    pub github_api_version: String,
    /// GitHub OAuth (user login) — separate OAuth App from the GitHub App used for API scans.
    pub github_oauth_client_id: Option<String>,
    pub github_oauth_client_secret: Option<String>,
    /// Must match the callback URL registered on the OAuth App (e.g. `http://127.0.0.1:3000/oauth/github/callback`).
    pub oauth_callback_url: Option<String>,
    /// Secret for signing session cookies (32+ bytes recommended; use a random value in production).
    pub session_secret: Option<String>,
    /// Run banded `language:Rust` REST search and upsert `search_repo_cache` during contributors pipeline.
    pub contributors_refresh_search_cache: bool,
    /// Max repos (by stars in `repositories`) to pull `GET /repos/.../contributors` for.
    pub contributors_repo_scan_limit: i64,
    /// Top N aggregated logins to refresh profiles for (REST user + events + optional GraphQL).
    pub contributors_profile_refresh_limit: i64,
    /// Try GraphQL `contributionsCollection` when scoring candidates.
    pub contributors_use_graphql: bool,
}

impl AppConfig {
    pub fn from_env() -> Result<Self> {
        dotenvy::dotenv().ok();

        let app_id = std::env::var("GITHUB_APP_ID")
            .map_err(|_| CoreError::Config("GITHUB_APP_ID is required".into()))?
            .parse()
            .map_err(|_| CoreError::Config("GITHUB_APP_ID must be a number".into()))?;

        let github_app_client_id = std::env::var("GITHUB_APP_CLIENT_ID")
            .ok()
            .filter(|s| !s.trim().is_empty());

        let installation_id = std::env::var("GITHUB_APP_INSTALLATION_ID")
            .map_err(|_| CoreError::Config("GITHUB_APP_INSTALLATION_ID is required".into()))?
            .parse()
            .map_err(|_| CoreError::Config("GITHUB_APP_INSTALLATION_ID must be a number".into()))?;

        let key_path = std::env::var("GITHUB_APP_PRIVATE_KEY_PATH").unwrap_or_else(|_| {
            "./github-app-private-key.pem".to_string()
        });
        let private_key_pem = std::fs::read_to_string(&key_path).map_err(|e| {
            CoreError::Config(format!(
                "Could not read GITHUB_APP_PRIVATE_KEY_PATH ({key_path}): {e}"
            ))
        })?;

        let webhook_secret = std::env::var("GITHUB_WEBHOOK_SECRET").ok().filter(|s| !s.is_empty());

        let database_url = std::env::var("DATABASE_URL")
            .map_err(|_| CoreError::Config("DATABASE_URL is required (PostgreSQL)".into()))?;

        let db_lower = database_url.to_lowercase();
        if !db_lower.starts_with("postgres://") && !db_lower.starts_with("postgresql://") {
            return Err(CoreError::Config(
                "DATABASE_URL must be a PostgreSQL connection string (postgres:// or postgresql://)"
                    .into(),
            ));
        }

        let repo_search_query = std::env::var("GITHUB_REPO_SEARCH_QUERY")
            .unwrap_or_else(|_| "language:Rust stars:>10".to_string());

        let enrich_limit = std::env::var("SCAN_ENRICH_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(40);

        let scheduler_interval_secs = std::env::var("SCHEDULER_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(3600);

        let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "127.0.0.1:3000".to_string());

        let github_api_version = std::env::var("GITHUB_API_VERSION").unwrap_or_else(|_| {
            DEFAULT_GITHUB_API_VERSION.to_string()
        });

        let github_oauth_client_id = std::env::var("GITHUB_OAUTH_CLIENT_ID")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let github_oauth_client_secret = std::env::var("GITHUB_OAUTH_CLIENT_SECRET")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let oauth_callback_url = std::env::var("OAUTH_CALLBACK_URL")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let session_secret = std::env::var("SESSION_SECRET")
            .ok()
            .filter(|s| !s.trim().is_empty());

        let contributors_refresh_search_cache = std::env::var("CONTRIBUTORS_REFRESH_SEARCH_CACHE")
            .ok()
            .map(|s| matches!(s.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true);

        let contributors_repo_scan_limit = std::env::var("CONTRIBUTORS_REPO_SCAN_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(25);

        let contributors_profile_refresh_limit = std::env::var("CONTRIBUTORS_PROFILE_REFRESH_LIMIT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(40);

        let contributors_use_graphql = std::env::var("CONTRIBUTORS_USE_GRAPHQL")
            .ok()
            .map(|s| matches!(s.to_lowercase().as_str(), "1" | "true" | "yes"))
            .unwrap_or(true);

        Ok(Self {
            app_id,
            github_app_client_id,
            installation_id,
            private_key_pem,
            webhook_secret,
            database_url,
            repo_search_query,
            enrich_limit,
            scheduler_interval_secs,
            bind_addr,
            github_api_version,
            github_oauth_client_id,
            github_oauth_client_secret,
            oauth_callback_url,
            session_secret,
            contributors_refresh_search_cache,
            contributors_repo_scan_limit,
            contributors_profile_refresh_limit,
            contributors_use_graphql,
        })
    }
}
