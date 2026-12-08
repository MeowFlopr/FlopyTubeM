use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket as StdUdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qrcode::QrCode;
use qrcode::render::svg;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::watch;

use crate::db::{now_epoch_ms, FlopyDatabase};
use crate::error::{FlopyError, FlopyResult};
use crate::models::{AccountSession, Track, UserPreferences};

pub const SYNC_DISCOVERY_PORT: u16 = 47821;
const SYNC_MAGIC: &str = "flopy-sync-v1";
const PEER_TTL_MS: i64 = 10_000;
const MAX_HTTP_BODY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlaybackPayload {
    pub queue: Vec<Track>,
    pub current_index: isize,
    pub position_ms: u64,
    pub is_playing: bool,
    pub queue_source: Option<String>,
    pub sent_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlaylist {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncDataBundle {
    pub preferences: UserPreferences,
    pub local_playlists: Vec<SyncPlaylist>,
    pub exported_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncBundleSummary {
    pub presets_count: usize,
    pub playlists_count: usize,
    pub added_tracks: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPeer {
    pub device_id: String,
    pub device_name: String,
    pub platform: String,
    pub ip: String,
    pub port: u16,
    pub current_track_title: Option<String>,
    pub current_artist: Option<String>,
    pub is_playing: bool,
    pub last_seen_ms: i64,
    #[serde(default)]
    pub has_account: bool,
    #[serde(default)]
    pub candidate_ips: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairingInfo {
    pub code: String,
    pub ip: String,
    pub candidate_ips: Vec<String>,
    pub port: u16,
    pub device_name: String,
    pub platform: String,
    pub deep_link: String,
    pub qr_svg: String,
    pub has_account: bool,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairClaimResult {
    pub peer: SyncPeer,
    pub account_received: bool,
    pub account_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairClaimRequest {
    code: String,
    device_id: String,
    device_name: String,
    platform: String,
    ip: String,
    port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PairClaimResponse {
    peer: SyncPeer,
    session: Option<AccountSession>,
}

#[derive(Debug, Clone, Default)]
pub struct SyncLocalSnapshot {
    pub current_track_title: Option<String>,
    pub current_artist: Option<String>,
    pub is_playing: bool,
    pub playback: Option<SyncPlaybackPayload>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncBeacon {
    magic: String,
    device_id: String,
    device_name: String,
    platform: String,
    http_port: u16,
    current_track_title: Option<String>,
    current_artist: Option<String>,
    is_playing: bool,
    #[serde(default)]
    has_account: bool,
    #[serde(default)]
    candidate_ips: Vec<String>,
}

#[derive(Debug, Clone)]
struct PeerEntry {
    peer: SyncPeer,
    manual: bool,
}

pub type SnapshotProvider = Arc<dyn Fn() -> SyncLocalSnapshot + Send + Sync>;
pub type HandoffCallback = Arc<dyn Fn(SyncPlaybackPayload) + Send + Sync>;
pub type BundleAppliedCallback = Arc<dyn Fn(SyncBundleSummary) + Send + Sync>;
pub type AccountSessionGetter = Arc<dyn Fn() -> Option<AccountSession> + Send + Sync>;
pub type AccountSessionCallback = Arc<dyn Fn(AccountSession) + Send + Sync>;

pub fn export_sync_bundle(db: &FlopyDatabase) -> FlopyResult<SyncDataBundle> {
    let preferences = db.get_preferences()?;
    let playlists = db.get_playlists()?;
    let mut local_playlists = Vec::with_capacity(playlists.len());
    for pl in playlists {
        let tracks = db.get_playlist_tracks(&pl.id)?;
        local_playlists.push(SyncPlaylist {
            id: pl.id,
            title: pl.title,
            description: pl.description,
            tracks,
        });
    }
    Ok(SyncDataBundle {
        preferences,
        local_playlists,
        exported_at_ms: now_epoch_ms(),
    })
}

pub fn merge_preferences(local: &UserPreferences, incoming: &UserPreferences) -> UserPreferences {
    let mut merged = local.clone();
    merged.language = incoming.language;
    merged.content_language = incoming.content_language.clone();
    merged.content_country = incoming.content_country.clone();
    merged.theme_mode = incoming.theme_mode;
    merged.palette_source = incoming.palette_source;
    merged.custom_seed_hex = incoming.custom_seed_hex.clone();
    merged.surface_style = incoming.surface_style;
    merged.winter_theme = incoming.winter_theme;
    merged.audio_quality = incoming.audio_quality;
    merged.volume_normalization = incoming.volume_normalization;
    merged.crossfade_seconds = incoming.crossfade_seconds;
    merged.gapless_enabled = incoming.gapless_enabled;
    merged.autoplay_radio = incoming.autoplay_radio;
    merged.custom_cursor = incoming.custom_cursor;
    merged.lyrics_offset_ms = incoming.lyrics_offset_ms;
    merged.whisper_model = incoming.whisper_model.clone();
    merged.whisper_language = incoming.whisper_language.clone();
    merged.lyrics_sources = incoming.lyrics_sources.clone();
    merged.whisper_auto_fallback = incoming.whisper_auto_fallback;
    merged.whisper_use_vad = incoming.whisper_use_vad;
    merged.whisper_vocal_separation = incoming.whisper_vocal_separation;
    merged.whisper_smart_model = incoming.whisper_smart_model;
    merged.cache_lyrics = incoming.cache_lyrics;
    merged.eq = incoming.eq.clone();

    for preset in &incoming.custom_eq_presets {
        if let Some(existing) = merged
            .custom_eq_presets
            .iter_mut()
            .find(|p| p.id == preset.id)
        {
            *existing = preset.clone();
        } else {
            merged.custom_eq_presets.push(preset.clone());
        }
    }
    merged
}

pub fn import_sync_bundle(
    db: &FlopyDatabase,
    bundle: &SyncDataBundle,
) -> FlopyResult<SyncBundleSummary> {
    let local_prefs = db.get_preferences()?;
    let merged_prefs = merge_preferences(&local_prefs, &bundle.preferences);
    db.save_preferences(&merged_prefs)?;

    let existing_playlists = db.get_playlists()?;
    let mut added_tracks = 0usize;

    for incoming_pl in &bundle.local_playlists {
        let title_norm = incoming_pl.title.trim().to_lowercase();
        let target_id = if let Some(found) = existing_playlists.iter().find(|p| {
            p.id == incoming_pl.id || p.title.trim().to_lowercase() == title_norm
        }) {
            found.id.clone()
        } else {
            let safe_title = if incoming_pl.title.trim().is_empty() {
                "Synced Playlist"
            } else {
                incoming_pl.title.trim()
            };
            db.create_playlist(safe_title, incoming_pl.description.as_deref())?
        };

        let existing_tracks = db.get_playlist_tracks(&target_id)?;
        let mut seen_ids: HashSet<String> = existing_tracks.into_iter().map(|t| t.id).collect();
        for track in &incoming_pl.tracks {
            if seen_ids.insert(track.id.clone()) {
                db.add_track_to_playlist(&target_id, track)?;
                added_tracks += 1;
            }
        }
    }

    Ok(SyncBundleSummary {
        presets_count: merged_prefs.custom_eq_presets.len(),
        playlists_count: bundle.local_playlists.len(),
        added_tracks,
    })
}

struct ActivePairCode {
    code: String,
    expires_at_ms: i64,
}

pub struct LanSyncService {
    device_id: String,
    device_name: Mutex<String>,
    platform: String,
    http_port: u16,
    peers: Arc<Mutex<HashMap<String, PeerEntry>>>,
    client: reqwest::Client,
    snapshot_provider: SnapshotProvider,
    session_getter: Mutex<Option<AccountSessionGetter>>,
    on_session_received: Mutex<Option<AccountSessionCallback>>,
    pair_code: Mutex<Option<ActivePairCode>>,
    db: FlopyDatabase,
    shutdown_tx: watch::Sender<bool>,
}

impl LanSyncService {
    pub fn start(
        rt: &tokio::runtime::Handle,
        db: FlopyDatabase,
        device_id: String,
        device_name: String,
        platform: String,
        snapshot_provider: SnapshotProvider,
        on_handoff: HandoffCallback,
        on_bundle_applied: BundleAppliedCallback,
    ) -> FlopyResult<Arc<Self>> {
        let std_listener = std::net::TcpListener::bind(("0.0.0.0", 0))
            .map_err(|e| FlopyError::Internal(format!("LAN sync bind HTTP failed: {e}")))?;
        std_listener
            .set_nonblocking(true)
            .map_err(|e| FlopyError::Internal(format!("LAN sync nonblocking HTTP failed: {e}")))?;
        let http_port = std_listener
            .local_addr()
            .map_err(|e| FlopyError::Internal(format!("LAN sync addr failed: {e}")))?
            .port();

        let client = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(4))
            .timeout(Duration::from_secs(12))
            .build()?;

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        let service = Arc::new(Self {
            device_id,
            device_name: Mutex::new(device_name),
            platform,
            http_port,
            peers: Arc::new(Mutex::new(HashMap::new())),
            client,
            snapshot_provider,
            session_getter: Mutex::new(None),
            on_session_received: Mutex::new(None),
            pair_code: Mutex::new(None),
            db,
            shutdown_tx,
        });

        let http_svc = service.clone();
        let mut http_shutdown = shutdown_rx.clone();
        rt.spawn(async move {
            let Ok(listener) = TcpListener::from_std(std_listener) else {
                return;
            };
            loop {
                tokio::select! {
                    _ = http_shutdown.changed() => {
                        if *http_shutdown.borrow() {
                            break;
                        }
                    }
                    accepted = listener.accept() => {
                        let Ok((stream, _addr)) = accepted else { continue; };
                        let svc = http_svc.clone();
                        let handoff_cb = on_handoff.clone();
                        let bundle_cb = on_bundle_applied.clone();
                        tokio::spawn(async move {
                            let _ = handle_http_connection(stream, svc, handoff_cb, bundle_cb).await;
                        });
                    }
                }
            }
        });

        let udp_svc = service.clone();
        let udp_shutdown = shutdown_rx;
        rt.spawn(async move {
            run_udp_discovery(udp_svc, udp_shutdown).await;
        });

        Ok(service)
    }

    pub fn set_device_name(&self, name: &str) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        let mut guard = self.device_name.lock().unwrap_or_else(|e| e.into_inner());
        *guard = trimmed.to_string();
    }

    pub fn set_session_hooks(
        &self,
        getter: AccountSessionGetter,
        on_received: AccountSessionCallback,
    ) {
        *self.session_getter.lock().unwrap_or_else(|e| e.into_inner()) = Some(getter);
        *self
            .on_session_received
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(on_received);
    }

    fn current_account_session(&self) -> Option<AccountSession> {
        let guard = self.session_getter.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(ref getter) = *guard {
            getter()
        } else {
            self.db
                .get_session()
                .ok()
                .flatten()
                .filter(|s| s.is_authenticated())
        }
    }

    fn apply_received_session(&self, session: AccountSession) {
        if !session.is_authenticated() {
            return;
        }
        let _ = self.db.save_session(&session);
        let cb = self
            .on_session_received
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        if let Some(callback) = cb {
            callback(session);
        }
    }

    pub fn local_info(&self) -> SyncPeer {
        let snap = (self.snapshot_provider)();
        let name = self
            .device_name
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let candidates = detect_local_ipv4_candidates();
        let primary = candidates
            .first()
            .cloned()
            .or_else(detect_primary_local_ip)
            .unwrap_or_else(|| "127.0.0.1".to_string());
        SyncPeer {
            device_id: self.device_id.clone(),
            device_name: name,
            platform: self.platform.clone(),
            ip: primary,
            port: self.http_port,
            current_track_title: snap.current_track_title,
            current_artist: snap.current_artist,
            is_playing: snap.is_playing,
            last_seen_ms: now_epoch_ms(),
            has_account: self.current_account_session().is_some(),
            candidate_ips: candidates,
        }
    }

    pub fn get_pairing_info(&self, refresh: bool) -> PairingInfo {
        let now = now_epoch_ms();
        let (code, expires_at_ms) = {
            let mut guard = self.pair_code.lock().unwrap_or_else(|e| e.into_inner());
            let valid = !refresh
                && guard
                    .as_ref()
                    .is_some_and(|c| c.expires_at_ms > now + 30_000);
            if valid {
                let c = guard.as_ref().unwrap();
                (c.code.clone(), c.expires_at_ms)
            } else {
                let code = generate_pair_code();
                let exp = now + 5 * 60_000;
                *guard = Some(ActivePairCode {
                    code: code.clone(),
                    expires_at_ms: exp,
                });
                (code, exp)
            }
        };

        let info = self.local_info();
        let ips_joined = if info.candidate_ips.is_empty() {
            info.ip.clone()
        } else {
            info.candidate_ips.join(",")
        };
        let encoded_name: String = url::form_urlencoded::byte_serialize(info.device_name.as_bytes()).collect();
        let deep_link = format!(
            "flopytubem://pair?ip={}&ips={}&port={}&code={}&name={}",
            info.ip, ips_joined, info.port, code, encoded_name
        );
        let qr_svg = render_qr_svg(&deep_link);

        PairingInfo {
            code,
            ip: info.ip,
            candidate_ips: info.candidate_ips,
            port: info.port,
            device_name: info.device_name,
            platform: info.platform,
            deep_link,
            qr_svg,
            has_account: info.has_account,
            expires_at_ms,
        }
    }

    fn verify_pair_code(&self, code: &str) -> bool {
        let clean = code.trim();
        if clean.is_empty() {
            return false;
        }
        let now = now_epoch_ms();
        let guard = self.pair_code.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .as_ref()
            .is_some_and(|active| active.expires_at_ms >= now && active.code.eq_ignore_ascii_case(clean))
    }

    pub async fn claim_pairing(
        &self,
        hosts: Vec<String>,
        port: u16,
        code: &str,
    ) -> FlopyResult<PairClaimResult> {
        let clean_code = code.trim().to_string();
        if clean_code.is_empty() || port == 0 {
            return Err(FlopyError::Internal("Invalid pairing parameters".to_string()));
        }
        let local = self.local_info();
        let req_body = PairClaimRequest {
            code: clean_code,
            device_id: local.device_id.clone(),
            device_name: local.device_name.clone(),
            platform: local.platform.clone(),
            ip: local.ip.clone(),
            port: local.port,
        };

        let mut last_err = None;
        for raw_host in hosts {
            let clean_host = raw_host.trim();
            if clean_host.is_empty() {
                continue;
            }
            let url = format!("http://{clean_host}:{port}/pair/claim");
            match self.client.post(&url).json(&req_body).send().await {
                Ok(resp) => {
                    if !resp.status().is_success() {
                        last_err = Some(format!("Pairing rejected ({})", resp.status()));
                        continue;
                    }
                    let mut parsed: PairClaimResponse = resp.json().await?;
                    if parsed.peer.device_id == self.device_id {
                        return Err(FlopyError::Internal("Cannot pair with self".to_string()));
                    }
                    parsed.peer.ip = clean_host.to_string();
                    parsed.peer.port = port;
                    parsed.peer.last_seen_ms = now_epoch_ms();
                    {
                        let mut map = self.peers.lock().unwrap_or_else(|e| e.into_inner());
                        map.insert(
                            parsed.peer.device_id.clone(),
                            PeerEntry {
                                peer: parsed.peer.clone(),
                                manual: true,
                            },
                        );
                    }
                    let mut account_received = false;
                    let mut account_name = None;
                    if let Some(sess) = parsed.session {
                        if sess.is_authenticated() {
                            account_name = sess.account_name.clone().or(sess.account_handle.clone());
                            self.apply_received_session(sess);
                            account_received = true;
                        }
                    }
                    return Ok(PairClaimResult {
                        peer: parsed.peer,
                        account_received,
                        account_name,
                    });
                }
                Err(e) => {
                    last_err = Some(e.to_string());
                }
            }
        }

        Err(FlopyError::Internal(
            last_err.unwrap_or_else(|| "Unable to reach device in LAN".to_string()),
        ))
    }

    pub async fn pair_by_code(&self, code: &str) -> FlopyResult<PairClaimResult> {
        let clean = code.trim();
        if clean.is_empty() {
            return Err(FlopyError::Internal("Empty pairing code".to_string()));
        }
        let peers = self.list_peers();
        for p in peers {
            let mut hosts = vec![p.ip.clone()];
            for cand in p.candidate_ips {
                if !hosts.contains(&cand) {
                    hosts.push(cand);
                }
            }
            if let Ok(res) = self.claim_pairing(hosts, p.port, clean).await {
                return Ok(res);
            }
        }
        Err(FlopyError::Internal(
            "No discovered LAN device accepted this code".to_string(),
        ))
    }

    pub async fn share_account_to_peer(&self, peer_id: &str) -> FlopyResult<String> {
        let Some(session) = self.current_account_session() else {
            return Err(FlopyError::Internal(
                "Sign in on this device first before sharing account".to_string(),
            ));
        };
        let base = self.peer_base_url(peer_id)?;
        self.client
            .post(format!("{base}/auth/share"))
            .json(&session)
            .send()
            .await?
            .error_for_status()?;
        Ok(session
            .account_name
            .or(session.account_handle)
            .unwrap_or_else(|| "Account".to_string()))
    }

    pub fn list_peers(&self) -> Vec<SyncPeer> {
        let now = now_epoch_ms();
        let mut map = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, entry| entry.manual || now - entry.peer.last_seen_ms <= PEER_TTL_MS);
        let mut out: Vec<SyncPeer> = map.values().map(|e| e.peer.clone()).collect();
        out.sort_by(|a, b| a.device_name.cmp(&b.device_name));
        out
    }

    pub async fn probe_peer(&self, host: &str, port: u16) -> FlopyResult<SyncPeer> {
        let clean_host = host.trim();
        if clean_host.is_empty() || port == 0 {
            return Err(FlopyError::Internal("Invalid peer address".to_string()));
        }
        let url = format!("http://{clean_host}:{port}/status");
        let mut peer: SyncPeer = self.client.get(&url).send().await?.error_for_status()?.json().await?;
        if peer.device_id == self.device_id {
            return Err(FlopyError::Internal("Cannot connect to self".to_string()));
        }
        peer.ip = clean_host.to_string();
        peer.port = port;
        peer.last_seen_ms = now_epoch_ms();
        let mut map = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        map.insert(
            peer.device_id.clone(),
            PeerEntry {
                peer: peer.clone(),
                manual: true,
            },
        );
        Ok(peer)
    }

    pub async fn send_handoff(&self, peer_id: &str, payload: SyncPlaybackPayload) -> FlopyResult<()> {
        let base = self.peer_base_url(peer_id)?;
        self.client
            .post(format!("{base}/handoff"))
            .json(&payload)
            .send()
            .await?
            .error_for_status()?;
        Ok(())
    }

    pub async fn pull_handoff(&self, peer_id: &str) -> FlopyResult<Option<SyncPlaybackPayload>> {
        let base = self.peer_base_url(peer_id)?;
        let payload: Option<SyncPlaybackPayload> = self
            .client
            .get(format!("{base}/handoff"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(payload)
    }

    pub async fn push_bundle(&self, peer_id: &str) -> FlopyResult<SyncBundleSummary> {
        let base = self.peer_base_url(peer_id)?;
        let bundle = export_sync_bundle(&self.db)?;
        let summary: SyncBundleSummary = self
            .client
            .post(format!("{base}/bundle"))
            .json(&bundle)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(summary)
    }

    pub async fn pull_bundle(&self, peer_id: &str) -> FlopyResult<SyncBundleSummary> {
        let base = self.peer_base_url(peer_id)?;
        let bundle: SyncDataBundle = self
            .client
            .get(format!("{base}/bundle"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        import_sync_bundle(&self.db, &bundle)
    }

    fn peer_base_url(&self, peer_id: &str) -> FlopyResult<String> {
        let map = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = map.get(peer_id) {
            return Ok(format!("http://{}:{}", entry.peer.ip, entry.peer.port));
        }
        if peer_id.contains(':') {
            return Ok(format!("http://{}", peer_id.trim()));
        }
        Err(FlopyError::Internal(format!("LAN peer not found: {peer_id}")))
    }

    fn record_beacon(&self, beacon: SyncBeacon, ip: IpAddr) {
        if beacon.magic != SYNC_MAGIC || beacon.device_id == self.device_id || beacon.http_port == 0 {
            return;
        }
        let ip_str = ip.to_string();
        let peer = SyncPeer {
            device_id: beacon.device_id.clone(),
            device_name: beacon.device_name,
            platform: beacon.platform,
            ip: ip_str,
            port: beacon.http_port,
            current_track_title: beacon.current_track_title,
            current_artist: beacon.current_artist,
            is_playing: beacon.is_playing,
            last_seen_ms: now_epoch_ms(),
            has_account: beacon.has_account,
            candidate_ips: beacon.candidate_ips,
        };
        let mut map = self.peers.lock().unwrap_or_else(|e| e.into_inner());
        let manual = map.get(&beacon.device_id).is_some_and(|e| e.manual);
        map.insert(beacon.device_id, PeerEntry { peer, manual });
    }

    fn build_beacon(&self) -> SyncBeacon {
        let snap = (self.snapshot_provider)();
        let name = self
            .device_name
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        SyncBeacon {
            magic: SYNC_MAGIC.to_string(),
            device_id: self.device_id.clone(),
            device_name: name,
            platform: self.platform.clone(),
            http_port: self.http_port,
            current_track_title: snap.current_track_title,
            current_artist: snap.current_artist,
            is_playing: snap.is_playing,
            has_account: self.current_account_session().is_some(),
            candidate_ips: detect_local_ipv4_candidates(),
        }
    }
}

impl Drop for LanSyncService {
    fn drop(&mut self) {
        let _ = self.shutdown_tx.send(true);
    }
}

pub fn stable_device_id(platform: &str, db_path: &std::path::Path) -> String {
    use sha1::{Digest, Sha1};
    use std::fmt::Write as _;

    let host = std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "device".to_string());
    let input = format!("{platform}|{host}|{}", db_path.display());
    let digest = Sha1::digest(input.as_bytes());
    let mut hex = String::with_capacity(16);
    for byte in digest.iter().take(8) {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}

fn is_vpn_or_virtual_iface_name(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    const BAD_NAMES: &[&str] = &[
        "tun",
        "tap",
        "utun",
        "wg",
        "wireguard",
        "tailscale",
        "zerotier",
        "vethernet",
        "hyper-v",
        "wsl",
        "docker",
        "vmnet",
        "vbox",
        "hamachi",
        "radmin",
        "openvpn",
        "clash",
        "nekoray",
        "sing-box",
        "amnezia",
        "proton",
        "nordlynx",
        "mullvad",
        "loopback",
    ];
    BAD_NAMES.iter().any(|k| low.contains(k))
}

pub fn lan_ipv4_priority(ip: Ipv4Addr) -> Option<u8> {
    if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast() {
        return None;
    }
    let [a, b, _, _] = ip.octets();
    // Filter CGNAT (100.64.0.0/10) and VPN TUN / benchmark ranges (198.18.0.0/15, e.g. 198.18.0.1).
    if (a == 100 && (64..=127).contains(&b)) || (a == 198 && (b == 18 || b == 19)) {
        return None;
    }
    if a == 192 && b == 168 {
        Some(3)
    } else if a == 10 {
        Some(2)
    } else if a == 172 && (16..=31).contains(&b) {
        Some(1)
    } else {
        None
    }
}

fn detect_local_ipv4_entries() -> Vec<(u8, Ipv4Addr, Option<Ipv4Addr>)> {
    let Ok(ifaces) = if_addrs::get_if_addrs() else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for iface in ifaces {
        if iface.is_loopback() || is_vpn_or_virtual_iface_name(&iface.name) {
            continue;
        }
        if let if_addrs::IfAddr::V4(v4) = iface.addr {
            if let Some(prio) = lan_ipv4_priority(v4.ip) {
                let bcast = match v4.broadcast {
                    Some(b) => Some(b),
                    None => {
                        let mask = u32::from(v4.netmask);
                        if mask != 0 && mask != u32::MAX {
                            Some(Ipv4Addr::from(u32::from(v4.ip) | !mask))
                        } else {
                            None
                        }
                    }
                };
                entries.push((prio, v4.ip, bcast));
            }
        }
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    entries
}

fn detect_local_ipv4_candidates() -> Vec<String> {
    let mut out = Vec::new();
    for (_, ip, _) in detect_local_ipv4_entries() {
        let s = ip.to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

fn detect_primary_local_ip() -> Option<String> {
    if let Some((_, ip, _)) = detect_local_ipv4_entries().into_iter().next() {
        return Some(ip.to_string());
    }
    let sock = StdUdpSocket::bind(("0.0.0.0", 0)).ok()?;
    sock.connect(("8.8.8.8", 80)).ok()?;
    let addr = sock.local_addr().ok()?;
    match addr.ip() {
        IpAddr::V4(v4) if lan_ipv4_priority(v4).is_some() => Some(v4.to_string()),
        _ => None,
    }
}

fn generate_pair_code() -> String {
    let seed = (now_epoch_ms() as u64).wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
    let num = ((seed >> 16) % 900_000) + 100_000;
    num.to_string()
}

fn render_qr_svg(data: &str) -> String {
    match QrCode::new(data.as_bytes()) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(200, 200)
            .quiet_zone(true)
            .dark_color(svg::Color("#111111"))
            .light_color(svg::Color("#FFFFFF"))
            .build(),
        Err(_) => String::new(),
    }
}

async fn run_udp_discovery(service: Arc<LanSyncService>, mut shutdown: watch::Receiver<bool>) {
    let std_sock = match StdUdpSocket::bind(("0.0.0.0", SYNC_DISCOVERY_PORT)) {
        Ok(s) => s,
        Err(_) => match StdUdpSocket::bind(("0.0.0.0", 0)) {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!("LAN UDP discovery bind failed: {e}");
                return;
            }
        },
    };
    let _ = std_sock.set_broadcast(true);
    if std_sock.set_nonblocking(true).is_err() {
        return;
    }
    let Ok(sock) = UdpSocket::from_std(std_sock) else {
        return;
    };

    let global_broadcast = SocketAddr::from(([255, 255, 255, 255], SYNC_DISCOVERY_PORT));
    let mut interval = tokio::time::interval(Duration::from_millis(2200));
    let mut buf = [0u8; 4096];

    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    break;
                }
            }
            _ = interval.tick() => {
                let beacon = service.build_beacon();
                if let Ok(bytes) = serde_json::to_vec(&beacon) {
                    let mut targets: Vec<SocketAddr> = Vec::new();
                    for (_, _, bcast) in detect_local_ipv4_entries() {
                        if let Some(b) = bcast {
                            let addr = SocketAddr::from((b, SYNC_DISCOVERY_PORT));
                            if !targets.contains(&addr) {
                                targets.push(addr);
                            }
                        }
                    }
                    targets.push(global_broadcast);
                    for target in targets {
                        let _ = sock.send_to(&bytes, target).await;
                    }
                }
            }
            recv = sock.recv_from(&mut buf) => {
                if let Ok((len, addr)) = recv {
                    if let Ok(beacon) = serde_json::from_slice::<SyncBeacon>(&buf[..len]) {
                        service.record_beacon(beacon, addr.ip());
                    }
                }
            }
        }
    }
}

async fn handle_http_connection(
    mut stream: TcpStream,
    service: Arc<LanSyncService>,
    on_handoff: HandoffCallback,
    on_bundle_applied: BundleAppliedCallback,
) -> std::io::Result<()> {
    let mut raw = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let header_end = loop {
        let read_res = tokio::time::timeout(Duration::from_secs(5), stream.read(&mut tmp)).await;
        let n = match read_res {
            Ok(Ok(0)) | Err(_) => return Ok(()),
            Ok(Ok(n)) => n,
            Ok(Err(e)) => return Err(e),
        };
        raw.extend_from_slice(&tmp[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if raw.len() > 64 * 1024 {
            write_json_response(&mut stream, 400, "Bad Request", b"{}").await?;
            return Ok(());
        }
    };

    let header_str = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = header_str.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_uppercase();
    let path = parts.next().unwrap_or("/");
    let path_clean = path.split('?').next().unwrap_or(path).to_string();

    let mut content_length: usize = 0;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                content_length = v.trim().parse::<usize>().unwrap_or(0);
            }
        }
    }
    if content_length > MAX_HTTP_BODY_BYTES {
        write_json_response(&mut stream, 413, "Payload Too Large", b"{}").await?;
        return Ok(());
    }

    let body_start = header_end + 4;
    while raw.len() < body_start + content_length {
        let read_res = tokio::time::timeout(Duration::from_secs(8), stream.read(&mut tmp)).await;
        match read_res {
            Ok(Ok(0)) | Err(_) => break,
            Ok(Ok(n)) => raw.extend_from_slice(&tmp[..n]),
            Ok(Err(e)) => return Err(e),
        }
    }
    let body_end = (body_start + content_length).min(raw.len());
    let body = &raw[body_start..body_end];

    match (method.as_str(), path_clean.as_str()) {
        ("GET", "/status") => {
            let info = service.local_info();
            let json = serde_json::to_vec(&info).unwrap_or_else(|_| b"{}".to_vec());
            write_json_response(&mut stream, 200, "OK", &json).await?;
        }
        ("GET", "/handoff") => {
            let snap = (service.snapshot_provider)();
            let json = serde_json::to_vec(&snap.playback).unwrap_or_else(|_| b"null".to_vec());
            write_json_response(&mut stream, 200, "OK", &json).await?;
        }
        ("POST", "/handoff") => match serde_json::from_slice::<SyncPlaybackPayload>(body) {
            Ok(payload) => {
                (on_handoff)(payload);
                write_json_response(&mut stream, 200, "OK", br#"{"ok":true}"#).await?;
            }
            Err(_) => {
                write_json_response(&mut stream, 400, "Bad Request", br#"{"error":"invalid handoff"}"#)
                    .await?;
            }
        },
        ("GET", "/bundle") => match export_sync_bundle(&service.db) {
            Ok(bundle) => {
                let json = serde_json::to_vec(&bundle).unwrap_or_else(|_| b"{}".to_vec());
                write_json_response(&mut stream, 200, "OK", &json).await?;
            }
            Err(_) => {
                write_json_response(&mut stream, 500, "Internal Server Error", br#"{"error":"export failed"}"#)
                    .await?;
            }
        },
        ("POST", "/bundle") => match serde_json::from_slice::<SyncDataBundle>(body) {
            Ok(bundle) => match import_sync_bundle(&service.db, &bundle) {
                Ok(summary) => {
                    (on_bundle_applied)(summary.clone());
                    let json = serde_json::to_vec(&summary).unwrap_or_else(|_| b"{}".to_vec());
                    write_json_response(&mut stream, 200, "OK", &json).await?;
                }
                Err(_) => {
                    write_json_response(&mut stream, 500, "Internal Server Error", br#"{"error":"import failed"}"#)
                        .await?;
                }
            },
            Err(_) => {
                write_json_response(&mut stream, 400, "Bad Request", br#"{"error":"invalid bundle"}"#)
                    .await?;
            }
        },
        ("POST", "/pair/claim") => match serde_json::from_slice::<PairClaimRequest>(body) {
            Ok(req) => {
                if !service.verify_pair_code(&req.code) {
                    write_json_response(&mut stream, 403, "Forbidden", br#"{"error":"invalid or expired code"}"#)
                        .await?;
                } else {
                    if !req.device_id.is_empty() && req.device_id != service.device_id && req.port > 0 {
                        let remote_ip = stream
                            .peer_addr()
                            .map(|a| a.ip().to_string())
                            .unwrap_or(req.ip.clone());
                        let peer = SyncPeer {
                            device_id: req.device_id,
                            device_name: req.device_name,
                            platform: req.platform,
                            ip: remote_ip,
                            port: req.port,
                            current_track_title: None,
                            current_artist: None,
                            is_playing: false,
                            last_seen_ms: now_epoch_ms(),
                            has_account: false,
                            candidate_ips: if req.ip.is_empty() { vec![] } else { vec![req.ip] },
                        };
                        let mut map = service.peers.lock().unwrap_or_else(|e| e.into_inner());
                        map.insert(peer.device_id.clone(), PeerEntry { peer, manual: true });
                    }
                    let resp = PairClaimResponse {
                        peer: service.local_info(),
                        session: service.current_account_session(),
                    };
                    let json = serde_json::to_vec(&resp).unwrap_or_else(|_| b"{}".to_vec());
                    write_json_response(&mut stream, 200, "OK", &json).await?;
                }
            }
            Err(_) => {
                write_json_response(&mut stream, 400, "Bad Request", br#"{"error":"invalid pair claim"}"#)
                    .await?;
            }
        },
        ("POST", "/auth/share") => match serde_json::from_slice::<AccountSession>(body) {
            Ok(sess) if sess.is_authenticated() => {
                service.apply_received_session(sess);
                write_json_response(&mut stream, 200, "OK", br#"{"ok":true}"#).await?;
            }
            _ => {
                write_json_response(&mut stream, 400, "Bad Request", br#"{"error":"invalid session"}"#)
                    .await?;
            }
        },
        _ => {
            write_json_response(&mut stream, 404, "Not Found", br#"{"error":"not found"}"#).await?;
        }
    }
    Ok(())
}

async fn write_json_response(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    body: &[u8],
) -> std::io::Result<()> {
    let head = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body).await?;
    stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_vpn_tun_and_prefers_lan_ranges() {
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(198, 18, 0, 1)), None);
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(198, 19, 12, 34)), None);
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(100, 64, 1, 2)), None);
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(169, 254, 10, 2)), None);
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(127, 0, 0, 1)), None);
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(192, 168, 1, 42)), Some(3));
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(10, 0, 0, 5)), Some(2));
        assert_eq!(lan_ipv4_priority(Ipv4Addr::new(172, 20, 1, 9)), Some(1));
    }

    #[test]
    fn generates_qr_svg_for_pairing_link() {
        let svg = render_qr_svg("flopytubem://pair?ip=192.168.1.42&port=44883&code=123456");
        assert!(svg.contains("<svg"));
        assert!(svg.contains("</svg>"));
    }
}
