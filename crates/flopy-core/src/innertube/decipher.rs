use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, mpsc};

use regex::Regex;
use rquickjs::{Context, Runtime};
use serde_json::{Value, json};
use tokio::sync::{Mutex, RwLock, oneshot};
use url::Url;

use crate::error::{FlopyError, FlopyResult};

// Embedded yt-dlp/ejs (SPDX-License-Identifier: Unlicense) + meriyah/astring AST solver.
const EJS_LIB_JS: &str = include_str!("../../assets/ejs/yt.solver.lib.min.js");
const EJS_CORE_JS: &str = include_str!("../../assets/ejs/yt.solver.core.min.js");
const EJS_PRELUDE_JS: &str = r#"
if (typeof globalThis.structuredClone !== 'function') {
  globalThis.structuredClone = function sc(v) {
    if (v === null || typeof v !== 'object') return v;
    if (Array.isArray(v)) return v.map(sc);
    if (v instanceof RegExp) return new RegExp(v.source, v.flags);
    if (v instanceof Date) return new Date(v.getTime());
    const out = {};
    for (const k of Object.keys(v)) out[k] = sc(v[k]);
    return out;
  };
}
globalThis.require = function(name) {
  const root = (typeof lib !== 'undefined' && lib) ? (lib.lib || lib) : null;
  if (!root) throw new Error('EJS lib not initialized');
  if (name === 'meriyah') return root.meriyah;
  if (name === 'astring') return root.astring;
  throw new Error('Unsupported module: ' + name);
};
"#;

const QUICKJS_STACK_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ExtractedPlayerFunctions {
    pub sig_function_name: Option<String>,
    pub sig_script_snippet: Option<String>,
    pub n_function_name: Option<String>,
    pub n_array_index: Option<usize>,
    pub n_script_snippet: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct SolvedChallenges {
    pub sigs: HashMap<String, String>,
    pub n_params: HashMap<String, String>,
}

struct EjsSolveRequest {
    player_url: String,
    player_js: Option<String>,
    preprocessed_player: Option<String>,
    sig_challenges: Vec<String>,
    n_challenges: Vec<String>,
}

struct EjsSolveOutput {
    solved: SolvedChallenges,
    preprocessed_player: Option<String>,
}

enum WorkerJob {
    EvalSnippet {
        script: String,
        reply: oneshot::Sender<FlopyResult<String>>,
    },
    SolveEjs {
        req: EjsSolveRequest,
        reply: oneshot::Sender<FlopyResult<EjsSolveOutput>>,
    },
}

/// Dedicated QuickJS-NG worker keeping one persistent EJS AST solver context with a 16 MiB stack.
#[derive(Clone)]
struct QuickJsWorker {
    tx: mpsc::Sender<WorkerJob>,
}

impl QuickJsWorker {
    fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<WorkerJob>();
        std::thread::Builder::new()
            .name("flopy-quickjs".to_string())
            .stack_size(QUICKJS_STACK_BYTES)
            .spawn(move || {
                let runtime = match Runtime::new() {
                    Ok(rt) => {
                        rt.set_max_stack_size(QUICKJS_STACK_BYTES);
                        rt
                    }
                    Err(e) => {
                        while let Ok(job) = rx.recv() {
                            match job {
                                WorkerJob::EvalSnippet { reply, .. } => {
                                    let _ = reply.send(Err(FlopyError::Decipher(e.to_string())));
                                }
                                WorkerJob::SolveEjs { reply, .. } => {
                                    let _ = reply.send(Err(FlopyError::Decipher(e.to_string())));
                                }
                            }
                        }
                        return;
                    }
                };

                let mut ejs_ctx: Option<Context> = None;

                while let Ok(job) = rx.recv() {
                    match job {
                        WorkerJob::EvalSnippet { script, reply } => {
                            let res = eval_in_fresh_context(&runtime, &script);
                            let _ = reply.send(res);
                        }
                        WorkerJob::SolveEjs { req, reply } => {
                            let res = solve_with_persistent_ejs(&runtime, &mut ejs_ctx, req);
                            let _ = reply.send(res);
                        }
                    }
                }
            })
            .ok();
        Self { tx }
    }

    async fn eval(&self, script: String) -> FlopyResult<String> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(WorkerJob::EvalSnippet {
                script,
                reply: reply_tx,
            })
            .map_err(|_| FlopyError::Decipher("QuickJS worker stopped".to_string()))?;
        reply_rx
            .await
            .map_err(|_| FlopyError::Decipher("QuickJS worker dropped response".to_string()))?
    }

    async fn solve_ejs(&self, req: EjsSolveRequest) -> FlopyResult<EjsSolveOutput> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(WorkerJob::SolveEjs {
                req,
                reply: reply_tx,
            })
            .map_err(|_| FlopyError::Decipher("QuickJS worker stopped".to_string()))?;
        reply_rx
            .await
            .map_err(|_| FlopyError::Decipher("QuickJS worker dropped response".to_string()))?
    }
}

