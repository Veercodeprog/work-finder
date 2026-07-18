-- Repository discovery + signals
CREATE TABLE IF NOT EXISTS repositories (
    github_id BIGINT PRIMARY KEY NOT NULL,
    full_name TEXT NOT NULL,
    owner_login TEXT NOT NULL,
    name TEXT NOT NULL,
    html_url TEXT NOT NULL,
    description TEXT,
    stargazers BIGINT NOT NULL DEFAULT 0,
    language TEXT,
    topics_json TEXT NOT NULL DEFAULT '[]',
    readme_excerpt TEXT,
    issues_help_wanted BIGINT NOT NULL DEFAULT 0,
    recent_merged_prs BIGINT NOT NULL DEFAULT 0,
    score DOUBLE PRECISION NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_repositories_score ON repositories (score DESC, stargazers DESC);

-- GitHub OAuth users (browser login; separate from GitHub App installation)
CREATE TABLE IF NOT EXISTS users (
    id BIGSERIAL PRIMARY KEY,
    github_id BIGINT NOT NULL UNIQUE,
    login TEXT NOT NULL,
    avatar_url TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
