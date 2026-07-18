use crate::graphql::RepoNode;

const README_KEYWORDS: &[&str] = &[
    "hiring",
    "we're hiring",
    "we are hiring",
    "jobs",
    "careers",
    "contribut",
    "contributor",
    "good first issue",
    "help wanted",
];

/// Heuristic score: stars, topics, README text, issue labels, recent merges.
pub fn score_repository(
    node: &RepoNode,
    readme: Option<&str>,
    issues_help: i64,
    merged_prs_90d: i64,
) -> f64 {
    let mut score: f64 = 0.0;

    // Popularity (log-scaled)
    let stars = node.stargazers.max(0) as f64;
    score += (1.0 + stars).ln() * 2.0;

    if node
        .language
        .as_deref()
        .map(|l| l.eq_ignore_ascii_case("rust"))
        .unwrap_or(false)
    {
        score += 3.0;
    }

    let topics_lower: Vec<String> = node
        .topics
        .iter()
        .map(|t| t.to_lowercase())
        .collect();
    if topics_lower.iter().any(|t| t == "rust") {
        score += 2.0;
    }
    if topics_lower
        .iter()
        .any(|t| t.contains("wasm") || t.contains("async"))
    {
        score += 0.5;
    }

    if let Some(text) = readme {
        let lower = text.to_lowercase();
        for kw in README_KEYWORDS {
            if lower.contains(kw) {
                score += 1.5;
            }
        }
    }

    score += (issues_help as f64).min(20.0) * 1.2;
    score += (merged_prs_90d as f64).min(50.0) * 0.15;

    // Description hints
    if let Some(d) = &node.description {
        let d = d.to_lowercase();
        if d.contains("hiring") || d.contains("contribut") {
            score += 1.0;
        }
    }

    score
}