fn format_quickjs_err(ctx: &rquickjs::Ctx<'_>, err: rquickjs::Error) -> FlopyError {
    if matches!(err, rquickjs::Error::Exception) {
        let exc = ctx.catch();
        if let Some(ex) = exc.as_exception() {
            let msg = ex.message().unwrap_or_default();
            if !msg.is_empty() {
                return FlopyError::Decipher(format!("JS exception: {msg}"));
            }
        }
    }
    FlopyError::Decipher(err.to_string())
}

fn eval_in_fresh_context(runtime: &Runtime, script: &str) -> FlopyResult<String> {
    let ctx = Context::full(runtime).map_err(|e| FlopyError::Decipher(e.to_string()))?;
    ctx.with(|ctx| {
        ctx.eval::<String, _>(script)
            .map_err(|e| format_quickjs_err(&ctx, e))
    })
}

fn init_ejs_context(runtime: &Runtime) -> FlopyResult<Context> {
    let ctx = Context::full(runtime).map_err(|e| FlopyError::Decipher(e.to_string()))?;
    ctx.with(|ctx| -> FlopyResult<()> {
        ctx.eval::<(), _>(EJS_LIB_JS)
            .map_err(|e| format_quickjs_err(&ctx, e))?;
        ctx.eval::<(), _>(EJS_PRELUDE_JS)
            .map_err(|e| format_quickjs_err(&ctx, e))?;
        ctx.eval::<(), _>(EJS_CORE_JS)
            .map_err(|e| format_quickjs_err(&ctx, e))?;
        Ok(())
    })?;
    Ok(ctx)
}

fn solve_with_persistent_ejs(
    runtime: &Runtime,
    ejs_ctx: &mut Option<Context>,
    req: EjsSolveRequest,
) -> FlopyResult<EjsSolveOutput> {
    if ejs_ctx.is_none() {
        *ejs_ctx = Some(init_ejs_context(runtime)?);
    }
    let ctx = ejs_ctx
        .as_ref()
        .ok_or_else(|| FlopyError::Decipher("EJS context unavailable".to_string()))?;

    let mut requests = Vec::new();
    if !req.sig_challenges.is_empty() {
        requests.push(json!({ "type": "sig", "challenges": req.sig_challenges }));
    }
    if !req.n_challenges.is_empty() {
        requests.push(json!({ "type": "n", "challenges": req.n_challenges }));
    }

    let input_json = if let Some(preprocessed) = req.preprocessed_player {
        json!({
            "type": "preprocessed",
            "preprocessed_player": preprocessed,
            "requests": requests,
        })
    } else if let Some(player_js) = req.player_js {
        json!({
            "type": "player",
            "player": player_js,
            "output_preprocessed": true,
            "requests": requests,
        })
    } else {
        return Err(FlopyError::Decipher(format!(
            "No player.js or preprocessed snapshot for {}",
            req.player_url
        )));
    };

    let serialized_input = serde_json::to_string(&input_json)?;
    let script = format!(
        "globalThis.__flopyInput = {serialized_input}; \
         JSON.stringify(jsc.default(globalThis.__flopyInput));"
    );

    let raw_out = ctx.with(|ctx| {
        ctx.eval::<String, _>(script)
            .map_err(|e| format_quickjs_err(&ctx, e))
    })?;

    let parsed: Value = serde_json::from_str(&raw_out)?;
    if parsed.get("type").and_then(Value::as_str) == Some("error") {
        let msg = parsed
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("Unknown EJS error");
        return Err(FlopyError::Decipher(msg.to_string()));
    }

    let mut solved = SolvedChallenges::default();
    let mut expect_sig_first = !req.sig_challenges.is_empty();
    let mut idx = 0usize;

    if let Some(responses) = parsed.get("responses").and_then(Value::as_array) {
        for resp in responses {
            let target_is_sig = if expect_sig_first && idx == 0 {
                expect_sig_first = false;
                true
            } else {
                false
            };
            idx += 1;

            if resp.get("type").and_then(Value::as_str) != Some("result") {
                if let Some(err) = resp.get("error").and_then(Value::as_str) {
                    tracing::warn!("EJS challenge solver partial error: {err}");
                }
                continue;
            }
            if let Some(map) = resp.get("data").and_then(Value::as_object) {
                for (k, v) in map {
                    if let Some(val) = v.as_str() {
                        if target_is_sig {
                            solved.sigs.insert(k.clone(), val.to_string());
                        } else {
                            solved.n_params.insert(k.clone(), val.to_string());
                        }
                    }
                }
            }
        }
    }

    let preprocessed_player = parsed
        .get("preprocessed_player")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    Ok(EjsSolveOutput {
        solved,
        preprocessed_player,
    })
}

