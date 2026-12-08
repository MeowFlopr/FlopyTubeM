use std::sync::{Arc, Mutex as StdMutex};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use flopy_audio::{PlaybackEngine, PlaybackEventSink, PlaybackPositionPayload, PlaybackStatePayload};
use flopy_core::db::{FlopyDatabase, now_epoch_ms};
use flopy_core::innertube::InnerTubeClient;
use flopy_core::models::{
    AppIconStyle, CloseBehavior, PlaybackStatus, SurfaceStyle, ThemeMode, Track, UserPreferences,
};
use flopy_core::sync::{LanSyncService, SyncLocalSnapshot, SyncPlaybackPayload};
use tauri::image::Image;
use tauri::utils::config::WindowEffectsConfig;
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::RwLock;

use crate::botguard::DesktopPoTokenProvider;
use crate::media_proxy::VideoProxyCache;

pub const CLOSE_ASK: u8 = 0;
pub const CLOSE_EXIT: u8 = 1;
pub const CLOSE_TRAY: u8 = 2;

const ICON_AURORA: &[u8] = include_bytes!("../icons/variants/aurora.png");
const ICON_VINYL: &[u8] = include_bytes!("../icons/variants/vinyl.png");
const ICON_EXPRESSIVE: &[u8] = include_bytes!("../icons/variants/expressive.png");
const ICON_FROST: &[u8] = include_bytes!("../icons/variants/frost.png");

pub fn close_behavior_to_u8(behavior: CloseBehavior) -> u8 {
    match behavior {
        CloseBehavior::Ask => CLOSE_ASK,
        CloseBehavior::Exit => CLOSE_EXIT,
        CloseBehavior::Tray => CLOSE_TRAY,
    }
}

pub struct AppState {
    pub db: FlopyDatabase,
    pub innertube: InnerTubeClient,
    pub engine: PlaybackEngine,
    pub botguard: Arc<DesktopPoTokenProvider>,
    pub prefs: RwLock<UserPreferences>,
    pub close_behavior: AtomicU8,
    pub is_exiting: AtomicBool,
    pub rt: tokio::runtime::Handle,
    pub video_proxy_base: String,
    pub video_proxy_token: String,
    pub video_proxy: VideoProxyCache,
    pub lan_sync: Arc<LanSyncService>,
}

impl AppState {
    pub fn sync_close_behavior(&self, behavior: CloseBehavior) {
        self.close_behavior
            .store(close_behavior_to_u8(behavior), Ordering::Release);
    }
}

pub struct TauriPlaybackSink {
    app: AppHandle,
    sync_snapshot: Arc<StdMutex<SyncLocalSnapshot>>,
}

impl TauriPlaybackSink {
    pub fn new(app: AppHandle, sync_snapshot: Arc<StdMutex<SyncLocalSnapshot>>) -> Self {
        Self { app, sync_snapshot }
    }
}

impl PlaybackEventSink for TauriPlaybackSink {
    fn on_state_changed(&self, state: PlaybackStatePayload) {
        {
            let mut snap = self.sync_snapshot.lock().unwrap_or_else(|e| e.into_inner());
            snap.current_track_title = state.current_track.as_ref().map(|t| t.title.clone());
            snap.current_artist = state.current_track.as_ref().map(|t| {
                let joined: Vec<&str> = t.artists.iter().map(|a| a.name.as_str()).collect();
                if joined.is_empty() {
                    "Unknown Artist".to_string()
                } else {
                    joined.join(", ")
                }
            });
            snap.is_playing = state.status == PlaybackStatus::Playing;
            snap.playback = if state.queue.is_empty() {
                None
            } else {
                Some(SyncPlaybackPayload {
                    queue: state.queue.clone(),
                    current_index: state.current_index,
                    position_ms: state.position_ms,
                    is_playing: state.status == PlaybackStatus::Playing,
                    queue_source: state.queue_source.clone(),
                    sent_at_ms: now_epoch_ms(),
                })
            };
        }
        let _ = self.app.emit("flopy://playback-state", state);
    }

    fn on_position_tick(&self, tick: PlaybackPositionPayload) {
        {
            let mut snap = self.sync_snapshot.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref mut pb) = snap.playback {
                pb.position_ms = tick.position_ms;
                pb.sent_at_ms = now_epoch_ms();
            }
        }
        let _ = self.app.emit("flopy://playback-pos", tick);
    }

    fn on_track_started(&self, track: Track) {
        let _ = self.app.emit("flopy://track-started", track);
    }
}

pub fn apply_window_effects(app: &AppHandle, prefs: &UserPreferences) {
    for label in ["main", "mini"] {
        let Some(window) = app.get_webview_window(label) else {
            continue;
        };
        if prefs.surface_style == SurfaceStyle::LiquidGlass
            && prefs.window_mica
            && prefs.theme_mode != ThemeMode::Amoled
        {
            let cfg = EffectsBuilder::new()
                .effects([Effect::Acrylic, Effect::Mica])
                .state(EffectState::Active)
                .build();
            let _ = window.set_effects(Some(cfg));
        } else {
            let _ = window.set_effects(None::<WindowEffectsConfig>);
        }
    }
}

pub fn apply_app_icon(app: &AppHandle, prefs: &UserPreferences) {
    let variant = match prefs.app_icon {
        AppIconStyle::AutoTheme => {
            if prefs.winter_theme {
                ICON_FROST
            } else if prefs.surface_style == SurfaceStyle::LiquidGlass {
                ICON_AURORA
            } else {
                ICON_EXPRESSIVE
            }
        }
        AppIconStyle::AuroraGlass => ICON_AURORA,
        AppIconStyle::VinylStudio => ICON_VINYL,
        AppIconStyle::M3Expressive => ICON_EXPRESSIVE,
        AppIconStyle::ArcticFrost => ICON_FROST,
    };

    let Ok(img) = Image::from_bytes(variant) else {
        return;
    };
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_icon(img.clone());
    }
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.set_icon(img.clone());
    }
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_icon(Some(img));
    }
}
