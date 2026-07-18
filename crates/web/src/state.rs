use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use github_core::{ContribScanOptions, Database, InstallationAuth, ScanOptions};
use oauth2::basic::BasicClient;

#[derive(Clone)]
pub struct Inner {
    pub db: Arc<Database>,
    pub installation_auth: Arc<InstallationAuth>,
    pub scan_options: ScanOptions,
    pub scan_running: Arc<AtomicBool>,
    pub contrib_scan_options: ContribScanOptions,
    pub contributors_running: Arc<AtomicBool>,
    pub webhook_secret: Option<String>,
    pub oauth_client: Option<Arc<BasicClient>>,
    /// Registered OAuth callback URL (must match GitHub OAuth app settings).
    pub oauth_redirect: Option<String>,
    pub session_secret: Vec<u8>,
}
