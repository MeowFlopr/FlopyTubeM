use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flopy_core::db::FlopyDatabase;
use flopy_core::error::{FlopyError, FlopyResult};
use flopy_core::innertube::auth;
use flopy_core::innertube::client::InnerTubeClient;
use flopy_core::innertube::pot::{
    BoxFuture, PoTokenProvider, WAA_REQUEST_KEY, exchange_integrity_token, fetch_waa_challenge,
};
use flopy_core::lyrics;
use flopy_core::models::{
    AccountSession, AudioQuality, DownloadedTrack, HomePage, LikeStatus, LyricsProvider,
    MediaItem, ProxyConfig, SearchFilter, StartupResumeInfo, Track, UserPreferences,
};
use flopy_core::sync::{
    LanSyncService, SyncLocalSnapshot, SyncPlaybackPayload, stable_device_id,
};
use jni::errors::ThrowRuntimeExAndDefault;
use jni::objects::{Global, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jlong};
use jni::{Env, EnvUnowned, JavaVM, jni_sig, jni_str};
use reqwest::Client;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::runtime::Runtime;
use tokio::sync::{Mutex, Notify, RwLock, oneshot};

type PendingMap = Arc<StdMutex<HashMap<u64, oneshot::Sender<Result<String, String>>>>>;

static APP_STATE: OnceLock<Arc<AndroidAppState>> = OnceLock::new();

pub struct AndroidPoTokenProvider {
    jvm: JavaVM,
    bridge_ref: Global<JObject<'static>>,
    http: Arc<RwLock<Client>>,
    init_lock: Mutex<()>,
    minter_expires_at_ms: RwLock<i64>,
    ready: AtomicBool,
    ready_notify: Notify,
    pending: PendingMap,
    next_id: AtomicU64,
}

impl AndroidPoTokenProvider {
    pub fn new(jvm: JavaVM, bridge_ref: Global<JObject<'static>>, http: Client) -> Self {
        Self {
            jvm,
            bridge_ref,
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
        tokio::time::timeout(Duration::from_secs(12), async {
            while !self.ready.load(Ordering::Acquire) {
                self.ready_notify.notified().await;
            }
        })
        .await
        .map_err(|_| {
            FlopyError::Internal("BotGuard WebView bridge timed out waiting for readiness".into())
        })
    }

    async fn call_webview(&self, js_fn_name: &str, arg: Value) -> FlopyResult<String> {
        self.wait_for_webview_ready().await?;
        let req_id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            let mut map = self
                .pending
                .lock()
                .map_err(|_| FlopyError::Internal("BotGuard pending mutex poisoned".into()))?;
            map.insert(req_id, tx);
        }

        let arg_json = serde_json::to_string(&arg)?;
        let dispatch_res: Result<(), String> = self
            .jvm
            .attach_current_thread(|env| -> Result<(), jni::errors::Error> {
                let j_fn = JString::from_str(env, js_fn_name)?;
                let j_arg = JString::from_str(env, &arg_json)?;
                env.call_method(
                    self.bridge_ref.as_obj(),
                    jni_str!("callBotGuard"),
                    jni_sig!((id: jlong, fn_name: JString, arg_json: JString) -> void),
                    &[
                        JValue::Long(req_id as i64),
                        JValue::Object(&j_fn),
                        JValue::Object(&j_arg),
                    ],
                )?;
                Ok(())
            })
            .map_err(|e| format!("JNI callBotGuard error: {e}"));

        if let Err(err) = dispatch_res {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&req_id);
            }
            return Err(FlopyError::Internal(err));
        }

        match tokio::time::timeout(Duration::from_secs(18), rx).await {
            Ok(Ok(Ok(val))) => Ok(val),
            Ok(Ok(Err(err_msg))) => {
                Err(FlopyError::Internal(format!("BotGuard VM error: {err_msg}")))
            }
            Ok(Err(_)) => Err(FlopyError::Internal(
                "BotGuard response channel closed".into(),
            )),
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&req_id);
                }
                Err(FlopyError::Internal(
                    "BotGuard WebView call timed out".into(),
                ))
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

        let it_resp = exchange_integrity_token(&http, WAA_REQUEST_KEY, &bg_response).await?;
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

