//! Banded search queries to work around GitHub’s **1,000 result cap** per search query.
//! Use multiple narrower queries (star ranges) so each stays under the cap while covering more repos overall.
//!
//! See: [Searching repositories](https://docs.github.com/en/rest/search/search#search-repositories)

/// Star-range slices for `language:Rust` discovery (tune via env or call sites).
pub fn rust_repo_discovery_bands() -> Vec<String> {
    vec![
        "language:Rust stars:>100000".into(),
        "language:Rust stars:50001..100000".into(),
        "language:Rust stars:20001..50000".into(),
        "language:Rust stars:10001..20000".into(),
        "language:Rust stars:5001..10000".into(),
        "language:Rust stars:2001..5000".into(),
        "language:Rust stars:1001..2000".into(),
        "language:Rust stars:501..1000".into(),
        "language:Rust stars:201..500".into(),
        "language:Rust stars:51..200".into(),
        "language:Rust stars:11..50".into(),
        "language:Rust stars:1..10".into(),
    ]
}
