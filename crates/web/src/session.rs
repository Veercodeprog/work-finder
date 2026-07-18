//! Signed session cookie for GitHub OAuth users (browser login).

use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;

type HmacSha256 = Hmac<Sha256>;

pub const SESSION_COOKIE: &str = "rgh_session";

pub fn sign_session(secret: &[u8], login: &str, github_id: i64) -> Result<String, &'static str> {
    if secret.len() < 32 {
        return Err("SESSION_SECRET must be at least 32 bytes");
    }
    let body = format!("{login}\t{github_id}");
    let mut mac = HmacSha256::new_from_slice(secret).map_err(|_| "bad hmac key")?;
    mac.update(body.as_bytes());
    let sig = hex::encode(mac.finalize().into_bytes());
    let token = format!("{body}\t{sig}");
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(token.as_bytes()))
}

pub fn verify_session(secret: &[u8], cookie_value: &str) -> Option<(String, i64)> {
    if secret.len() < 32 {
        return None;
    }
    let decoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(cookie_value.trim())
        .ok()?;
    let s = String::from_utf8(decoded).ok()?;
    let (body, sig_hex) = s.rsplit_once('\t')?;
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(body.as_bytes());
    let expected = hex::encode(mac.finalize().into_bytes());
    if expected != *sig_hex {
        return None;
    }
    let (login, gid_s) = body.split_once('\t')?;
    let github_id: i64 = gid_s.parse().ok()?;
    Some((login.to_string(), github_id))
}

pub fn parse_cookies(header: &str) -> impl Iterator<Item = (&str, &str)> + '_ {
    header.split(';').filter_map(|p| {
        let p = p.trim();
        let (k, v) = p.split_once('=')?;
        Some((k.trim(), v.trim()))
    })
}
