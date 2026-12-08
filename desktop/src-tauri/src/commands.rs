use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use flopy_audio::{PlaybackEngine, PlaybackStatePayload};
use flopy_core::db::now_epoch_ms;
use flopy_core::models::PlaybackStatus;
use flopy_core::sync::{
    PairClaimResult, PairingInfo, SyncBundleSummary, SyncPeer, SyncPlaybackPayload,
};
use flopy_audio::stream_source::prune_audio_cache;
use flopy_core::innertube::auth;
use flopy_core::innertube::client::InnerTubeClient;
use flopy_core::lyrics;
use flopy_core::models::{
    AccountSession, ArtistDetail, CloseBehavior, DownloadFormat, DownloadedTrack, EqSettings,
    HomePage, LikeStatus, ListeningStats, LocalPlaylistSummary, LyricsData, LyricsProvider,
    LyricsSourceOption, MediaItem, PlaylistDetail, ProxyConfig, SearchFilter, SearchPage,
    StartupResumeInfo, Track, UserPreferences,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::auth_window;
use crate::state::{AppState, apply_app_icon, apply_window_effects};

fn err_str<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub preferences: UserPreferences,
    pub session: AccountSession,
    pub playback_state: PlaybackStatePayload,
    pub output_devices: Vec<String>,
    pub cache_size_bytes: u64,
    pub default_download_dir: String,
}

#[tauri::command]
pub async fn get_bootstrap_state(state: State<'_, AppState>) -> Result<BootstrapPayload, String> {
    let preferences = state.prefs.read().await.clone();
    let session = state.innertube.session().await;
    let playback_state = state.engine.snapshot().await;
    let default_download_dir = default_downloads_path().to_string_lossy().into_owned();
    Ok(BootstrapPayload {
        preferences,
        session,
        playback_state,
        output_devices: Vec::new(),
        cache_size_bytes: 0,
        default_download_dir,
    })
}

