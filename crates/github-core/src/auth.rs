use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use parking_lot::RwLock;
use serde::Serialize;
use serde_json::Value;

use crate::config::AppConfig;
use crate::error::{CoreError, Result};
use crate::github_api::{ACCEPT_GITHUB_JSON, REST_API_ROOT};

#[derive(Debug, Serialize)]
struct JwtClaims {
    /// Issued at (GitHub recommends ~60s in the past for clock skew).
    iat: i64,
    /// Expiration — must be ≤ 10 minutes from `iat`.
    exp: i64,
    /// Issuer: GitHub recommends the app **Client ID**; numeric App ID is also accepted.
    /// See [Generating a JWT for a GitHub App](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-json-web-token-jwt-for-a-github-app).
    iss: String,
}

#[derive(Clone)]
pub struct InstallationAuth {
    installation_id: u64,
    encoding_key: Arc<EncodingKey>,
    client: reqwest::Client,
    cache: Arc<RwLock<Option<CachedToken>>>,
    /// Value of JWT `iss` (client ID string or numeric app id).
    jwt_issuer: String,
    /// `X-GitHub-Api-Version` on every REST and GraphQL call.
    api_version: String,
}

#[derive(Clone)]
struct CachedToken {
    token: String,
    refresh_before: DateTime<Utc>,
}

impl InstallationAuth {
    /// Build auth from loaded [`AppConfig`] (env). Uses `GITHUB_APP_CLIENT_ID` for JWT `iss` when set.
    pub fn from_app_config(config: &AppConfig) -> Result<Self> {
        Self::build(
            config.installation_id,
            &config.private_key_pem,
            config
                .github_app_client_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .unwrap_or_else(|| config.app_id.to_string()),
            &config.github_api_version,
        )
    }

    fn build(
        installation_id: u64,
        private_key_pem: &str,
        jwt_issuer: String,
        api_version: &str,
    ) -> Result<Self> {
        let encoding_key = EncodingKey::from_rsa_pem(private_key_pem.as_bytes())?;
        let client = reqwest::Client::builder()
            // Required by GitHub; use an identifiable app name. See REST “User-Agent”.
            .user_agent(concat!("rust-gh-hiring/", env!("CARGO_PKG_VERSION")))
            .build()?;

        Ok(Self {
            installation_id,
            encoding_key: Arc::new(encoding_key),
            client,
            cache: Arc::new(RwLock::new(None)),
            jwt_issuer,
            api_version: api_version.to_string(),
        })
    }

    /// Apply headers required for GitHub REST and GraphQL with an installation (or app) token.
    pub(crate) fn apply_github_headers(
        &self,
        request: reqwest::RequestBuilder,
        bearer_token: &str,
    ) -> reqwest::RequestBuilder {
        request
            .header("Authorization", format!("Bearer {bearer_token}"))
            .header("Accept", ACCEPT_GITHUB_JSON)
            .header("X-GitHub-Api-Version", &self.api_version)
    }

    fn build_jwt(&self) -> Result<String> {
        let now = Utc::now().timestamp();
        let exp = now + 600; // max 10 minutes
        let claims = JwtClaims {
            iat: now - 60,
            exp,
            iss: self.jwt_issuer.clone(),
        };
        let mut header = Header::new(Algorithm::RS256);
        header.typ = Some("JWT".into());
        Ok(encode(&header, &claims, self.encoding_key.as_ref())?)
    }

    async fn fetch_installation_token(&self) -> Result<CachedToken> {
        let jwt = self.build_jwt()?;
        let url = format!(
            "{REST_API_ROOT}/app/installations/{}/access_tokens",
            self.installation_id
        );
        let res = self
            .apply_github_headers(self.client.post(&url), &jwt)
            .send()
            .await?;

        let status = res.status();
        let body = res.text().await?;
        if !status.is_success() {
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: body,
            });
        }

        let v: Value = serde_json::from_str(&body)?;
        let token = v["token"]
            .as_str()
            .ok_or_else(|| CoreError::Config("missing token in installation response".into()))?
            .to_string();
        let expires_at = v["expires_at"]
            .as_str()
            .ok_or_else(|| CoreError::Config("missing expires_at in installation response".into()))?;
        let expires: DateTime<Utc> = DateTime::parse_from_rfc3339(expires_at)
            .map_err(|e| CoreError::Config(format!("bad expires_at: {e}")))?
            .with_timezone(&Utc);
        let refresh_before = expires - chrono::Duration::seconds(60);

        Ok(CachedToken {
            token,
            refresh_before,
        })
    }

    /// Returns a valid installation access token, refreshing from GitHub when needed.
    pub async fn installation_token(&self) -> Result<String> {
        {
            let guard = self.cache.read();
            if let Some(c) = guard.as_ref() {
                if Utc::now() < c.refresh_before {
                    return Ok(c.token.clone());
                }
            }
        }

        let fresh = self.fetch_installation_token().await?;
        let token = fresh.token.clone();
        *self.cache.write() = Some(fresh);
        Ok(token)
    }

    pub fn http_client(&self) -> &reqwest::Client {
        &self.client
    }

    pub fn api_version(&self) -> &str {
        &self.api_version
    }

    /// Best-effort wait using `x-ratelimit-reset` from a response (REST primary and GraphQL secondary).
    pub async fn wait_for_rate_limit_reset(headers: &reqwest::header::HeaderMap) {
        if let Some(reset) = headers.get("x-ratelimit-reset") {
            if let Ok(s) = reset.to_str() {
                if let Ok(ts) = s.parse::<i64>() {
                    let reset_at = chrono::DateTime::from_timestamp(ts, 0).unwrap_or(Utc::now());
                    let now = Utc::now();
                    if reset_at > now {
                        let wait = (reset_at - now).to_std().unwrap_or(Duration::from_secs(1));
                        let capped = wait.min(Duration::from_secs(120));
                        tracing::warn!("rate limited; sleeping {:?}", capped);
                        tokio::time::sleep(capped).await;
                    }
                }
            }
        } else {
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }
}
