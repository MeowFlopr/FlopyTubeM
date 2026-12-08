use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flopy_core::error::{FlopyError, FlopyResult};
use flopy_core::innertube::pot::{
    BoxFuture, PoTokenProvider, WAA_REQUEST_KEY, exchange_integrity_token, fetch_waa_challenge,
};
use flopy_core::models::ProxyConfig;
use reqwest::Client;
use serde_json::json;
use tauri::{AppHandle, Manager};
use tokio::sync::{Mutex, Notify, RwLock, oneshot};

type PendingMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<Result<String, String>>>>>;

pub struct DesktopPoTokenProvider {
    app: AppHandle,
    http: Arc<RwLock<Client>>,
    init_lock: Mutex<()>,
    minter_expires_at_ms: RwLock<i64>,
    ready: AtomicBool,
    ready_notify: Notify,
    pending: PendingMap,
    next_id: AtomicU64,
}

impl DesktopPoTokenProvider {
    pub fn new(app: AppHandle, http: Client) -> Self {
        Self {
            app,
            http: Arc::new(RwLock::new(http)),
            init_lock: Mutex::new(()),
            minter_expires_at_ms: RwLock::new(0),
            ready: AtomicBool::new(false),
            ready_notify: Notify::new(),
            pending: Arc::new(StdMutex::new(HashMap::new())),
            next_id: AtomicU64::new(1),
        }
    }

    pub async fn update_http_client(&self, proxy: &ProxyConfig) -> FlopyResult<()> {
        let next = flopy_core::innertube::client::build_http_client(proxy)?;
        *self.http.write().await = next;
        *self.minter_expires_at_ms.write().await = 0;
        Ok(())
    }

    pub fn mark_ready(&self) {
        self.ready.store(true, Ordering::Release);
        self.ready_notify.notify_waiters();
    }

    pub fn submit_result(&self, request_id: u64, ok: bool, payload: String) {
        let sender = self
            .pending
            .lock()
            .ok()
            .and_then(|mut map| map.remove(&request_id));
        if let Some(tx) = sender {
            let res = if ok { Ok(payload) } else { Err(payload) };
            let _ = tx.send(res);
        }
    }

    async fn wait_for_webview_ready(&self) -> FlopyResult<()> {
        if self.ready.load(Ordering::Acquire) {
            return Ok(());
        }
        tokio::time::timeout(Duration::from_secs(10), async {
            while !self.ready.load(Ordering::Acquire) {
                self.ready_notify.notified().await;
            }
        })
        .await
        .map_err(|_| FlopyError::Internal("BotGuard WebView bridge timed out waiting for frontend".to_string()))
    }

    async fn call_webview(&self, js_fn_name: &str, arg: serde_json::Value) -> FlopyResult<String> {
        self.wait_for_webview_ready().await?;
        let window = self
            .app
            .get_webview_window("main")
            .ok_or_else(|| FlopyError::Internal("Main window unavailable for BotGuard".to_string()))?;

        let req_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            let mut map = self
                .pending
                .lock()
                .map_err(|_| FlopyError::Internal("BotGuard pending mutex poisoned".to_string()))?;
            map.insert(req_id, tx);
        }

        let arg_json = serde_json::to_string(&arg)?;
        let script = format!("window.{js_fn_name}({req_id}, {arg_json});");
        if let Err(err) = window.eval(&script) {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(FlopyError::Internal(format!("WebView eval error: {err}")));
        }

        match tokio::time::timeout(Duration::from_secs(18), rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(err_msg))) => Err(FlopyError::Internal(format!("BotGuard VM error: {err_msg}"))),
            Ok(Err(_)) => Err(FlopyError::Internal("BotGuard response channel closed".to_string())),
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err(FlopyError::Internal("BotGuard WebView call timed out".to_string()))
            }
        }
    }

    async fn ensure_minter_initialized(&self) -> FlopyResult<()> {
        let now = now_epoch_ms();
        if *self.minter_expires_at_ms.read().await > now + 120_000 {
            return Ok(());
        }

        let _guard = self.init_lock.lock().await;
        let now = now_epoch_ms();
        if *self.minter_expires_at_ms.read().await > now + 120_000 {
            return Ok(());
        }

        let http = self.http.read().await.clone();
        let challenge = fetch_waa_challenge(&http, WAA_REQUEST_KEY).await?;
        let bg_response = self
            .call_webview(
                "__flopyBgSnapshot",
                json!({
                    "interpreterJs": challenge.interpreter_js,
                    "program": challenge.program,
                    "globalName": challenge.global_name,
                }),
            )
            .await?;

        let it_resp =
            exchange_integrity_token(&http, WAA_REQUEST_KEY, &bg_response).await?;
        let _ = self
            .call_webview(
                "__flopyBgInitMinter",
                json!({
                    "integrityToken": it_resp.integrity_token,
                }),
            )
            .await?;

        let ttl_ms = (it_resp.estimated_ttl_secs as i64).clamp(600, 43_200) * 1000;
        *self.minter_expires_at_ms.write().await = now + ttl_ms;
        Ok(())
    }
}

impl PoTokenProvider for DesktopPoTokenProvider {
    fn generate_content_po_token<'a>(&'a self, video_id: &'a str) -> BoxFuture<'a, FlopyResult<String>> {
        Box::pin(async move {
            self.ensure_minter_initialized().await?;
            match self
                .call_webview("__flopyBgMint", json!({ "contentBinding": video_id }))
                .await
            {
                Ok(tok) if !tok.is_empty() => Ok(tok),
                Ok(_) => Err(FlopyError::Internal("BotGuard minted empty token".to_string())),
                Err(err) => {
                    // Reset expiry in case minter state was cleared (e.g. WebView reload), then retry once.
                    *self.minter_expires_at_ms.write().await = 0;
                    self.ensure_minter_initialized().await?;
                    let tok = self
                        .call_webview("__flopyBgMint", json!({ "contentBinding": video_id }))
                        .await?;
                    if tok.is_empty() {
                        return Err(err);
                    }
                    Ok(tok)
                }
            }
        })
    }
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
