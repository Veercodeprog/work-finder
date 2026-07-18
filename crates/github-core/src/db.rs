use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

use crate::error::Result;

/// Persisted repository row with hiring / contribution signals.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepositoryRow {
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

#[derive(Debug, Clone)]
pub struct UserRow {
    pub id: i64,
    pub github_id: i64,
    pub login: String,
    pub avatar_url: Option<String>,
}

#[derive(Clone)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(10)
            .connect(database_url)
            .await?;

        sqlx::migrate!("./migrations").run(&pool).await?;

        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    pub async fn upsert_repository(&self, row: &RepositoryRow) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO repositories (
                github_id, full_name, owner_login, name, html_url, description,
                stargazers, language, topics_json, readme_excerpt,
                issues_help_wanted, recent_merged_prs, score, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14::timestamptz)
            ON CONFLICT (github_id) DO UPDATE SET
                full_name = EXCLUDED.full_name,
                owner_login = EXCLUDED.owner_login,
                name = EXCLUDED.name,
                html_url = EXCLUDED.html_url,
                description = EXCLUDED.description,
                stargazers = EXCLUDED.stargazers,
                language = EXCLUDED.language,
                topics_json = EXCLUDED.topics_json,
                readme_excerpt = EXCLUDED.readme_excerpt,
                issues_help_wanted = EXCLUDED.issues_help_wanted,
                recent_merged_prs = EXCLUDED.recent_merged_prs,
                score = EXCLUDED.score,
                updated_at = EXCLUDED.updated_at
            "#,
        )
        .bind(row.github_id)
        .bind(&row.full_name)
        .bind(&row.owner_login)
        .bind(&row.name)
        .bind(&row.html_url)
        .bind(&row.description)
        .bind(row.stargazers)
        .bind(&row.language)
        .bind(&row.topics_json)
        .bind(&row.readme_excerpt)
        .bind(row.issues_help_wanted)
        .bind(row.recent_merged_prs)
        .bind(row.score)
        .bind(&row.updated_at)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_ranked(&self, limit: i64) -> Result<Vec<RepositoryRow>> {
        let rows = sqlx::query_as::<_, RepoPg>(
            r#"
            SELECT github_id, full_name, owner_login, name, html_url, description,
                   stargazers, language, topics_json, readme_excerpt,
                   issues_help_wanted, recent_merged_prs, score,
                   updated_at::text AS updated_at
            FROM repositories
            ORDER BY score DESC, stargazers DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn get_by_full_name(&self, full_name: &str) -> Result<Option<RepositoryRow>> {
        let row = sqlx::query_as::<_, RepoPg>(
            r#"
            SELECT github_id, full_name, owner_login, name, html_url, description,
                   stargazers, language, topics_json, readme_excerpt,
                   issues_help_wanted, recent_merged_prs, score,
                   updated_at::text AS updated_at
            FROM repositories WHERE full_name = $1
            "#,
        )
        .bind(full_name)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(Into::into))
    }

    pub async fn bump_score(&self, full_name: &str, delta: f64) -> Result<()> {
        let now = chrono::Utc::now().to_rfc3339();
        sqlx::query(
            "UPDATE repositories SET score = score + $2, updated_at = $3::timestamptz WHERE full_name = $1",
        )
        .bind(full_name)
        .bind(delta)
        .bind(&now)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn upsert_oauth_user(
        &self,
        github_id: i64,
        login: &str,
        avatar_url: Option<&str>,
    ) -> Result<UserRow> {
        let row = sqlx::query_as::<_, UserPg>(
            r#"
            INSERT INTO users (github_id, login, avatar_url)
            VALUES ($1, $2, $3)
            ON CONFLICT (github_id) DO UPDATE SET
                login = EXCLUDED.login,
                avatar_url = EXCLUDED.avatar_url
            RETURNING id, github_id, login, avatar_url
            "#,
        )
        .bind(github_id)
        .bind(login)
        .bind(avatar_url)
        .fetch_one(&self.pool)
        .await?;

        Ok(row.into())
    }

    // --- Search cache (banded Rust discovery) ---

    pub async fn upsert_search_repo_cache(
        &self,
        full_name: &str,
        github_id: i64,
        stargazers: i64,
        html_url: &str,
        description: Option<&str>,
        band: &str,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO search_repo_cache (full_name, github_id, stargazers, html_url, description, search_band, updated_at)
            VALUES ($1, $2, $3, $4, $5, $6, NOW())
            ON CONFLICT (full_name) DO UPDATE SET
                github_id = EXCLUDED.github_id,
                stargazers = EXCLUDED.stargazers,
                html_url = EXCLUDED.html_url,
                description = EXCLUDED.description,
                search_band = EXCLUDED.search_band,
                updated_at = NOW()
            "#,
        )
        .bind(full_name)
        .bind(github_id)
        .bind(stargazers)
        .bind(html_url)
        .bind(description)
        .bind(band)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_search_repo_cache(&self, limit: i64) -> Result<Vec<SearchCachedRepoRow>> {
        let rows = sqlx::query_as::<_, SearchCachedRepoPg>(
            r#"
            SELECT full_name, github_id, stargazers, html_url, description, search_band, updated_at::text AS updated_at
            FROM search_repo_cache
            ORDER BY stargazers DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    // --- Repo contributors ---

    pub async fn upsert_repo_contributor(
        &self,
        repo_full_name: &str,
        login: &str,
        contributions: i64,
        avatar_url: Option<&str>,
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO repo_contributors (repo_full_name, contributor_login, contributions, avatar_url, updated_at)
            VALUES ($1, $2, $3, $4, NOW())
            ON CONFLICT (repo_full_name, contributor_login) DO UPDATE SET
                contributions = EXCLUDED.contributions,
                avatar_url = EXCLUDED.avatar_url,
                updated_at = NOW()
            "#,
        )
        .bind(repo_full_name)
        .bind(login)
        .bind(contributions)
        .bind(avatar_url)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_contributors_for_repo(
        &self,
        repo_full_name: &str,
    ) -> Result<Vec<RepoContributorRow>> {
        let rows = sqlx::query_as::<_, RepoContributorPg>(
            r#"
            SELECT repo_full_name, contributor_login, contributions, avatar_url, updated_at::text AS updated_at
            FROM repo_contributors
            WHERE repo_full_name = $1
            ORDER BY contributions DESC
            "#,
        )
        .bind(repo_full_name)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn list_aggregated_contributors(&self, limit: i64) -> Result<Vec<ContributorAggregateRow>> {
        let rows = sqlx::query_as::<_, ContributorAggPg>(
            r#"
            SELECT contributor_login,
                   SUM(contributions)::BIGINT AS total_contributions,
                   COUNT(DISTINCT repo_full_name)::INT AS distinct_repos
            FROM repo_contributors
            GROUP BY contributor_login
            ORDER BY total_contributions DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn upsert_candidate_profile(&self, row: &CandidateProfileRow) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO rust_candidate_profiles (
                login, github_id, avatar_url, followers, public_repos, location, bio,
                aggregate_commits, distinct_repos, recent_activity_summary, graphql_contributions_json,
                rust_focus_score, oss_contributor_score, total_score, updated_at
            ) VALUES (
                $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, NOW()
            )
            ON CONFLICT (login) DO UPDATE SET
                github_id = EXCLUDED.github_id,
                avatar_url = EXCLUDED.avatar_url,
                followers = EXCLUDED.followers,
                public_repos = EXCLUDED.public_repos,
                location = EXCLUDED.location,
                bio = EXCLUDED.bio,
                aggregate_commits = EXCLUDED.aggregate_commits,
                distinct_repos = EXCLUDED.distinct_repos,
                recent_activity_summary = EXCLUDED.recent_activity_summary,
                graphql_contributions_json = EXCLUDED.graphql_contributions_json,
                rust_focus_score = EXCLUDED.rust_focus_score,
                oss_contributor_score = EXCLUDED.oss_contributor_score,
                total_score = EXCLUDED.total_score,
                updated_at = NOW()
            "#,
        )
        .bind(&row.login)
        .bind(row.github_id)
        .bind(&row.avatar_url)
        .bind(row.followers)
        .bind(row.public_repos)
        .bind(&row.location)
        .bind(&row.bio)
        .bind(row.aggregate_commits)
        .bind(row.distinct_repos)
        .bind(&row.recent_activity_summary)
        .bind(&row.graphql_contributions_json)
        .bind(row.rust_focus_score)
        .bind(row.oss_contributor_score)
        .bind(row.total_score)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn list_candidate_profiles(&self, limit: i64) -> Result<Vec<CandidateProfileRow>> {
        let rows = sqlx::query_as::<_, CandidateProfilePg>(
            r#"
            SELECT login, github_id, avatar_url, followers, public_repos, location, bio,
                   aggregate_commits, distinct_repos, recent_activity_summary, graphql_contributions_json,
                   rust_focus_score, oss_contributor_score, total_score, updated_at::text AS updated_at
            FROM rust_candidate_profiles
            ORDER BY total_score DESC, aggregate_commits DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(Into::into).collect())
    }

    pub async fn list_top_repositories_for_contributor_scan(&self, limit: i64) -> Result<Vec<String>> {
        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT full_name FROM repositories ORDER BY stargazers DESC, score DESC LIMIT $1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().map(|r| r.0).collect())
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SearchCachedRepoRow {
    pub full_name: String,
    pub github_id: Option<i64>,
    pub stargazers: i64,
    pub html_url: String,
    pub description: Option<String>,
    pub search_band: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RepoContributorRow {
    pub repo_full_name: String,
    pub contributor_login: String,
    pub contributions: i64,
    pub avatar_url: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContributorAggregateRow {
    pub contributor_login: String,
    pub total_contributions: i64,
    pub distinct_repos: i32,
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

#[derive(sqlx::FromRow)]
struct SearchCachedRepoPg {
    full_name: String,
    github_id: Option<i64>,
    stargazers: i64,
    html_url: String,
    description: Option<String>,
    search_band: Option<String>,
    updated_at: String,
}

impl From<SearchCachedRepoPg> for SearchCachedRepoRow {
    fn from(r: SearchCachedRepoPg) -> Self {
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

#[derive(sqlx::FromRow)]
struct RepoContributorPg {
    repo_full_name: String,
    contributor_login: String,
    contributions: i64,
    avatar_url: Option<String>,
    updated_at: String,
}

impl From<RepoContributorPg> for RepoContributorRow {
    fn from(r: RepoContributorPg) -> Self {
        Self {
            repo_full_name: r.repo_full_name,
            contributor_login: r.contributor_login,
            contributions: r.contributions,
            avatar_url: r.avatar_url,
            updated_at: r.updated_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct ContributorAggPg {
    contributor_login: String,
    total_contributions: i64,
    distinct_repos: i32,
}

impl From<ContributorAggPg> for ContributorAggregateRow {
    fn from(r: ContributorAggPg) -> Self {
        Self {
            contributor_login: r.contributor_login,
            total_contributions: r.total_contributions,
            distinct_repos: r.distinct_repos,
        }
    }
}

#[derive(sqlx::FromRow)]
struct CandidateProfilePg {
    login: String,
    github_id: Option<i64>,
    avatar_url: Option<String>,
    followers: i64,
    public_repos: i64,
    location: Option<String>,
    bio: Option<String>,
    aggregate_commits: i64,
    distinct_repos: i32,
    recent_activity_summary: Option<String>,
    graphql_contributions_json: Option<String>,
    rust_focus_score: f64,
    oss_contributor_score: f64,
    total_score: f64,
    updated_at: String,
}

impl From<CandidateProfilePg> for CandidateProfileRow {
    fn from(r: CandidateProfilePg) -> Self {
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

#[derive(sqlx::FromRow)]
struct RepoPg {
    github_id: i64,
    full_name: String,
    owner_login: String,
    name: String,
    html_url: String,
    description: Option<String>,
    stargazers: i64,
    language: Option<String>,
    topics_json: String,
    readme_excerpt: Option<String>,
    issues_help_wanted: i64,
    recent_merged_prs: i64,
    score: f64,
    updated_at: String,
}

impl From<RepoPg> for RepositoryRow {
    fn from(r: RepoPg) -> Self {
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

#[derive(sqlx::FromRow)]
struct UserPg {
    id: i64,
    github_id: i64,
    login: String,
    avatar_url: Option<String>,
}

impl From<UserPg> for UserRow {
    fn from(u: UserPg) -> Self {
        Self {
            id: u.id,
            github_id: u.github_id,
            login: u.login,
            avatar_url: u.avatar_url,
        }
    }
}