#[derive(Clone)]
pub struct PlayerJsDecipher {
    script_cache: Arc<RwLock<HashMap<String, String>>>,
    preprocessed_cache: Arc<RwLock<HashMap<String, String>>>,
    sts_cache: Arc<RwLock<HashMap<String, u64>>>,
    fetch_mutex: Arc<Mutex<()>>,
    solve_mutex: Arc<Mutex<()>>,
    disk_cache_dir: Arc<std::sync::RwLock<Option<PathBuf>>>,
    worker: QuickJsWorker,
}

impl Default for PlayerJsDecipher {
    fn default() -> Self {
        Self::new()
    }
}

impl PlayerJsDecipher {
    pub fn new() -> Self {
        let disk_cache_dir = dirs::cache_dir()
            .or_else(dirs::data_local_dir)
            .map(|p| p.join("FlopyTubeM").join("ejs_cache"));
        Self {
            script_cache: Arc::new(RwLock::new(HashMap::new())),
            preprocessed_cache: Arc::new(RwLock::new(HashMap::new())),
            sts_cache: Arc::new(RwLock::new(HashMap::new())),
            fetch_mutex: Arc::new(Mutex::new(())),
            solve_mutex: Arc::new(Mutex::new(())),
            disk_cache_dir: Arc::new(std::sync::RwLock::new(disk_cache_dir)),
            worker: QuickJsWorker::spawn(),
        }
    }

    pub fn set_disk_cache_dir(&self, dir: PathBuf) {
        if let Ok(mut guard) = self.disk_cache_dir.write() {
            *guard = Some(dir);
        }
    }

    pub async fn extract_sts(&self, http: &reqwest::Client, player_js_url: &str) -> Option<u64> {
        if let Some(sts) = self.sts_cache.read().await.get(player_js_url).copied() {
            return Some(sts);
        }
        let js = self.load_player_js(http, player_js_url).await.ok()?;
        let sts = parse_signature_timestamp(&js)?;
        self.sts_cache
            .write()
            .await
            .insert(player_js_url.to_string(), sts);
        Some(sts)
    }

