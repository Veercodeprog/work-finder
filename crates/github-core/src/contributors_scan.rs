//! Fetch popular Rust repos (banded search), repo contributors, aggregate counts, and scored profiles.

use crate::auth::InstallationAuth;
use crate::db::{
    CandidateProfileRow, Database,
};
use crate::error::Result;
use crate::graphql::GraphqlClient;
use crate::profile_score::{score_candidate, UserProfileSignals};
use crate::rest::RestClient;
use crate::search_split::rust_repo_discovery_bands;

#[derive(Debug, Clone)]
pub struct ContribScanOptions {
    /// Run banded REST search and fill `search_repo_cache`.
    pub refresh_search_cache: bool,
    /// Max repositories to pull contributors for (from `repositories` table by stars).
    pub repo_scan_limit: i64,
    /// How many top aggregated logins to refresh profiles for.
    pub profile_refresh_limit: i64,
    /// Try GraphQL `contributionsCollection` (may be null for non-viewer).
    pub use_graphql_for_profiles: bool,
}

impl Default for ContribScanOptions {
    fn default() -> Self {
        Self {
            refresh_search_cache: true,
            repo_scan_limit: 25,
            profile_refresh_limit: 40,
            use_graphql_for_profiles: true,
        }
    }
}

#[derive(Debug, Default)]
pub struct ContribScanSummary {
    pub search_bands_run: usize,
    pub search_repos_upserted: usize,
    pub repos_with_contributors_fetched: usize,
    pub contributor_upserts: usize,
    pub profiles_upserted: usize,
}

pub async fn run_contributors_pipeline(
    auth: &InstallationAuth,
    db: &Database,
    options: &ContribScanOptions,
) -> Result<ContribScanSummary> {
    let rest = RestClient::new(auth.clone());
    let gql = GraphqlClient::new(auth.clone());
    let mut summary = ContribScanSummary::default();

    if options.refresh_search_cache {
        for band in rust_repo_discovery_bands() {
            let items = rest.search_repositories_capped(&band).await?;
            summary.search_bands_run += 1;
            for it in items {
                db.upsert_search_repo_cache(
                    &it.full_name,
                    it.id,
                    it.stargazers_count,
                    &it.html_url,
                    it.description.as_deref(),
                    &band,
                )
                .await?;
                summary.search_repos_upserted += 1;
            }
        }
    }

    let repo_names = db
        .list_top_repositories_for_contributor_scan(options.repo_scan_limit)
        .await?;

    for full in &repo_names {
        let Some((owner, name)) = full.split_once('/') else {
            continue;
        };
        let contributors = match rest.repo_contributors_all_pages(owner, name).await {
            Ok(c) => c,
            Err(e) => {
                tracing::warn!(repo = %full, "contributors: {e}");
                continue;
            }
        };
        summary.repos_with_contributors_fetched += 1;
        for c in contributors {
            db.upsert_repo_contributor(full, &c.login, c.contributions, c.avatar_url.as_deref())
                .await?;
            summary.contributor_upserts += 1;
        }
    }

    let aggregates = db
        .list_aggregated_contributors(options.profile_refresh_limit)
        .await?;

    for agg in aggregates {
        let user = match rest.get_user_public_profile(&agg.contributor_login).await {
            Ok(u) => u,
            Err(e) => {
                tracing::warn!(login = %agg.contributor_login, "user: {e}");
                continue;
            }
        };
        let Some(u) = user else {
            continue;
        };

        let events_text = rest
            .summarize_user_public_events(&u.login, 30)
            .await
            .unwrap_or_default();

        let gql_parsed = if options.use_graphql_for_profiles {
            match gql.user_contributions_last_year(&u.login).await {
                Ok(o) => o,
                Err(e) => {
                    tracing::debug!(login = %u.login, "graphql contributions: {e}");
                    None
                }
            }
        } else {
            None
        };

        let gql_json = gql_parsed
            .as_ref()
            .and_then(|g| serde_json::to_string(g).ok());

        let signals = UserProfileSignals {
            login: u.login.clone(),
            bio: u.bio.clone(),
            location: u.location.clone(),
            followers: u.followers,
            public_repos: u.public_repos,
            aggregate_commits: agg.total_contributions,
            distinct_repos: agg.distinct_repos,
            recent_activity_text: events_text.clone(),
            graphql_commit_contribs: gql_parsed.as_ref().and_then(|g| g.commit_contributions),
            graphql_pr_contribs: gql_parsed.as_ref().and_then(|g| g.pr_contributions),
        };

        let (rust_s, oss_s, total_s) = score_candidate(&signals);

        let row = CandidateProfileRow {
            login: u.login,
            github_id: Some(u.id),
            avatar_url: u.avatar_url,
            followers: u.followers,
            public_repos: u.public_repos,
            location: u.location,
            bio: u.bio,
            aggregate_commits: agg.total_contributions,
            distinct_repos: agg.distinct_repos,
            recent_activity_summary: Some(events_text),
            graphql_contributions_json: gql_json,
            rust_focus_score: rust_s,
            oss_contributor_score: oss_s,
            total_score: total_s,
            updated_at: chrono::Utc::now().to_rfc3339(),
        };

        db.upsert_candidate_profile(&row).await?;
        summary.profiles_upserted += 1;
    }

    Ok(summary)
}
