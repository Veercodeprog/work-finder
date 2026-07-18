-- Per-repo contributor rows from GET /repos/{owner}/{repo}/contributors
CREATE TABLE IF NOT EXISTS repo_contributors (
    id BIGSERIAL PRIMARY KEY,
    repo_full_name TEXT NOT NULL,
    contributor_login TEXT NOT NULL,
    contributions BIGINT NOT NULL DEFAULT 0,
    avatar_url TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (repo_full_name, contributor_login)
);

CREATE INDEX IF NOT EXISTS idx_repo_contributors_repo ON repo_contributors (repo_full_name);
CREATE INDEX IF NOT EXISTS idx_repo_contributors_login ON repo_contributors (contributor_login);

-- Cached user profiles + aggregated scores (cross-repo)
CREATE TABLE IF NOT EXISTS rust_candidate_profiles (
    login TEXT PRIMARY KEY,
    github_id BIGINT,
    avatar_url TEXT,
    followers BIGINT NOT NULL DEFAULT 0,
    public_repos BIGINT NOT NULL DEFAULT 0,
    location TEXT,
    bio TEXT,
    aggregate_commits BIGINT NOT NULL DEFAULT 0,
    distinct_repos INT NOT NULL DEFAULT 0,
    recent_activity_summary TEXT,
    graphql_contributions_json TEXT,
    rust_focus_score DOUBLE PRECISION NOT NULL DEFAULT 0,
    oss_contributor_score DOUBLE PRECISION NOT NULL DEFAULT 0,
    total_score DOUBLE PRECISION NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_rust_profiles_score ON rust_candidate_profiles (total_score DESC);

-- Optional: cache REST search hits (banded discovery) for UI "Discover"
CREATE TABLE IF NOT EXISTS search_repo_cache (
    full_name TEXT PRIMARY KEY,
    github_id BIGINT,
    stargazers BIGINT NOT NULL DEFAULT 0,
    html_url TEXT NOT NULL,
    description TEXT,
    search_band TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_search_repo_cache_stars ON search_repo_cache (stargazers DESC);