    pub async fn solve_challenges(
        &self,
        http: &reqwest::Client,
        player_js_url: &str,
        sig_challenges: Vec<String>,
        n_challenges: Vec<String>,
    ) -> FlopyResult<SolvedChallenges> {
        if sig_challenges.is_empty() && n_challenges.is_empty() {
            return Ok(SolvedChallenges::default());
        }

        let sig_challenges = dedup_vec(sig_challenges);
        let n_challenges = dedup_vec(n_challenges);

        let _solve_guard = self.solve_mutex.lock().await;
        let cached_pp = self.load_preprocessed_player(player_js_url).await;

        let req = if let Some(pp) = cached_pp {
            EjsSolveRequest {
                player_url: player_js_url.to_string(),
                player_js: None,
                preprocessed_player: Some(pp),
                sig_challenges: sig_challenges.clone(),
                n_challenges: n_challenges.clone(),
            }
        } else {
            let js = self.load_player_js(http, player_js_url).await?;
            EjsSolveRequest {
                player_url: player_js_url.to_string(),
                player_js: Some(js),
                preprocessed_player: None,
                sig_challenges: sig_challenges.clone(),
                n_challenges: n_challenges.clone(),
            }
        };

        let out = match self.worker.solve_ejs(req).await {
            Ok(out) => out,
            Err(_) => {
                // Invalidate stale cached preprocessed snapshot and retry cleanly from fresh player.js.
                self.preprocessed_cache.write().await.remove(player_js_url);
                let js = self.load_player_js(http, player_js_url).await?;
                self.worker
                    .solve_ejs(EjsSolveRequest {
                        player_url: player_js_url.to_string(),
                        player_js: Some(js),
                        preprocessed_player: None,
                        sig_challenges,
                        n_challenges,
                    })
                    .await?
            }
        };

        if let Some(pp) = out.preprocessed_player {
            self.save_preprocessed_player(player_js_url, pp).await;
        }
        Ok(out.solved)
    }

    pub async fn decipher_cipher_url(
        &self,
        http: &reqwest::Client,
        player_js_url: &str,
        signature_cipher: &str,
    ) -> FlopyResult<Option<String>> {
        let params: HashMap<String, String> = url::form_urlencoded::parse(signature_cipher.as_bytes())
            .into_owned()
            .collect();
        let Some(base_url) = params.get("url").cloned() else {
            return Ok(None);
        };
        let encrypted_sig = params.get("s").cloned().filter(|s| !s.is_empty());
        let sig_param = params
            .get("sp")
            .cloned()
            .unwrap_or_else(|| "signature".to_string());
        let n_val = extract_query_param(&base_url, "n");

        let solved = self
            .solve_challenges(
                http,
                player_js_url,
                encrypted_sig.iter().cloned().collect(),
                n_val.iter().cloned().collect(),
            )
            .await?;

        let mut resolved = base_url;
        if let Some(enc) = encrypted_sig {
            let Some(deciphered) = solved.sigs.get(&enc) else {
                return Ok(None);
            };
            resolved = upsert_query_param(&resolved, &sig_param, deciphered)?;
        }
        if let Some(n) = n_val {
            if let Some(transformed) = solved.n_params.get(&n) {
                resolved = upsert_query_param(&resolved, "n", transformed)?;
            }
        }
        Ok(Some(resolved))
    }

    pub async fn dethrottle_url(
        &self,
        http: &reqwest::Client,
        player_js_url: Option<&str>,
        raw_url: &str,
    ) -> String {
        let Some(js_url) = player_js_url.filter(|s| !s.is_empty()) else {
            return raw_url.to_string();
        };
        let Some(n_val) = extract_query_param(raw_url, "n") else {
            return raw_url.to_string();
        };
        let Ok(solved) = self
            .solve_challenges(http, js_url, Vec::new(), vec![n_val.clone()])
            .await
        else {
            return raw_url.to_string();
        };
        match solved.n_params.get(&n_val) {
            Some(transformed) => {
                upsert_query_param(raw_url, "n", transformed).unwrap_or_else(|_| raw_url.to_string())
            }
            None => raw_url.to_string(),
        }
    }

    pub async fn decipher_signature_from_script(
        &self,
        snippet: &str,
        fn_name: &str,
        encrypted_sig: &str,
    ) -> FlopyResult<String> {
        let escaped = escape_js_string(encrypted_sig);
        let payload = format!("{snippet}\n{fn_name}(\"{escaped}\");");
        self.worker.eval(payload).await
    }

