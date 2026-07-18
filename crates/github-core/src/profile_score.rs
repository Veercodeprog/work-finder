//! Heuristics for “Rust focus” and “open-source contributor” signals.

#[derive(Debug, Clone, Default)]
pub struct UserProfileSignals {
    pub login: String,
    pub bio: Option<String>,
    pub location: Option<String>,
    pub followers: i64,
    pub public_repos: i64,
    pub aggregate_commits: i64,
    pub distinct_repos: i32,
    /// Short text from recent public events (types + repo names).
    pub recent_activity_text: String,
    /// Optional totals from GraphQL `contributionsCollection`.
    pub graphql_commit_contribs: Option<i64>,
    pub graphql_pr_contribs: Option<i64>,
}

fn text_hints_rust(s: &str) -> f64 {
    let lower = s.to_lowercase();
    let mut score = 0.0;
    if lower.contains("rust") {
        score += 12.0;
    }
    if lower.contains("wasm") || lower.contains("tokio") || lower.contains("cargo") {
        score += 4.0;
    }
    score
}

/// Returns `(rust_focus_score, oss_contributor_score, total_score)`.
pub fn score_candidate(s: &UserProfileSignals) -> (f64, f64, f64) {
    let mut rust = 0.0;
    rust += text_hints_rust(&s.login);
    if let Some(ref b) = s.bio {
        rust += text_hints_rust(b);
    }
    if let Some(ref l) = s.location {
        rust += text_hints_rust(l) * 0.5;
    }
    rust += text_hints_rust(&s.recent_activity_text) * 1.5;

    if s.public_repos >= 20 {
        rust += 3.0;
    } else if s.public_repos >= 8 {
        rust += 1.5;
    }

    if let Some(gc) = s.graphql_commit_contribs {
        rust += (gc as f64).ln_1p().min(8.0);
    }

    let mut oss = 0.0;
    oss += (s.distinct_repos as f64).min(40.0) * 2.2;
    oss += (s.aggregate_commits as f64).ln_1p() * 3.0;
    if let Some(pr) = s.graphql_pr_contribs {
        oss += (pr as f64).ln_1p() * 1.5;
    }
    // Breadth: contributing across many top repos is stronger than one mega-repo only
    if s.distinct_repos >= 5 {
        oss += 6.0;
    } else if s.distinct_repos >= 3 {
        oss += 3.0;
    }

    oss += (s.followers as f64).ln_1p().min(6.0);

    let total = rust * 0.48 + oss * 0.52;
    (rust, oss, total)
}
