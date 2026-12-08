use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use reqwest::{Client, Proxy};
use serde_json::{Map, Value, json};
use tokio::sync::{Mutex, RwLock};

use crate::error::{FlopyError, FlopyResult};
use crate::innertube::auth;
use crate::innertube::context::{ClientProfile, RuntimeClientConfig};
use crate::innertube::decipher::{
    PlayerJsDecipher, apply_solved_to_cipher_or_url, extract_query_param, upsert_query_param,
};
use crate::innertube::parsers::{
    self, AccountProfileInfo, NextQueueResult, ParsedAdaptiveAudio,
};
use crate::innertube::pot::PoTokenProvider;
use crate::models::{
    AccountSession, ArtistDetail, AudioQuality, HomePage, LikeStatus, LyricsData, PlaylistDetail,
    ProxyConfig, ProxyMode, ResolvedStream, ResolvedVideoStream, SearchFilter, SearchPage, Track,
};

#[derive(Clone)]
pub struct InnerTubeClient {
    http: Arc<RwLock<Client>>,
    proxy: Arc<RwLock<ProxyConfig>>,
    session: Arc<RwLock<AccountSession>>,
    runtime_config: Arc<RwLock<RuntimeClientConfig>>,
    content_locale: Arc<RwLock<(String, String)>>,
    config_mutex: Arc<Mutex<()>>,
    stream_cache: Arc<RwLock<HashMap<String, ResolvedStream>>>,
    video_cache: Arc<RwLock<HashMap<String, (Option<ResolvedVideoStream>, i64)>>>,
    pot_cache: Arc<RwLock<HashMap<String, (String, i64)>>>,
    po_token_provider: Arc<RwLock<Option<Arc<dyn PoTokenProvider>>>>,
    decipher: PlayerJsDecipher,
}

impl Default for InnerTubeClient {
    fn default() -> Self {
        Self::new(ProxyConfig::default(), "ru".to_string(), "RU".to_string())
            .unwrap_or_else(|_| Self {
                http: Arc::new(RwLock::new(Client::new())),
                proxy: Arc::new(RwLock::new(ProxyConfig::default())),
                session: Arc::new(RwLock::new(AccountSession::default())),
                runtime_config: Arc::new(RwLock::new(RuntimeClientConfig::default())),
                content_locale: Arc::new(RwLock::new(("ru".to_string(), "RU".to_string()))),
                config_mutex: Arc::new(Mutex::new(())),
                stream_cache: Arc::new(RwLock::new(HashMap::new())),
                video_cache: Arc::new(RwLock::new(HashMap::new())),
                pot_cache: Arc::new(RwLock::new(HashMap::new())),
                po_token_provider: Arc::new(RwLock::new(None)),
                decipher: PlayerJsDecipher::new(),
            })
    }
}

impl InnerTubeClient {
    pub fn new(
        proxy: ProxyConfig,
        content_hl: String,
        content_gl: String,
    ) -> FlopyResult<Self> {
        let client = build_http_client(&proxy)?;
        Ok(Self {
            http: Arc::new(RwLock::new(client)),
            proxy: Arc::new(RwLock::new(proxy)),
            session: Arc::new(RwLock::new(AccountSession::default())),
            runtime_config: Arc::new(RwLock::new(RuntimeClientConfig::default())),
            content_locale: Arc::new(RwLock::new((content_hl, content_gl))),
            config_mutex: Arc::new(Mutex::new(())),
            stream_cache: Arc::new(RwLock::new(HashMap::new())),
            video_cache: Arc::new(RwLock::new(HashMap::new())),
            pot_cache: Arc::new(RwLock::new(HashMap::new())),
            po_token_provider: Arc::new(RwLock::new(None)),
            decipher: PlayerJsDecipher::new(),
        })
    }

    pub async fn set_po_token_provider(&self, provider: Option<Arc<dyn PoTokenProvider>>) {
        *self.po_token_provider.write().await = provider;
        self.stream_cache.write().await.clear();
        self.pot_cache.write().await.clear();
    }

    pub fn set_ejs_cache_dir(&self, dir: std::path::PathBuf) {
        self.decipher.set_disk_cache_dir(dir);
    }

    pub async fn http_client(&self) -> Client {
        self.http.read().await.clone()
    }

    pub async fn set_proxy(&self, proxy: ProxyConfig) -> FlopyResult<()> {
        let next = build_http_client(&proxy)?;
        *self.http.write().await = next;
        *self.proxy.write().await = proxy;
        self.stream_cache.write().await.clear();
        Ok(())
    }

    pub async fn set_content_locale(&self, hl: String, gl: String) {
        *self.content_locale.write().await = (hl, gl);
    }

    pub async fn session(&self) -> AccountSession {
        self.session.read().await.clone()
    }

    pub async fn restore_session_fast(&self, saved: AccountSession) {
        if let Some(ref vd) = saved.visitor_data {
            self.runtime_config.write().await.visitor_data = Some(vd.clone());
        }
        if let Some(ref dsid) = saved.data_sync_id {
            self.runtime_config.write().await.data_sync_id = Some(dsid.clone());
        }
        *self.session.write().await = saved;
    }

