use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::Value;

use crate::auth::InstallationAuth;
use crate::error::{CoreError, Result};
use crate::github_api::REST_API_ROOT;

pub struct RestClient {
    auth: InstallationAuth,
}

/// One repository from [Search repositories](https://docs.github.com/en/rest/search/search#search-repositories).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SearchRepoItem {
    pub id: i64,
    pub full_name: String,
    pub stargazers_count: i64,
    pub html_url: String,
    pub description: Option<String>,
}

/// One row from [List repository contributors](https://docs.github.com/en/rest/repos/repos#list-repository-contributors).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContributorApi {
    pub login: String,
    pub id: i64,
    pub contributions: i64,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct UserPublicProfile {
    pub login: String,
    pub id: i64,
    pub avatar_url: Option<String>,
    pub followers: i64,
    pub public_repos: i64,
    pub location: Option<String>,
    pub bio: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GhContributor {
    login: String,
    id: i64,
    contributions: i64,
    avatar_url: Option<String>,
}

impl RestClient {
    pub fn new(auth: InstallationAuth) -> Self {
        Self { auth }
    }

    async fn get_with_auth(&self, url: &str) -> Result<reqwest::Response> {
        let token = self.auth.installation_token().await?;
        let res = self
            .auth
            .apply_github_headers(self.auth.http_client().get(url), &token)
            .send()
            .await?;

        if res.status() == reqwest::StatusCode::FORBIDDEN
            || res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
        {
            InstallationAuth::wait_for_rate_limit_reset(res.headers()).await;
            let token = self.auth.installation_token().await?;
            return self
                .auth
                .apply_github_headers(self.auth.http_client().get(url), &token)
                .send()
                .await
                .map_err(Into::into);
        }

        Ok(res)
    }

    /// Parse `Link: <url>; rel="next", ...` for pagination.
    pub fn next_page_url(headers: &reqwest::header::HeaderMap) -> Option<String> {
        let link = headers.get("link")?.to_str().ok()?;
        for part in link.split(',') {
            let part = part.trim();
            if part.contains("rel=\"next\"") || part.contains("rel=next") {
                let start = part.find('<')? + 1;
                let end = part.find('>')?;
                return Some(part[start..end].to_string());
            }
        }
        None
    }

    /// Search repositories; **max ~1,000 items per query** (GitHub). Uses `per_page=100` and pages until exhausted.
    pub async fn search_repositories_capped(&self, q: &str) -> Result<Vec<SearchRepoItem>> {
        let mut all = Vec::new();
        let mut page = 1u32;
        loop {
            if all.len() >= 1000 {
                break;
            }
            let url = format!(
                "{REST_API_ROOT}/search/repositories?q={}&per_page=100&sort=stars&order=desc&page={}",
                urlencoding::encode(q),
                page
            );
            let res = self.get_with_auth(&url).await?;
            let status = res.status();
            let headers = res.headers().clone();
            let text = res.text().await?;
            if !status.is_success() {
                return Err(CoreError::GithubApi {
                    status: status.as_u16(),
                    message: text,
                });
            }
            let v: Value = serde_json::from_str(&text)?;
            let items = v["items"].as_array().cloned().unwrap_or_default();
            let page_len = items.len();
            if page_len == 0 {
                break;
            }
            for it in items {
                if let Some(s) = search_item_from_value(&it) {
                    all.push(s);
                }
                if all.len() >= 1000 {
                    break;
                }
            }
            let has_next = Self::next_page_url(&headers).is_some();
            if !has_next || page_len < 100 {
                break;
            }
            page += 1;
            if page > 15 {
                break;
            }
        }
        Ok(all)
    }

    /// [List contributors](https://docs.github.com/en/rest/repos/repos#list-repository-contributors) with `per_page=100` and pagination.
    pub async fn repo_contributors_all_pages(&self, owner: &str, repo: &str) -> Result<Vec<ContributorApi>> {
        let mut all = Vec::new();
        for page in 1u32..=30u32 {
            let url = format!(
                "{REST_API_ROOT}/repos/{owner}/{repo}/contributors?per_page=100&page={page}"
            );
            let res = self.get_with_auth(&url).await?;
            if res.status() == StatusCode::NOT_FOUND {
                return Ok(all);
            }
            let status = res.status();
            let text = res.text().await?;
            if !status.is_success() {
                return Err(CoreError::GithubApi {
                    status: status.as_u16(),
                    message: text,
                });
            }
            let parsed: Vec<GhContributor> = serde_json::from_str(&text).unwrap_or_default();
            if parsed.is_empty() {
                break;
            }
            let n = parsed.len();
            for c in parsed {
                all.push(ContributorApi {
                    login: c.login,
                    id: c.id,
                    contributions: c.contributions,
                    avatar_url: c.avatar_url,
                });
            }
            if n < 100 {
                break;
            }
        }
        Ok(all)
    }

    /// [Get a user](https://docs.github.com/en/rest/users/users#get-a-user) (public fields).
    pub async fn get_user_public_profile(&self, login: &str) -> Result<Option<UserPublicProfile>> {
        let url = format!("{REST_API_ROOT}/users/{login}");
        let res = self.get_with_auth(&url).await?;
        if res.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: text,
            });
        }
        Ok(serde_json::from_str(&text).ok())
    }

    /// [List public events](https://docs.github.com/en/rest/activity/events#list-public-events-for-a-user) — summarized for scoring.
    pub async fn summarize_user_public_events(&self, login: &str, max: usize) -> Result<String> {
        let url = format!(
            "{REST_API_ROOT}/users/{login}/events/public?per_page={}",
            max.min(100)
        );
        let res = self.get_with_auth(&url).await?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Ok(String::new());
        }
        let arr: Vec<Value> = serde_json::from_str(&text).unwrap_or_default();
        let mut parts = Vec::new();
        for ev in arr.iter().take(20) {
            let typ = ev["type"].as_str().unwrap_or("?");
            let repo = ev["repo"]["name"].as_str().unwrap_or("");
            parts.push(format!("{typ}:{repo}"));
        }
        Ok(parts.join("; "))
    }

    /// README body as UTF-8 (JSON response with base64 `content`, per [Get a repository README](https://docs.github.com/en/rest/repos/contents#get-a-repository-readme)).
    pub async fn readme_raw(&self, owner: &str, repo: &str) -> Result<Option<String>> {
        let url = format!("{REST_API_ROOT}/repos/{owner}/{repo}/readme");
        let res = self.get_with_auth(&url).await?;
        if res.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: body,
            });
        }

        let v: serde_json::Value = res.json().await?;
        let content = v["content"].as_str();
        let encoding = v["encoding"].as_str().unwrap_or("base64");
        match (content, encoding) {
            (Some(b64), "base64") => {
                use base64::{engine::general_purpose::STANDARD, Engine};
                let bytes = STANDARD
                    .decode(b64.replace('\n', "").as_bytes())
                    .map_err(|e| CoreError::Config(format!("readme base64: {e}")))?;
                Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
            }
            _ => Ok(None),
        }
    }

    pub async fn count_friendly_issues(&self, owner: &str, repo: &str) -> Result<i64> {
        let q = format!(
            "repo:{}/{} is:issue is:open (label:\"help wanted\" OR label:\"good first issue\")",
            owner, repo
        );
        let url = format!(
            "{REST_API_ROOT}/search/issues?q={}&per_page=1",
            urlencoding::encode(&q)
        );
        let res = self.get_with_auth(&url).await?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: text,
            });
        }
        let v: serde_json::Value = serde_json::from_str(&text)?;
        Ok(v["total_count"].as_i64().unwrap_or(0))
    }

    pub async fn count_recent_merged_prs(&self, owner: &str, repo: &str, days: i64) -> Result<i64> {
        let since = chrono::Utc::now() - chrono::Duration::days(days);
        let since_str = since.format("%Y-%m-%d").to_string();
        let q = format!(
            "repo:{}/{} is:pr is:merged merged:>={}",
            owner, repo, since_str
        );
        let url = format!(
            "{REST_API_ROOT}/search/issues?q={}&per_page=1",
            urlencoding::encode(&q)
        );
        let res = self.get_with_auth(&url).await?;
        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: text,
            });
        }
        let v: serde_json::Value = serde_json::from_str(&text)?;
        Ok(v["total_count"].as_i64().unwrap_or(0))
    }
}

fn search_item_from_value(v: &Value) -> Option<SearchRepoItem> {
    Some(SearchRepoItem {
        id: v["id"].as_i64()?,
        full_name: v["full_name"].as_str()?.to_string(),
        stargazers_count: v["stargazers_count"].as_i64().unwrap_or(0),
        html_url: v["html_url"].as_str()?.to_string(),
        description: v["description"].as_str().map(str::to_string),
    })
}
