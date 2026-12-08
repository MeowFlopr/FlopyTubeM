use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

use reqwest::Client;
use symphonia_core::io::MediaSource;
use tokio::runtime::Handle;

const CHUNK_SIZE: usize = 256 * 1024;
const PREFETCH_AHEAD_CHUNKS: u64 = 4;
const MAX_MEM_CHUNKS: usize = 64; // ~16 MiB ring cap per active stream
const MAX_FETCH_ATTEMPTS: usize = 3;

struct SourceCache {
    chunks: HashMap<u64, Arc<[u8]>>,
    lru: VecDeque<u64>,
    prefetching: HashSet<u64>,
}

impl SourceCache {
    fn new() -> Self {
        Self {
            chunks: HashMap::new(),
            lru: VecDeque::new(),
            prefetching: HashSet::new(),
        }
    }

    fn insert(&mut self, index: u64, data: Arc<[u8]>) {
        if !self.chunks.contains_key(&index) {
            if self.chunks.len() >= MAX_MEM_CHUNKS {
                if let Some(evict) = self.lru.pop_front() {
                    self.chunks.remove(&evict);
                }
            }
            self.lru.push_back(index);
        }
        self.chunks.insert(index, data);
        self.prefetching.remove(&index);
    }

    fn get(&self, index: u64) -> Option<Arc<[u8]>> {
        self.chunks.get(&index).cloned()
    }
}

struct SharedCache {
    inner: Mutex<SourceCache>,
    cv: Condvar,
}

impl SharedCache {
    fn new() -> Self {
        Self {
            inner: Mutex::new(SourceCache::new()),
            cv: Condvar::new(),
        }
    }
}

/// Seekable HTTP Range stream backed by chunked memory ring-cache, optional persistent disk
/// chunk cache (`audio_cache/{video_id}_{itag}`), in-flight deduplication, retry logic,
/// and multi-chunk asynchronous read-ahead.
pub struct HttpRangeMediaSource {
    http: Client,
    url: String,
    user_agent: String,
    origin: Option<String>,
    referer: Option<String>,
    rt: Handle,
    total_len: Option<u64>,
    pos: u64,
    cache: Arc<SharedCache>,
    disk_dir: Option<PathBuf>,
    cancelled: Arc<AtomicBool>,
}

impl HttpRangeMediaSource {
    #[allow(clippy::too_many_arguments)]
    pub async fn open(
        http: Client,
        url: String,
        user_agent: String,
        origin: Option<String>,
        referer: Option<String>,
        rt: Handle,
        cancelled: Arc<AtomicBool>,
        cache_key: Option<String>,
        cache_max_bytes: u64,
    ) -> Result<Self, String> {
        let disk_dir = (cache_max_bytes > 0)
            .then(|| cache_key.map(|k| audio_cache_dir().join(sanitize_key(&k))))
            .flatten();

        if let Some(ref dir) = disk_dir {
            if let Some((first_chunk, total_len)) = try_read_disk_head(dir).await {
                let shared = Arc::new(SharedCache::new());
                if let Ok(mut guard) = shared.inner.lock() {
                    guard.insert(0, Arc::from(first_chunk));
                }
                let src = Self {
                    http,
                    url,
                    user_agent,
                    origin,
                    referer,
                    rt,
                    total_len,
                    pos: 0,
                    cache: shared,
                    disk_dir: Some(dir.clone()),
                    cancelled,
                };
                src.trigger_prefetch_window(1);
                return Ok(src);
            }
        }

        let end = (CHUNK_SIZE - 1) as u64;
        let (first_chunk, total_len) = fetch_range_with_retry(
            &http,
            &url,
            &user_agent,
            origin.as_deref(),
            referer.as_deref(),
            0,
            Some(end),
            &cancelled,
        )
        .await?;

        let first_arc: Arc<[u8]> = Arc::from(first_chunk);
        if let Some(ref dir) = disk_dir {
            let dir_c = dir.clone();
            let data_c = first_arc.clone();
            rt.spawn(async move {
                let _ = write_disk_meta(&dir_c, total_len).await;
                let _ = write_disk_chunk(&dir_c, 0, &data_c).await;
                prune_audio_cache(cache_max_bytes).await;
            });
        }

        let shared = Arc::new(SharedCache::new());
        if let Ok(mut guard) = shared.inner.lock() {
            guard.insert(0, first_arc);
        }

        let src = Self {
            http,
            url,
            user_agent,
            origin,
            referer,
            rt,
            total_len,
            pos: 0,
            cache: shared,
            disk_dir,
            cancelled,
        };
        src.trigger_prefetch_window(1);
        Ok(src)
    }