    pub async fn update_session(&self, new_session: AccountSession) {
        *self.session.write().await = new_session;
        self.stream_cache.write().await.clear();
        let _ = self.refresh_runtime_config(true).await;
    }

    pub async fn clear_session(&self) {
        let vd = self.runtime_config.read().await.visitor_data.clone();
        *self.session.write().await = AccountSession {
            visitor_data: vd,
            ..AccountSession::default()
        };
        self.stream_cache.write().await.clear();
    }

    pub async fn test_connectivity(&self) -> FlopyResult<String> {
        let http = self.http_client().await;
        let resp = http
            .get("https://music.youtube.com/generate_204")
            .header("User-Agent", ClientProfile::WebRemix.user_agent())
            .send()
            .await?;
        let status = resp.status().as_u16();
        if (200..400).contains(&status) {
            Ok(format!("HTTP {status}"))
        } else {
            Err(FlopyError::HttpStatus {
                endpoint: "generate_204".to_string(),
                status,
                body: String::new(),
            })
        }
    }

    pub async fn ensure_bootstrapped(&self) {
        let cfg = self.runtime_config.read().await.clone();
        if cfg.visitor_data.is_none()
            || cfg.player_js_url.is_none()
            || cfg.signature_timestamp.is_none()
        {
            let _ = self.refresh_runtime_config(false).await;
        }
    }

    pub async fn refresh_runtime_config(&self, force: bool) -> RuntimeClientConfig {
        let _guard = self.config_mutex.lock().await;
        let current = self.runtime_config.read().await.clone();
        if !force
            && current.visitor_data.is_some()
            && current.player_js_url.is_some()
            && current.signature_timestamp.is_some()
        {
            return current;
        }

        let sess = self.session.read().await.clone();
        let (hl, gl) = self.content_locale.read().await.clone();
        let http = self.http_client().await;

        let fetch_page = |url: &'static str| {
            let mut req = http
                .get(url)
                .header("User-Agent", ClientProfile::WebRemix.user_agent())
                .header("Cookie", if sess.cookie_header.trim().is_empty() { "SOCS=CAI" } else { sess.cookie_header.as_str() })
                .header("Accept-Language", format!("{hl}-{gl},{hl};q=0.9,en;q=0.8"));
            if url.contains("music.youtube.com") {
                req = req.header("Origin", "https://music.youtube.com");
            }
            async move {
                match req.send().await {
                    Ok(r) => r.text().await.unwrap_or_default(),
                    Err(_) => String::new(),
                }
            }
        };