impl PoTokenProvider for AndroidPoTokenProvider {
    fn generate_content_po_token<'a>(
        &'a self,
        video_id: &'a str,
    ) -> BoxFuture<'a, FlopyResult<String>> {
        Box::pin(async move {
            self.ensure_minter_initialized().await?;
            match self
                .call_webview("__flopyBgMint", json!({ "contentBinding": video_id }))
                .await
            {
                Ok(tok) if !tok.is_empty() => Ok(tok),
                Ok(_) => Err(FlopyError::Internal("BotGuard minted empty token".into())),
                Err(err) => {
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

pub struct AndroidAppState {
    pub rt: Runtime,
    pub db: FlopyDatabase,
    pub innertube: InnerTubeClient,
    pub prefs: RwLock<UserPreferences>,
    pub botguard: Arc<AndroidPoTokenProvider>,
    pub cache_dir: PathBuf,
    pub download_dir: PathBuf,
    pub models_dir: PathBuf,
    pub lan_sync: Arc<LanSyncService>,
    pub sync_snapshot: Arc<StdMutex<SyncLocalSnapshot>>,
    pub pending_handoff: Arc<StdMutex<Option<SyncPlaybackPayload>>>,
    pub pending_bundle_update: Arc<AtomicBool>,
    pub pending_session_update: Arc<AtomicBool>,
}

fn ok_json<T: serde::Serialize>(data: &T) -> String {
    serde_json::to_string(&json!({ "ok": true, "data": data }))
        .unwrap_or_else(|e| err_json(format!("Serialization error: {e}")))
}

fn err_json(msg: impl Into<String>) -> String {
    serde_json::to_string(&json!({ "ok": false, "error": msg.into() }))
        .unwrap_or_else(|_| r#"{"ok":false,"error":"Internal error"}"#.to_string())
}

fn make_jstring<'local>(env: &mut Env<'local>, s: &str) -> JString<'local> {
    JString::from_str(env, s).unwrap_or_else(|_| JString::null())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_flopercin_flopytubem_core_NativeBridge_nativeInit<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    context: JObject<'caller>,
    files_dir: JString<'caller>,
    cache_dir: JString<'caller>,
    download_dir: JString<'caller>,
    bridge_obj: JObject<'caller>,
) -> JString<'caller> {
    unowned_env
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            #[cfg(target_os = "android")]
            {
                android_logger::init_once(
                    android_logger::Config::default()
                        .with_max_level(log::LevelFilter::Info)
                        .with_tag("FlopyRust"),
                );
                if let Err(err) = rustls_platform_verifier::android::init_with_env(env, context) {
                    return Ok(make_jstring(
                        env,
                        &err_json(format!("TLS verifier init failed: {err}")),
                    ));
                }
            }
            #[cfg(not(target_os = "android"))]
            let _ = context;

            if APP_STATE.get().is_some() {
                return Ok(make_jstring(env, &ok_json(&true)));
            }

            let files_str = files_dir.to_string();
            let cache_str = cache_dir.to_string();
            let dl_str = download_dir.to_string();

            let jvm = env.get_java_vm()?;
            let bridge_ref = env.new_global_ref(bridge_obj)?;

            let rt = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .worker_threads(4)
                .build()
            {
                Ok(r) => r,
                Err(e) => return Ok(make_jstring(env, &err_json(format!("tokio runtime error: {e}")))),
            };

            let db_path = PathBuf::from(&files_str).join("flopytubem_v2.db");
            let db = match FlopyDatabase::open_path(db_path) {
                Ok(d) => d,
                Err(e) => return Ok(make_jstring(env, &err_json(format!("DB open error: {e}")))),
            };

            let prefs = db.get_preferences().unwrap_or_default();
            let saved_session = db.get_session().ok().flatten().unwrap_or_default();

            let innertube = match InnerTubeClient::new(
                prefs.proxy.clone(),
                prefs.content_language.clone(),
                prefs.content_country.clone(),
            ) {
                Ok(c) => c,
                Err(e) => return Ok(make_jstring(env, &err_json(format!("InnerTube init error: {e}")))),
            };

            let ejs_cache = PathBuf::from(&cache_str).join("ejs_cache");
            let _ = std::fs::create_dir_all(&ejs_cache);
            innertube.set_ejs_cache_dir(ejs_cache);

            let bg_http = rt.block_on(innertube.http_client());
            let botguard = Arc::new(AndroidPoTokenProvider::new(jvm, bridge_ref, bg_http));

            rt.block_on(async {
                innertube.set_po_token_provider(Some(botguard.clone())).await;
                if !saved_session.cookie_header.is_empty() || saved_session.visitor_data.is_some() {
                    innertube.restore_session_fast(saved_session).await;
                }
            });

            let dl_path = PathBuf::from(&dl_str);
            let _ = std::fs::create_dir_all(&dl_path);
            let models_dir = PathBuf::from(&files_str).join("models");

            let sync_snapshot = Arc::new(StdMutex::new(SyncLocalSnapshot::default()));
            let pending_handoff = Arc::new(StdMutex::new(None));
            let pending_bundle_update = Arc::new(AtomicBool::new(false));
            let pending_session_update = Arc::new(AtomicBool::new(false));
            let snap_read = sync_snapshot.clone();
            let handoff_slot = pending_handoff.clone();
            let bundle_flag = pending_bundle_update.clone();
            let session_flag = pending_session_update.clone();
            let device_id = stable_device_id("android", db.db_path());
            let rt_handle = rt.handle().clone();
            let lan_sync = match LanSyncService::start(
                &rt_handle,
                db.clone(),
                device_id,
                "Android".to_string(),
                "android".to_string(),
                Arc::new(move || snap_read.lock().unwrap_or_else(|e| e.into_inner()).clone()),
                Arc::new(move |payload| {
                    *handoff_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload);
                }),
                Arc::new(move |_| {
                    bundle_flag.store(true, Ordering::Release);
                }),
            ) {
                Ok(s) => s,
                Err(e) => {
                    return Ok(make_jstring(
                        env,
                        &err_json(format!("LAN sync init error: {e}")),
                    ));
                }
            };

            let sess_rt = rt_handle.clone();
            let sess_it = innertube.clone();
            let sess_db = db.clone();
            lan_sync.set_session_hooks(
                Arc::new(move || {
                    sess_db
                        .get_session()
                        .ok()
                        .flatten()
                        .filter(|s| s.is_authenticated())
                }),
                Arc::new(move |sess| {
                    let it = sess_it.clone();
                    let flag = session_flag.clone();
                    sess_rt.spawn(async move {
                        it.update_session(sess).await;
                        flag.store(true, Ordering::Release);
                    });
                }),
            );

            let state = Arc::new(AndroidAppState {
                rt,
                db,
                innertube,
                prefs: RwLock::new(prefs),
                botguard,
                cache_dir: PathBuf::from(&cache_str),
                download_dir: dl_path,
                models_dir,
                lan_sync,
                sync_snapshot,
                pending_handoff,
                pending_bundle_update,
                pending_session_update,
            });

            let _ = APP_STATE.set(state);
            Ok(make_jstring(env, &ok_json(&true)))
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_flopercin_flopytubem_core_NativeBridge_nativeBotGuardReady<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
) {
    if let Some(state) = APP_STATE.get() {
        state.botguard.mark_ready();
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_flopercin_flopytubem_core_NativeBridge_nativeBotGuardSubmit<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    request_id: jlong,
    ok: jboolean,
    payload: JString<'caller>,
) {
    unowned_env
        .with_env(|_env| -> jni::errors::Result<()> {
            if let Some(state) = APP_STATE.get() {
                let payload_str = payload.to_string();
                state
                    .botguard
                    .submit_result(request_id as u64, ok, payload_str);
            }
            Ok(())
        })
        .resolve::<ThrowRuntimeExAndDefault>();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_flopercin_flopytubem_core_NativeBridge_nativeInvoke<'caller>(
    mut unowned_env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    command: JString<'caller>,
    args_json: JString<'caller>,
) -> JString<'caller> {
    unowned_env
        .with_env(|env| -> jni::errors::Result<JString<'caller>> {
            let Some(state) = APP_STATE.get().cloned() else {
                return Ok(make_jstring(env, &err_json("Native state not initialized")));
            };
            let cmd = command.to_string();
            let raw_args = args_json.to_string();
            let args: Value = match serde_json::from_str(&raw_args) {
                Ok(v) => v,
                Err(e) => {
                    return Ok(make_jstring(
                        env,
                        &err_json(format!("Invalid args JSON: {e}")),
                    ));
                }
            };

            let response = state.rt.block_on(dispatch_command(state.clone(), &cmd, args));
            Ok(make_jstring(env, &response))
        })
        .resolve::<ThrowRuntimeExAndDefault>()
}

