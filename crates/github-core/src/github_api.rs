//! GitHub HTTP API constants aligned with official documentation.
//!
//! - REST entrypoint and discovery: [`api.github.com`](https://api.github.com/)
//! - GraphQL endpoint and `POST` + JSON body: [Forming calls with GraphQL](https://docs.github.com/en/graphql/guides/forming-calls-with-graphql)
//! - Required headers (`Accept`, `X-GitHub-Api-Version`, `User-Agent`): [REST API resources](https://docs.github.com/en/rest/using-the-rest-api/getting-started-with-the-rest-api)
//! - Supported `X-GitHub-Api-Version` values: [API versions](https://docs.github.com/en/rest/about-the-rest-api/api-versions)

/// GitHub GraphQL API URL (constant for all operations).
pub const GRAPHQL_URL: &str = "https://api.github.com/graphql";

/// REST API origin (`https://api.github.com`).
pub const REST_API_ROOT: &str = "https://api.github.com";

/// Default REST version header. Override with `GITHUB_API_VERSION` if you need to pin an older line.
pub const DEFAULT_GITHUB_API_VERSION: &str = "2026-03-10";

/// `Accept` for typical JSON responses (see REST docs — “Media types”).
pub const ACCEPT_GITHUB_JSON: &str = "application/vnd.github+json";