        let ytm_html = fetch_page("https://music.youtube.com/").await;
        let extract_str_from = |src: &str, key: &str| -> Option<String> {
            let re = Regex::new(&format!(r#""{key}"\s*:\s*"([^"]+)""#)).ok()?;
            re.captures(src)
                .and_then(|c| c.get(1))
                .map(|m| m.as_str().to_string())
        };

        let mut web_remix_version = extract_str_from(&ytm_html, "INNERTUBE_CLIENT_VERSION")
            .unwrap_or_else(|| current.web_remix_version.clone());
        let mut visitor_data = extract_str_from(&ytm_html, "VISITOR_DATA")
            .or_else(|| sess.visitor_data.clone())
            .or_else(|| current.visitor_data.clone());
        let data_sync_id =
            extract_str_from(&ytm_html, "DATASYNC_ID").or_else(|| sess.data_sync_id.clone());
        let mut player_js_url = extract_str_from(&ytm_html, "jsUrl")
            .or_else(|| extract_str_from(&ytm_html, "PLAYER_JS_URL"))
            .map(|s| s.replace("\\/", "/"))
            .or_else(|| current.player_js_url.clone());
        let mut api_key = extract_str_from(&ytm_html, "INNERTUBE_API_KEY")
            .or_else(|| current.api_key.clone());

        if visitor_data.is_none() || player_js_url.is_none() || api_key.is_none() {
            let yt_html = fetch_page("https://www.youtube.com/watch?v=khnokW3Mw24").await;
            if visitor_data.is_none() {
                visitor_data = extract_str_from(&yt_html, "VISITOR_DATA");
            }
            if player_js_url.is_none() {
                player_js_url = extract_str_from(&yt_html, "jsUrl")
                    .or_else(|| extract_str_from(&yt_html, "PLAYER_JS_URL"))
                    .map(|s| s.replace("\\/", "/"));
            }
            if api_key.is_none() {
                api_key = extract_str_from(&yt_html, "INNERTUBE_API_KEY");
            }
            if web_remix_version == ClientProfile::WebRemix.default_version() {
                if let Some(v) = extract_str_from(&ytm_html, "INNERTUBE_CLIENT_VERSION") {
                    web_remix_version = v;
                }
            }
        }

        let signature_timestamp = if let Some(ref js_url) = player_js_url {
            self.decipher
                .extract_sts(&http, js_url)
                .await
                .or(current.signature_timestamp)
        } else {
            current.signature_timestamp
        };

        let next_cfg = RuntimeClientConfig {
            web_remix_version,
            visitor_data,
            data_sync_id,
            player_js_url,
            signature_timestamp,
            api_key,
        };

        *self.runtime_config.write().await = next_cfg.clone();

        if next_cfg.visitor_data != sess.visitor_data || next_cfg.data_sync_id != sess.data_sync_id
        {
            let mut s = self.session.write().await;
            s.visitor_data = next_cfg.visitor_data.clone();
            s.data_sync_id = next_cfg.data_sync_id.clone();
        }

        next_cfg
    }

    pub async fn verify_account_profile(&self) -> FlopyResult<Option<AccountProfileInfo>> {
        if !self.session.read().await.is_authenticated() {
            return Ok(None);
        }
        let resp = self
            .post_innertube(
                "account/account_menu",
                ClientProfile::WebRemix,
                json!({ "deviceTheme": "DEVICE_THEME_SUPPORTED" }),
                None,
                None,
                None,
            )
            .await?;

        let info = parsers::parse_account_menu(&resp);
        if let Some(ref prof) = info {
            let mut s = self.session.write().await;
            if let Some(ref n) = prof.name {
                s.account_name = Some(n.clone());
            }
            if let Some(ref h) = prof.handle {
                s.account_handle = Some(h.clone());
            }
            if let Some(ref a) = prof.avatar_url {
                s.avatar_url = Some(a.clone());
            }
        }
        Ok(info)
    }

    pub async fn get_home(&self, continuation: Option<&str>) -> FlopyResult<HomePage> {
        self.ensure_bootstrapped().await;
        let body = if continuation.is_none() {
            json!({ "browseId": "FEmusic_home" })
        } else {
            json!({})
        };
        let resp = self
            .post_innertube("browse", ClientProfile::WebRemix, body, continuation, None, None)
            .await?;
        Ok(parsers::parse_home_page(&resp))
    }

    pub async fn get_explore(&self) -> FlopyResult<HomePage> {
        self.ensure_bootstrapped().await;
        let resp = self
            .post_innertube(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": "FEmusic_explore" }),
                None,
                None,
                None,
            )
            .await?;
        Ok(parsers::parse_home_page(&resp))
    }

    pub async fn get_library_section(
        &self,
        browse_id: &str,
        continuation: Option<&str>,
    ) -> FlopyResult<HomePage> {
        self.ensure_bootstrapped().await;
        let body = if continuation.is_none() {
            json!({ "browseId": browse_id })
        } else {
            json!({})
        };
        let resp = self
            .post_innertube("browse", ClientProfile::WebRemix, body, continuation, None, None)
            .await?;
        Ok(parsers::parse_home_page(&resp))
    }

    pub async fn search(
        &self,
        query: &str,
        filter: SearchFilter,
        continuation: Option<&str>,
    ) -> FlopyResult<SearchPage> {
        self.ensure_bootstrapped().await;
        let body = if continuation.is_none() {
            let mut map = Map::new();
            map.insert("query".to_string(), Value::String(query.to_string()));
            if let Some(params) = filter.params() {
                map.insert("params".to_string(), Value::String(params.to_string()));
            }
            Value::Object(map)
        } else {
            json!({})
        };
        let resp = self
            .post_innertube("search", ClientProfile::WebRemix, body, continuation, None, None)
            .await?;
        Ok(parsers::parse_search_page(&resp))
    }

    pub async fn get_search_suggestions(&self, query: &str) -> FlopyResult<Vec<String>> {
        self.ensure_bootstrapped().await;
        let resp = self
            .post_innertube(
                "music/get_search_suggestions",
                ClientProfile::WebRemix,
                json!({ "input": query }),
                None,
                None,
                None,
            )
            .await?;
        Ok(parsers::parse_search_suggestions(&resp))
    }

    pub async fn get_playlist_or_album(
        &self,
        browse_id: &str,
        continuation: Option<&str>,
    ) -> FlopyResult<PlaylistDetail> {
        self.ensure_bootstrapped().await;
        let normalized_id = if !browse_id.starts_with("VL")
            && !browse_id.starts_with("MPREb_")
            && !browse_id.starts_with("FE")
            && !browse_id.starts_with("UC")
        {
            format!("VL{browse_id}")
        } else {
            browse_id.to_string()
        };

        let body = if continuation.is_none() {
            json!({ "browseId": normalized_id })
        } else {
            json!({})
        };
        let resp = self
            .post_innertube("browse", ClientProfile::WebRemix, body, continuation, None, None)
            .await?;
        Ok(parsers::parse_playlist_or_album(&normalized_id, &resp))
    }

    pub async fn get_all_playlist_tracks(
        &self,
        browse_id: &str,
        max_pages: usize,
    ) -> FlopyResult<Vec<Track>> {
        let mut all = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let first = self.get_playlist_or_album(browse_id, None).await?;
        for tr in first.tracks {
            if seen.insert(tr.id.clone()) {
                all.push(tr);
            }
        }
        let mut next_cont = first.continuation;
        let mut page = 1usize;
        while let Some(cont) = next_cont.take() {
            if page >= max_pages {
                break;
            }
            page += 1;
            let Ok(chunk) = self.get_playlist_or_album(browse_id, Some(&cont)).await else {
                break;
            };
            let mut added_any = false;
            for tr in chunk.tracks {
                if seen.insert(tr.id.clone()) {
                    all.push(tr);
                    added_any = true;
                }
            }
            if !added_any {
                break;
            }
            next_cont = chunk.continuation;
        }
        Ok(all)
    }

    pub async fn get_artist(&self, browse_id: &str) -> FlopyResult<ArtistDetail> {
        self.ensure_bootstrapped().await;
        let resp = self
            .post_innertube(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": browse_id }),
                None,
                None,
                None,
            )
            .await?;
        Ok(parsers::parse_artist(browse_id, &resp))
    }

    pub async fn get_next_queue(
        &self,
        video_id: &str,
        playlist_id: Option<&str>,
        continuation: Option<&str>,
    ) -> FlopyResult<NextQueueResult> {
        self.ensure_bootstrapped().await;
        let pl_id = playlist_id
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("RDAMVM{video_id}"));
        let resp = self
            .post_innertube(
                "next",
                ClientProfile::WebRemix,
                json!({
                    "enablePersistentPlaylistPanel": true,
                    "isAudioOnly": true,
                    "videoId": video_id,
                    "playlistId": pl_id,
                }),
                continuation,
                None,
                None,
            )
            .await?;
        Ok(parsers::parse_next_queue_and_lyrics(&resp))
    }

