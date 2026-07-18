use crate::types::{
    CachedRepoContributorRow, CandidateProfileRow, ContributorAggregateRow, DiscoverRepoRow, RepoRow,
};
use leptos::prelude::*;
use leptos_meta::{provide_meta_context, Meta, MetaTags, Stylesheet, Title};
use leptos_router::components::{Route, Router, Routes};
use leptos_router::hooks::use_params_map;
use leptos_router::path;

#[server(GetRepos, "/api/sf")]
pub async fn get_repos(limit: usize) -> Result<Vec<RepoRow>, ServerFnError> {
    use std::sync::Arc;
    let inner = expect_context::<Arc<crate::state::Inner>>();
    let rows = inner.db.list_ranked(limit as i64).await?;
    Ok(rows.into_iter().map(RepoRow::from).collect())
}

#[server(GetDiscoverRepos, "/api/sf")]
pub async fn get_discover_repos(limit: usize) -> Result<Vec<DiscoverRepoRow>, ServerFnError> {
    use std::sync::Arc;
    let inner = expect_context::<Arc<crate::state::Inner>>();
    let rows = inner.db.list_search_repo_cache(limit as i64).await?;
    Ok(rows.into_iter().map(DiscoverRepoRow::from).collect())
}

#[server(GetContributorAggregates, "/api/sf")]
pub async fn get_contributor_aggregates(
    limit: usize,
) -> Result<Vec<ContributorAggregateRow>, ServerFnError> {
    use std::sync::Arc;
    let inner = expect_context::<Arc<crate::state::Inner>>();
    let rows = inner.db.list_aggregated_contributors(limit as i64).await?;
    Ok(rows.into_iter().map(ContributorAggregateRow::from).collect())
}

#[server(GetCandidateProfiles, "/api/sf")]
pub async fn get_candidate_profiles(limit: usize) -> Result<Vec<CandidateProfileRow>, ServerFnError> {
    use std::sync::Arc;
    let inner = expect_context::<Arc<crate::state::Inner>>();
    let rows = inner.db.list_candidate_profiles(limit as i64).await?;
    Ok(rows.into_iter().map(CandidateProfileRow::from).collect())
}

#[server(GetRepoContributorsCached, "/api/sf")]
pub async fn get_repo_contributors_cached(
    owner: String,
    name: String,
) -> Result<Vec<CachedRepoContributorRow>, ServerFnError> {
    use std::sync::Arc;
    let inner = expect_context::<Arc<crate::state::Inner>>();
    let full = format!("{owner}/{name}");
    let rows = inner.db.list_contributors_for_repo(&full).await?;
    Ok(rows.into_iter().map(CachedRepoContributorRow::from).collect())
}

pub fn shell(options: leptos::config::LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1"/>
                <Stylesheet id="leptos" href="/pkg/web.css"/>
                <AutoReload options=options.clone() />
                <HydrationScripts options/>
                <MetaTags/>
            </head>
            <body class="bevy-root">
                <App/>
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    view! {
        <Meta name="color-scheme" content="dark"/>
        <Title text="Rust GH Hiring"/>
        <Router>
            <main class="shell">
                <AppNav/>
                <Routes fallback=|| view! { <p class="error-box">"Not found"</p> }>
                    <Route path=path!("/") view=HomePage/>
                    <Route path=path!("/discover") view=DiscoverPage/>
                    <Route path=path!("/contributors") view=AggregatesPage/>
                    <Route path=path!("/candidates") view=CandidatesPage/>
                    <Route path=path!("/repos/:owner/:name/contributors") view=RepoContributorsPage/>
                </Routes>
            </main>
        </Router>
    }
}

#[component]
fn AppNav() -> impl IntoView {
    view! {
        <nav class="top-nav">
            <a class="logo" href="/">
                <span class="logo-mark"></span>
                "Rust GH Hiring"
            </a>
            <div class="nav-links">
                <a href="/">"Ranked repos"</a>
                <a href="/discover">"Discover"</a>
                <a href="/contributors">"Aggregates"</a>
                <a href="/candidates">"Candidates"</a>
            </div>
            <div class="nav-actions">
                <a class="btn btn-primary" href="/oauth/github">"Sign in"</a>
                <a class="btn" href="/oauth/logout">"Sign out"</a>
                <span class="pill">"Leptos SSR"</span>
            </div>
        </nav>
    }
}