fn parse_arg<T: for<'de> Deserialize<'de>>(args: &Value) -> Result<T, String> {
    serde_json::from_value(args.clone()).map_err(|e| format!("Invalid arguments: {e}"))
}

async fn dispatch_command(state: Arc<AndroidAppState>, cmd: &str, args: Value) -> String {
    match dispatch_inner(state, cmd, args).await {
        Ok(val) => serde_json::to_string(&json!({ "ok": true, "data": val }))
            .unwrap_or_else(|e| err_json(e.to_string())),
        Err(err) => err_json(err),
    }
}

async fn dispatch_inner(
    state: Arc<AndroidAppState>,
    cmd: &str,
    args: Value,
) -> Result<Value, String> {
    let val = match cmd {
        "get_bootstrap_state" => {
            let preferences = state.prefs.read().await.clone();
            let session = state.innertube.session().await;
            let default_download_dir = state.download_dir.to_string_lossy().into_owned();
            json!({
                "preferences": preferences,
                "session": session,
                "defaultDownloadDir": default_download_dir,
            })
        }
        "save_preferences" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                prefs: UserPreferences,
            }
            let Args { prefs } = parse_arg(&args)?;
            let prev = state.prefs.read().await.clone();
            state.db.save_preferences(&prefs).map_err(|e| e.to_string())?;
            if prev.proxy != prefs.proxy {
                state
                    .innertube
                    .set_proxy(prefs.proxy.clone())
                    .await
                    .map_err(|e| e.to_string())?;
                state
                    .botguard
                    .update_http_client(&prefs.proxy)
                    .await
                    .map_err(|e| e.to_string())?;
            }
            if prev.content_language != prefs.content_language
                || prev.content_country != prefs.content_country
            {
                state
                    .innertube
                    .set_content_locale(
                        prefs.content_language.clone(),
                        prefs.content_country.clone(),
                    )
                    .await;
            }
            *state.prefs.write().await = prefs.clone();
            serde_json::to_value(prefs).map_err(|e| e.to_string())?
        }
        "test_proxy_connection" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                proxy: ProxyConfig,
            }
            let Args { proxy } = parse_arg(&args)?;
            let probe = InnerTubeClient::new(proxy, "en".into(), "US".into())
                .map_err(|e| e.to_string())?;
            let res = probe.test_connectivity().await.map_err(|e| e.to_string())?;
            json!(res)
        }
        "clear_app_cache" => {
            let _ = state.db.clear_lyrics_cache();
            let ejs = state.cache_dir.join("ejs_cache");
            let mut freed = 0u64;
            if ejs.exists() {
                freed = dir_size_bytes(&ejs);
                let _ = std::fs::remove_dir_all(&ejs);
            }
            json!(freed)
        }
        "clear_lyrics_cache_only" => {
            state
                .db
                .clear_lyrics_cache()
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "get_home" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                #[serde(default)]
                continuation: Option<String>,
            }
            let Args { continuation } = parse_arg(&args)?;
            let page = state
                .innertube
                .get_home(continuation.as_deref())
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(page).map_err(|e| e.to_string())?
        }
        "get_explore" => {
            let page = state
                .innertube
                .get_explore()
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(page).map_err(|e| e.to_string())?
        }
        "get_search" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                query: String,
                #[serde(default)]
                filter: SearchFilter,
                #[serde(default)]
                continuation: Option<String>,
            }
            let Args {
                query,
                filter,
                continuation,
            } = parse_arg(&args)?;
            if continuation.is_none() {
                let _ = state.db.record_search_query(&query);
            }
            let page = state
                .innertube
                .search(&query, filter, continuation.as_deref())
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(page).map_err(|e| e.to_string())?
        }
        "get_search_suggestions" => {
            #[derive(Deserialize)]
            struct Args {
                query: String,
            }
            let Args { query } = parse_arg(&args)?;
            let items = state
                .innertube
                .get_search_suggestions(&query)
                .await
                .map_err(|e| e.to_string())?;
            json!(items)
        }
        "get_search_history" => {
            let items = state
                .db
                .get_search_history(15)
                .map_err(|e| e.to_string())?;
            json!(items)
        }
        "delete_search_history_item" => {
            #[derive(Deserialize)]
            struct Args {
                query: String,
            }
            let Args { query } = parse_arg(&args)?;
            state
                .db
                .delete_search_query(&query)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "clear_search_history" => {
            state
                .db
                .clear_search_history()
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "get_playlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                browse_id: String,
                #[serde(default)]
                continuation: Option<String>,
            }
            let Args {
                browse_id,
                continuation,
            } = parse_arg(&args)?;
            let detail = state
                .innertube
                .get_playlist_or_album(&browse_id, continuation.as_deref())
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(detail).map_err(|e| e.to_string())?
        }
        "get_artist" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                browse_id: String,
            }
            let Args { browse_id } = parse_arg(&args)?;
            let detail = state
                .innertube
                .get_artist(&browse_id)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(detail).map_err(|e| e.to_string())?
        }
        "resolve_artist_by_name" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                name: String,
                #[serde(default)]
                track_id: Option<String>,
                #[serde(default)]
                track_title: Option<String>,
            }
            let Args {
                name,
                track_id,
                track_title,
            } = parse_arg(&args)?;
            let res = resolve_artist_by_name_impl(
                &state.innertube,
                &name,
                track_id.as_deref(),
                track_title.as_deref(),
            )
            .await?;
            json!(res)
        }
        "get_library_playlists" => {
            if !state.innertube.session().await.is_authenticated() {
                serde_json::to_value(HomePage {
                    sections: Vec::new(),
                    continuation: None,
                })
                .map_err(|e| e.to_string())?
            } else {
                let page = state
                    .innertube
                    .get_library_section("FEmusic_liked_playlists", None)
                    .await
                    .map_err(|e| e.to_string())?;
                serde_json::to_value(page).map_err(|e| e.to_string())?
            }
        }
        "get_liked_songs" => {
            let mut tracks = state.db.get_liked_tracks().map_err(|e| e.to_string())?;
            let mut seen: std::collections::HashSet<String> =
                tracks.iter().map(|t| t.id.clone()).collect();
            if state.innertube.session().await.is_authenticated()
                && let Ok(remote_tracks) = state.innertube.get_all_playlist_tracks("VLLM", 40).await
            {
                for t in remote_tracks {
                    if seen.insert(t.id.clone()) {
                        tracks.push(t);
                    }
                }
            }
            serde_json::to_value(tracks).map_err(|e| e.to_string())?
        }
        "get_history" => {
            let tracks = state.db.get_history(120).map_err(|e| e.to_string())?;
            serde_json::to_value(tracks).map_err(|e| e.to_string())?
        }
        "get_local_playlists" => {
            let pls = state.db.get_playlists().map_err(|e| e.to_string())?;
            serde_json::to_value(pls).map_err(|e| e.to_string())?
        }
        "create_local_playlist" => {
            #[derive(Deserialize)]
            struct Args {
                title: String,
            }
            let Args { title } = parse_arg(&args)?;
            let id = state
                .db
                .create_playlist(&title, None)
                .map_err(|e| e.to_string())?;
            json!(id)
        }
        "delete_local_playlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                playlist_id: String,
            }
            let Args { playlist_id } = parse_arg(&args)?;
            state
                .db
                .delete_playlist(&playlist_id)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "get_local_playlist_tracks" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                playlist_id: String,
            }
            let Args { playlist_id } = parse_arg(&args)?;
            let tracks = state
                .db
                .get_playlist_tracks(&playlist_id)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(tracks).map_err(|e| e.to_string())?
        }
        "add_track_to_local_playlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                playlist_id: String,
                track: Track,
            }
            let Args { playlist_id, track } = parse_arg(&args)?;
            state
                .db
                .add_track_to_playlist(&playlist_id, &track)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "remove_track_from_local_playlist" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                playlist_id: String,
                track_id: String,
            }
            let Args {
                playlist_id,
                track_id,
            } = parse_arg(&args)?;
            state
                .db
                .remove_track_from_playlist(&playlist_id, &track_id)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "toggle_like_track" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
            }
            let Args { track } = parse_arg(&args)?;
            let liked = state.db.toggle_like(&track).map_err(|e| e.to_string())?;
            if state.innertube.session().await.is_authenticated() {
                let status = if liked {
                    LikeStatus::Like
                } else {
                    LikeStatus::None
                };
                let _ = state.innertube.set_like_status(&track.id, status).await;
            }
            json!(liked)
        }
        "set_like_track" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
                liked: bool,
            }
            let Args { track, liked } = parse_arg(&args)?;
            let saved = state
                .db
                .set_like(&track, liked)
                .map_err(|e| e.to_string())?;
            if state.innertube.session().await.is_authenticated() {
                let status = if saved {
                    LikeStatus::Like
                } else {
                    LikeStatus::None
                };
                let _ = state.innertube.set_like_status(&track.id, status).await;
            }
            json!(saved)
        }
        "get_listening_stats" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                day_start_ms: i64,
                week_start_ms: i64,
                month_start_ms: i64,
            }
            let Args {
                day_start_ms,
                week_start_ms,
                month_start_ms,
            } = parse_arg(&args)?;
            let stats = state
                .db
                .get_listening_stats(day_start_ms, week_start_ms, month_start_ms)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(stats).map_err(|e| e.to_string())?
        }
        "get_startup_resume_info" => {
            let last_local = state.db.get_last_playback_state().ok().flatten();
            let mut account_recent = None;
            if state.innertube.session().await.is_authenticated()
                && let Ok(hist) = state
                    .innertube
                    .get_library_section("FEmusic_history", None)
                    .await
            {
                let first_remote = hist.sections.into_iter().flat_map(|s| s.items).find_map(|item| {
                    if let MediaItem::Song { track } = item {
                        Some(track)
                    } else {
                        None
                    }
                });
                if let Some(remote_track) = first_remote {
                    let differs_from_local = last_local
                        .as_ref()
                        .is_none_or(|local| local.track.id != remote_track.id);
                    if differs_from_local {
                        account_recent = Some(remote_track);
                    }
                }
            }
            let info = StartupResumeInfo {
                last_local,
                account_recent,
            };
            serde_json::to_value(info).map_err(|e| e.to_string())?
        }
        "get_account_history" => {
            if !state.innertube.session().await.is_authenticated() {
                json!(Vec::<Track>::new())
            } else {
                let page = state
                    .innertube
                    .get_library_section("FEmusic_history", None)
                    .await
                    .map_err(|e| e.to_string())?;
                let mut tracks = Vec::new();
                for sec in page.sections {
                    for item in sec.items {
                        if let MediaItem::Song { track } = item {
                            tracks.push(track);
                        }
                    }
                }
                serde_json::to_value(tracks).map_err(|e| e.to_string())?
            }
        }
        "get_next_queue" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                video_id: String,
                #[serde(default)]
                playlist_id: Option<String>,
                #[serde(default)]
                continuation: Option<String>,
            }
            let Args {
                video_id,
                playlist_id,
                continuation,
            } = parse_arg(&args)?;
            let res = state
                .innertube
                .get_next_queue(&video_id, playlist_id.as_deref(), continuation.as_deref())
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(res).map_err(|e| e.to_string())?
        }
        "resolve_audio_stream" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                video_id: String,
                #[serde(default)]
                quality: AudioQuality,
                #[serde(default)]
                force_refresh: bool,
            }
            let Args {
                video_id,
                quality,
                force_refresh,
            } = parse_arg(&args)?;
            let stream = state
                .innertube
                .resolve_audio_stream(&video_id, quality, force_refresh)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(stream).map_err(|e| e.to_string())?
        }
        "resolve_video_stream" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                video_id: String,
            }
            let Args { video_id } = parse_arg(&args)?;
            let stream = state
                .innertube
                .resolve_video_stream(&video_id)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(stream).map_err(|e| e.to_string())?
        }
        "get_lyrics" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track: Track,
                #[serde(default)]
                force_refresh: bool,
                #[serde(default)]
                provider: LyricsProvider,
            }
            let Args {
                track,
                force_refresh,
                provider,
            } = parse_arg(&args)?;
            let prefs = state.prefs.read().await.clone();
            let data = lyrics::resolve_lyrics_for_request(
                &state.innertube,
                &state.db,
                &track,
                provider,
                force_refresh,
                &prefs,
            )
            .await;
            serde_json::to_value(data).map_err(|e| e.to_string())?
        }
        "get_lyrics_sources" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track_id: String,
            }
            let Args { track_id } = parse_arg(&args)?;
            let list = state
                .db
                .list_cached_lyrics_providers(&track_id)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(list).map_err(|e| e.to_string())?
        }
        #[cfg(feature = "ai-lyrics")]
        "get_whisper_models" => {
            let list = flopy_whisper::list_model_statuses(&state.models_dir);
            serde_json::to_value(list).map_err(|e| e.to_string())?
        }
        #[cfg(feature = "ai-lyrics")]
        "download_whisper_model" => {
            #[derive(Deserialize)]
            struct Args {
                model: String,
            }
            let Args { model } = parse_arg(&args)?;
            let kind = flopy_whisper::WhisperModelKind::from_id(&model);
            let http = state.innertube.http_client().await;
            let status = flopy_whisper::download_model(&http, &state.models_dir, kind, |_, _| {})
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(status).map_err(|e| e.to_string())?
        }
        #[cfg(feature = "ai-lyrics")]
        "delete_whisper_model" => {
            #[derive(Deserialize)]
            struct Args {
                model: String,
            }
            let Args { model } = parse_arg(&args)?;
            let kind = flopy_whisper::WhisperModelKind::from_id(&model);
            flopy_whisper::delete_model(&state.models_dir, kind).map_err(|e| e.to_string())?;
            Value::Null
        }
        #[cfg(feature = "ai-lyrics")]
        "transcribe_lyrics_ai" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
                #[serde(default)]
                model: Option<String>,
                #[serde(default)]
                language: Option<String>,
            }
            let Args {
                track,
                model,
                language,
            } = parse_arg(&args)?;
            let prefs = state.prefs.read().await.clone();
            let model_id = model
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&prefs.whisper_model);
            let lang = language
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&prefs.whisper_language);
            let kind = flopy_whisper::WhisperModelKind::from_id(model_id);
            let opts = flopy_whisper::TranscribeOptions {
                use_vad: prefs.whisper_use_vad,
                vocal_separation: prefs.whisper_vocal_separation,
                smart_model: prefs.whisper_smart_model,
            };
            let data = flopy_whisper::transcribe_track_to_lyrics_with_options(
                &state.innertube,
                &state.db,
                &track,
                &state.models_dir,
                kind,
                lang,
                opts,
                prefs.cache_lyrics,
            )
            .await
            .map_err(|e| e.to_string())?;
            serde_json::to_value(data).map_err(|e| e.to_string())?
        }
        #[cfg(feature = "ai-lyrics")]
        "align_plain_lyrics_ai" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track: Track,
                plain_text: String,
                #[serde(default)]
                source_label: Option<String>,
                #[serde(default)]
                model: Option<String>,
                #[serde(default)]
                language: Option<String>,
            }
            let Args {
                track,
                plain_text,
                source_label,
                model,
                language,
            } = parse_arg(&args)?;
            let prefs = state.prefs.read().await.clone();
            let model_id = model
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&prefs.whisper_model);
            let lang = language
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&prefs.whisper_language);
            let kind = flopy_whisper::WhisperModelKind::from_id(model_id);
            let opts = flopy_whisper::TranscribeOptions {
                use_vad: prefs.whisper_use_vad,
                vocal_separation: prefs.whisper_vocal_separation,
                smart_model: prefs.whisper_smart_model,
            };
            let data = flopy_whisper::align_plain_lyrics_for_track(
                &state.innertube,
                &state.db,
                &track,
                &plain_text,
                source_label.as_deref(),
                &state.models_dir,
                kind,
                lang,
                opts,
                prefs.cache_lyrics,
            )
            .await
            .map_err(|e| e.to_string())?;
            serde_json::to_value(data).map_err(|e| e.to_string())?
        }
        #[cfg(not(feature = "ai-lyrics"))]
        "get_whisper_models" => Value::Array(Vec::new()),
        #[cfg(not(feature = "ai-lyrics"))]
        "download_whisper_model"
        | "delete_whisper_model"
        | "transcribe_lyrics_ai"
        | "align_plain_lyrics_ai" => {
            return Err("AI lyrics recognition is disabled".to_string());
        }
        "record_playback" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
            }
            let Args { track } = parse_arg(&args)?;
            state
                .db
                .record_playback(&track)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "record_play_start" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
            }
            let Args { track } = parse_arg(&args)?;
            state
                .db
                .record_play_start(&track)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "record_listening_ms" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track: Track,
                delta_ms: u64,
                position_ms: u64,
            }
            let Args {
                track,
                delta_ms,
                position_ms,
            } = parse_arg(&args)?;
            state
                .db
                .record_listening_ms(&track, delta_ms, position_ms)
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "get_downloaded_tracks" => {
            let rows = state
                .db
                .get_downloaded_tracks()
                .map_err(|e| e.to_string())?;
            serde_json::to_value(rows).map_err(|e| e.to_string())?
        }
        "get_downloaded_track_path" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track_id: String,
            }
            let Args { track_id } = parse_arg(&args)?;
            let p = state
                .db
                .get_downloaded_track_path(&track_id)
                .map_err(|e| e.to_string())?;
            json!(p)
        }
        "download_track" => {
            #[derive(Deserialize)]
            struct Args {
                track: Track,
            }
            let Args { track } = parse_arg(&args)?;
            let downloaded = download_track_impl(&state, track).await?;
            serde_json::to_value(downloaded).map_err(|e| e.to_string())?
        }
        "delete_downloaded_track" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                track_id: String,
            }
            let Args { track_id } = parse_arg(&args)?;
            if let Some(path) = state
                .db
                .remove_downloaded_track(&track_id)
                .map_err(|e| e.to_string())?
            {
                let _ = tokio::fs::remove_file(path).await;
            }
            Value::Null
        }
        "save_web_auth_session" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                cookie_header: String,
            }
            let Args { cookie_header } = parse_arg(&args)?;
            let sess = AccountSession {
                cookie_header,
                ..AccountSession::default()
            };
            if !sess.is_authenticated() {
                return Err("Missing SAPISID / __Secure-3PAPISID cookie".to_string());
            }
            state.innertube.update_session(sess).await;
            let _ = state.innertube.verify_account_profile().await;
            let updated = state.innertube.session().await;
            state.db.save_session(&updated).map_err(|e| e.to_string())?;
            serde_json::to_value(updated).map_err(|e| e.to_string())?
        }
        "import_auth_token" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                raw_input: String,
            }
            let Args { raw_input } = parse_arg(&args)?;
            let decoded = auth::decode_session_transfer_token(&raw_input)
                .ok_or_else(|| "Invalid FLOPYM1 token or YouTube Music Cookie string".to_string())?;
            state.innertube.update_session(decoded).await;
            let _ = state.innertube.verify_account_profile().await;
            let updated = state.innertube.session().await;
            state.db.save_session(&updated).map_err(|e| e.to_string())?;
            serde_json::to_value(updated).map_err(|e| e.to_string())?
        }
        "export_auth_token" => {
            let sess = state.innertube.session().await;
            if !sess.is_authenticated() {
                return Err("Not signed in".to_string());
            }
            let tok = auth::encode_session_transfer_token(&sess)
                .ok_or_else(|| "Failed to encode transfer token".to_string())?;
            json!(tok)
        }
        "logout_account" => {
            state.innertube.clear_session().await;
            state.db.clear_session().map_err(|e| e.to_string())?;
            let updated = state.innertube.session().await;
            serde_json::to_value(updated).map_err(|e| e.to_string())?
        }
        "get_lan_sync_status" => {
            let info = state.lan_sync.local_info();
            serde_json::to_value(info).map_err(|e| e.to_string())?
        }
        "get_lan_peers" => {
            let peers = state.lan_sync.list_peers();
            serde_json::to_value(peers).map_err(|e| e.to_string())?
        }
        "probe_lan_peer" => {
            #[derive(Deserialize)]
            struct Args {
                host: String,
                port: u16,
            }
            let Args { host, port } = parse_arg(&args)?;
            let peer = state
                .lan_sync
                .probe_peer(&host, port)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(peer).map_err(|e| e.to_string())?
        }
        "update_lan_sync_state" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                device_name: Option<String>,
                queue: Vec<Track>,
                current_index: isize,
                position_ms: u64,
                is_playing: bool,
                queue_source: Option<String>,
            }
            let Args {
                device_name,
                queue,
                current_index,
                position_ms,
                is_playing,
                queue_source,
            } = parse_arg(&args)?;
            if let Some(ref name) = device_name {
                state.lan_sync.set_device_name(name);
            }
            {
                let mut snap = state
                    .sync_snapshot
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let cur_track = if current_index >= 0 {
                    queue.get(current_index as usize)
                } else {
                    None
                };
                snap.current_track_title = cur_track.map(|t| t.title.clone());
                snap.current_artist = cur_track.map(|t| {
                    let joined: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
                    if joined.is_empty() {
                        "Unknown Artist".to_string()
                    } else {
                        joined.join(", ")
                    }
                });
                snap.is_playing = is_playing;
                snap.playback = if queue.is_empty() {
                    None
                } else {
                    Some(SyncPlaybackPayload {
                        queue,
                        current_index,
                        position_ms,
                        is_playing,
                        queue_source,
                        sent_at_ms: now_epoch_ms(),
                    })
                };
            }
            let pending_handoff = state
                .pending_handoff
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            let bundle_applied = state.pending_bundle_update.swap(false, Ordering::AcqRel);
            if bundle_applied {
                if let Ok(reloaded) = state.db.get_preferences() {
                    *state.prefs.write().await = reloaded;
                }
            }
            let session_updated = state.pending_session_update.swap(false, Ordering::AcqRel);
            let new_session = if session_updated {
                Some(state.innertube.session().await)
            } else {
                None
            };
            json!({
                "pendingHandoff": pending_handoff,
                "bundleApplied": bundle_applied,
                "sessionUpdated": session_updated,
                "session": new_session,
            })
        }
        "send_playback_handoff" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                peer_id: String,
                payload: SyncPlaybackPayload,
            }
            let Args { peer_id, payload } = parse_arg(&args)?;
            state
                .lan_sync
                .send_handoff(&peer_id, payload)
                .await
                .map_err(|e| e.to_string())?;
            Value::Null
        }
        "pull_playback_handoff" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                peer_id: String,
            }
            let Args { peer_id } = parse_arg(&args)?;
            let payload = state
                .lan_sync
                .pull_handoff(&peer_id)
                .await
                .map_err(|e| e.to_string())?;
            serde_json::to_value(payload).map_err(|e| e.to_string())?
        }
        "sync_data_with_peer" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                peer_id: String,
                push: bool,
            }
            let Args { peer_id, push } = parse_arg(&args)?;
            let summary = if push {
                state
                    .lan_sync
                    .push_bundle(&peer_id)
                    .await
                    .map_err(|e| e.to_string())?
            } else {
                let s = state
                    .lan_sync
                    .pull_bundle(&peer_id)
                    .await
                    .map_err(|e| e.to_string())?;
                if let Ok(reloaded) = state.db.get_preferences() {
                    *state.prefs.write().await = reloaded;
                }
                s
            };
            serde_json::to_value(summary).map_err(|e| e.to_string())?
        }
        "get_pairing_info" => {
            #[derive(Deserialize, Default)]
            struct Args {
                #[serde(default)]
                refresh: bool,
            }
            let Args { refresh } = if args.is_null() {
                Args::default()
            } else {
                parse_arg(&args)?
            };
            let info = state.lan_sync.get_pairing_info(refresh);
            serde_json::to_value(info).map_err(|e| e.to_string())?
        }
        "claim_pairing" => {
            #[derive(Deserialize)]
            struct Args {
                hosts: Vec<String>,
                port: u16,
                code: String,
            }
            let Args { hosts, port, code } = parse_arg(&args)?;
            let res = state
                .lan_sync
                .claim_pairing(hosts, port, &code)
                .await
                .map_err(|e| e.to_string())?;
            if res.account_received {
                if let Ok(Some(sess)) = state.db.get_session() {
                    state.innertube.update_session(sess).await;
                    state.pending_session_update.store(true, Ordering::Release);
                }
            }
            serde_json::to_value(res).map_err(|e| e.to_string())?
        }
        "pair_by_code" => {
            #[derive(Deserialize)]
            struct Args {
                code: String,
            }
            let Args { code } = parse_arg(&args)?;
            let res = state
                .lan_sync
                .pair_by_code(&code)
                .await
                .map_err(|e| e.to_string())?;
            if res.account_received {
                if let Ok(Some(sess)) = state.db.get_session() {
                    state.innertube.update_session(sess).await;
                    state.pending_session_update.store(true, Ordering::Release);
                }
            }
            serde_json::to_value(res).map_err(|e| e.to_string())?
        }
        "share_account_to_peer" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct Args {
                peer_id: String,
            }
            let Args { peer_id } = parse_arg(&args)?;
            let acc_name = state
                .lan_sync
                .share_account_to_peer(&peer_id)
                .await
                .map_err(|e| e.to_string())?;
            Value::String(acc_name)
        }
        other => return Err(format!("Unknown command: {other}")),
    };
    Ok(val)
}

