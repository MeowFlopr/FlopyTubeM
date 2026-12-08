use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use flopy_core::models::{AccountSession, ProxyConfig, ProxyMode};
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use url::Url;

use crate::state::AppState;

pub const AUTH_WINDOW_LABEL: &str = "ytm_auth";
const GOOGLE_LOGIN_URL: &str = "https://accounts.google.com/ServiceLogin?service=youtube&uilel=3&passive=true&continue=https%3A%2F%2Fmusic.youtube.com%2F";

pub async fn open_ytm_auth_window(app: AppHandle, proxy: ProxyConfig) -> Result<(), String> {
    if let Some(existing) = app.get_webview_window(AUTH_WINDOW_LABEL) {
        let _ = existing.unminimize();
        let _ = existing.show();
        let _ = existing.set_focus();
        return Ok(());
    }

    let captured = Arc::new(AtomicBool::new(false));
    let checking = Arc::new(AtomicBool::new(false));

    let captured_load = captured.clone();
    let checking_load = checking.clone();
    let captured_poll = captured.clone();
    let checking_poll = checking.clone();
    let captured_close = captured.clone();

    let app_load = app.clone();
    let app_poll = app.clone();
    let app_close = app.clone();

    let url = Url::parse(GOOGLE_LOGIN_URL).map_err(|e| e.to_string())?;
    let mut builder = WebviewWindowBuilder::new(&app, AUTH_WINDOW_LABEL, WebviewUrl::External(url))
        .title("FlopyTubeM - YouTube Music Sign In")
        .inner_size(520.0, 740.0)
        .min_inner_size(420.0, 560.0)
        .center()
        .focused(true)
        .data_directory(auth_webview_data_dir())
        .initialization_script(
            r#"
            (function() {
              try {
                if (document.documentElement) {
                  document.documentElement.style.backgroundColor = '#141218';
                }
              } catch (_) {}
            })();
            "#,
        );

    match proxy.mode {
        ProxyMode::Http | ProxyMode::Socks5 => {
            let host = proxy.host.trim();
            if !host.is_empty() {
                let scheme = if proxy.mode == ProxyMode::Socks5 {
                    "socks5"
                } else {
                    "http"
                };
                if let Ok(proxy_url) = Url::parse(&format!("{scheme}://{host}:{}", proxy.port)) {
                    builder = builder.proxy_url(proxy_url);
                }
            }
        }
        ProxyMode::Direct => {
            builder = builder.additional_browser_args("--no-proxy-server");
        }
        ProxyMode::System => {}
    }

    // Never call `cookies_for_url` synchronously inside `on_page_load`: on Windows WebView2,
    // `on_page_load` runs on the main event loop thread, while `cookies_for_url` sends a message
    // back to that same event loop and blocks on `rx.recv()`, causing a total UI deadlock.
    builder = builder.on_page_load(move |_window, payload| {
        if !matches!(payload.event(), PageLoadEvent::Finished) {
            return;
        }
        if captured_load.load(Ordering::Acquire) {
            return;
        }
        let host = payload.url().host_str().unwrap_or_default().to_string();
        if !host.ends_with("music.youtube.com") && !host.ends_with("youtube.com") {
            return;
        }

        let app_clone = app_load.clone();
        let cap = captured_load.clone();
        let chk = checking_load.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(250)).await;
            try_capture_cookies(app_clone, cap, chk).await;
        });
    });

    let win = builder.build().map_err(|e| e.to_string())?;
    win.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) && !captured_close.load(Ordering::Acquire) {
            let _ = app_close.emit("flopy://auth-cancelled", ());
        }
    });

    // Fallback periodic probe in case YouTube Music finishes login via SPA/JS navigation
    // without triggering another full PageLoadEvent::Finished.
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(900)).await;
            if captured_poll.load(Ordering::Acquire) {
                break;
            }
            let Some(auth_win) = app_poll.get_webview_window(AUTH_WINDOW_LABEL) else {
                break;
            };
            let is_ytm = auth_win
                .url()
                .ok()
                .and_then(|u| u.host_str().map(|h| h.to_string()))
                .is_some_and(|h| h.ends_with("music.youtube.com") || h.ends_with("youtube.com"));
            if is_ytm {
                try_capture_cookies(app_poll.clone(), captured_poll.clone(), checking_poll.clone())
                    .await;
            }
        }
    });

    Ok(())
}

async fn try_capture_cookies(
    app: AppHandle,
    captured: Arc<AtomicBool>,
    checking: Arc<AtomicBool>,
) {
    if captured.load(Ordering::Acquire) {
        return;
    }
    if checking
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    struct ResetFlag(Arc<AtomicBool>);
    impl Drop for ResetFlag {
        fn drop(&mut self) {
            self.0.store(false, Ordering::Release);
        }
    }
    let _reset = ResetFlag(checking);

    let Some(window) = app.get_webview_window(AUTH_WINDOW_LABEL) else {
        return;
    };

    let Ok(ytm_url) = Url::parse("https://music.youtube.com/") else {
        return;
    };
    let Ok(yt_url) = Url::parse("https://www.youtube.com/") else {
        return;
    };

    let win_for_blocking = window.clone();
    let jar_res = tokio::task::spawn_blocking(move || {
        let mut jar: BTreeMap<String, String> = BTreeMap::new();
        for probe in [yt_url, ytm_url] {
            if let Ok(cookies) = win_for_blocking.cookies_for_url(probe) {
                for c in cookies {
                    jar.insert(c.name().to_string(), c.value().to_string());
                }
            }
        }
        jar
    })
    .await;

    let Ok(jar) = jar_res else {
        return;
    };

    if !jar.contains_key("SAPISID") && !jar.contains_key("__Secure-3PAPISID") {
        return;
    }

    if captured.swap(true, Ordering::AcqRel) {
        return;
    }

    let cookie_header = jar
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");

    let state = app.state::<AppState>();
    let session = AccountSession {
        cookie_header,
        ..AccountSession::default()
    };
    state.innertube.update_session(session).await;
    let _ = state.innertube.verify_account_profile().await;
    let updated = state.innertube.session().await;
    let _ = state.db.save_session(&updated);
    let _ = app.emit("flopy://session-updated", &updated);
    let _ = window.close();
}

fn auth_webview_data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("FlopyTubeM")
        .join("auth_webview")
}
