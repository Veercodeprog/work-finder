use serde::Deserialize;
use serde_json::json;

use crate::auth::InstallationAuth;
use crate::error::{CoreError, Result};
use crate::github_api::GRAPHQL_URL;

#[derive(Debug, Clone)]
pub struct RepoNode {
    pub github_id: i64,
    pub full_name: String,
    pub owner_login: String,
    pub name: String,
    pub html_url: String,
    pub description: Option<String>,
    pub stargazers: i64,
    pub language: Option<String>,
    pub topics: Vec<String>,
}

#[derive(Deserialize)]
struct GraphqlResponse {
    data: Option<SearchData>,
    errors: Option<Vec<GraphqlError>>,
}

#[derive(Deserialize)]
struct GraphqlError {
    message: String,
    /// e.g. `RATE_LIMITED` — see [GraphQL resource limitations](https://docs.github.com/en/graphql/overview/resource-limitations)
    #[serde(rename = "type")]
    error_type: Option<String>,
}

#[derive(Deserialize)]
struct SearchData {
    search: SearchConnection,
}

#[derive(Deserialize)]
struct SearchConnection {
    #[serde(default)]
    page_info: PageInfo,
    #[serde(default)]
    nodes: Vec<Option<RepoNodeRaw>>,
}

#[derive(Deserialize, Default)]
struct PageInfo {
    #[serde(default)]
    has_next_page: bool,
    #[serde(default)]
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RepoNodeRaw {
    database_id: Option<i64>,
    name: String,
    name_with_owner: String,
    url: String,
    description: Option<String>,
    stargazer_count: i64,
    primary_language: Option<Language>,
    repository_topics: Option<TopicConnection>,
    owner: Owner,
}

#[derive(Deserialize)]
struct Language {
    name: String,
}

#[derive(Deserialize)]
struct TopicConnection {
    nodes: Vec<Option<TopicNode>>,
}

#[derive(Deserialize)]
struct TopicNode {
    topic: TopicName,
}

#[derive(Deserialize)]
struct TopicName {
    name: String,
}

#[derive(Deserialize)]
struct Owner {
    login: String,
}

pub struct GraphqlClient {
    auth: InstallationAuth,
}

impl GraphqlClient {
    pub fn new(auth: InstallationAuth) -> Self {
        Self { auth }
    }

    fn graphql_rate_limited(errors: &[GraphqlError]) -> bool {
        errors.iter().any(|e| {
            matches!(e.error_type.as_deref(), Some("RATE_LIMITED" | "THROTTLED"))
                || e.message.to_lowercase().contains("rate limit")
        })
    }

    pub async fn search_repositories(
        &self,
        search_query: &str,
        max_pages: u32,
        page_size: i32,
    ) -> Result<Vec<RepoNode>> {
        let mut all = Vec::new();
        let mut cursor: Option<String> = None;

        for _ in 0..max_pages {
            let mut attempt = 0u32;
            let page_result = loop {
                attempt += 1;
                let token = self.auth.installation_token().await?;
                let query = r#"
                query($q: String!, $first: Int!, $after: String) {
                  search(query: $q, type: REPOSITORY, first: $first, after: $after) {
                    pageInfo { hasNextPage endCursor }
                    nodes {
                      ... on Repository {
                        databaseId
                        name
                        nameWithOwner
                        url
                        description
                        stargazerCount
                        primaryLanguage { name }
                        repositoryTopics(first: 20) {
                          nodes { topic { name } }
                        }
                        owner { ... on User { login } ... on Organization { login } }
                      }
                    }
                  }
                }
            "#;

                let body = json!({
                    "query": query,
                    "variables": {
                        "q": search_query,
                        "first": page_size,
                        "after": cursor,
                    }
                });

                let res = self
                    .auth
                    .apply_github_headers(
                        self.auth.http_client().post(GRAPHQL_URL),
                        &token,
                    )
                    .json(&body)
                    .send()
                    .await?;

                if res.status() == reqwest::StatusCode::FORBIDDEN
                    || res.status() == reqwest::StatusCode::TOO_MANY_REQUESTS
                {
                    InstallationAuth::wait_for_rate_limit_reset(res.headers()).await;
                    if attempt >= 5 {
                        return Err(CoreError::GithubApi {
                            status: res.status().as_u16(),
                            message: "GraphQL rate limited after retries".into(),
                        });
                    }
                    continue;
                }

                let status = res.status();
                let headers = res.headers().clone();
                let text = res.text().await?;
                if !status.is_success() {
                    return Err(CoreError::GithubApi {
                        status: status.as_u16(),
                        message: text,
                    });
                }

                let parsed: GraphqlResponse = serde_json::from_str(&text)?;
                if let Some(ref errs) = parsed.errors {
                    if Self::graphql_rate_limited(errs) && attempt < 5 {
                        InstallationAuth::wait_for_rate_limit_reset(&headers).await;
                        continue;
                    }
                    let msg = errs
                        .iter()
                        .map(|e| e.message.as_str())
                        .collect::<Vec<_>>()
                        .join("; ");
                    break Err(CoreError::GithubApi {
                        status: 422,
                        message: msg,
                    });
                }

                break Ok(parsed);
            }?;

            let Some(data) = page_result.data else {
                break;
            };

            let search = data.search;
            for n in search.nodes.into_iter().flatten() {
                let Some(db_id) = n.database_id else {
                    continue;
                };
                let topics = n
                    .repository_topics
                    .map(|t| {
                        t.nodes
                            .into_iter()
                            .flatten()
                            .map(|x| x.topic.name)
                            .collect()
                    })
                    .unwrap_or_default();

                all.push(RepoNode {
                    github_id: db_id,
                    full_name: n.name_with_owner,
                    owner_login: n.owner.login,
                    name: n.name,
                    html_url: n.url,
                    description: n.description,
                    stargazers: n.stargazer_count,
                    language: n.primary_language.map(|l| l.name),
                    topics,
                });
            }

            if !search.page_info.has_next_page {
                break;
            }
            cursor = search.page_info.end_cursor;
        }

        Ok(all)
    }