#[component]
fn HomePage() -> impl IntoView {
    let repos_res = Resource::new(|| (), |_| get_repos(50));

    view! {
        <section class="hero">
            <h1>"Rust opportunities"</h1>
            <p>
                "Ranked repositories from GraphQL discovery and REST enrichment. "
                "Contributor discovery, aggregates, and scored profiles live under the nav links; "
                "run "
                <code class="inline-code">"POST /tasks/contributors-sync"</code>
                " to refresh caches (GitHub App)."
            </p>
        </section>
        <Suspense fallback=move || view! { <div class="loading">"Loading repository signals…"</div> }>
            {move || match repos_res.get() {
                None => view! { <div class="loading">"Loading…"</div> }.into_any(),
                Some(Ok(rows)) => view! { <RepoList rows=rows.clone()/> }.into_any(),
                Some(Err(e)) => view! { <div class="error-box">{e.to_string()}</div> }.into_any(),
            }}
        </Suspense>
        <p class="footer-note">
            "UI inspired by the "
            <a href="https://bevy.org/" style="color: var(--cyan);">"Bevy"</a>
            " aesthetic. Built with "
            <a href="https://book.leptos.dev/" style="color: var(--cyan);">"Leptos"</a>
            "."
        </p>
    }
}

#[component]
fn DiscoverPage() -> impl IntoView {
    let res = Resource::new(|| (), |_| get_discover_repos(80));

    view! {
        <section class="hero">
            <h1>"Banded Rust discovery"</h1>
            <p class="page-intro">
                "Results from multiple "
                <code class="inline-code">"language:Rust stars:…"</code>
                " REST searches so each query stays under GitHub’s 1,000-result cap. "
                "Stored in "
                <code class="inline-code">"search_repo_cache"</code>
                " when the contributors pipeline runs."
            </p>
        </section>
        <Suspense fallback=move || view! { <div class="loading">"Loading discovery cache…"</div> }>
            {move || match res.get() {
                None => view! { <div class="loading">"Loading…"</div> }.into_any(),
                Some(Ok(rows)) => view! { <DiscoverTable rows=rows.clone()/> }.into_any(),
                Some(Err(e)) => view! { <div class="error-box">{e.to_string()}</div> }.into_any(),
            }}
        </Suspense>
    }
}