#[tauri::command]
pub async fn save_preferences(
    prefs: UserPreferences,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UserPreferences, String> {
    let prev = state.prefs.read().await.clone();
    let mut normalized = prefs.clone();
    normalized.close_to_tray = normalized.close_behavior == CloseBehavior::Tray;
    state.db.save_preferences(&normalized).map_err(err_str)?;

    if prev.proxy != prefs.proxy {
        state
            .innertube
            .set_proxy(prefs.proxy.clone())
            .await
            .map_err(err_str)?;
        state
            .botguard
            .update_http_client(&prefs.proxy)
            .await
            .map_err(err_str)?;
    }

    if prev.content_language != prefs.content_language
        || prev.content_country != prefs.content_country
    {
        state
            .innertube
            .set_content_locale(prefs.content_language.clone(), prefs.content_country.clone())
            .await;
    }

    if prev.audio_quality != normalized.audio_quality
        || prev.volume_normalization != normalized.volume_normalization
        || prev.output_device_name != normalized.output_device_name
        || prev.cache_max_mb != normalized.cache_max_mb
        || prev.cache_audio_mode != normalized.cache_audio_mode
        || prev.crossfade_seconds != normalized.crossfade_seconds
        || prev.gapless_enabled != normalized.gapless_enabled
    {
        state
            .engine
            .set_audio_preferences(
                normalized.audio_quality,
                normalized.volume_normalization,
                normalized.output_device_name.clone(),
                normalized.cache_max_mb,
                normalized.cache_audio_mode,
                normalized.crossfade_seconds,
                normalized.gapless_enabled,
            )
            .await;
    }

    if prev.cache_max_mb > normalized.cache_max_mb && normalized.cache_max_mb > 0 {
        let max_bytes = (normalized.cache_max_mb as u64).saturating_mul(1024 * 1024);
        state.rt.spawn(async move {
            prune_audio_cache(max_bytes).await;
        });
    }

    if prev.autoplay_radio != normalized.autoplay_radio {
        state.engine.set_autoplay_radio(normalized.autoplay_radio).await;
    }
    if prev.eq != normalized.eq {
        state.engine.set_eq_settings(normalized.eq.clone()).await;
    }

    if prev.surface_style != normalized.surface_style
        || prev.window_mica != normalized.window_mica
        || prev.theme_mode != normalized.theme_mode
    {
        apply_window_effects(&app, &normalized);
    }
    if prev.app_icon != normalized.app_icon
        || prev.winter_theme != normalized.winter_theme
        || prev.surface_style != normalized.surface_style
    {
        apply_app_icon(&app, &normalized);
    }
    if prev.close_behavior != normalized.close_behavior {
        state.sync_close_behavior(normalized.close_behavior);
    }
    *state.prefs.write().await = normalized.clone();
    Ok(normalized)
}

#[tauri::command]
pub async fn test_proxy_connection(proxy: ProxyConfig) -> Result<String, String> {
    let probe = InnerTubeClient::new(proxy, "en".to_string(), "US".to_string()).map_err(err_str)?;
    probe.test_connectivity().await.map_err(err_str)
}

#[tauri::command]
pub async fn clear_app_cache(state: State<'_, AppState>) -> Result<u64, String> {
    let _ = state.db.clear_lyrics_cache();
    let mut cleared = 0u64;
    for dir in app_cache_dirs() {
        if dir.exists() {
            cleared += dir_size_bytes(&dir);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    Ok(cleared)
}

#[tauri::command]
pub async fn clear_lyrics_cache_only(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_lyrics_cache().map_err(err_str)
}

#[tauri::command]
pub async fn open_cache_folder() -> Result<(), String> {
    if let Some(root) = dirs_cache_root() {
        let _ = tokio::fs::create_dir_all(&root).await;
        #[cfg(windows)]
        {
            let _ = std::process::Command::new("explorer").arg(&root).spawn();
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn resolve_artist_by_name(
    name: String,
    track_id: Option<String>,
    track_title: Option<String>,
    state: State<'_, AppState>,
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

    // 1. Resolve directly from the track's watch/next metadata so homonymous artists never collide.
    if let Some(tid) = track_id.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        if let Ok(next) = state.innertube.get_next_queue(tid, None, None).await {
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

    // 2. Fall back to searching the specific track "{artist} {title}" in Songs/All.
    if let Some(title) = track_title
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let query = format!("{clean} {title}");
        for filter in [SearchFilter::Songs, SearchFilter::All] {
            if let Ok(page) = state.innertube.search(&query, filter, None).await {
                let tid_opt = track_id.as_deref().map(str::trim).filter(|s| !s.is_empty());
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

    // 3. Last resort: artist search by name, preferring an exact case-insensitive name match.
    let page = state
        .innertube
        .search(clean, SearchFilter::Artists, None)
        .await
        .map_err(err_str)?;
    let exact = page.items.iter().find_map(|item| {
        if let MediaItem::Artist {
            browse_id, title, ..
        } = item
            && title.trim().to_lowercase() == clean_low
        {
            Some(browse_id.clone())
        } else {
            None
        }
    });
    if exact.is_some() {
        return Ok(exact);
    }
    let found = page.items.into_iter().find_map(|item| {
        if let MediaItem::Artist { browse_id, .. } = item {
            Some(browse_id)
        } else {
            None
        }
    });
    Ok(found)
}

#[tauri::command]
pub async fn get_home(
    continuation: Option<String>,
    state: State<'_, AppState>,
) -> Result<HomePage, String> {
    state
        .innertube
        .get_home(continuation.as_deref())
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_explore(state: State<'_, AppState>) -> Result<HomePage, String> {
    state.innertube.get_explore().await.map_err(err_str)
}

#[tauri::command]
pub async fn get_search(
    query: String,
    filter: SearchFilter,
    continuation: Option<String>,
    state: State<'_, AppState>,
) -> Result<SearchPage, String> {
    if continuation.is_none() && !query.trim().is_empty() {
        let _ = state.db.record_search_query(&query);
    }
    state
        .innertube
        .search(&query, filter, continuation.as_deref())
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_search_suggestions(
    query: String,
    state: State<'_, AppState>,
) -> Result<Vec<String>, String> {
    state
        .innertube
        .get_search_suggestions(&query)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_search_history(state: State<'_, AppState>) -> Result<Vec<String>, String> {
    state.db.get_search_history(20).map_err(err_str)
}

#[tauri::command]
pub async fn delete_search_history_item(
    query: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.delete_search_query(&query).map_err(err_str)
}

#[tauri::command]
pub async fn clear_search_history(state: State<'_, AppState>) -> Result<(), String> {
    state.db.clear_search_history().map_err(err_str)
}

#[tauri::command]
pub async fn get_playlist(
    browse_id: String,
    continuation: Option<String>,
    state: State<'_, AppState>,
) -> Result<PlaylistDetail, String> {
    state
        .innertube
        .get_playlist_or_album(&browse_id, continuation.as_deref())
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_artist(
    browse_id: String,
    state: State<'_, AppState>,
) -> Result<ArtistDetail, String> {
    state.innertube.get_artist(&browse_id).await.map_err(err_str)
}

#[tauri::command]
pub async fn get_library_playlists(state: State<'_, AppState>) -> Result<HomePage, String> {
    if !state.innertube.session().await.is_authenticated() {
        return Ok(HomePage {
            sections: Vec::new(),
            continuation: None,
        });
    }
    state
        .innertube
        .get_library_section("FEmusic_liked_playlists", None)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_liked_songs(state: State<'_, AppState>) -> Result<Vec<Track>, String> {
    let mut tracks = state.db.get_liked_tracks().map_err(err_str)?;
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
    Ok(tracks)
}

#[tauri::command]
pub async fn get_history(state: State<'_, AppState>) -> Result<Vec<Track>, String> {
    state.db.get_history(100).map_err(err_str)
}

#[tauri::command]
pub async fn get_local_playlists(
    state: State<'_, AppState>,
) -> Result<Vec<LocalPlaylistSummary>, String> {
    state.db.get_playlists().map_err(err_str)
}

#[tauri::command]
pub async fn create_local_playlist(
    title: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    state.db.create_playlist(&title, None).map_err(err_str)
}

#[tauri::command]
pub async fn delete_local_playlist(
    playlist_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.db.delete_playlist(&playlist_id).map_err(err_str)
}

#[tauri::command]
pub async fn get_local_playlist_tracks(
    playlist_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<Track>, String> {
    state.db.get_playlist_tracks(&playlist_id).map_err(err_str)
}

#[tauri::command]
pub async fn add_track_to_local_playlist(
    playlist_id: String,
    track: Track,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .add_track_to_playlist(&playlist_id, &track)
        .map_err(err_str)
}

#[tauri::command]
pub async fn remove_track_from_local_playlist(
    playlist_id: String,
    track_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .db
        .remove_track_from_playlist(&playlist_id, &track_id)
        .map_err(err_str)
}

#[tauri::command]
pub async fn toggle_like_track(track: Track, state: State<'_, AppState>) -> Result<bool, String> {
    let liked = state.db.toggle_like(&track).map_err(err_str)?;
    if state.innertube.session().await.is_authenticated() {
        let status = if liked {
            LikeStatus::Like
        } else {
            LikeStatus::None
        };
        let _ = state.innertube.set_like_status(&track.id, status).await;
    }
    Ok(liked)
}

#[tauri::command]
pub async fn set_like_track(
    track: Track,
    liked: bool,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    let saved = state.db.set_like(&track, liked).map_err(err_str)?;
    if state.innertube.session().await.is_authenticated() {
        let status = if saved {
            LikeStatus::Like
        } else {
            LikeStatus::None
        };
        let _ = state.innertube.set_like_status(&track.id, status).await;
    }
    Ok(saved)
}

#[tauri::command]
pub async fn get_listening_stats(
    day_start_ms: i64,
    week_start_ms: i64,
    month_start_ms: i64,
    state: State<'_, AppState>,
) -> Result<ListeningStats, String> {
    state
        .db
        .get_listening_stats(day_start_ms, week_start_ms, month_start_ms)
        .map_err(err_str)
}

#[tauri::command]
pub async fn get_startup_resume_info(
    state: State<'_, AppState>,
) -> Result<StartupResumeInfo, String> {
    let last_local = state.db.get_last_playback_state().map_err(err_str)?;
    let mut account_recent = None;
    if state.innertube.session().await.is_authenticated()
        && let Ok(hist) = state
            .innertube
            .get_library_section("FEmusic_history", None)
            .await
    {
        let first_remote = hist.sections.into_iter().flat_map(|s| s.items).find_map(|item| {
            if let flopy_core::models::MediaItem::Song { track } = item {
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
    Ok(StartupResumeInfo {
        last_local,
        account_recent,
    })
}

#[tauri::command]
pub async fn get_account_history(state: State<'_, AppState>) -> Result<Vec<Track>, String> {
    if !state.innertube.session().await.is_authenticated() {
        return Ok(Vec::new());
    }
    let page = state
        .innertube
        .get_library_section("FEmusic_history", None)
        .await
        .map_err(err_str)?;
    let mut tracks = Vec::new();
    for sec in page.sections {
        for item in sec.items {
            if let flopy_core::models::MediaItem::Song { track } = item {
                tracks.push(track);
            }
        }
    }
    Ok(tracks)
}

#[tauri::command]
pub async fn play_track_at(
    track: Track,
    context_queue: Vec<Track>,
    position_ms: u64,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .play_track_at(track, context_queue, position_ms)
        .await;
    Ok(())
}

#[tauri::command]
pub async fn finalize_exit(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    state
        .is_exiting
        .store(true, std::sync::atomic::Ordering::Release);
    if let Some(auth_win) = app.get_webview_window(auth_window::AUTH_WINDOW_LABEL) {
        let _ = auth_win.destroy();
    }
    state.engine.stop().await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
pub async fn play_track(
    track: Track,
    context_queue: Vec<Track>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.play_track(track, context_queue).await;
    Ok(())
}

#[tauri::command]
pub async fn start_radio(track: Track, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.start_radio(track).await;
    Ok(())
}

#[tauri::command]
pub async fn set_sleep_timer(
    minutes: Option<u32>,
    after_current_track: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .engine
        .set_sleep_timer(minutes, after_current_track)
        .await;
    Ok(())
}

#[tauri::command]
pub async fn play_queue_item(index: usize, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.play_queue_item(index).await;
    Ok(())
}

#[tauri::command]
pub async fn play_next_in_queue(track: Track, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.play_next_in_queue(track).await;
    Ok(())
}

#[tauri::command]
pub async fn add_to_queue_end(track: Track, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.add_to_queue_end(track).await;
    Ok(())
}

#[tauri::command]
pub async fn remove_from_queue(index: usize, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.remove_from_queue(index).await;
    Ok(())
}

#[tauri::command]
pub async fn move_queue_item(
    from_index: usize,
    to_index: usize,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.move_queue_item(from_index, to_index).await;
    Ok(())
}

#[tauri::command]
pub async fn clear_inactive_queue(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.clear_inactive_queue().await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_play_pause(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.toggle_play_pause().await;
    Ok(())
}

#[tauri::command]
pub async fn skip_next(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.skip_next().await;
    Ok(())
}

#[tauri::command]
pub async fn skip_previous(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.skip_previous().await;
    Ok(())
}

#[tauri::command]
pub async fn seek_to(position_ms: u64, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.seek_to(position_ms).await;
    Ok(())
}

#[tauri::command]
pub async fn set_volume(volume: f32, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.set_volume(volume).await;
    Ok(())
}

#[tauri::command]
pub async fn toggle_shuffle(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.toggle_shuffle().await;
    Ok(())
}

#[tauri::command]
pub async fn cycle_repeat_mode(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.cycle_repeat_mode().await;
    Ok(())
}

#[tauri::command]
pub async fn get_lyrics(
    track: Track,
    force_refresh: Option<bool>,
    provider: Option<LyricsProvider>,
    state: State<'_, AppState>,
) -> Result<LyricsData, String> {
    let prefs = state.prefs.read().await.clone();
    Ok(lyrics::resolve_lyrics_for_request(
        &state.innertube,
        &state.db,
        &track,
        provider.unwrap_or(LyricsProvider::Auto),
        force_refresh.unwrap_or(false),
        &prefs,
    )
    .await)
}

#[tauri::command]
pub async fn get_lyrics_sources(
    track_id: String,
    state: State<'_, AppState>,
) -> Result<Vec<LyricsSourceOption>, String> {
    state
        .db
        .list_cached_lyrics_providers(&track_id)
        .map_err(err_str)
}

#[tauri::command]
pub async fn list_audio_devices() -> Vec<String> {
    tokio::task::spawn_blocking(flopy_audio::list_output_devices)
        .await
        .unwrap_or_default()
}

#[tauri::command]
pub async fn get_cache_size_bytes() -> u64 {
    tokio::task::spawn_blocking(compute_cache_dir_size)
        .await
        .unwrap_or(0)
}

#[tauri::command]
pub async fn open_auth_window(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let proxy = state.prefs.read().await.proxy.clone();
    auth_window::open_ytm_auth_window(app, proxy).await
}

#[tauri::command]
pub async fn resolve_close_prompt(
    behavior: CloseBehavior,
    remember: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<UserPreferences, String> {
    let updated_prefs = {
        let mut prefs = state.prefs.write().await;
        if remember {
            prefs.close_behavior = behavior;
            prefs.close_to_tray = behavior == CloseBehavior::Tray;
            state.db.save_preferences(&prefs).map_err(err_str)?;
            state.sync_close_behavior(behavior);
        }
        prefs.clone()
    };

    match behavior {
        CloseBehavior::Tray => {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.hide();
            }
        }
        CloseBehavior::Exit => {
            if let Some(auth_win) = app.get_webview_window(auth_window::AUTH_WINDOW_LABEL) {
                let _ = auth_win.destroy();
            }
            state.engine.stop().await;
            app.exit(0);
        }
        CloseBehavior::Ask => {}
    }

    Ok(updated_prefs)
}

#[tauri::command]
pub async fn import_auth_token(
    raw_input: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AccountSession, String> {
    let session = auth::decode_session_transfer_token(&raw_input)
        .ok_or_else(|| "Invalid FLOPYM1 token or YouTube Music Cookie string".to_string())?;
    state.innertube.update_session(session).await;
    let _ = state.innertube.verify_account_profile().await;
    let updated = state.innertube.session().await;
    state.db.save_session(&updated).map_err(err_str)?;
    let _ = app.emit("flopy://session-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub async fn export_auth_token(state: State<'_, AppState>) -> Result<String, String> {
    let session = state.innertube.session().await;
    if !session.is_authenticated() {
        return Err("Not signed in".to_string());
    }
    auth::encode_session_transfer_token(&session)
        .ok_or_else(|| "Failed to encode transfer token".to_string())
}

#[tauri::command]
pub async fn logout_account(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AccountSession, String> {
    state.innertube.clear_session().await;
    state.db.clear_session().map_err(err_str)?;
    let updated = state.innertube.session().await;
    let _ = app.emit("flopy://session-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn botguard_ready(state: State<'_, AppState>) {
    state.botguard.mark_ready();
}

#[tauri::command]
pub fn botguard_submit_result(
    request_id: u64,
    ok: bool,
    payload: String,
    state: State<'_, AppState>,
) {
    state.botguard.submit_result(request_id, ok, payload);
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoClipInfo {
    pub stream_url: String,
    pub quality_label: String,
    pub width: u32,
    pub height: u32,
}

#[tauri::command]
pub async fn get_video_clip_url(
    video_id: String,
    force_refresh: Option<bool>,
    state: State<'_, AppState>,
) -> Result<VideoClipInfo, String> {
    if force_refresh.unwrap_or(false) {
        state.video_proxy.invalidate(&video_id).await;
    }
    let resolved = state.video_proxy.get_or_resolve(&video_id).await?;
    let stream_url = format!(
        "{}/video/{}?token={}",
        state.video_proxy_base, video_id, state.video_proxy_token
    );
    Ok(VideoClipInfo {
        stream_url,
        quality_label: resolved.quality_label,
        width: resolved.width,
        height: resolved.height,
    })
}

#[tauri::command]
pub async fn pause_audio_for_video(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.pause().await;
    Ok(())
}

#[tauri::command]
pub async fn resume_audio_from_video(
    position_ms: u64,
    should_play: bool,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.engine.seek_to(position_ms).await;
    if should_play {
        state.engine.resume().await;
    }
    Ok(())
}

#[tauri::command]
pub async fn pick_download_folder(state: State<'_, AppState>) -> Result<Option<String>, String> {
    let current = state.prefs.read().await.download_dir.clone();
    let start_dir = current
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_downloads_path);

    let picked = tokio::task::spawn_blocking(move || {
        let mut dialog = rfd::FileDialog::new();
        if start_dir.exists() {
            dialog = dialog.set_directory(&start_dir);
        }
        dialog
            .pick_folder()
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(err_str)?;
    Ok(picked)
}

#[tauri::command]
pub async fn get_downloaded_tracks(
    state: State<'_, AppState>,
) -> Result<Vec<DownloadedTrack>, String> {
    state.db.get_downloaded_tracks().map_err(err_str)
}

#[tauri::command]
pub async fn download_track(
    track: Track,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DownloadedTrack, String> {
    let prefs = state.prefs.read().await.clone();
    let base_dir = prefs
        .download_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_downloads_path);

    let artist_label = primary_artist_name(&track);
    let target_dir = if prefs.download_subfolders {
        base_dir.join(sanitize_filename(&artist_label))
    } else {
        base_dir
    };
    tokio::fs::create_dir_all(&target_dir)
        .await
        .map_err(err_str)?;

    let resolved = state
        .innertube
        .resolve_audio_stream(&track.id, prefs.audio_quality, false)
        .await
        .map_err(err_str)?;
    let raw_ext = if resolved.mime_type.contains("mp4") || resolved.mime_type.contains("m4a") {
        "m4a"
    } else if resolved.mime_type.contains("ogg") {
        "ogg"
    } else {
        "webm"
    };

    let clean_title = sanitize_filename(&track.title);
    let base_file_stem = if prefs.download_subfolders {
        clean_title.clone()
    } else {
        sanitize_filename(&format!("{artist_label} - {clean_title}"))
    };
    let raw_tmp_path = target_dir.join(format!(".{}_{}.part", clean_title, track.id));
    let cover_tmp_path = target_dir.join(format!(".{}_{}.cover.jpg", clean_title, track.id));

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
    let mut resp = req.send().await.map_err(err_str)?;
    if !resp.status().is_success() {
        return Err(format!("Download failed: HTTP {}", resp.status()));
    }

    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::File::create(&raw_tmp_path)
        .await
        .map_err(err_str)?;
    while let Some(chunk) = resp.chunk().await.map_err(err_str)? {
        file.write_all(&chunk).await.map_err(err_str)?;
    }
    file.flush().await.map_err(err_str)?;
    drop(file);

    let want_mp3 = prefs.download_format == DownloadFormat::Mp3;
    let has_cover = if want_mp3 && prefs.download_embed_cover {
        if let Some(ref thumb) = track.thumbnail_url {
            let hi_res = flopy_core::innertube::parsers::upgrade_thumbnail_resolution(thumb);
            download_cover_image(&http, &hi_res, &cover_tmp_path).await
        } else {
            false
        }
    } else {
        false
    };

    let existing_same_track = state
        .db
        .get_downloaded_track_path(&track.id)
        .ok()
        .flatten()
        .map(PathBuf::from);

    let mp3_candidate = pick_unique_track_path(
        &target_dir,
        &base_file_stem,
        "mp3",
        existing_same_track.as_deref(),
    );

    let mut final_path = mp3_candidate.clone();
    let mut final_mime = "audio/mpeg".to_string();

    let converted = if want_mp3 {
        let cover_for_ffmpeg = has_cover.then(|| cover_tmp_path.clone());
        let track_for_tags = track.clone();
        let src_for_ffmpeg = raw_tmp_path.clone();
        let dst_for_ffmpeg = mp3_candidate.clone();
        tokio::task::spawn_blocking(move || {
            convert_to_mp3_with_cover(
                &src_for_ffmpeg,
                &dst_for_ffmpeg,
                cover_for_ffmpeg.as_deref(),
                &track_for_tags,
            )
        })
        .await
        .unwrap_or(false)
    } else {
        false
    };

    if converted {
        let _ = tokio::fs::remove_file(&raw_tmp_path).await;
    } else {
        let fallback_path = pick_unique_track_path(
            &target_dir,
            &base_file_stem,
            raw_ext,
            existing_same_track.as_deref(),
        );
        tokio::fs::rename(&raw_tmp_path, &fallback_path)
            .await
            .map_err(err_str)?;
        final_path = fallback_path;
        final_mime = resolved.mime_type;
    }

    if has_cover {
        let _ = tokio::fs::remove_file(&cover_tmp_path).await;
    }

    let total_bytes = tokio::fs::metadata(&final_path)
        .await
        .map(|m| m.len())
        .unwrap_or(0);

    let downloaded = DownloadedTrack {
        track,
        file_path: final_path.to_string_lossy().into_owned(),
        file_size_bytes: total_bytes,
        mime_type: final_mime,
        downloaded_at: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0),
    };
    state
        .db
        .save_downloaded_track(&downloaded)
        .map_err(err_str)?;
    if let Ok(all) = state.db.get_downloaded_tracks() {
        let _ = app.emit("flopy://downloads-updated", &all);
    }
    Ok(downloaded)
}

#[tauri::command]
pub async fn delete_downloaded_track(
    track_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if let Some(path) = state.db.remove_downloaded_track(&track_id).map_err(err_str)? {
        let _ = tokio::fs::remove_file(path).await;
    }
    if let Ok(all) = state.db.get_downloaded_tracks() {
        let _ = app.emit("flopy://downloads-updated", &all);
    }
    Ok(())
}

#[cfg(feature = "ai-lyrics")]
#[tauri::command]
pub async fn get_whisper_models() -> Result<Vec<flopy_whisper::WhisperModelStatus>, String> {
    let dir = flopy_whisper::default_models_dir();
    Ok(flopy_whisper::list_model_statuses(&dir))
}

#[cfg(not(feature = "ai-lyrics"))]
#[tauri::command]
pub async fn get_whisper_models() -> Result<Vec<serde_json::Value>, String> {
    Ok(Vec::new())
}

#[cfg(feature = "ai-lyrics")]
#[tauri::command]
pub async fn download_whisper_model(
    model: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<flopy_whisper::WhisperModelStatus, String> {
    let kind = flopy_whisper::WhisperModelKind::from_id(&model);
    let dir = flopy_whisper::default_models_dir();
    let http = state.innertube.http_client().await;
    let app_c = app.clone();
    let model_id = kind.id().to_string();
    flopy_whisper::download_model(&http, &dir, kind, move |downloaded, total| {
        let _ = app_c.emit(
            "flopy://whisper-download",
            serde_json::json!({
                "model": model_id,
                "downloadedBytes": downloaded,
                "totalBytes": total,
            }),
        );
    })
    .await
    .map_err(err_str)
}

#[cfg(not(feature = "ai-lyrics"))]
#[tauri::command]
pub async fn download_whisper_model(
    _model: String,
) -> Result<serde_json::Value, String> {
    Err("AI lyrics recognition is disabled".to_string())
}

#[cfg(feature = "ai-lyrics")]
#[tauri::command]
pub async fn delete_whisper_model(model: String) -> Result<(), String> {
    let kind = flopy_whisper::WhisperModelKind::from_id(&model);
    let dir = flopy_whisper::default_models_dir();
    flopy_whisper::delete_model(&dir, kind).map_err(err_str)
}

#[cfg(not(feature = "ai-lyrics"))]
#[tauri::command]
pub async fn delete_whisper_model(_model: String) -> Result<(), String> {
    Err("AI lyrics recognition is disabled".to_string())
}

#[cfg(feature = "ai-lyrics")]
#[tauri::command]
pub async fn transcribe_lyrics_ai(
    track: Track,
    model: Option<String>,
    language: Option<String>,
    state: State<'_, AppState>,
) -> Result<LyricsData, String> {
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
    let dir = flopy_whisper::default_models_dir();
    let opts = flopy_whisper::TranscribeOptions {
        use_vad: prefs.whisper_use_vad,
        vocal_separation: prefs.whisper_vocal_separation,
        smart_model: prefs.whisper_smart_model,
    };
    flopy_whisper::transcribe_track_to_lyrics_with_options(
        &state.innertube,
        &state.db,
        &track,
        &dir,
        kind,
        lang,
        opts,
        prefs.cache_lyrics,
    )
    .await
    .map_err(err_str)
}

#[cfg(not(feature = "ai-lyrics"))]
#[tauri::command]
pub async fn transcribe_lyrics_ai(
    _track: Track,
    _model: Option<String>,
    _language: Option<String>,
) -> Result<LyricsData, String> {
    Err("AI lyrics recognition is disabled".to_string())
}

#[cfg(feature = "ai-lyrics")]
#[tauri::command]
pub async fn align_plain_lyrics_ai(
    track: Track,
    plain_text: String,
    source_label: Option<String>,
    model: Option<String>,
    language: Option<String>,
    state: State<'_, AppState>,
) -> Result<LyricsData, String> {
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
    let dir = flopy_whisper::default_models_dir();
    let opts = flopy_whisper::TranscribeOptions {
        use_vad: prefs.whisper_use_vad,
        vocal_separation: prefs.whisper_vocal_separation,
        smart_model: prefs.whisper_smart_model,
    };
    flopy_whisper::align_plain_lyrics_for_track(
        &state.innertube,
        &state.db,
        &track,
        &plain_text,
        source_label.as_deref(),
        &dir,
        kind,
        lang,
        opts,
        prefs.cache_lyrics,
    )
    .await
    .map_err(err_str)
}

#[cfg(not(feature = "ai-lyrics"))]
#[tauri::command]
pub async fn align_plain_lyrics_ai(
    _track: Track,
    _plain_text: String,
    _source_label: Option<String>,
    _model: Option<String>,
    _language: Option<String>,
) -> Result<LyricsData, String> {
    Err("AI lyrics recognition is disabled".to_string())
}

#[tauri::command]
pub async fn toggle_mini_player(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window("mini") {
        let _ = win.destroy();
        return Ok(false);
    }
    let prefs = state.prefs.read().await.clone();
    let builder = tauri::WebviewWindowBuilder::new(
        &app,
        "mini",
        tauri::WebviewUrl::App("index.html?view=mini".into()),
    )
    .title("FlopyTubeM Mini")
    .inner_size(364.0, 146.0)
    .min_inner_size(320.0, 132.0)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true);

    let win = builder.build().map_err(err_str)?;
    let _ = win.set_focus();
    apply_window_effects(&app, &prefs);
    apply_app_icon(&app, &prefs);
    Ok(true)
}

#[tauri::command]
pub async fn show_main_window(app: AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub async fn open_downloads_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = state
        .prefs
        .read()
        .await
        .download_dir
        .clone()
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(default_downloads_path);
    let _ = tokio::fs::create_dir_all(&dir).await;
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&dir).spawn();
    }
    Ok(())
}

fn default_downloads_path() -> PathBuf {
    dirs::audio_dir()
        .or_else(dirs::download_dir)
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("FlopyTubeM")
}

fn primary_artist_name(track: &Track) -> String {
    track
        .artists
        .iter()
        .map(|a| a.name.trim())
        .find(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Unknown Artist") && s != &"Композиция")
        .unwrap_or("Unknown Artist")
        .to_string()
}

fn pick_unique_track_path(
    dir: &std::path::Path,
    clean_title: &str,
    ext: &str,
    reuse_existing: Option<&std::path::Path>,
) -> PathBuf {
    let first = dir.join(format!("{clean_title}.{ext}"));
    if !first.exists() || reuse_existing.is_some_and(|p| p == first) {
        return first;
    }
    for idx in 2..100 {
        let candidate = dir.join(format!("{clean_title} ({idx}).{ext}"));
        if !candidate.exists() || reuse_existing.is_some_and(|p| p == candidate) {
            return candidate;
        }
    }
    first
}

async fn download_cover_image(http: &reqwest::Client, url: &str, dst: &std::path::Path) -> bool {
    let Ok(resp) = http.get(url).send().await else {
        return false;
    };
    if !resp.status().is_success() {
        return false;
    }
    let Ok(bytes) = resp.bytes().await else {
        return false;
    };
    if bytes.is_empty() {
        return false;
    }
    tokio::fs::write(dst, &bytes).await.is_ok()
}

fn find_ffmpeg_executable() -> Option<PathBuf> {
    if let Ok(status) = {
        let mut c = std::process::Command::new("ffmpeg");
        c.arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            c.creation_flags(0x08000000);
        }
        c.status()
    } && status.success()
    {
        return Some(PathBuf::from("ffmpeg"));
    }

    #[cfg(windows)]
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let winget_ffmpeg = PathBuf::from(local)
            .join("Microsoft")
            .join("WinGet")
            .join("Links")
            .join("ffmpeg.exe");
        if winget_ffmpeg.is_file() {
            return Some(winget_ffmpeg);
        }
    }
    None
}

fn convert_to_mp3_with_cover(
    input_audio: &std::path::Path,
    output_mp3: &std::path::Path,
    cover_path: Option<&std::path::Path>,
    track: &Track,
) -> bool {
    let Some(ffmpeg) = find_ffmpeg_executable() else {
        return false;
    };

    let mut cmd = std::process::Command::new(ffmpeg);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }

    cmd.arg("-y").arg("-i").arg(input_audio);
    if let Some(cover) = cover_path {
        cmd.arg("-i").arg(cover);
    }
    cmd.args(["-map", "0:a"]);
    if cover_path.is_some() {
        cmd.args([
            "-map",
            "1:v",
            "-c:v",
            "mjpeg",
            "-vf",
            "crop=min(iw\\,ih):min(iw\\,ih),scale=600:600",
            "-disposition:v:0",
            "attached_pic",
        ]);
    }
    cmd.args([
        "-c:a",
        "libmp3lame",
        "-q:a",
        "0",
        "-id3v2_version",
        "3",
        "-metadata",
        &format!("title={}", track.title),
        "-metadata",
        &format!("artist={}", primary_artist_name(track)),
    ]);
    if let Some(ref album) = track.album {
        cmd.args(["-metadata", &format!("album={}", album.name)]);
    }
    cmd.arg(output_mp3)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());

    cmd.status().is_ok_and(|s| s.success()) && output_mp3.is_file()
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            _ => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        "Track".to_string()
    } else {
        trimmed.chars().take(120).collect()
    }
}

fn app_cache_dirs() -> Vec<std::path::PathBuf> {
    let Some(base) = dirs_cache_root() else {
        return Vec::new();
    };
    vec![base.join("audio_cache"), base.join("ejs_cache")]
}

fn dirs_cache_root() -> Option<std::path::PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .map(|p| p.join("FlopyTubeM"))
}

fn compute_cache_dir_size() -> u64 {
    app_cache_dirs().iter().map(|d| dir_size_bytes(d)).sum()
}

fn dir_size_bytes(path: &std::path::Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let p = entry.path();
            if p.is_dir() {
                dir_size_bytes(&p)
            } else {
                entry.metadata().map(|m| m.len()).unwrap_or(0)
            }
        })
        .sum()
}

pub async fn apply_playback_handoff(engine: &PlaybackEngine, payload: SyncPlaybackPayload) {
    if payload.queue.is_empty() {
        return;
    }
    let idx = if payload.current_index >= 0 {
        (payload.current_index as usize).min(payload.queue.len() - 1)
    } else {
        0
    };
    let track = payload.queue[idx].clone();
    engine
        .play_track_at(track, payload.queue, payload.position_ms)
        .await;
    if !payload.is_playing {
        engine.pause().await;
    }
}

pub async fn reload_synced_preferences(
    state: &AppState,
    app: &AppHandle,
) -> Result<UserPreferences, String> {
    let updated = state.db.get_preferences().map_err(err_str)?;
    *state.prefs.write().await = updated.clone();
    state.sync_close_behavior(updated.close_behavior);
    state
        .engine
        .set_audio_preferences(
            updated.audio_quality,
            updated.volume_normalization,
            updated.output_device_name.clone(),
            updated.cache_max_mb,
            updated.cache_audio_mode,
            updated.crossfade_seconds,
            updated.gapless_enabled,
        )
        .await;
    state.engine.set_autoplay_radio(updated.autoplay_radio).await;
    state.engine.set_eq_settings(updated.eq.clone()).await;
    apply_window_effects(app, &updated);
    let _ = app.emit("flopy://prefs-updated", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn get_lan_sync_status(state: State<'_, AppState>) -> SyncPeer {
    state.lan_sync.local_info()
}

#[tauri::command]
pub fn get_lan_peers(state: State<'_, AppState>) -> Vec<SyncPeer> {
    state.lan_sync.list_peers()
}

#[tauri::command]
pub async fn probe_lan_peer(
    state: State<'_, AppState>,
    host: String,
    port: u16,
) -> Result<SyncPeer, String> {
    state.lan_sync.probe_peer(&host, port).await.map_err(err_str)
}

#[tauri::command]
pub async fn send_playback_handoff(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<(), String> {
    let snap = state.engine.snapshot().await;
    if snap.queue.is_empty() {
        return Err("Queue is empty".to_string());
    }
    let payload = SyncPlaybackPayload {
        queue: snap.queue,
        current_index: snap.current_index,
        position_ms: snap.position_ms,
        is_playing: snap.status == PlaybackStatus::Playing,
        queue_source: snap.queue_source,
        sent_at_ms: now_epoch_ms(),
    };
    state
        .lan_sync
        .send_handoff(&peer_id, payload)
        .await
        .map_err(err_str)
}

#[tauri::command]
pub async fn pull_playback_handoff(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<bool, String> {
    let Some(payload) = state.lan_sync.pull_handoff(&peer_id).await.map_err(err_str)? else {
        return Ok(false);
    };
    apply_playback_handoff(&state.engine, payload).await;
    Ok(true)
}

#[tauri::command]
pub async fn sync_data_with_peer(
    app: AppHandle,
    state: State<'_, AppState>,
    peer_id: String,
    push: bool,
) -> Result<SyncBundleSummary, String> {
    if push {
        state
            .lan_sync
            .push_bundle(&peer_id)
            .await
            .map_err(err_str)
    } else {
        let summary = state
            .lan_sync
            .pull_bundle(&peer_id)
            .await
            .map_err(err_str)?;
        reload_synced_preferences(&state, &app).await?;
        let _ = app.emit("flopy://sync-bundle-applied", &summary);
        Ok(summary)
    }
}

#[tauri::command]
pub async fn apply_eq_live(eq: EqSettings, state: State<'_, AppState>) -> Result<(), String> {
    state.engine.set_eq_settings(eq).await;
    Ok(())
}

#[tauri::command]
pub fn get_pairing_info(
    refresh: Option<bool>,
    state: State<'_, AppState>,
) -> PairingInfo {
    state.lan_sync.get_pairing_info(refresh.unwrap_or(false))
}

#[tauri::command]
pub async fn claim_pairing(
    app: AppHandle,
    state: State<'_, AppState>,
    hosts: Vec<String>,
    port: u16,
    code: String,
) -> Result<PairClaimResult, String> {
    let res = state
        .lan_sync
        .claim_pairing(hosts, port, &code)
        .await
        .map_err(err_str)?;
    if res.account_received {
        if let Ok(Some(sess)) = state.db.get_session() {
            state.innertube.update_session(sess.clone()).await;
            let _ = app.emit("flopy://session-updated", &sess);
        }
    }
    Ok(res)
}

#[tauri::command]
pub async fn pair_by_code(
    app: AppHandle,
    state: State<'_, AppState>,
    code: String,
) -> Result<PairClaimResult, String> {
    let res = state.lan_sync.pair_by_code(&code).await.map_err(err_str)?;
    if res.account_received {
        if let Ok(Some(sess)) = state.db.get_session() {
            state.innertube.update_session(sess.clone()).await;
            let _ = app.emit("flopy://session-updated", &sess);
        }
    }
    Ok(res)
}

#[tauri::command]
pub async fn share_account_to_peer(
    state: State<'_, AppState>,
    peer_id: String,
) -> Result<String, String> {
    state
        .lan_sync
        .share_account_to_peer(&peer_id)
        .await
        .map_err(err_str)
}