    pub async fn get_ytm_lyrics(&self, video_id: &str) -> FlopyResult<Option<LyricsData>> {
        let next = self.get_next_queue(video_id, None, None).await?;
        let Some(browse_id) = next.lyrics_browse_id else {
            return Ok(None);
        };
        let resp = self
            .post_innertube(
                "browse",
                ClientProfile::WebRemix,
                json!({ "browseId": browse_id }),
                None,
                None,
                None,
            )
            .await?;
        Ok(parsers::parse_lyrics_browse(video_id, &resp))
    }

    pub async fn set_like_status(&self, video_id: &str, status: LikeStatus) -> bool {
        if !self.session.read().await.is_authenticated() {
            return false;
        }
        let endpoint = match status {
            LikeStatus::Like => "like/like",
            LikeStatus::Dislike => "like/dislike",
            LikeStatus::None => "like/removelike",
        };
        self.post_innertube(
            endpoint,
            ClientProfile::WebRemix,
            json!({ "target": { "videoId": video_id } }),
            None,
            None,
            None,
        )
        .await
        .is_ok()
    }

    async fn resolve_content_po_token(&self, video_id: &str) -> Option<String> {
        let now = now_epoch_ms();
        if let Some((tok, exp)) = self.pot_cache.read().await.get(video_id).cloned() {
            if now < exp {
                return Some(tok);
            }
        }
        let provider = self.po_token_provider.read().await.clone()?;
        match provider.generate_content_po_token(video_id).await {
            Ok(token) if !token.trim().is_empty() => {
                // Content-bound WebPO tokens remain valid for up to ~12h matching the IT TTL.
                self.pot_cache
                    .write()
                    .await
                    .insert(video_id.to_string(), (token.clone(), now + 6 * 3600 * 1000));
                Some(token)
            }
            Ok(_) => None,
            Err(err) => {
                tracing::warn!("PoToken generation failed for {video_id}: {err}");
                None
            }
        }
    }

