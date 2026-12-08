use std::future::Future;
use std::pin::Pin;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE, URL_SAFE_NO_PAD};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::error::{FlopyError, FlopyResult};

pub const WAA_REQUEST_KEY: &str = "O43z0dpjhgX20SCx4KAo";
const WAA_API_KEY: &str = "AIzaSyDyT5W0Jh49F30Pqqtyfdf7pDLFKLJoAnw";
const WAA_CREATE_URL: &str = "https://jnn-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/Create";
const WAA_GENERATE_IT_URL: &str =
    "https://jnn-pa.googleapis.com/$rpc/google.internal.waa.v1.Waa/GenerateIT";
const WAA_USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36(KHTML, like Gecko)";

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Platform-agnostic Proof-of-Origin token provider (implemented via WebView2 on Desktop, WebView on Android).
pub trait PoTokenProvider: Send + Sync {
    fn generate_content_po_token<'a>(
        &'a self,
        video_id: &'a str,
    ) -> BoxFuture<'a, FlopyResult<String>>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaaChallenge {
    pub message_id: Option<String>,
    pub interpreter_js: String,
    pub interpreter_hash: Option<String>,
    pub program: String,
    pub global_name: String,
    pub client_experiments_state_blob: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityTokenResponse {
    pub integrity_token: String,
    pub estimated_ttl_secs: u64,
    pub mint_refresh_threshold: Option<u64>,
    pub websafe_fallback_token: Option<String>,
}

pub async fn fetch_waa_challenge(
    http: &Client,
    request_key: &str,
) -> FlopyResult<WaaChallenge> {
    let payload = serde_json::to_string(&json!([request_key]))?;
    let resp = http
        .post(WAA_CREATE_URL)
        .header("Content-Type", "application/json+protobuf")
        .header("x-goog-api-key", WAA_API_KEY)
        .header("x-user-agent", "grpc-web-javascript/0.1")
        .header("User-Agent", WAA_USER_AGENT)
        .body(payload)
        .send()
        .await?;

    let status = resp.status().as_u16();
    let text = resp.text().await?;
    if !(200..300).contains(&status) {
        return Err(FlopyError::HttpStatus {
            endpoint: "Waa/Create".to_string(),
            status,
            body: text.chars().take(300).collect(),
        });
    }

    let raw: Value = serde_json::from_str(&text)?;
    parse_waa_challenge(http, &raw).await
}

pub async fn exchange_integrity_token(
    http: &Client,
    request_key: &str,
    botguard_response: &str,
) -> FlopyResult<IntegrityTokenResponse> {
    let payload = serde_json::to_string(&json!([request_key, botguard_response]))?;
    let resp = http
        .post(WAA_GENERATE_IT_URL)
        .header("Content-Type", "application/json+protobuf")
        .header("x-goog-api-key", WAA_API_KEY)
        .header("x-user-agent", "grpc-web-javascript/0.1")
        .header("User-Agent", WAA_USER_AGENT)
        .body(payload)
        .send()
        .await?;

    let status = resp.status().as_u16();
    let text = resp.text().await?;
    if !(200..300).contains(&status) {
        return Err(FlopyError::HttpStatus {
            endpoint: "Waa/GenerateIT".to_string(),
            status,
            body: text.chars().take(300).collect(),
        });
    }

    let arr: Vec<Value> = serde_json::from_str(&text)?;
    let integrity_token = arr
        .first()
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| FlopyError::Internal("Waa/GenerateIT missing integrity token".to_string()))?
        .to_string();
    let estimated_ttl_secs = arr.get(1).and_then(Value::as_u64).unwrap_or(43_200);
    let mint_refresh_threshold = arr.get(2).and_then(Value::as_u64);
    let websafe_fallback_token = arr
        .get(3)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Ok(IntegrityTokenResponse {
        integrity_token,
        estimated_ttl_secs,
        mint_refresh_threshold,
        websafe_fallback_token,
    })
}

async fn parse_waa_challenge(http: &Client, raw: &Value) -> FlopyResult<WaaChallenge> {
    let arr = raw
        .as_array()
        .ok_or_else(|| FlopyError::Internal("Waa/Create response is not an array".to_string()))?;

    let descrambled_storage;
    let challenge_arr: &[Value] = if let Some(scrambled) = arr.get(1).and_then(Value::as_str) {
        let decoded = decode_base64_flex(scrambled)?;
        let unscrambled: Vec<u8> = decoded.into_iter().map(|b| b.wrapping_add(97)).collect();
        descrambled_storage = serde_json::from_slice::<Value>(&unscrambled)?;
        descrambled_storage.as_array().ok_or_else(|| {
            FlopyError::Internal("Descrambled Waa/Create payload is not an array".to_string())
        })?
    } else if let Some(inner) = arr.first().and_then(Value::as_array) {
        inner
    } else {
        return Err(FlopyError::Internal("Invalid Waa/Create payload".to_string()));
    };

    let message_id = challenge_arr
        .first()
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let inline_js = find_first_non_empty_str(challenge_arr.get(1));
    let interp_url = find_first_non_empty_str(challenge_arr.get(2));
    let interpreter_hash = challenge_arr
        .get(3)
        .and_then(Value::as_str)
        .map(ToString::to_string);
    let program = challenge_arr
        .get(4)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| FlopyError::Internal("Waa/Create missing program bytecode".to_string()))?
        .to_string();
    let global_name = challenge_arr
        .get(5)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| FlopyError::Internal("Waa/Create missing globalName".to_string()))?
        .to_string();
    let client_experiments_state_blob = challenge_arr
        .get(7)
        .and_then(Value::as_str)
        .map(ToString::to_string);

    let interpreter_js = if let Some(js) = inline_js {
        js
    } else if let Some(url) = interp_url {
        let full = if url.starts_with("//") {
            format!("https:{url}")
        } else {
            url
        };
        http.get(full)
            .header("User-Agent", WAA_USER_AGENT)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?
    } else {
        return Err(FlopyError::Internal(
            "Waa/Create returned neither inline JS nor interpreter URL".to_string(),
        ));
    };

    Ok(WaaChallenge {
        message_id,
        interpreter_js,
        interpreter_hash,
        program,
        global_name,
        client_experiments_state_blob,
    })
}

fn find_first_non_empty_str(val: Option<&Value>) -> Option<String> {
    val?.as_array()?
        .iter()
        .filter_map(Value::as_str)
        .find(|s| !s.is_empty())
        .map(ToString::to_string)
}

fn decode_base64_flex(input: &str) -> FlopyResult<Vec<u8>> {
    STANDARD
        .decode(input)
        .or_else(|_| URL_SAFE.decode(input))
        .or_else(|_| URL_SAFE_NO_PAD.decode(input))
        .map_err(|e| FlopyError::Internal(format!("Invalid WAA base64 challenge: {e}")))
}