async fn resolve_artist_by_name_impl(
    innertube: &InnerTubeClient,
    name: &str,
    track_id: Option<&str>,
    track_title: Option<&str>,
) -> Result<Option<String>, String> {
    let clean = name.trim().trim_end_matches(" - Topic").trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case("Unknown Artist") {
        return Ok(None);
    }
    let clean_low = clean.to_lowercase();

    let pick_matching_artist_id = |artists: &[flopy_core::models::ArtistRef]| -> Option<String> {
        artists
            .iter()
            .find(|a| {
                a.id.is_some()
                    && (a.name.trim().to_lowercase() == clean_low
                        || a.name.trim().to_lowercase().contains(&clean_low)
                        || clean_low.contains(&a.name.trim().to_lowercase()))
            })
            .and_then(|a| a.id.clone())
            .or_else(|| {
                if artists.len() == 1 {
                    artists[0].id.clone()
                } else {
                    None
                }
            })
    };

    if let Some(tid) = track_id.map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(next) = innertube.get_next_queue(tid, None, None).await {
            if let Some(matched) = next
                .tracks
                .iter()
                .find(|t| t.id == tid)
                .or_else(|| next.tracks.first())
                .and_then(|t| pick_matching_artist_id(&t.artists))
            {
                return Ok(Some(matched));
            }
        }
    }

    if let Some(title) = track_title.map(str::trim).filter(|s| !s.is_empty()) {
        let query = format!("{clean} {title}");
        for filter in [SearchFilter::Songs, SearchFilter::All] {
            if let Ok(page) = innertube.search(&query, filter, None).await {
                let tid_opt = track_id.map(str::trim).filter(|s| !s.is_empty());
                if let Some(found_id) = page.items.iter().find_map(|item| {
                    if let MediaItem::Song { track } = item {
                        if tid_opt.is_some_and(|tid| track.id == tid)
                            || track.title.to_lowercase().contains(&title.to_lowercase())
                        {
                            return pick_matching_artist_id(&track.artists);
                        }
                    }
                    None
                }) {
                    return Ok(Some(found_id));
                }
            }
        }
    }

    let page = innertube
        .search(clean, SearchFilter::Artists, None)
        .await
        .map_err(|e| e.to_string())?;
    let mut exact = None;
    let mut fallback = None;
    for item in page.items.into_iter().chain(
        page.sections
            .into_iter()
            .flat_map(|s| s.items.into_iter()),
    ) {
        if let MediaItem::Artist {
            browse_id, title, ..
        } = item
        {
            if fallback.is_none() {
                fallback = Some(browse_id.clone());
            }
            if title.trim().to_lowercase() == clean_low {
                exact = Some(browse_id);
                break;
            }
        }
    }
    Ok(exact.or(fallback))
}