    fn fetch_chunk_blocking(&self, chunk_idx: u64) -> io::Result<Arc<[u8]>> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Stream cancelled",
            ));
        }

        let start = chunk_idx * CHUNK_SIZE as u64;
        if let Some(total) = self.total_len {
            if start >= total {
                return Ok(Arc::from(Vec::new()));
            }
        }

        let hit_chunk: Option<Arc<[u8]>> = {
            let mut guard = self
                .cache
                .inner
                .lock()
                .map_err(|_| io::Error::other("Cache mutex poisoned"))?;
            loop {
                if self.cancelled.load(Ordering::Relaxed) {
                    return Err(io::Error::new(
                        io::ErrorKind::Interrupted,
                        "Stream cancelled",
                    ));
                }
                if let Some(hit) = guard.get(chunk_idx) {
                    break Some(hit);
                }
                if guard.prefetching.contains(&chunk_idx) {
                    let (next_guard, _) = self
                        .cache
                        .cv
                        .wait_timeout(guard, Duration::from_millis(250))
                        .map_err(|_| io::Error::other("Cache condvar poisoned"))?;
                    guard = next_guard;
                    continue;
                }
                guard.prefetching.insert(chunk_idx);
                break None;
            }
        };
        if let Some(hit) = hit_chunk {
            self.trigger_prefetch_window(chunk_idx + 1);
            return Ok(hit);
        }

        // Check persistent disk chunk cache before hitting network.
        if let Some(ref dir) = self.disk_dir {
            if let Some(bytes) = read_disk_chunk_sync(dir, chunk_idx) {
                let arc: Arc<[u8]> = Arc::from(bytes);
                if let Ok(mut guard) = self.cache.inner.lock() {
                    guard.insert(chunk_idx, arc.clone());
                    self.cache.cv.notify_all();
                }
                self.trigger_prefetch_window(chunk_idx + 1);
                return Ok(arc);
            }
        }

        let end = match self.total_len {
            Some(total) => (start + CHUNK_SIZE as u64 - 1).min(total.saturating_sub(1)),
            None => start + CHUNK_SIZE as u64 - 1,
        };

        let http = self.http.clone();
        let url = self.url.clone();
        let ua = self.user_agent.clone();
        let origin = self.origin.clone();
        let referer = self.referer.clone();
        let cancelled = self.cancelled.clone();

        let fetch_res = self.rt.block_on(async move {
            fetch_range_with_retry(
                &http,
                &url,
                &ua,
                origin.as_deref(),
                referer.as_deref(),
                start,
                Some(end),
                &cancelled,
            )
            .await
        });

        match fetch_res {
            Ok((bytes, _)) => {
                let arc: Arc<[u8]> = Arc::from(bytes);
                if let Some(ref dir) = self.disk_dir {
                    let dir_c = dir.clone();
                    let data_c = arc.clone();
                    self.rt.spawn(async move {
                        let _ = write_disk_chunk(&dir_c, chunk_idx, &data_c).await;
                    });
                }
                if let Ok(mut guard) = self.cache.inner.lock() {
                    guard.insert(chunk_idx, arc.clone());
                    self.cache.cv.notify_all();
                }
                self.trigger_prefetch_window(chunk_idx + 1);
                Ok(arc)
            }
            Err(err) => {
                if let Ok(mut guard) = self.cache.inner.lock() {
                    guard.prefetching.remove(&chunk_idx);
                    self.cache.cv.notify_all();
                }
                if self.cancelled.load(Ordering::Relaxed) {
                    Err(io::Error::new(io::ErrorKind::Interrupted, err))
                } else {
                    Err(io::Error::new(io::ErrorKind::TimedOut, err))
                }
            }
        }
    }

    fn trigger_prefetch_window(&self, start_idx: u64) {
        for offset in 0..PREFETCH_AHEAD_CHUNKS {
            self.trigger_prefetch_single(start_idx + offset);
        }
    }

    fn trigger_prefetch_single(&self, next_idx: u64) {
        if self.cancelled.load(Ordering::Relaxed) {
            return;
        }
        let start = next_idx * CHUNK_SIZE as u64;
        if let Some(total) = self.total_len {
            if start >= total {
                return;
            }
        }

        if let Ok(mut guard) = self.cache.inner.lock() {
            if guard.get(next_idx).is_some() || guard.prefetching.contains(&next_idx) {
                return;
            }
            guard.prefetching.insert(next_idx);
        } else {
            return;
        }

        let end = match self.total_len {
            Some(total) => (start + CHUNK_SIZE as u64 - 1).min(total.saturating_sub(1)),
            None => start + CHUNK_SIZE as u64 - 1,
        };
        let http = self.http.clone();
        let url = self.url.clone();
        let ua = self.user_agent.clone();
        let origin = self.origin.clone();
        let referer = self.referer.clone();
        let cache = self.cache.clone();
        let disk_dir = self.disk_dir.clone();
        let cancelled = self.cancelled.clone();

        self.rt.spawn(async move {
            if cancelled.load(Ordering::Relaxed) {
                if let Ok(mut guard) = cache.inner.lock() {
                    guard.prefetching.remove(&next_idx);
                    cache.cv.notify_all();
                }
                return;
            }
            if let Some(ref dir) = disk_dir {
                if let Some(bytes) = read_disk_chunk_async(dir, next_idx).await {
                    if let Ok(mut guard) = cache.inner.lock() {
                        guard.insert(next_idx, Arc::from(bytes));
                        cache.cv.notify_all();
                    }
                    return;
                }
            }
            match fetch_range_with_retry(
                &http,
                &url,
                &ua,
                origin.as_deref(),
                referer.as_deref(),
                start,
                Some(end),
                &cancelled,
            )
            .await
            {
                Ok((bytes, _)) => {
                    let arc: Arc<[u8]> = Arc::from(bytes);
                    if let Some(ref dir) = disk_dir {
                        let _ = write_disk_chunk(dir, next_idx, &arc).await;
                    }
                    if let Ok(mut guard) = cache.inner.lock() {
                        guard.insert(next_idx, arc);
                        cache.cv.notify_all();
                    }
                }
                Err(_) => {
                    if let Ok(mut guard) = cache.inner.lock() {
                        guard.prefetching.remove(&next_idx);
                        cache.cv.notify_all();
                    }
                }
            }
        });
    }
}

