//! Serializable rows for the UI and server functions (WASM build avoids `github-core` / sqlx).

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepoRow {
    pub github_id: i64,
    pub full_name: String,
    pub owner_login: String,
    pub name: String,
    pub html_url: String,
    pub description: Option<String>,
    pub stargazers: i64,
    pub language: Option<String>,
    pub topics_json: String,
    pub readme_excerpt: Option<String>,
    pub issues_help_wanted: i64,
    pub recent_merged_prs: i64,
    pub score: f64,
    pub updated_at: String,
}

/// Cached banded REST search hits (`search_repo_cache`).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DiscoverRepoRow {
    pub full_name: String,
    pub github_id: Option<i64>,
    pub stargazers: i64,
    pub html_url: String,
    pub description: Option<String>,
    pub search_band: Option<String>,
    pub updated_at: String,
}

/// Cross-repo aggregate from `repo_contributors`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContributorAggregateRow {
    pub contributor_login: String,
    pub total_contributions: i64,
    pub distinct_repos: i32,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CachedRepoContributorRow {
    pub repo_full_name: String,
    pub contributor_login: String,
    pub contributions: i64,
    pub avatar_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct CandidateProfileRow {
    pub login: String,
    pub github_id: Option<i64>,
    pub avatar_url: Option<String>,
    pub followers: i64,
    pub public_repos: i64,
    pub location: Option<String>,
    pub bio: Option<String>,
    pub aggregate_commits: i64,
    pub distinct_repos: i32,
    pub recent_activity_summary: Option<String>,
    pub graphql_contributions_json: Option<String>,
    pub rust_focus_score: f64,
    pub oss_contributor_score: f64,
    pub total_score: f64,
    pub updated_at: String,
}

#[cfg(feature = "ssr")]
impl From<github_core::RepositoryRow> for RepoRow {
    fn from(r: github_core::RepositoryRow) -> Self {
        Self {
            github_id: r.github_id,
            full_name: r.full_name,
            owner_login: r.owner_login,
            name: r.name,
            html_url: r.html_url,
            description: r.description,
            stargazers: r.stargazers,
            language: r.language,
            topics_json: r.topics_json,
            readme_excerpt: r.readme_excerpt,
            issues_help_wanted: r.issues_help_wanted,
            recent_merged_prs: r.recent_merged_prs,
            score: r.score,
            updated_at: r.updated_at,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<github_core::SearchCachedRepoRow> for DiscoverRepoRow {
    fn from(r: github_core::SearchCachedRepoRow) -> Self {
        Self {
            full_name: r.full_name,
            github_id: r.github_id,
            stargazers: r.stargazers,
            html_url: r.html_url,
            description: r.description,
            search_band: r.search_band,
            updated_at: r.updated_at,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<github_core::ContributorAggregateRow> for ContributorAggregateRow {
    fn from(r: github_core::ContributorAggregateRow) -> Self {
        Self {
            contributor_login: r.contributor_login,
            total_contributions: r.total_contributions,
            distinct_repos: r.distinct_repos,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<github_core::RepoContributorRow> for CachedRepoContributorRow {
    fn from(r: github_core::RepoContributorRow) -> Self {
        Self {
            repo_full_name: r.repo_full_name,
            contributor_login: r.contributor_login,
            contributions: r.contributions,
            avatar_url: r.avatar_url,
            updated_at: r.updated_at,
        }
    }
}

#[cfg(feature = "ssr")]
impl From<github_core::CandidateProfileRow> for CandidateProfileRow {
    fn from(r: github_core::CandidateProfileRow) -> Self {
        Self {
            login: r.login,
            github_id: r.github_id,
            avatar_url: r.avatar_url,
            followers: r.followers,
            public_repos: r.public_repos,
            location: r.location,
            bio: r.bio,
            aggregate_commits: r.aggregate_commits,
            distinct_repos: r.distinct_repos,
            recent_activity_summary: r.recent_activity_summary,
            graphql_contributions_json: r.graphql_contributions_json,
            rust_focus_score: r.rust_focus_score,
            oss_contributor_score: r.oss_contributor_score,
            total_score: r.total_score,
            updated_at: r.updated_at,
        }
    }
}
