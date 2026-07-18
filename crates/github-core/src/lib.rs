//! Shared GitHub App authentication, GraphQL/REST clients, scoring, PostgreSQL (sqlx), and scan orchestration.

mod auth;
mod config;
mod contributors_scan;
mod db;
mod error;
mod github_api;
mod graphql;
mod profile_score;
mod rest;
mod scan;
mod scoring;
mod search_split;
mod webhook_verify;

pub use auth::InstallationAuth;
pub use config::AppConfig;
pub use contributors_scan::{run_contributors_pipeline, ContribScanOptions, ContribScanSummary};
pub use db::{
    CandidateProfileRow, ContributorAggregateRow, Database, RepoContributorRow, RepositoryRow,
    SearchCachedRepoRow, UserRow,
};
pub use error::{CoreError, Result};
pub use github_api::{DEFAULT_GITHUB_API_VERSION, GRAPHQL_URL, REST_API_ROOT};
pub use graphql::{GraphqlClient, RepoNode, UserContributionGraphql};
pub use profile_score::{score_candidate, UserProfileSignals};
pub use rest::RestClient;
pub use scan::{run_scan, ScanOptions, ScanSummary};
pub use search_split::rust_repo_discovery_bands;
pub use webhook_verify::verify_github_signature;