impl Read for HttpRangeMediaSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        if let Some(total) = self.total_len {
            if self.pos >= total {
                return Ok(0);
            }
        }

        let chunk_idx = self.pos / CHUNK_SIZE as u64;
        let offset_in_chunk = (self.pos % CHUNK_SIZE as u64) as usize;
        let chunk = self.fetch_chunk_blocking(chunk_idx)?;
        if offset_in_chunk >= chunk.len() {
            return Ok(0);
        }

        let available = &chunk[offset_in_chunk..];
        let to_copy = available.len().min(buf.len());
        buf[..to_copy].copy_from_slice(&available[..to_copy]);
        self.pos += to_copy as u64;
        Ok(to_copy)
    }
}

impl Seek for HttpRangeMediaSource {
    fn seek(&mut self, style: SeekFrom) -> io::Result<u64> {
        let next_pos: i64 = match style {
            SeekFrom::Start(p) => p as i64,
            SeekFrom::Current(delta) => self.pos as i64 + delta,
            SeekFrom::End(delta) => {
                let total = self.total_len.ok_or_else(|| {
                    io::Error::new(io::ErrorKind::Unsupported, "Unknown stream length")
                })?;
                total as i64 + delta
            }
        };
        if next_pos < 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Seek before start of stream",
            ));
        }
        self.pos = next_pos as u64;
        Ok(self.pos)
    }
}

impl MediaSource for HttpRangeMediaSource {
    fn is_seekable(&self) -> bool {
        self.total_len.is_some()
    }

    fn byte_len(&self) -> Option<u64> {
        self.total_len
    }
}

async fn fetch_range_with_retry(
    http: &Client,
    url: &str,
    user_agent: &str,
    origin: Option<&str>,
    referer: Option<&str>,
    start: u64,
    end: Option<u64>,
    cancelled: &AtomicBool,
) -> Result<(Vec<u8>, Option<u64>), String> {
    let mut last_err = String::new();
    for attempt in 0..MAX_FETCH_ATTEMPTS {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Stream cancelled".to_string());
        }
        match fetch_range(http, url, user_agent, origin, referer, start, end).await {
            Ok(ok) => return Ok(ok),
            Err(err) => {
                last_err = err;
                if attempt + 1 < MAX_FETCH_ATTEMPTS {
                    tokio::time::sleep(Duration::from_millis(180 * (attempt as u64 + 1))).await;
                }
            }
        }
    }
    Err(last_err)
}

