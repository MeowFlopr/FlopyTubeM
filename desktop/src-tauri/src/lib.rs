mod auth_window;
mod botguard;
mod commands;
mod media_proxy;
mod state;

use std::ffi::c_void;
use std::sync::{Arc, Mutex as StdMutex};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use flopy_audio::PlaybackEngine;
use flopy_core::db::FlopyDatabase;
use flopy_core::innertube::InnerTubeClient;
use flopy_core::innertube::PoTokenProvider;
use flopy_core::sync::{LanSyncService, SyncLocalSnapshot, stable_device_id};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, WindowEvent};
use tokio::sync::RwLock;

use crate::botguard::DesktopPoTokenProvider;
use crate::state::{
    AppState, CLOSE_ASK, CLOSE_TRAY, TauriPlaybackSink, apply_app_icon, apply_window_effects,
    close_behavior_to_u8,
};

pub fn run() {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("Failed to create Tokio runtime");
    let rt_handle = rt.handle().clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .setup(move |app| {
            let db = FlopyDatabase::open_default()
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let prefs = db.get_preferences().unwrap_or_default();
            let saved_session = db.get_session().ok().flatten();

            let innertube = InnerTubeClient::new(
                prefs.proxy.clone(),
                prefs.content_language.clone(),
                prefs.content_country.clone(),
            )
            .map_err(|e| std::io::Error::other(e.to_string()))?;

            let bg_http = flopy_core::innertube::client::build_http_client(&prefs.proxy)
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let botguard = Arc::new(DesktopPoTokenProvider::new(app.handle().clone(), bg_http));

            let sync_snapshot = Arc::new(StdMutex::new(SyncLocalSnapshot::default()));
            let sink = Arc::new(TauriPlaybackSink::new(
                app.handle().clone(),
                sync_snapshot.clone(),
            ));
            let engine = PlaybackEngine::new(innertube.clone(), db.clone(), sink, rt_handle.clone());

            let hwnd_ptr: Option<*mut c_void> = app
                .get_webview_window("main")
                .and_then(|win| {
                    let handle = win.window_handle().ok()?;
                    match handle.as_raw() {
                        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get() as *mut c_void),
                        _ => None,
                    }
                });

            let prefs_clone = prefs.clone();
            let has_saved_session = saved_session
                .as_ref()
                .is_some_and(|s| s.is_authenticated());
            let innertube_init = innertube.clone();
            let engine_init = engine.clone();
            let bg_provider: Arc<dyn PoTokenProvider> = botguard.clone();
            let rt_proxy = rt_handle.clone();
            let (video_proxy_base, video_proxy_token, video_proxy) =
                rt_handle.block_on(async move {
                    innertube_init.set_po_token_provider(Some(bg_provider)).await;
                    if let Some(sess) = saved_session {
                        innertube_init.restore_session_fast(sess).await;
                    }
                    engine_init
                        .set_audio_preferences(
                            prefs_clone.audio_quality,
                            prefs_clone.volume_normalization,
                            prefs_clone.output_device_name.clone(),
                            prefs_clone.cache_max_mb,
                            prefs_clone.cache_audio_mode,
                            prefs_clone.crossfade_seconds,
                            prefs_clone.gapless_enabled,
                        )
                        .await;
                    engine_init
                        .set_autoplay_radio(prefs_clone.autoplay_radio)
                        .await;
                    engine_init
                        .set_eq_settings(prefs_clone.eq.clone())
                        .await;
                    engine_init
                        .attach_smtc(hwnd_ptr, prefs_clone.discord_or_smtc)
                        .await;
                    media_proxy::spawn_video_proxy(innertube_init, rt_proxy)
                        .await
                        .expect("Failed to start video proxy")
                });

            // Keep runtime alive for the entire lifetime of Tauri's managed state.
            let _keep_rt = Box::leak(Box::new(rt));

            let device_id = stable_device_id("desktop", db.db_path());
            let device_name = std::env::var("COMPUTERNAME")
                .or_else(|_| std::env::var("HOSTNAME"))
                .unwrap_or_else(|_| "FlopyTubeM PC".to_string());
            let snap_read = sync_snapshot.clone();
            let handoff_rt = rt_handle.clone();
            let handoff_engine = engine.clone();
            let handoff_app = app.handle().clone();
            let bundle_rt = rt_handle.clone();
            let bundle_app = app.handle().clone();
            let lan_sync = LanSyncService::start(
                &rt_handle,
                db.clone(),
                device_id,
                device_name,
                "desktop".to_string(),
                Arc::new(move || snap_read.lock().unwrap_or_else(|e| e.into_inner()).clone()),
                Arc::new(move |payload| {
                    let eng = handoff_engine.clone();
                    let app_h = handoff_app.clone();
                    handoff_rt.spawn(async move {
                        commands::apply_playback_handoff(&eng, payload).await;
                        let _ = app_h.emit("flopy://sync-applied", "handoff");
                    });
                }),
                Arc::new(move |summary| {
                    let app_h = bundle_app.clone();
                    bundle_rt.spawn(async move {
                        let st = app_h.state::<AppState>();
                        let _ = commands::reload_synced_preferences(&st, &app_h).await;
                        let _ = app_h.emit("flopy://sync-bundle-applied", summary);
                    });
                }),
            )
            .map_err(|e| std::io::Error::other(e.to_string()))?;

            let sess_get_rt = rt_handle.clone();
            let sess_get_it = innertube.clone();
            let sess_set_rt = rt_handle.clone();
            let sess_set_it = innertube.clone();
            let sess_set_app = app.handle().clone();
            lan_sync.set_session_hooks(
                Arc::new(move || {
                    let it = sess_get_it.clone();
                    tokio::task::block_in_place(|| {
                        sess_get_rt.block_on(async move {
                            let s = it.session().await;
                            if s.is_authenticated() { Some(s) } else { None }
                        })
                    })
                }),
                Arc::new(move |sess| {
                    let it = sess_set_it.clone();
                    let app_h = sess_set_app.clone();
                    sess_set_rt.spawn(async move {
                        it.update_session(sess.clone()).await;
                        let _ = app_h.emit("flopy://session-updated", &sess);
                    });
                }),
            );

            app.manage(AppState {
                db,
                innertube,
                engine: engine.clone(),
                botguard,
                close_behavior: AtomicU8::new(close_behavior_to_u8(prefs.close_behavior)),
                is_exiting: AtomicBool::new(false),
                prefs: RwLock::new(prefs.clone()),
                rt: rt_handle.clone(),
                video_proxy_base,
                video_proxy_token,
                video_proxy,
                lan_sync,
            });

            apply_window_effects(app.handle(), &prefs);
            setup_tray(app)?;
            apply_app_icon(app.handle(), &prefs);

            if has_saved_session {
                let app_sync = app.handle().clone();
                rt_handle.spawn(async move {
                    let st = app_sync.state::<AppState>();
                    let _ = st.innertube.refresh_runtime_config(true).await;
                    if st.innertube.verify_account_profile().await.is_ok() {
                        let updated = st.innertube.session().await;
                        let _ = st.db.save_session(&updated);
                        let _ = app_sync.emit("flopy://session-updated", &updated);
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() != "main" {
                return;
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                if state.is_exiting.load(Ordering::Acquire) {
                    return;
                }
                match state.close_behavior.load(Ordering::Acquire) {
                    CLOSE_ASK => {
                        api.prevent_close();
                        let _ = window.unminimize();
                        let _ = window.show();
                        let _ = window.set_focus();
                        let _ = window.emit("flopy://close-requested", ());
                    }
                    CLOSE_TRAY => {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                    _ => {
                        api.prevent_close();
                        state.is_exiting.store(true, Ordering::Release);
                        let _ = window.emit("flopy://app-exiting", ());
                        let app_handle = window.app_handle().clone();
                        let eng = state.engine.clone();
                        state.rt.spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(950)).await;
                            if let Some(auth_win) =
                                app_handle.get_webview_window(auth_window::AUTH_WINDOW_LABEL)
                            {
                                let _ = auth_win.destroy();
                            }
                            if let Some(mini_win) = app_handle.get_webview_window("mini") {
                                let _ = mini_win.destroy();
                            }
                            eng.stop().await;
                            app_handle.exit(0);
                        });
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_bootstrap_state,
            commands::save_preferences,
            commands::test_proxy_connection,
            commands::clear_app_cache,
            commands::clear_lyrics_cache_only,
            commands::open_cache_folder,
            commands::resolve_artist_by_name,
            commands::get_home,
            commands::get_explore,
            commands::get_search,
            commands::get_search_suggestions,
            commands::get_search_history,
            commands::delete_search_history_item,
            commands::clear_search_history,
            commands::get_playlist,
            commands::get_artist,
            commands::get_library_playlists,
            commands::get_liked_songs,
            commands::get_history,
            commands::get_local_playlists,
            commands::create_local_playlist,
            commands::delete_local_playlist,
            commands::get_local_playlist_tracks,
            commands::add_track_to_local_playlist,
            commands::remove_track_from_local_playlist,
            commands::toggle_like_track,
            commands::set_like_track,
            commands::get_listening_stats,
            commands::get_startup_resume_info,
            commands::get_account_history,
            commands::play_track,
            commands::start_radio,
            commands::set_sleep_timer,
            commands::play_track_at,
            commands::finalize_exit,
            commands::play_queue_item,
            commands::play_next_in_queue,
            commands::add_to_queue_end,
            commands::remove_from_queue,
            commands::move_queue_item,
            commands::clear_inactive_queue,
            commands::toggle_play_pause,
            commands::skip_next,
            commands::skip_previous,
            commands::seek_to,
            commands::set_volume,
            commands::toggle_shuffle,
            commands::cycle_repeat_mode,
            commands::get_lyrics,
            commands::get_lyrics_sources,
            commands::get_whisper_models,
            commands::download_whisper_model,
            commands::delete_whisper_model,
            commands::transcribe_lyrics_ai,
            commands::align_plain_lyrics_ai,
            commands::toggle_mini_player,
            commands::show_main_window,
            commands::get_lan_sync_status,
            commands::get_lan_peers,
            commands::probe_lan_peer,
            commands::send_playback_handoff,
            commands::pull_playback_handoff,
            commands::sync_data_with_peer,
            commands::apply_eq_live,
            commands::get_pairing_info,
            commands::claim_pairing,
            commands::pair_by_code,
            commands::share_account_to_peer,
            commands::list_audio_devices,
            commands::get_cache_size_bytes,
            commands::pick_download_folder,
            commands::get_downloaded_tracks,
            commands::download_track,
            commands::delete_downloaded_track,
            commands::open_downloads_folder,
            commands::get_video_clip_url,
            commands::pause_audio_for_video,
            commands::resume_audio_from_video,
            commands::open_auth_window,
            commands::resolve_close_prompt,
            commands::import_auth_token,
            commands::export_auth_token,
            commands::logout_account,
            commands::botguard_ready,
            commands::botguard_submit_result,
        ])
        .run(tauri::generate_context!())
        .expect("Error running FlopyTubeM application");
}

fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "FlopyTubeM", true, None::<&str>)?;
    let toggle_item = MenuItem::with_id(app, "toggle", "Play / Pause", true, None::<&str>)?;
    let next_item = MenuItem::with_id(app, "next", "Next Track", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &toggle_item, &next_item, &quit_item])?;

    let mut builder = TrayIconBuilder::with_id("main-tray")
        .menu(&menu)
        .tooltip("FlopyTubeM")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
            "toggle" => {
                let state = app.state::<AppState>();
                let eng = state.engine.clone();
                state.rt.spawn(async move { eng.toggle_play_pause().await });
            }
            "next" => {
                let state = app.state::<AppState>();
                let eng = state.engine.clone();
                state.rt.spawn(async move { eng.skip_next().await });
            }
            "quit" => {
                if let Some(auth_win) = app.get_webview_window(auth_window::AUTH_WINDOW_LABEL) {
                    let _ = auth_win.destroy();
                }
                if let Some(mini_win) = app.get_webview_window("mini") {
                    let _ = mini_win.destroy();
                }
                let state = app.state::<AppState>();
                let eng = state.engine.clone();
                state.rt.block_on(async move { eng.stop().await });
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(w) = app.get_webview_window("main") {
                    let _ = w.unminimize();
                    let _ = w.show();
                    let _ = w.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}