    pub async fn resolve_audio_stream(
        &self,
        video_id: &str,
        quality: AudioQuality,
        force_refresh: bool,
    ) -> FlopyResult<ResolvedStream> {
        if !force_refresh {
            if let Some(cached) = self.stream_cache.read().await.get(video_id).cloned() {
                if now_epoch_ms() < cached.expires_at_epoch_ms - 120_000 {
                    return Ok(cached);
                }
            }
        }

        self.ensure_bootstrapped().await;
        let cfg = self.runtime_config.read().await.clone();
        let http = self.http_client().await;
        let is_auth = self.session.read().await.is_authenticated();
        let content_pot = self.resolve_content_po_token(video_id).await;

        // When a WebPO token is present (required in Dec 2026 to pass the 1 MiB CDN gate), prioritize
        // WEB_REMIX first because it returns clean signatureCipher HTTP/Range streams rather than SABR-only.
        let client_order = if content_pot.is_some() || is_auth {
            [
                ClientProfile::WebRemix,
                ClientProfile::TvHtml5,
                ClientProfile::Ios,
                ClientProfile::AndroidMusic,
            ]
        } else {
            [
                ClientProfile::Ios,
                ClientProfile::WebRemix,
                ClientProfile::TvHtml5,
                ClientProfile::AndroidMusic,
            ]
        };

        let mut last_reason = None;

        for profile in client_order {
            let pot_for_req = profile
                .is_web_browser_client()
                .then(|| content_pot.as_deref())
                .flatten();

            let Ok(resp) = self
                .post_innertube(
                    "player",
                    profile,
                    json!({
                        "videoId": video_id,
                        "contentCheckOk": true,
                        "racyCheckOk": true,
                    }),
                    None,
                    cfg.signature_timestamp,
                    pot_for_req,
                )
                .await
            else {
                continue;
            };

            let parsed = parsers::parse_player_payload(video_id, profile.client_name(), &resp);
            if parsed.playability_status != "OK" || parsed.audio_formats.is_empty() {
                last_reason = Some(format!(
                    "{}: {} ({})",
                    profile.client_name(),
                    parsed.playability_status,
                    parsed
                        .playability_reason
                        .unwrap_or_else(|| "no audio formats".to_string())
                ));
                continue;
            }

            let Some(selected) = select_best_audio_format(&parsed.audio_formats, quality) else {
                continue;
            };

            let mut url = if profile.requires_js_decipher() {
                let js_url = match cfg.player_js_url.as_deref() {
                    Some(u) if !u.is_empty() => Some(u.to_string()),
                    _ => self.refresh_runtime_config(true).await.player_js_url,
                };
                let Some(js_url) = js_url else {
                    last_reason = Some("Missing player.js URL for cipher resolution".to_string());
                    continue;
                };

                let mut sigs = Vec::new();
                let mut n_vals = Vec::new();
                if let Some(ref cipher) = selected.signature_cipher {
                    let params: HashMap<String, String> =
                        url::form_urlencoded::parse(cipher.as_bytes())
                            .into_owned()
                            .collect();
                    if let Some(s) = params.get("s").filter(|s| !s.is_empty()) {
                        sigs.push(s.clone());
                    }
                    if let Some(raw_u) = params.get("url") {
                        if let Some(n) = extract_query_param(raw_u, "n") {
                            n_vals.push(n);
                        }
                    }
                } else if let Some(ref direct) = selected.direct_url {
                    if let Some(n) = extract_query_param(direct, "n") {
                        n_vals.push(n);
                    }
                }

                let solved = match self
                    .decipher
                    .solve_challenges(&http, &js_url, sigs, n_vals)
                    .await
                {
                    Ok(s) => s,
                    Err(err) => {
                        last_reason = Some(format!("EJS decipher error: {err}"));
                        continue;
                    }
                };
                match apply_solved_to_cipher_or_url(
                    selected.direct_url.as_deref(),
                    selected.signature_cipher.as_deref(),
                    &solved,
                ) {
                    Ok(Some(u)) => u,
                    Ok(None) => continue,
                    Err(err) => {
                        last_reason = Some(format!("URL assembly failed: {err}"));
                        continue;
                    }
                }
            } else if let Some(ref direct) = selected.direct_url {
                direct.clone()
            } else {
                continue;
            };

            if profile.is_web_browser_client() {
                if let Some(ref pot) = content_pot {
                    if let Ok(with_pot) = upsert_query_param(&url, "pot", pot) {
                        url = with_pot;
                    }
                }
            }

            let origin = profile.origin().map(ToString::to_string);
            let referer = origin.as_ref().map(|o| format!("{o}/"));

            let resolved = ResolvedStream {
                video_id: video_id.to_string(),
                url,
                mime_type: selected.mime_type,
                itag: selected.itag,
                bitrate_bps: selected.bitrate_bps,
                codec: selected.codec,
                loudness_db: parsed.loudness_db,
                expires_at_epoch_ms: now_epoch_ms() + parsed.expires_in_seconds * 1000,
                client_used: profile.client_name().to_string(),
                user_agent: profile.user_agent().to_string(),
                duration_ms: selected.approx_duration_ms.or(parsed.duration_ms),
                origin,
                referer,
            };
            self.stream_cache
                .write()
                .await
                .insert(video_id.to_string(), resolved.clone());
            return Ok(resolved);
        }

        Err(FlopyError::StreamUnavailable(last_reason.unwrap_or_else(
            || format!("Unable to resolve playable audio stream for {video_id}"),
        )))
    }

    pub async fn invalidate_video_cache(&self, video_id: &str) {
        self.video_cache.write().await.remove(video_id);
    }

    pub async fn find_counterpart_video_id(&self, video_id: &str) -> Option<String> {
        self.ensure_bootstrapped().await;
        let resp = self
            .post_innertube(
                "next",
                ClientProfile::WebRemix,
                json!({
                    "enablePersistentPlaylistPanel": true,
                    "isAudioOnly": false,
                    "videoId": video_id,
                    "playlistId": format!("RDAMVM{video_id}"),
                }),
                None,
                None,
                None,
            )
            .await
            .ok()?;
        parsers::extract_counterpart_video_id(video_id, &resp)
    }

    pub async fn resolve_video_stream(
        &self,
        video_id: &str,
    ) -> FlopyResult<ResolvedVideoStream> {
        let now_ms = now_epoch_ms();
        if let Some((cached, exp_ms)) = self.video_cache.read().await.get(video_id).cloned() {
            if exp_ms > now_ms {
                return cached.ok_or_else(|| {
                    FlopyError::StreamUnavailable("NO_CLIP_AVAILABLE".to_string())
                });
            }
        }
        let res = self.resolve_video_stream_inner(video_id, true).await;
        match &res {
            Ok(stream) => {
                self.video_cache
                    .write()
                    .await
                    .insert(video_id.to_string(), (Some(stream.clone()), now_ms + 20 * 60_000));
            }
            Err(FlopyError::StreamUnavailable(msg)) if msg == "NO_CLIP_AVAILABLE" => {
                self.video_cache
                    .write()
                    .await
                    .insert(video_id.to_string(), (None, now_ms + 20 * 60_000));
            }
            Err(_) => {}
        }
        res
    }