async fn fetch_range(
    http: &Client,
    url: &str,
    user_agent: &str,
    origin: Option<&str>,
    referer: Option<&str>,
    start: u64,
    end: Option<u64>,
) -> Result<(Vec<u8>, Option<u64>), String> {
    let range_hdr = match end {
        Some(e) => format!("bytes={start}-{e}"),
        None => format!("bytes={start}-"),
    };
    let mut req = http
        .get(url)
        .header("User-Agent", user_agent)
        .header("Range", range_hdr);
    if let Some(o) = origin.filter(|s| !s.is_empty()) {
        req = req.header("Origin", o);
    }
    if let Some(r) = referer.filter(|s| !s.is_empty()) {
        req = req.header("Referer", r);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("CDN HTTP error: {e}"))?;

    let status = resp.status();
    if !status.is_success() {
        return Err(format!("CDN returned HTTP {status}"));
    }

    let total_len = resp
        .headers()
        .get("content-range")
        .and_then(|v| v.to_str().ok())
        .and_then(parse_content_range_total)
        .or_else(|| {
            resp.headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .map(|len| start + len)
        });

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("CDN body read error: {e}"))?;
    Ok((bytes.to_vec(), total_len))
}

fn parse_content_range_total(header: &str) -> Option<u64> {
    let (_, total_part) = header.split_once('/')?;
    let trimmed = total_part.trim();
    if trimmed == "*" {
        None
    } else {
        trimmed.parse::<u64>().ok()
    }
}

pub fn audio_cache_dir() -> PathBuf {
    dirs::cache_dir()
        .or_else(dirs::data_local_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("FlopyTubeM")
        .join("audio_cache")
}

fn sanitize_key(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect()
}

fn chunk_path(dir: &Path, idx: u64) -> PathBuf {
    dir.join(format!("{idx:06}.chk"))
}

async fn try_read_disk_head(dir: &Path) -> Option<(Vec<u8>, Option<u64>)> {
    let meta_bytes = tokio::fs::read(dir.join("meta.txt")).await.ok()?;
    let meta_str = String::from_utf8(meta_bytes).ok()?;
    let total_len = meta_str.trim().parse::<u64>().ok().filter(|&n| n > 0);
    let chunk0 = tokio::fs::read(chunk_path(dir, 0)).await.ok()?;
    if chunk0.is_empty() {
        return None;
    }
    Some((chunk0, total_len))
}

async fn write_disk_meta(dir: &Path, total_len: Option<u64>) -> io::Result<()> {
    tokio::fs::create_dir_all(dir).await?;
    let val = total_len.map(|n| n.to_string()).unwrap_or_default();
    tokio::fs::write(dir.join("meta.txt"), val.as_bytes()).await
}

async fn write_disk_chunk(dir: &Path, idx: u64, data: &[u8]) -> io::Result<()> {
    if data.is_empty() {
        return Ok(());
    }
    tokio::fs::create_dir_all(dir).await?;
    let p = chunk_path(dir, idx);
    let tmp = dir.join(format!("{idx:06}.tmp"));
    tokio::fs::write(&tmp, data).await?;
    tokio::fs::rename(&tmp, &p).await
}

fn read_disk_chunk_sync(dir: &Path, idx: u64) -> Option<Vec<u8>> {
    std::fs::read(chunk_path(dir, idx)).ok().filter(|b| !b.is_empty())
}

async fn read_disk_chunk_async(dir: &Path, idx: u64) -> Option<Vec<u8>> {
    tokio::fs::read(chunk_path(dir, idx))
        .await
        .ok()
        .filter(|b| !b.is_empty())
}

pub async fn prune_audio_cache(max_bytes: u64) {
    if max_bytes == 0 {
        return;
    }
    let root = audio_cache_dir();
    let _ = tokio::task::spawn_blocking(move || {
        let Ok(entries) = std::fs::read_dir(&root) else {
            return;
        };
        let mut folders: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total: u64 = 0;
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let size = dir_bytes(&p);
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            total += size;
            folders.push((p, size, mtime));
        }
        if total <= max_bytes {
            return;
        }
        folders.sort_by_key(|(_, _, m)| *m);
        for (p, size, _) in folders {
            if total <= max_bytes {
                break;
            }
            if std::fs::remove_dir_all(&p).is_ok() {
                total = total.saturating_sub(size);
            }
        }
    })
    .await;
}

fn dir_bytes(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}