async fn download_track_impl(
    state: &AndroidAppState,
    track: Track,
) -> Result<DownloadedTrack, String> {
    let prefs = state.prefs.read().await.clone();
    let base_dir = prefs
        .download_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| state.download_dir.clone());
    tokio::fs::create_dir_all(&base_dir)
        .await
        .map_err(|e| e.to_string())?;

    let resolved = state
        .innertube
        .resolve_audio_stream(&track.id, prefs.audio_quality, false)
        .await
        .map_err(|e| e.to_string())?;

    let ext = if resolved.mime_type.contains("mp4") || resolved.mime_type.contains("m4a") {
        "m4a"
    } else if resolved.mime_type.contains("ogg") {
        "ogg"
    } else {
        "webm"
    };

    let artist = track
        .artists
        .iter()
        .map(|a| a.name.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("Unknown Artist");
    let stem = sanitize_filename(&format!("{artist} - {}", track.title));
    let final_path = base_dir.join(format!("{stem}_{}.{ext}", sanitize_filename(&track.id)));
    let tmp_path = base_dir.join(format!(".{}_{}.part", sanitize_filename(&track.id), ext));

    let http = state.innertube.http_client().await;
    let mut req = http
        .get(&resolved.url)
        .header("User-Agent", &resolved.user_agent);
    if let Some(ref o) = resolved.origin {
        req = req.header("Origin", o);
    }
    if let Some(ref r) = resolved.referer {
        req = req.header("Referer", r);
    }
    let mut resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status()));
    }

    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::File::create(&tmp_path)
        .await
        .map_err(|e| e.to_string())?;
    while let Some(chunk) = resp.chunk().await.map_err(|e| e.to_string())? {
        file.write_all(&chunk).await.map_err(|e| e.to_string())?;
    }
    file.flush().await.map_err(|e| e.to_string())?;
    drop(file);
    tokio::fs::rename(&tmp_path, &final_path)
        .await
        .map_err(|e| e.to_string())?;

    let total_bytes = tokio::fs::metadata(&final_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let downloaded = DownloadedTrack {
        track,
        file_path: final_path.to_string_lossy().into_owned(),
        file_size_bytes: total_bytes,
        mime_type: resolved.mime_type,
        downloaded_at: now_epoch_ms(),
    };
    state
        .db
        .save_downloaded_track(&downloaded)
        .map_err(|e| e.to_string())?;
    Ok(downloaded)
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "track".to_string()
    } else {
        trimmed.chars().take(100).collect()
    }
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            total += dir_size_bytes(&p);
        } else if let Ok(meta) = entry.metadata() {
            total += meta.len();
        }
    }
    total
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
