use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha1::{Digest, Sha1};

use crate::models::AccountSession;

const YTM_ORIGIN: &str = "https://music.youtube.com";
const TRANSFER_PREFIX: &str = "FLOPYM1:";

pub fn build_authorization_header(
    session: &AccountSession,
    origin: Option<&str>,
    epoch_seconds: Option<u64>,
) -> Option<String> {
    let origin = origin.unwrap_or(YTM_ORIGIN);
    let ts = epoch_seconds.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    });

    let sapisid = session
        .extract_cookie("SAPISID")
        .or_else(|| session.extract_cookie("__Secure-3PAPISID"));
    let p1 = session.extract_cookie("__Secure-1PAPISID");
    let p3 = session.extract_cookie("__Secure-3PAPISID");

    // Brand accounts encode "pageId||userId" in DATASYNC_ID where BOTH parts are non-empty and distinct.
    // Personal Google accounts encode "<gaiaId>||" (empty right-hand side) and MUST NOT send X-Goog-PageId.
    let brand_page_id = extract_brand_page_id(session.data_sync_id.as_deref());
    let user_session_id = brand_page_id.as_deref().or_else(|| {
        session
            .data_sync_id
            .as_deref()
            .and_then(|s| s.split("||").next())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    });

    let mut parts = Vec::with_capacity(3);
    if let Some(val) = sapisid {
        parts.push(format!(
            "SAPISIDHASH {}",
            compute_hash(ts, &val, origin, user_session_id)
        ));
    }
    if let Some(val) = p1 {
        parts.push(format!(
            "SAPISID1PHASH {}",
            compute_hash(ts, &val, origin, user_session_id)
        ));
    }
    if let Some(val) = p3 {
        parts.push(format!(
            "SAPISID3PHASH {}",
            compute_hash(ts, &val, origin, user_session_id)
        ));
    }

    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

pub fn compute_hash(
    epoch_seconds: u64,
    sapisid: &str,
    origin: &str,
    user_session_id: Option<&str>,
) -> String {
    let input = match user_session_id {
        Some(uid) if !uid.is_empty() => format!("{uid} {epoch_seconds} {sapisid} {origin}"),
        _ => format!("{epoch_seconds} {sapisid} {origin}"),
    };
    let digest = Sha1::digest(input.as_bytes());
    let mut hex = String::with_capacity(40);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{byte:02x}");
    }
    match user_session_id {
        Some(uid) if !uid.is_empty() => format!("{epoch_seconds}_{hex}_u"),
        _ => format!("{epoch_seconds}_{hex}"),
    }
}

pub fn extract_brand_page_id(data_sync_id: Option<&str>) -> Option<String> {
    let raw = data_sync_id?;
    let (left, right) = raw.split_once("||")?;
    let page_id = left.trim();
    let user_id = right.trim();
    if page_id.is_empty() || user_id.is_empty() || page_id == user_id {
        return None;
    }
    Some(page_id.to_string())
}

pub fn encode_session_transfer_token(session: &AccountSession) -> Option<String> {
    let json = serde_json::to_vec(session).ok()?;
    Some(format!("{TRANSFER_PREFIX}{}", URL_SAFE_NO_PAD.encode(json)))
}

pub fn decode_session_transfer_token(raw: &str) -> Option<AccountSession> {
    let trimmed = raw.trim();
    if let Some(payload) = trimmed.strip_prefix(TRANSFER_PREFIX) {
        let bytes = URL_SAFE_NO_PAD.decode(payload).ok()?;
        let session: AccountSession = serde_json::from_slice(&bytes).ok()?;
        return session.is_authenticated().then_some(session);
    }
    if trimmed.contains("SAPISID=") || trimmed.contains("__Secure-3PAPISID=") {
        let session = AccountSession {
            cookie_header: trimmed.to_string(),
            ..AccountSession::default()
        };
        return session.is_authenticated().then_some(session);
    }
    None
}