    /// Optional richer per-user contribution totals in one round-trip ([`contributionsCollection`](https://docs.github.com/en/graphql/reference/objects#contributionscollection)).
    /// May return `None` if the API does not expose data for this actor (e.g. non-viewer users).
    pub async fn user_contributions_last_year(
        &self,
        login: &str,
    ) -> Result<Option<UserContributionGraphql>> {
        let from = (chrono::Utc::now() - chrono::Duration::days(365))
            .format("%Y-%m-%dT00:00:00Z")
            .to_string();
        let to = chrono::Utc::now().format("%Y-%m-%dT23:59:59Z").to_string();

        let gql = r#"
        query($login: String!, $from: DateTime!, $to: DateTime!) {
          user(login: $login) {
            contributionsCollection(from: $from, to: $to) {
              totalCommitContributions
              totalIssueContributions
              totalPullRequestContributions
              totalPullRequestReviewContributions
            }
          }
        }"#;

        let token = self.auth.installation_token().await?;
        let body = json!({
            "query": gql,
            "variables": {
                "login": login,
                "from": from,
                "to": to,
            }
        });

        let res = self
            .auth
            .apply_github_headers(self.auth.http_client().post(GRAPHQL_URL), &token)
            .json(&body)
            .send()
            .await?;

        let status = res.status();
        let text = res.text().await?;
        if !status.is_success() {
            return Err(CoreError::GithubApi {
                status: status.as_u16(),
                message: text,
            });
        }

        let parsed: UserContribGraphqlResponse = serde_json::from_str(&text)?;
        if parsed.errors.is_some() {
            return Ok(None);
        }
        let Some(data) = parsed.data else {
            return Ok(None);
        };
        let Some(u) = data.user else {
            return Ok(None);
        };
        let Some(cc) = u.contributions_collection else {
            return Ok(None);
        };

        Ok(Some(UserContributionGraphql {
            commit_contributions: cc.total_commit_contributions,
            pr_contributions: cc.total_pull_request_contributions,
            issue_contributions: cc.total_issue_contributions,
            review_contributions: cc.total_pull_request_review_contributions,
        }))
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct UserContributionGraphql {
    pub commit_contributions: Option<i64>,
    pub pr_contributions: Option<i64>,
    pub issue_contributions: Option<i64>,
    pub review_contributions: Option<i64>,
}

#[derive(Deserialize)]
struct UserContribGraphqlResponse {
    data: Option<UserContribData>,
    errors: Option<Vec<GraphqlError>>,
}

#[derive(Deserialize)]
struct UserContribData {
    user: Option<UserContribUser>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserContribUser {
    contributions_collection: Option<UserContribCollection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UserContribCollection {
    total_commit_contributions: Option<i64>,
    total_issue_contributions: Option<i64>,
    total_pull_request_contributions: Option<i64>,
    total_pull_request_review_contributions: Option<i64>,
}
