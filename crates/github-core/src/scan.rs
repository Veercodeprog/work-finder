use chrono::Utc;

use crate::auth::InstallationAuth;
use crate::db::{Database, RepositoryRow};
use crate::error::Result;
use crate::graphql::{GraphqlClient, RepoNode};
use crate::rest::RestClient;
use crate::scoring;

#[derive(Debug, Clone)]
pub struct ScanOptions {
    pub search_query: String,
    pub enrich_limit: usize,
    /// Max GraphQL search pages (30 repos each by default).
    pub graphql_max_pages: u32,
    pub graphql_page_size: i32,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            search_query: "language:Rust stars:>10".into(),
            enrich_limit: 40,
            graphql_max_pages: 5,
            graphql_page_size: 30,
        }
    }
}

#[derive(Debug, Default)]
pub struct ScanSummary {
    pub discovered: usize,
    pub upserted_baseline: usize,
    pub enriched: usize,
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        s.chars().take(max).collect::<String>()
    }
}

fn baseline_row(node: &RepoNode, now: &str) -> RepositoryRow {
    let topics_json = serde_json::to_string(&node.topics).unwrap_or_else(|_| "[]".into());
    let score = scoring::score_repository(node, None, 0, 0);
    RepositoryRow {
        github_id: node.github_id,
        full_name: node.full_name.clone(),
        owner_login: node.owner_login.clone(),
        name: node.name.clone(),
        html_url: node.html_url.clone(),
        description: node.description.clone(),
        stargazers: node.stargazers,
        language: node.language.clone(),
        topics_json,
        readme_excerpt: None,
        issues_help_wanted: 0,
        recent_merged_prs: 0,
        score,
        updated_at: now.to_string(),
    }
}

/// GraphQL discovery for all matching repos, then REST enrichment for the top candidates by stars.
pub async fn run_scan(auth: &InstallationAuth, db: &Database, options: &ScanOptions) -> Result<ScanSummary> {
    let gql = GraphqlClient::new(auth.clone());
    let rest = RestClient::new(auth.clone());

    let repos = gql
        .search_repositories(
            &options.search_query,
            options.graphql_max_pages,
            options.graphql_page_size,
        )
        .await?;

    let discovered = repos.len();
    let now = Utc::now().to_rfc3339();

    for node in &repos {
        let row = baseline_row(node, &now);
        db.upsert_repository(&row).await?;
    }
    let upserted_baseline = discovered;

    let mut sorted = repos;
    sorted.sort_by(|a, b| b.stargazers.cmp(&a.stargazers));
    let to_enrich: Vec<_> = sorted.into_iter().take(options.enrich_limit).collect();
    let mut enriched = 0usize;

    for node in to_enrich {
        let readme = match rest.readme_raw(&node.owner_login, &node.name).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!(repo = %node.full_name, "readme fetch: {e}");
                None
            }
        };
        let excerpt = readme.as_ref().map(|s| truncate(s, 2000));

        let issues_help = match rest.count_friendly_issues(&node.owner_login, &node.name).await {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!(repo = %node.full_name, "issues search: {e}");
                0
            }
        };

        let merged = match rest
            .count_recent_merged_prs(&node.owner_login, &node.name, 90)
            .await
        {
            Ok(n) => n,
            Err(e) => {
                tracing::warn!(repo = %node.full_name, "merged PR search: {e}");
                0
            }
        };

        let score = scoring::score_repository(&node, readme.as_deref(), issues_help, merged);
        let topics_json = serde_json::to_string(&node.topics).unwrap_or_else(|_| "[]".into());

        let row = RepositoryRow {
            github_id: node.github_id,
            full_name: node.full_name,
            owner_login: node.owner_login,
            name: node.name,
            html_url: node.html_url,
            description: node.description,
            stargazers: node.stargazers,
            language: node.language,
            topics_json,
            readme_excerpt: excerpt,
            issues_help_wanted: issues_help,
            recent_merged_prs: merged,
            score,
            updated_at: now.clone(),
        };
        db.upsert_repository(&row).await?;
        enriched += 1;
    }

    Ok(ScanSummary {
        discovered,
        upserted_baseline,
        enriched,
    })
}