    async fn resolve_video_stream_inner(
        &self,
        video_id: &str,
        allow_counterpart: bool,
    ) -> FlopyResult<ResolvedVideoStream> {
        self.ensure_bootstrapped().await;
        let mut cfg = self.runtime_config.read().await.clone();
        let http = self.http_client().await;
        let is_auth = self.session.read().await.is_authenticated();
        let content_pot = self.resolve_content_po_token(video_id).await;

        let client_order = if content_pot.is_some() || is_auth {
            [
                ClientProfile::WebRemix,
                ClientProfile::TvHtml5,
                ClientProfile::Ios,
                ClientProfile::AndroidMusic,
            ]
        } else {
            [
                ClientProfile::TvHtml5,
                ClientProfile::WebRemix,
                ClientProfile::Ios,
                ClientProfile::AndroidMusic,
            ]
        };
        let mut last_reason = None;
        let mut refreshed_runtime = false;
        let mut head_only_fallback: Option<ResolvedVideoStream> = None;

        for profile in client_order {
            let pot_for_req = profile
                .is_web_browser_client()
                .then(|| content_pot.as_deref())
                .flatten();

            let Ok(resp) = self
                .post_innertube(
                    "player",
                    profile,
                    json!({
                        "videoId": video_id,
                        "contentCheckOk": true,
                        "racyCheckOk": true,
                    }),
                    None,
                    cfg.signature_timestamp,
                    pot_for_req,
                )
                .await
            else {
                continue;
            };

            let parsed = parsers::parse_player_payload(video_id, profile.client_name(), &resp);
            if parsed.playability_status == "OK"
                && parsed.music_video_type.as_deref() == Some("MUSIC_VIDEO_TYPE_ATV")
            {
                if allow_counterpart {
                    if let Some(cp_vid) = self.find_counterpart_video_id(video_id).await {
                        if let Ok(mut cp_stream) =
                            Box::pin(self.resolve_video_stream_inner(&cp_vid, false)).await
                        {
                            cp_stream.video_id = video_id.to_string();
                            return Ok(cp_stream);
                        }
                    }
                }
                return Err(FlopyError::StreamUnavailable(
                    "NO_CLIP_AVAILABLE".to_string(),
                ));
            }
            if parsed.playability_status != "OK" || parsed.video_formats.is_empty() {
                last_reason = Some(format!(
                    "{}: {} (no video formats)",
                    profile.client_name(),
                    parsed.playability_status
                ));
                continue;
            }

            let mut sorted = parsed.video_formats;
            sorted.sort_by(|a, b| {
                let a_h264 = a.mime_type.contains("mp4") && a.mime_type.contains("avc1");
                let b_h264 = b.mime_type.contains("mp4") && b.mime_type.contains("avc1");
                let a_mp4 = a.mime_type.contains("mp4") && !a.mime_type.contains("av01");
                let b_mp4 = b.mime_type.contains("mp4") && !b.mime_type.contains("av01");
                let a_vp9 = a.mime_type.contains("vp9") || a.mime_type.contains("vp09");
                let b_vp9 = b.mime_type.contains("vp9") || b.mime_type.contains("vp09");
                let a_av1 = a.mime_type.contains("av01");
                let b_av1 = b.mime_type.contains("av01");
                let a_cap = if a.height <= 1080 { a.height } else { 1080 - (a.height - 1080) / 10 };
                let b_cap = if b.height <= 1080 { b.height } else { 1080 - (b.height - 1080) / 10 };
                a_av1
                    .cmp(&b_av1)
                    .then_with(|| b_h264.cmp(&a_h264))
                    .then_with(|| b_mp4.cmp(&a_mp4))
                    .then_with(|| b_vp9.cmp(&a_vp9))
                    .then_with(|| b_cap.cmp(&a_cap))
            });

            // Prefer H.264 / VP9 over AV1 (WebView2 without AV1 extension fails on av01 streams).
            let has_non_av1 = sorted.iter().any(|f| !f.mime_type.contains("av01"));
            if has_non_av1 {
                sorted.retain(|f| !f.mime_type.contains("av01"));
            }

            let origin = profile.origin().map(ToString::to_string);
            let referer = origin.as_ref().map(|o| format!("{o}/"));

            for selected in sorted.into_iter().take(10) {
                let mut url = if profile.requires_js_decipher() {
                    if cfg.player_js_url.as_deref().is_none_or(str::is_empty) && !refreshed_runtime {
                        cfg = self.refresh_runtime_config(true).await;
                        refreshed_runtime = true;
                    }
                    let Some(js_url) = cfg.player_js_url.as_deref().filter(|s| !s.is_empty()) else {
                        last_reason = Some("Missing player.js URL for video decipher".to_string());
                        break;
                    };
                    let mut sigs = Vec::new();
                    let mut n_vals = Vec::new();
                    if let Some(ref cipher) = selected.signature_cipher {
                        let params: HashMap<String, String> =
                            url::form_urlencoded::parse(cipher.as_bytes())
                                .into_owned()
                                .collect();
                        if let Some(s) = params.get("s").filter(|s| !s.is_empty()) {
                            sigs.push(s.clone());
                        }
                        if let Some(raw_u) = params.get("url") {
                            if let Some(n) = extract_query_param(raw_u, "n") {
                                n_vals.push(n);
                            }
                        }
                    } else if let Some(ref direct) = selected.direct_url {
                        if let Some(n) = extract_query_param(direct, "n") {
                            n_vals.push(n);
                        }
                    }
                    let solved = match self
                        .decipher
                        .solve_challenges(&http, js_url, sigs.clone(), n_vals.clone())
                        .await
                    {
                        Ok(s) => s,
                        Err(_) if !refreshed_runtime => {
                            cfg = self.refresh_runtime_config(true).await;
                            refreshed_runtime = true;
                            let Some(next_js_url) = cfg.player_js_url.as_deref().filter(|s| !s.is_empty()) else {
                                continue;
                            };
                            let Ok(s) = self
                                .decipher
                                .solve_challenges(&http, next_js_url, sigs, n_vals)
                                .await
                            else {
                                continue;
                            };
                            s
                        }
                        Err(_) => continue,
                    };
                    match apply_solved_to_cipher_or_url(
                        selected.direct_url.as_deref(),
                        selected.signature_cipher.as_deref(),
                        &solved,
                    ) {
                        Ok(Some(u)) => u,
                        _ => continue,
                    }
                } else if let Some(ref direct) = selected.direct_url {
                    direct.clone()
                } else {
                    continue;
                };

                if profile.is_web_browser_client() {
                    if let Some(ref pot) = content_pot {
                        if let Ok(with_pot) = upsert_query_param(&url, "pot", pot) {
                            url = with_pot;
                        }
                    }
                }

                match probe_video_stream_reachable(
                    &http,
                    &url,
                    profile.user_agent(),
                    origin.as_deref(),
                    referer.as_deref(),
                )
                .await
                {
                    VideoProbeResult::FullReachable => {
                        return Ok(ResolvedVideoStream {
                            video_id: video_id.to_string(),
                            url,
                            mime_type: selected.mime_type,
                            quality_label: selected.quality_label,
                            width: selected.width,
                            height: selected.height,
                            user_agent: profile.user_agent().to_string(),
                            origin,
                            referer,
                        });
                    }
                    VideoProbeResult::HeadOnly => {
                        if head_only_fallback.is_none() {
                            head_only_fallback = Some(ResolvedVideoStream {
                                video_id: video_id.to_string(),
                                url,
                                mime_type: selected.mime_type,
                                quality_label: selected.quality_label,
                                width: selected.width,
                                height: selected.height,
                                user_agent: profile.user_agent().to_string(),
                                origin: origin.clone(),
                                referer: referer.clone(),
                            });
                        }
                        last_reason = Some(format!(
                            "{}: stream blocked past 1 MiB",
                            profile.client_name()
                        ));
                    }
                    VideoProbeResult::Unreachable => {
                        last_reason = Some(format!("{}: CDN rejected stream", profile.client_name()));
                    }
                }
            }
        }

        if let Some(fallback) = head_only_fallback {
            return Ok(fallback);
        }

        Err(FlopyError::StreamUnavailable(last_reason.unwrap_or_else(
            || format!("Unable to resolve video clip stream for {video_id}"),
        )))
    }

