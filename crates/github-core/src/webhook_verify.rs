use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::error::{CoreError, Result};

type HmacSha256 = Hmac<Sha256>;

/// Verifies `X-Hub-Signature-256: sha256=<hex>` from GitHub webhooks.
pub fn verify_github_signature(secret: &str, body: &[u8], signature_header: &str) -> Result<()> {
    let expected_prefix = "sha256=";
    if !signature_header.starts_with(expected_prefix) {
        return Err(CoreError::WebhookSignature);
    }
    let their_hex = &signature_header[expected_prefix.len()..];
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| CoreError::WebhookSignature)?;
    mac.update(body);
    let ours = mac.finalize().into_bytes();
    let theirs = hex::decode(their_hex).map_err(|_| CoreError::WebhookSignature)?;
    if theirs.len() != ours.len() || !subtle_constant_time_eq(&ours, &theirs) {
        return Err(CoreError::WebhookSignature);
    }
    Ok(())
}

fn subtle_constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
