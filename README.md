# rust-gh-hiring

Starter workspace in Rust for discovering active Rust organizations and repositories that may be hiring or open to contributors.

## What it does

- **GitHub App** authentication (JWT → installation token) for GraphQL discovery and REST enrichment.
- **PostgreSQL** persistence (`sqlx` + migrations in `crates/github-core/migrations`).
- **GitHub OAuth** (separate OAuth App) for browser sign-in; **signed session cookie** (`SESSION_SECRET`).
- **Leptos SSR** UI with a **Bevy-inspired** dark theme (orange / cyan accents), per [Leptos Book](https://book.leptos.dev/).
- **CLI** for scans and ranked listings.
- Background **scheduler** plus **Axum** routes: health, webhooks, JSON API, OAuth.

## Layout

| Crate | Role |
|--------|------|
| `crates/github-core` | Auth, GitHub clients, scoring, PostgreSQL |
| `crates/web` | Leptos SSR + Axum (UI, OAuth, API, scheduler) |
| `crates/cli` | `scan` / `list` commands |

## Prerequisites

- Rust toolchain (`rustup`), **wasm32** target for full Leptos builds:  
  `rustup target add wasm32-unknown-unknown`
- **PostgreSQL** 14+ and a database, e.g.  
  `createdb rust_gh_hiring`
- [cargo-leptos](https://github.com/leptos-rs/cargo-leptos) for the smoothest dev experience (WASM + SCSS):  
  `cargo install cargo-leptos`

## Setup

1. Create a [GitHub App](https://github.com/settings/apps) (read-only: metadata, contents, PRs, issues). Subscribe to **Pull requests**, **Issues**, **Installation**. Install it and save the PEM as `github-app-private-key.pem`.
2. Create a [GitHub OAuth App](https://github.com/settings/developers) for user login. Authorization callback URL must match `OAUTH_CALLBACK_URL` (e.g. `http://127.0.0.1:3000/oauth/github/callback`).
3. Copy `.env.example` → `.env` and fill all values (especially `DATABASE_URL`, OAuth, `SESSION_SECRET` ≥ 32 bytes).
4. From the repo root:

```bash
cargo run -p cli -- scan
cargo run -p cli -- list --limit 20
```

### Web UI (recommended: cargo-leptos)

```bash
cd crates/web
cargo leptos watch
```

Then open the site address from the log (default **http://127.0.0.1:3000**). This builds the WASM bundle, compiles SCSS, and serves `/pkg/*`.

### Web UI (server-only, no WASM bundle)

`cargo run -p web` will start Axum + SSR, but **without** `cargo leptos` you must place built assets under `target/site/pkg/` (CSS/WASM) or the page will load without styles/hydration.

## HTTP endpoints

| Method | Path | Notes |
|--------|------|--------|
| GET | `/healthz` | Liveness |
| GET | `/` | Leptos home (ranked repos) |
| POST | `/webhooks/github` | GitHub webhooks (`X-Hub-Signature-256`) |
| POST | `/tasks/scan` | Trigger background scan |
| GET | `/api/repos?limit=100` | JSON ranked repos |
| GET | `/api/me` | JSON `{ "user": { "login", "github_id" } \| null }` |
| GET | `/oauth/github` | Start OAuth |
| GET | `/oauth/github/callback` | OAuth callback |
| GET | `/oauth/logout` | Clear session |

## GitHub API notes

- REST: [`api.github.com`](https://api.github.com/) with `Accept`, `X-GitHub-Api-Version`, `User-Agent` ([REST docs](https://docs.github.com/en/rest/using-the-rest-api/getting-started-with-the-rest-api)).
- GraphQL: `POST https://api.github.com/graphql` ([guide](https://docs.github.com/en/graphql/guides/forming-calls-with-graphql)).
- GitHub App JWT: [Generating a JWT](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-json-web-token-jwt-for-a-github-app).

## Notes

- **Two GitHub registrations**: one **GitHub App** (installation + scans), one **OAuth App** (user login).
- Migrations run automatically on connect (`sqlx::migrate!`).
- For production, use a strong `SESSION_SECRET`, HTTPS, and `SameSite`/`Secure` cookies as appropriate.