#[component]
fn DiscoverTable(rows: Vec<DiscoverRepoRow>) -> impl IntoView {
    view! {
        <div class="table-wrap">
            <table class="data-table">
                <thead>
                    <tr>
                        <th>"Repository"</th>
                        <th>"Stars"</th>
                        <th>"Search band"</th>
                        <th>"Updated"</th>
                    </tr>
                </thead>
                <tbody>
                    {rows
                        .into_iter()
                        .map(|r| {
                            let band = r.search_band.clone().unwrap_or_else(|| "—".to_string());
                            let parts: Vec<&str> = r.full_name.split('/').collect();
                            let owner = parts.first().copied().unwrap_or("");
                            let name = parts.get(1).copied().unwrap_or("");
                            let contrib_href = format!("/repos/{owner}/{name}/contributors");
                            view! {
                                <tr>
                                    <td>
                                        <a href=r.html_url.clone() target="_blank" rel="noopener">{r.full_name.clone()}</a>
                                        " · "
                                        <a class="table-link" href=contrib_href.clone()>"contributors"</a>
                                    </td>
                                    <td>{r.stargazers}</td>
                                    <td class="cell-muted"><code>{band}</code></td>
                                    <td class="cell-muted">{r.updated_at.clone()}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn AggregatesPage() -> impl IntoView {
    let res = Resource::new(|| (), |_| get_contributor_aggregates(120));

    view! {
        <section class="hero">
            <h1>"Cross-repo contributors"</h1>
            <p class="page-intro">
                "Aggregated commit counts from "
                <code class="inline-code">"GET /repos/{owner}/{repo}/contributors?per_page=100"</code>
                " across scanned top repositories. "
                "High "
                <strong>"distinct repos"</strong>
                " means breadth across many popular Rust projects."
            </p>
        </section>
        <Suspense fallback=move || view! { <div class="loading">"Loading aggregates…"</div> }>
            {move || match res.get() {
                None => view! { <div class="loading">"Loading…"</div> }.into_any(),
                Some(Ok(rows)) => view! { <AggregatesTable rows=rows.clone()/> }.into_any(),
                Some(Err(e)) => view! { <div class="error-box">{e.to_string()}</div> }.into_any(),
            }}
        </Suspense>
    }
}

#[component]
fn AggregatesTable(rows: Vec<ContributorAggregateRow>) -> impl IntoView {
    view! {
        <div class="table-wrap">
            <table class="data-table">
                <thead>
                    <tr>
                        <th>"Login"</th>
                        <th>"Total commits (cached)"</th>
                        <th>"Distinct repos"</th>
                    </tr>
                </thead>
                <tbody>
                    {rows
                        .into_iter()
                        .map(|r| {
                            let login = r.contributor_login.clone();
                            let gh = format!("https://github.com/{login}");
                            view! {
                                <tr>
                                    <td>
                                        <a href=gh target="_blank" rel="noopener">{login.clone()}</a>
                                    </td>
                                    <td>{r.total_contributions}</td>
                                    <td>{r.distinct_repos}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn CandidatesPage() -> impl IntoView {
    let res = Resource::new(|| (), |_| get_candidate_profiles(60));

    view! {
        <section class="hero">
            <h1>"Scored Rust profiles"</h1>
            <p class="page-intro">
                "Heuristic "
                <span class="score-pill rust">"Rust focus"</span>
                " and "
                <span class="score-pill oss">"OSS contributor"</span>
                " scores from bio, location, public activity text, aggregate commits, repo breadth, "
                "and optional GraphQL "
                <code class="inline-code">"contributionsCollection"</code>
                " (when GitHub returns it for that user)."
            </p>
        </section>
        <Suspense fallback=move || view! { <div class="loading">"Loading candidates…"</div> }>
            {move || match res.get() {
                None => view! { <div class="loading">"Loading…"</div> }.into_any(),
                Some(Ok(rows)) => view! { <CandidateGrid rows=rows.clone()/> }.into_any(),
                Some(Err(e)) => view! { <div class="error-box">{e.to_string()}</div> }.into_any(),
            }}
        </Suspense>
    }
}

#[component]
fn CandidateGrid(rows: Vec<CandidateProfileRow>) -> impl IntoView {
    view! {
        <div class="candidate-grid">
            {rows
                .into_iter()
                .map(|c| {
                    let login = c.login.clone();
                    let gh = format!("https://github.com/{login}");
                    let rust = format!("{:.1}", c.rust_focus_score);
                    let oss = format!("{:.1}", c.oss_contributor_score);
                    let tot = format!("{:.1}", c.total_score);
                    let bio = c.bio.clone();
                    let loc = c.location.clone();
                    let activity = c.recent_activity_summary.clone();
                    let gql = c.graphql_contributions_json.clone();
                    view! {
                        <article class="candidate-card">
                            <div class="candidate-card-head">
                                <div>
                                    <a class="candidate-login" href=gh.clone() target="_blank" rel="noopener">{login.clone()}</a>
                                    <div class="candidate-meta">
                                        {c.followers}" followers · "
                                        {c.public_repos}" public repos · "
                                        {c.aggregate_commits}" agg. commits · "
                                        {c.distinct_repos}" repos"
                                    </div>
                                </div>
                                <div class="score-block">
                                    <span class="score-pill rust">{rust}</span>
                                    <span class="score-pill oss">{oss}</span>
                                    <span class="score-pill total">{tot}</span>
                                </div>
                            </div>
                            {loc.map(|l| view! { <p class="candidate-loc">{l}</p> })}
                            {bio.map(|b| view! { <p class="candidate-bio">{b}</p> })}
                            {activity.map(|t| {
                                let short: String = t.chars().take(400).collect();
                                view! { <p class="candidate-activity">{short}</p> }
                            })}
                            {gql.filter(|s| !s.is_empty()).map(|j| {
                                view! {
                                    <details class="gql-details">
                                        <summary>"GraphQL contributions JSON"</summary>
                                        <pre class="gql-pre">{j}</pre>
                                    </details>
                                }
                            })}
                        </article>
                    }
                })
                .collect_view()}
        </div>
    }
}

#[component]
fn RepoContributorsPage() -> impl IntoView {
    let params = use_params_map();
    let contrib_res = Resource::new(
        move || {
            let p = params.get();
            (
                p.get("owner").unwrap_or_default(),
                p.get("name").unwrap_or_default(),
            )
        },
        |(owner, name)| async move { get_repo_contributors_cached(owner, name).await },
    );

    view! {
        <section class="hero">
            <h1>"Repository contributors (cache)"</h1>
            <p class="page-intro">
                "Rows from "
                <code class="inline-code">"repo_contributors"</code>
                " — populated via the contributors sync. "
                "REST source: "
                <code class="inline-code">"GET /repos/owner/repo/contributors?per_page=100"</code>
                " with Link-header pagination."
            </p>
        </section>
        <Suspense fallback=move || view! { <div class="loading">"Loading contributors…"</div> }>
            {move || match contrib_res.get() {
                None => view! { <div class="loading">"Loading…"</div> }.into_any(),
                Some(Err(e)) => {
                    let msg = e.to_string();
                    view! { <div class="error-box">{msg}</div> }.into_any()
                }
                Some(Ok(rows)) => {
                    if rows.is_empty() {
                        view! {
                            <p class="error-box">
                                "No cached contributors for this repo yet. Run POST /tasks/contributors-sync and ensure this repo is in the top-N scan list."
                            </p>
                        }
                        .into_any()
                    } else {
                        let title = rows[0].repo_full_name.clone();
                        view! {
                            <h2 class="subheading">{title}</h2>
                            <ContributorsTable rows=rows.clone()/>
                        }
                        .into_any()
                    }
                }
            }}
        </Suspense>
    }
}

#[component]
fn ContributorsTable(rows: Vec<CachedRepoContributorRow>) -> impl IntoView {
    view! {
        <div class="table-wrap">
            <table class="data-table">
                <thead>
                    <tr>
                        <th>"Contributor"</th>
                        <th>"Commits (this repo)"</th>
                    </tr>
                </thead>
                <tbody>
                    {rows
                        .into_iter()
                        .map(|r| {
                            let login = r.contributor_login.clone();
                            let gh = format!("https://github.com/{login}");
                            view! {
                                <tr>
                                    <td>
                                        <a href=gh target="_blank" rel="noopener">{login.clone()}</a>
                                    </td>
                                    <td>{r.contributions}</td>
                                </tr>
                            }
                        })
                        .collect_view()}
                </tbody>
            </table>
        </div>
    }
}

#[component]
fn RepoList(rows: Vec<RepoRow>) -> impl IntoView {
    view! {
        <div class="repo-grid">
            {rows
                .into_iter()
                .map(|r| {
                    let name = r.full_name.clone();
                    let url = r.html_url.clone();
                    let contrib = {
                        let parts: Vec<&str> = name.split('/').collect();
                        let o = parts.first().copied().unwrap_or("");
                        let n = parts.get(1).copied().unwrap_or("");
                        format!("/repos/{o}/{n}/contributors")
                    };
                    let score = format!("{:.1}", r.score);
                    let stars = r.stargazers;
                    let ih = r.issues_help_wanted;
                    let mp = r.recent_merged_prs;
                    let desc = r.description.clone();
                    let excerpt = r.readme_excerpt.clone().map(|ex| {
                        let short: String = ex.chars().take(220).collect();
                        view! { <p class="repo-excerpt">{short}"…"</p> }
                    });
                    view! {
                        <article class="repo-card">
                            <div class="repo-card-header">
                                <span class="repo-name">
                                    <a href=url.clone() target="_blank" rel="noopener">{name.clone()}</a>
                                </span>
                                <span class="repo-meta">
                                    <a class="table-link" href=contrib>"contributors"</a>
                                    " · "
                                    <strong>{score}</strong>
                                    " · ★" {stars}
                                    " · issues " {ih}
                                    " · merged " {mp}
                                </span>
                            </div>
                            {desc.map(|d| view! { <p class="repo-desc">{d}</p> })}
                            {excerpt}
                        </article>
                    }
                })
                .collect_view()}
        </div>
    }
}