    async fn post_innertube(
        &self,
        endpoint: &str,
        profile: ClientProfile,
        extra_body: Value,
        continuation: Option<&str>,
        signature_timestamp: Option<u64>,
        po_token: Option<&str>,
    ) -> FlopyResult<Value> {
        let sess = self.session.read().await.clone();
        let cfg = self.runtime_config.read().await.clone();
        let (hl, gl) = self.content_locale.read().await.clone();
        let http = self.http_client().await;

        let visitor = cfg
            .visitor_data
            .as_deref()
            .or(sess.visitor_data.as_deref());
        let live_ver = (profile == ClientProfile::WebRemix).then_some(cfg.web_remix_version.as_str());
        let context_obj = profile.build_context_json(
            &hl,
            &gl,
            visitor,
            live_ver,
            signature_timestamp,
            po_token,
        );

        let mut merged = Map::new();
        if let Some(ctx_map) = context_obj.as_object() {
            for (k, v) in ctx_map {
                merged.insert(k.clone(), v.clone());
            }
        }
        if let Some(extra_map) = extra_body.as_object() {
            for (k, v) in extra_map {
                merged.insert(k.clone(), v.clone());
            }
        }

        let mut url = reqwest::Url::parse(&format!(
            "{}/{endpoint}",
            profile.api_base()
        ))?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("prettyPrint", "false");
            if let Some(ref key) = cfg.api_key {
                q.append_pair("key", key);
            }
            if let Some(tok) = continuation.filter(|s| !s.is_empty()) {
                q.append_pair("ctoken", tok);
                q.append_pair("continuation", tok);
                q.append_pair("type", "next");
            }
        }

        let client_ver = if profile == ClientProfile::WebRemix {
            cfg.web_remix_version.as_str()
        } else {
            profile.default_version()
        };

        let mut req = http
            .post(url)
            .header("User-Agent", profile.user_agent())
            .header("X-YouTube-Client-Name", profile.numeric_id())
            .header("X-YouTube-Client-Version", client_ver)
            .header("Accept-Language", format!("{hl}-{gl},{hl};q=0.9,en;q=0.8"));