    pub async fn transform_n_from_script(
        &self,
        snippet: &str,
        fn_name: &str,
        n_value: &str,
        array_index: Option<usize>,
    ) -> FlopyResult<String> {
        let escaped = escape_js_string(n_value);
        let call = match array_index {
            Some(idx) => format!("{fn_name}[{idx}](\"{escaped}\")"),
            None => format!("{fn_name}(\"{escaped}\")"),
        };
        let payload = format!("{snippet}\n{call};");
        self.worker.eval(payload).await
    }

    async fn load_preprocessed_player(&self, player_js_url: &str) -> Option<String> {
        if let Some(hit) = self
            .preprocessed_cache
            .read()
            .await
            .get(player_js_url)
            .cloned()
        {
            return Some(hit);
        }
        let path = self.preprocessed_cache_path(player_js_url)?;
        let content = tokio::task::spawn_blocking(move || std::fs::read_to_string(path).ok())
            .await
            .ok()??;
        if content.is_empty() {
            return None;
        }
        self.preprocessed_cache
            .write()
            .await
            .insert(player_js_url.to_string(), content.clone());
        Some(content)
    }

    async fn save_preprocessed_player(&self, player_js_url: &str, pp: String) {
        self.preprocessed_cache
            .write()
            .await
            .insert(player_js_url.to_string(), pp.clone());
        if let Some(path) = self.preprocessed_cache_path(player_js_url) {
            let _ = tokio::task::spawn_blocking(move || {
                if let Some(parent) = path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(path, pp);
            })
            .await;
        }
    }

    fn preprocessed_cache_path(&self, player_js_url: &str) -> Option<PathBuf> {
        let guard = self.disk_cache_dir.read().ok()?;
        let dir = guard.as_ref()?;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        player_js_url.hash(&mut hasher);
        "ejs-0.9.0".hash(&mut hasher);
        Some(dir.join(format!("{:016x}.ejs.js", hasher.finish())))
    }

    async fn load_player_js(&self, http: &reqwest::Client, url: &str) -> FlopyResult<String> {
        if let Some(cached) = self.script_cache.read().await.get(url).cloned() {
            return Ok(cached);
        }
        let _guard = self.fetch_mutex.lock().await;
        if let Some(cached) = self.script_cache.read().await.get(url).cloned() {
            return Ok(cached);
        }
        let full_url = if url.starts_with("http") {
            url.to_string()
        } else if url.starts_with("//") {
            format!("https:{url}")
        } else {
            format!("https://www.youtube.com{url}")
        };
        let body = http.get(&full_url).send().await?.text().await?;
        if !body.is_empty() {
            if let Some(sts) = parse_signature_timestamp(&body) {
                self.sts_cache.write().await.insert(url.to_string(), sts);
            }
            self.script_cache
                .write()
                .await
                .insert(url.to_string(), body.clone());
        }
        Ok(body)
    }
}

pub fn parse_signature_timestamp(player_js: &str) -> Option<u64> {
    let re = Regex::new(r"signatureTimestamp\s*:\s*(\d+)").ok()?;
    re.captures(player_js)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u64>().ok())
}

pub fn apply_solved_to_cipher_or_url(
    direct_url: Option<&str>,
    signature_cipher: Option<&str>,
    solved: &SolvedChallenges,
) -> FlopyResult<Option<String>> {
    let mut url = if let Some(raw) = direct_url {
        raw.to_string()
    } else if let Some(cipher) = signature_cipher {
        let params: HashMap<String, String> =
            url::form_urlencoded::parse(cipher.as_bytes())
                .into_owned()
                .collect();
        let Some(base_url) = params.get("url").cloned() else {
            return Ok(None);
        };
        let sp = params
            .get("sp")
            .cloned()
            .unwrap_or_else(|| "signature".to_string());
        if let Some(enc) = params.get("s").filter(|s| !s.is_empty()) {
            let Some(dec) = solved.sigs.get(enc) else {
                return Ok(None);
            };
            upsert_query_param(&base_url, &sp, dec)?
        } else {
            base_url
        }
    } else {
        return Ok(None);
    };

    if let Some(n) = extract_query_param(&url, "n") {
        if let Some(transformed) = solved.n_params.get(&n) {
            url = upsert_query_param(&url, "n", transformed)?;
        }
    }
    Ok(Some(url))
}

