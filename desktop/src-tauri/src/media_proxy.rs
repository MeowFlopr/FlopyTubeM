use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use flopy_core::innertube::InnerTubeClient;
use flopy_core::models::ResolvedVideoStream;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::RwLock;

#[derive(Clone)]
pub struct VideoProxyCache {
    innertube: InnerTubeClient,
    token: String,
    streams: Arc<RwLock<HashMap<String, (ResolvedVideoStream, i64)>>>,
    inflight_locks: Arc<tokio::sync::Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>>,
}

impl VideoProxyCache {
    pub fn new(innertube: InnerTubeClient, token: String) -> Self {
        Self {
            innertube,
            token,
            streams: Arc::new(RwLock::new(HashMap::new())),
            inflight_locks: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }

    pub async fn get_or_resolve(&self, video_id: &str) -> Result<ResolvedVideoStream, String> {
        self.get_or_resolve_inner(video_id, false).await
    }

    pub async fn invalidate(&self, video_id: &str) {
        self.streams.write().await.remove(video_id);
        self.innertube.invalidate_video_cache(video_id).await;
    }

    async fn video_lock(&self, video_id: &str) -> Arc<tokio::sync::Mutex<()>> {
        let mut map = self.inflight_locks.lock().await;
        map.entry(video_id.to_string())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    async fn get_or_resolve_inner(
        &self,
        video_id: &str,
        force_refresh: bool,
    ) -> Result<ResolvedVideoStream, String> {
        let now = now_ms();
        if !force_refresh {
            if let Some((cached, exp)) = self.streams.read().await.get(video_id).cloned() {
                if now < exp {
                    return Ok(cached);
                }
            }
        }

        let lock = self.video_lock(video_id).await;
        let _guard = lock.lock().await;

        let now = now_ms();
        if !force_refresh {
            if let Some((cached, exp)) = self.streams.read().await.get(video_id).cloned() {
                if now < exp {
                    return Ok(cached);
                }
            }
        }

        let resolved = self
            .innertube
            .resolve_video_stream(video_id)
            .await
            .map_err(|e| e.to_string())?;
        self.streams
            .write()
            .await
            .insert(video_id.to_string(), (resolved.clone(), now + 1_800_000));
        Ok(resolved)
    }
}

pub async fn spawn_video_proxy(
    innertube: InnerTubeClient,
    rt: tokio::runtime::Handle,
) -> Result<(String, String, VideoProxyCache), String> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind video proxy: {e}"))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("Failed to get video proxy addr: {e}"))?;
    let token = format!(
        "ftm_{}_{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(1)
    );
    let cache = VideoProxyCache::new(innertube, token.clone());
    let cache_srv = cache.clone();
    let rt_conn = rt.clone();

    rt.spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                break;
            };
            let c = cache_srv.clone();
            rt_conn.spawn(async move {
                let _ = handle_client(stream, c).await;
            });
        }
    });

    Ok((format!("http://127.0.0.1:{}", addr.port()), token, cache))
}

async fn handle_client(mut sock: TcpStream, cache: VideoProxyCache) -> Result<(), String> {
    let mut reader = BufReader::new(&mut sock);
    let mut req_line = String::new();
    if reader
        .read_line(&mut req_line)
        .await
        .map_err(|e| e.to_string())?
        == 0
    {
        return Ok(());
    }

    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");

    let mut range_hdr: Option<String> = None;
    loop {
        let mut line = String::new();
        let n = reader
            .read_line(&mut line)
            .await
            .map_err(|e| e.to_string())?;
        if n == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("range") {
                range_hdr = Some(v.trim().to_string());
            }
        }
    }

    if method == "OPTIONS" {
        sock.write_all(
            b"HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Headers: Range\r\nConnection: close\r\n\r\n",
        )
        .await
        .map_err(|e| e.to_string())?;
        return Ok(());
    }

    if method != "GET" && method != "HEAD" {
        sock.write_all(b"HTTP/1.1 405 Method Not Allowed\r\nConnection: close\r\n\r\n")
            .await
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let token_ok = query
        .split('&')
        .filter_map(|p| p.split_once('='))
        .any(|(k, v)| k == "token" && v == cache.token);
    if !token_ok {
        sock.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")
            .await
            .map_err(|e| e.to_string())?;
        return Ok(());
    }

    let Some(video_id) = path.strip_prefix("/video/").filter(|s| !s.is_empty()) else {
        sock.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
            .await
            .map_err(|e| e.to_string())?;
        return Ok(());
    };

    let mut resolved = match cache.get_or_resolve(video_id).await {
        Ok(r) => r,
        Err(_) => {
            sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")
                .await
                .map_err(|e| e.to_string())?;
            return Ok(());
        }
    };

    let http = cache.innertube.http_client().await;
    let send_upstream = |stream: &ResolvedVideoStream| {
        let mut req = http
            .request(
                if method == "HEAD" {
                    reqwest::Method::HEAD
                } else {
                    reqwest::Method::GET
                },
                &stream.url,
            )
            .header("User-Agent", &stream.user_agent);
        if let Some(ref r) = range_hdr {
            req = req.header("Range", r);
        }
        if let Some(ref o) = stream.origin {
            req = req.header("Origin", o);
        }
        if let Some(ref rf) = stream.referer {
            req = req.header("Referer", rf);
        }
        req.send()
    };

    let mut resp = match send_upstream(&resolved).await {
        Ok(r) if !matches!(r.status().as_u16(), 401 | 403 | 404 | 410) => r,
        _ => {
            cache.invalidate(video_id).await;
            resolved = match cache.get_or_resolve_inner(video_id, true).await {
                Ok(r) => r,
                Err(_) => {
                    sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")
                        .await
                        .map_err(|e| e.to_string())?;
                    return Ok(());
                }
            };
            match send_upstream(&resolved).await {
                Ok(r) => r,
                Err(_) => {
                    sock.write_all(b"HTTP/1.1 502 Bad Gateway\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n")
                        .await
                        .map_err(|e| e.to_string())?;
                    return Ok(());
                }
            }
        }
    };

    let status = resp.status();
    let status_line = format!(
        "HTTP/1.1 {} {}\r\n",
        status.as_u16(),
        status.canonical_reason().unwrap_or("OK")
    );
    let mut hdr_buf = String::from(status_line);
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("video/mp4");
    hdr_buf.push_str(&format!("Content-Type: {ct}\r\n"));
    hdr_buf.push_str("Accept-Ranges: bytes\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n");
    if let Some(cl) = resp.headers().get("content-length").and_then(|v| v.to_str().ok()) {
        hdr_buf.push_str(&format!("Content-Length: {cl}\r\n"));
    }
    if let Some(cr) = resp.headers().get("content-range").and_then(|v| v.to_str().ok()) {
        hdr_buf.push_str(&format!("Content-Range: {cr}\r\n"));
    }
    hdr_buf.push_str("\r\n");

    sock.write_all(hdr_buf.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    if method == "HEAD" {
        return Ok(());
    }

    while let Ok(Some(chunk)) = resp.chunk().await {
        if sock.write_all(&chunk).await.is_err() {
            break;
        }
    }
    Ok(())
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
