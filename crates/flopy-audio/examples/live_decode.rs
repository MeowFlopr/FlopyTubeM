use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use flopy_audio::decoder::SymphoniaStreamSource;
use flopy_audio::stream_source::HttpRangeMediaSource;
use flopy_core::error::{FlopyError, FlopyResult};
use flopy_core::innertube::InnerTubeClient;
use flopy_core::innertube::pot::{BoxFuture, PoTokenProvider};
use flopy_core::models::{AudioQuality, ProxyConfig};
use rodio::Source;

struct DevNodePoTokenProvider;

impl PoTokenProvider for DevNodePoTokenProvider {
    fn generate_content_po_token<'a>(&'a self, video_id: &'a str) -> BoxFuture<'a, FlopyResult<String>> {
        Box::pin(async move {
            let vid = video_id.to_string();
            let dir = std::env::var_os("FLOPY_BGUTILS_DIR")
                .map(std::path::PathBuf::from)
                .ok_or_else(|| {
                    FlopyError::Internal(
                        "Set FLOPY_BGUTILS_DIR to a directory with bgutils-js and jsdom installed"
                            .to_string(),
                    )
                })?;
            let script = format!(
                "import {{ BotGuardClient, getChallenge }} from 'bgutils-js/botguard';\
                 import {{ buildURL, getHeaders, USER_AGENT }} from 'bgutils-js/utils';\
                 import {{ WebPoMinter }} from 'bgutils-js/webpo';\
                 import {{ JSDOM }} from 'jsdom';\
                 const dom = new JSDOM('<!DOCTYPE html><html></html>', {{ url: 'https://music.youtube.com/', referrer: 'https://music.youtube.com/', userAgent: USER_AGENT }});\
                 Object.assign(globalThis, {{ window: dom.window, document: dom.window.document, location: dom.window.location, origin: dom.window.origin }});\
                 if (!Reflect.has(globalThis, 'navigator')) Object.defineProperty(globalThis, 'navigator', {{ value: dom.window.navigator }});\
                 const rk = 'O43z0dpjhgX20SCx4KAo';\
                 const ch = await getChallenge({{ fetchFunction: fetch, requestKey: rk, useYouTubeAPI: true }});\
                 new Function(ch.interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue)();\
                 const bg = await BotGuardClient.create({{ program: ch.program, globalName: ch.globalName, globalObject: globalThis }});\
                 const out = []; const resp = await bg.snapshot({{ webPoSignalOutput: out }});\
                 const itRes = await fetch(buildURL('GenerateIT', true), {{ method: 'POST', headers: getHeaders(), body: JSON.stringify([rk, resp]) }});\
                 const [integrityToken, estimatedTtlSecs, mintRefreshThreshold, websafeFallbackToken] = await itRes.json();\
                 const minter = await WebPoMinter.create({{ integrityToken, estimatedTtlSecs, mintRefreshThreshold, websafeFallbackToken }}, out);\
                 console.log(await minter.mintAsWebsafeString({:?}));",
                vid
            );
            let out = tokio::task::spawn_blocking(move || {
                std::process::Command::new("node")
                    .current_dir(&dir)
                    .arg("--use-env-proxy")
                    .arg("--input-type=module")
                    .arg("-e")
                    .arg(script)
                    .output()
            })
            .await
            .map_err(|e| FlopyError::Internal(format!("join error: {e}")))?
            .map_err(|e| FlopyError::Internal(format!("node pot helper failed: {e}")))?;
            if !out.status.success() {
                return Err(FlopyError::Internal(
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                ));
            }
            Ok(String::from_utf8_lossy(&out.stdout)
                .lines()
                .last()
                .unwrap_or("")
                .trim()
                .to_string())
        })
    }
}

#[tokio::main]
async fn main() {
    let client = InnerTubeClient::new(ProxyConfig::default(), "ru".into(), "RU".into())
        .expect("init client");
    client
        .set_po_token_provider(Some(Arc::new(DevNodePoTokenProvider)))
        .await;

    for quality in [AudioQuality::High, AudioQuality::Medium] {
        println!("=== Testing decode for quality {quality:?} ===");
        let stream = client
            .resolve_audio_stream("khnokW3Mw24", quality, true)
            .await
            .expect("resolve stream");
        println!(
            "Resolved {} itag={} mime={} bitrate={}",
            stream.client_used, stream.itag, stream.mime_type, stream.bitrate_bps
        );

        let http = client.http_client().await;
        let cancel = Arc::new(AtomicBool::new(false));
        let media = HttpRangeMediaSource::open(
            http,
            stream.url,
            stream.user_agent,
            stream.origin,
            stream.referer,
            tokio::runtime::Handle::current(),
            cancel,
            None,
            0,
        )
        .await
        .expect("open http range media source");

        let mime = stream.mime_type.clone();
        let res = tokio::task::spawn_blocking(move || {
            let mut src = SymphoniaStreamSource::from_media_source(Box::new(media), Some(&mime))?;
            let ch = src.channels();
            let sr = src.sample_rate();
            let dur = src.total_duration();
            let first_samples: Vec<f32> = src.by_ref().take(4800).collect();
            let seek_mid = src.try_seek(Duration::from_secs(75));
            let after_mid: Vec<f32> = src.by_ref().take(4800).collect();
            let seek_late = src.try_seek(Duration::from_secs(160));
            let after_late: Vec<f32> = src.by_ref().take(4800).collect();
            Ok::<_, String>((
                ch,
                sr,
                dur,
                first_samples.len(),
                seek_mid,
                after_mid.len(),
                seek_late,
                after_late.len(),
            ))
        })
        .await
        .expect("join")
        .expect("decode");

        println!(
            "Decoded OK: ch={}, sr={}, dur={:?}, first={}, seek_75s={:?}->{}, seek_160s={:?}->{}",
            res.0, res.1, res.2, res.3, res.4, res.5, res.6, res.7
        );
    }

    println!("Output devices: {:?}", flopy_audio::list_output_devices());
}