fn dedup_vec(items: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if !item.is_empty() && seen.insert(item.clone()) {
            out.push(item);
        }
    }
    out
}

pub fn extract_functions(js: &str) -> ExtractedPlayerFunctions {
    let (sig_function_name, sig_script_snippet) = extract_signature_cipher(js);
    let (n_function_name, n_array_index, n_script_snippet) = extract_n_transform(js);
    ExtractedPlayerFunctions {
        sig_function_name,
        sig_script_snippet,
        n_function_name,
        n_array_index,
        n_script_snippet,
    }
}

fn extract_signature_cipher(js: &str) -> (Option<String>, Option<String>) {
    let patterns = [
        r"\b[cs]\s*&&\s*[a-zA-Z0-9_$]+\.set\([^,]+,\s*encodeURIComponent\(([a-zA-Z0-9_$]+)\(",
        r"\b[a-zA-Z0-9_$]+\s*&&\s*\([a-zA-Z0-9_$]+\s*=\s*([a-zA-Z0-9_$]+)\(decodeURIComponent\([a-zA-Z0-9_$]+\)\)\)",
    ];

    let func_name = patterns.iter().find_map(|pat| {
        Regex::new(pat)
            .ok()?
            .captures(js)?
            .get(1)
            .map(|m| m.as_str().to_string())
    });

    let Some(func_name) = func_name else {
        return (None, None);
    };
    let Some(func_decl) = find_function_declaration(js, &func_name) else {
        return (None, None);
    };

    let helper_re = Regex::new(r"([a-zA-Z0-9_$]+)\.[a-zA-Z0-9_$]+\(").ok();
    let mut seen = Vec::new();
    if let Some(re) = helper_re {
        for cap in re.captures_iter(&func_decl) {
            if let Some(name) = cap.get(1).map(|m| m.as_str()) {
                if name != "a" && name != "Math" && name != "String" && !seen.contains(&name) {
                    seen.push(name);
                }
            }
        }
    }

    let helpers: Vec<String> = seen
        .into_iter()
        .filter_map(|name| find_var_object_declaration(js, name))
        .collect();

    let snippet = if helpers.is_empty() {
        func_decl
    } else {
        format!("{}\n{func_decl}", helpers.join("\n"))
    };
    (Some(func_name), Some(snippet))
}