        if profile.is_web_browser_client() {
            let origin = profile.origin().unwrap_or("https://music.youtube.com");
            let referer = format!("{origin}/");
            req = req
                .header("Origin", origin)
                .header("Referer", &referer)
                .header("X-Origin", origin);
        }

        if let Some(vd) = visitor {
            req = req.header("X-Goog-Visitor-Id", vd);
        }

        if profile.supports_cookies() && !sess.cookie_header.trim().is_empty() {
            req = req.header("Cookie", &sess.cookie_header);
            if let Some(auth_hdr) = auth::build_authorization_header(&sess, None, None) {
                req = req
                    .header("Authorization", auth_hdr)
                    .header("X-Goog-AuthUser", "0");
                if let Some(page_id) = auth::extract_brand_page_id(sess.data_sync_id.as_deref()) {
                    req = req.header("X-Goog-PageId", page_id);
                }
            }
        }

        let resp = req.json(&Value::Object(merged)).send().await?;
        let status = resp.status().as_u16();
        let text = resp.text().await?;
        if !(200..300).contains(&status) {
            return Err(FlopyError::HttpStatus {
                endpoint: endpoint.to_string(),
                status,
                body: text.chars().take(300).collect(),
            });
        }
        Ok(serde_json::from_str(&text)?)
    }
}

pub fn select_best_audio_format(
    formats: &[ParsedAdaptiveAudio],
    quality: AudioQuality,
) -> Option<ParsedAdaptiveAudio> {
    if formats.is_empty() {
        return None;
    }
    let mut sorted = formats.to_vec();
    sorted.sort_by(|a, b| {
        let a_opus = a.codec.to_ascii_lowercase().contains("opus");
        let b_opus = b.codec.to_ascii_lowercase().contains("opus");
        b_opus
            .cmp(&a_opus)
            .then_with(|| b.bitrate_bps.cmp(&a.bitrate_bps))
    });

    match quality {
        AudioQuality::High | AudioQuality::Auto => sorted.into_iter().next(),
        AudioQuality::Medium => sorted
            .iter()
            .find(|f| f.bitrate_bps <= 140_000)
            .cloned()
            .or_else(|| sorted.into_iter().last()),
        AudioQuality::Low => formats.iter().min_by_key(|f| f.bitrate_bps).cloned(),
    }
}

pub fn build_http_client(proxy: &ProxyConfig) -> FlopyResult<Client> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_secs(12))
        .read_timeout(Duration::from_secs(20));

    match proxy.mode {
        ProxyMode::System => {}
        ProxyMode::Direct => {
            builder = builder.no_proxy();
        }
        ProxyMode::Http | ProxyMode::Socks5 => {
            let host = proxy.host.trim();
            if host.is_empty() {
                return Err(FlopyError::InvalidProxy(
                    "Proxy host cannot be empty".to_string(),
                ));
            }
            let scheme = match proxy.mode {
                ProxyMode::Http => "http",
                ProxyMode::Socks5 => "socks5h",
                _ => "http",
            };
            let proxy_url = format!("{scheme}://{host}:{}", proxy.port);
            let mut req_proxy = Proxy::all(&proxy_url)
                .map_err(|e| FlopyError::InvalidProxy(e.to_string()))?;
            if let (Some(u), Some(p)) = (
                proxy.username.as_deref().filter(|s| !s.is_empty()),
                proxy.password.as_deref(),
            ) {
                req_proxy = req_proxy.basic_auth(u, p);
            }
            builder = builder.proxy(req_proxy);
        }
    }

    builder.build().map_err(Into::into)
}

enum VideoProbeResult {
    FullReachable,
    HeadOnly,
    Unreachable,
}

fn parse_total_bytes_from_content_range(hdr: Option<&reqwest::header::HeaderValue>) -> Option<u64> {
    let s = hdr?.to_str().ok()?;
    let total = s.rsplit('/').next()?.trim();
    total.parse::<u64>().ok()
}

async fn probe_video_stream_reachable(
    http: &Client,
    url: &str,
    user_agent: &str,
    origin: Option<&str>,
    referer: Option<&str>,
) -> VideoProbeResult {
    let send_range = |range: &'static str| {
        let mut req = http
            .get(url)
            .timeout(Duration::from_secs(6))
            .header("User-Agent", user_agent)
            .header("Range", range);
        if let Some(o) = origin.filter(|s| !s.is_empty()) {
            req = req.header("Origin", o);
        }
        if let Some(r) = referer.filter(|s| !s.is_empty()) {
            req = req.header("Referer", r);
        }
        req.send()
    };

    let Ok(head_resp) = send_range("bytes=0-1").await else {
        return VideoProbeResult::Unreachable;
    };
    if !head_resp.status().is_success() {
        return VideoProbeResult::Unreachable;
    }

    let total_bytes = parse_total_bytes_from_content_range(head_resp.headers().get("content-range"));
    if total_bytes.is_some_and(|len| len > 1_200_000) {
        return match send_range("bytes=1100000-1100001").await {
            Ok(resp) if resp.status().is_success() => VideoProbeResult::FullReachable,
            _ => VideoProbeResult::HeadOnly,
        };
    }

    VideoProbeResult::FullReachable
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