fn extract_n_transform(js: &str) -> (Option<String>, Option<usize>, Option<String>) {
    let array_patterns = [
        (
            r#"\.get\("n"\)\s*&&\s*\(b\s*=\s*([a-zA-Z0-9_$]+)\[(\d+)]\(b\)"#,
            1usize,
            2usize,
        ),
        (
            r#"([a-zA-Z0-9_$]+)\s*=\s*([a-zA-Z0-9_$]+)\[(\d+)]\(\1\)[^;]{0,60}\.set\("n","#,
            2usize,
            3usize,
        ),
    ];

    for (pat, arr_grp, idx_grp) in array_patterns {
        if let Ok(re) = Regex::new(pat) {
            if let Some(cap) = re.captures(js) {
                if let (Some(arr_m), Some(idx_m)) = (cap.get(arr_grp), cap.get(idx_grp)) {
                    let arr_name = arr_m.as_str();
                    if let Ok(index) = idx_m.as_str().parse::<usize>() {
                        if let Some(array_decl) = find_var_array_declaration(js, arr_name) {
                            let inner = array_decl
                                .split_once('=')
                                .map(|(_, rhs)| rhs)
                                .unwrap_or("")
                                .trim()
                                .trim_matches(|c| matches!(c, '[' | ']' | ';' | ' '));
                            let names: Vec<&str> = inner
                                .split(',')
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .collect();
                            if let Some(target_fn) = names.get(index) {
                                if let Some(fn_body) = find_function_declaration(js, target_fn) {
                                    return (
                                        Some(arr_name.to_string()),
                                        Some(index),
                                        Some(format!("{fn_body}\n{array_decl}")),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    if let Ok(re) =
        Regex::new(r#"\.get\("n"\)\s*&&\s*\([a-zA-Z0-9_$]+\s*=\s*([a-zA-Z0-9_$]+)\([a-zA-Z0-9_$]+\)"#)
    {
        if let Some(cap) = re.captures(js) {
            if let Some(fn_name) = cap.get(1).map(|m| m.as_str()) {
                if let Some(fn_body) = find_function_declaration(js, fn_name) {
                    return (Some(fn_name.to_string()), None, Some(fn_body));
                }
            }
        }
    }

    (None, None, None)
}

fn find_function_declaration(js: &str, name: &str) -> Option<String> {
    let escaped = regex::escape(name);
    let patterns = [
        format!(r"\bfunction\s+{escaped}\s*\([^)]*\)\s*\{{"),
        format!(r"(?:var|let|const)\s+{escaped}\s*=\s*function\s*\([^)]*\)\s*\{{"),
        format!(r"[,;\n]\s*{escaped}\s*=\s*function\s*\([^)]*\)\s*\{{"),
    ];

    for pat in patterns {
        let re = Regex::new(&pat).ok()?;
        let Some(mat) = re.find(js) else { continue };
        let rel_open = js[mat.start()..].find('{')?;
        let open_idx = mat.start() + rel_open;
        let end_idx = scan_balanced_end(js, open_idx, b'{', b'}')?;
        let raw = js[mat.start()..=end_idx].trim_start_matches([',', ';', '\n', ' ']);
        if raw.starts_with(&format!("{name}=")) || raw.starts_with(&format!("{name} =")) {
            return Some(format!("var {raw};"));
        }
        return Some(raw.to_string());
    }
    None
}

fn find_var_object_declaration(js: &str, name: &str) -> Option<String> {
    let escaped = regex::escape(name);
    let re = Regex::new(&format!(r"\bvar\s+{escaped}\s*=\s*\{{")).ok()?;
    let mat = re.find(js)?;
    let rel_open = js[mat.start()..].find('{')?;
    let open_idx = mat.start() + rel_open;
    let end_idx = scan_balanced_end(js, open_idx, b'{', b'}')?;
    Some(format!("{};", &js[mat.start()..=end_idx]))
}

fn find_var_array_declaration(js: &str, name: &str) -> Option<String> {
    let escaped = regex::escape(name);
    let re = Regex::new(&format!(r"\bvar\s+{escaped}\s*=\s*\[")).ok()?;
    let mat = re.find(js)?;
    let rel_open = js[mat.start()..].find('[')?;
    let open_idx = mat.start() + rel_open;
    let end_idx = scan_balanced_end(js, open_idx, b'[', b']')?;
    Some(format!("{};", &js[mat.start()..=end_idx]))
}

fn scan_balanced_end(source: &str, open_index: usize, open_ch: u8, close_ch: u8) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut depth = 0usize;
    let mut i = open_index;
    let mut quote: Option<u8> = None;
    let mut escaped = false;

    while i < bytes.len() {
        let ch = bytes[i];
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == b'\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
        } else if matches!(ch, b'\'' | b'"' | b'`') {
            quote = Some(ch);
        } else if ch == open_ch {
            depth += 1;
        } else if ch == close_ch {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn escape_js_string(val: &str) -> String {
    val.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub fn extract_query_param(raw_url: &str, key: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    parsed
        .query_pairs()
        .find_map(|(k, v)| (k == key).then(|| v.into_owned()))
}

pub fn upsert_query_param(raw_url: &str, key: &str, value: &str) -> FlopyResult<String> {
    let mut parsed = Url::parse(raw_url)?;
    let mut pairs: Vec<(String, String)> = parsed
        .query_pairs()
        .filter(|(k, _)| k != key)
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    pairs.push((key.to_string(), value.to_string()));
    {
        let mut ser = parsed.query_pairs_mut();
        ser.clear();
        for (k, v) in pairs {
            ser.append_pair(&k, &v);
        }
    }
    Ok(parsed.into())
}
