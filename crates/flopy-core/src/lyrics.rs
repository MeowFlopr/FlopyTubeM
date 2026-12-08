use std::sync::OnceLock;

use regex::Regex;
use serde::Deserialize;

use crate::db::{FlopyDatabase, infer_lyrics_provider};
use crate::innertube::InnerTubeClient;
use crate::models::{LyricsData, LyricsLine, LyricsProvider, LyricsSource, Track, UserPreferences};

const LRCLIB_USER_AGENT: &str = "FlopyTubeM/2.0 (https://github.com/MeowFlopr/FlopyTubeM)";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LrcLibTrackDto {
    #[serde(default)]
    track_name: Option<String>,
    #[serde(default)]
    artist_name: Option<String>,
    #[serde(default)]
    duration: Option<f64>,
    #[serde(default)]
    instrumental: bool,
    #[serde(default)]
    plain_lyrics: Option<String>,
    #[serde(default)]
    synced_lyrics: Option<String>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResp {
    #[serde(default)]
    result: Option<NetEaseSearchResult>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSearchResult {
    #[serde(default)]
    songs: Vec<NetEaseSong>,
}

#[derive(Debug, Deserialize)]
struct NetEaseSong {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    duration: Option<u64>,
    #[serde(default)]
    artists: Vec<NetEaseArtist>,
}

#[derive(Debug, Deserialize)]
struct NetEaseArtist {
    #[serde(default)]
    name: String,
}

#[derive(Debug, Deserialize)]
struct NetEaseLyricResp {
    #[serde(default)]
    lrc: Option<NetEaseLyricText>,
}

#[derive(Debug, Deserialize)]
struct NetEaseLyricText {
    #[serde(default)]
    lyric: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LyricsOvhResp {
    #[serde(default)]
    lyrics: Option<String>,
}

pub fn parse_lrc(raw_lrc: Option<&str>) -> Vec<LyricsLine> {
    let Some(raw) = raw_lrc.filter(|s| !s.trim().is_empty()) else {
        return Vec::new();
    };
    let ts_re = timestamp_regex();
    let meta_re = metadata_regex();
    let mut parsed = Vec::new();
    let mut break_times: Vec<i64> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || meta_re.is_match(trimmed) {
            continue;
        }
        let matches: Vec<_> = ts_re.captures_iter(trimmed).collect();
        if matches.is_empty() {
            continue;
        }
        let text = ts_re.replace_all(trimmed, "").trim().to_string();
        for cap in matches {
            let Some(mins) = cap.get(1).and_then(|m| m.as_str().parse::<i64>().ok()) else {
                continue;
            };
            let Some(secs) = cap.get(2).and_then(|m| m.as_str().parse::<i64>().ok()) else {
                continue;
            };
            let millis = match cap.get(3).map(|m| m.as_str()) {
                None | Some("") => 0,
                Some(f) if f.len() == 1 => f.parse::<i64>().unwrap_or(0) * 100,
                Some(f) if f.len() == 2 => f.parse::<i64>().unwrap_or(0) * 10,
                Some(f) => f[..3].parse::<i64>().unwrap_or(0),
            };
            let ts_ms = mins * 60_000 + secs * 1000 + millis;
            if text.is_empty() || is_instrumental_marker(&text) {
                break_times.push(ts_ms);
                continue;
            }
            if is_credit_line(&text) {
                continue;
            }
            parsed.push(LyricsLine {
                start_time_ms: ts_ms,
                end_time_ms: None,
                text: text.clone(),
            });
        }
    }

    parsed.sort_by_key(|l| l.start_time_ms);
    break_times.sort_unstable();
    for i in 0..parsed.len() {
        let start = parsed[i].start_time_ms;
        let next_start = parsed.get(i + 1).map(|n| n.start_time_ms);
        let next_break = break_times
            .iter()
            .copied()
            .find(|&b| b > start && next_start.is_none_or(|n| b < n));
        parsed[i].end_time_ms = match (next_start, next_break) {
            (Some(n), Some(b)) => Some(n.min(b)),
            (Some(n), None) => Some(n),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
    }
    parsed
}

pub fn find_active_line_index(lines: &[LyricsLine], position_ms: i64) -> isize {
    if lines.is_empty() {
        return -1;
    }
    let idx = lines.partition_point(|l| l.start_time_ms <= position_ms);
    if idx == 0 {
        -1
    } else {
        (idx - 1) as isize
    }
}

pub fn default_online_lyrics_order() -> &'static [LyricsProvider] {
    &[
        LyricsProvider::Ytm,
        LyricsProvider::Lrclib,
        LyricsProvider::Netease,
        LyricsProvider::LyricsOvh,
    ]
}

pub fn empty_lyrics(track_id: &str, provider: Option<LyricsProvider>) -> LyricsData {
    LyricsData {
        track_id: track_id.to_string(),
        lines: Vec::new(),
        plain_text: None,
        source: LyricsSource::None,
        attribution: None,
        is_instrumental: false,
        provider,
    }
}

fn has_plain_or_instrumental(data: &LyricsData) -> bool {
    data.is_instrumental
        || data.plain_text.as_deref().is_some_and(|t| !t.trim().is_empty())
        || !data.lines.is_empty()
}

fn prepare_clean_query(track: &Track) -> (String, Vec<String>) {
    let mut clean_artists: Vec<String> = track
        .artists
        .iter()
        .flat_map(|a| split_artists(&a.name))
        .collect();
    clean_artists.dedup();

    let mut clean_title = normalize_title(&track.title);
    // YouTube video titles often come as "Artist - Song Title"; strip the artist prefix for external lookups.
    if let Some((head, tail)) = clean_title.split_once(" - ") {
        let head_norm = normalize_compare(head);
        let tail_clean = normalize_title(tail);
        if !tail_clean.is_empty() {
            let matches_known_artist = clean_artists
                .iter()
                .any(|a| normalize_compare(a) == head_norm || head_norm.contains(&normalize_compare(a)));
            if matches_known_artist {
                clean_title = tail_clean;
            } else if clean_artists.is_empty() && !head.trim().is_empty() {
                clean_artists.extend(split_artists(head));
                clean_title = tail_clean;
            }
        }
    }

    (clean_title, clean_artists)
}

pub async fn resolve_lyrics_for_request(
    client: &InnerTubeClient,
    db: &FlopyDatabase,
    track: &Track,
    provider: LyricsProvider,
    force_refresh: bool,
    prefs: &UserPreferences,
) -> LyricsData {
    if provider == LyricsProvider::WhisperAi {
        if let Ok(Some(cached)) = db.get_cached_lyrics_for_provider(&track.id, LyricsProvider::WhisperAi) {
            if prefs.cache_lyrics {
                let _ = db.cache_lyrics(&cached);
            }
            return cached;
        }
        return empty_lyrics(&track.id, Some(LyricsProvider::WhisperAi));
    }

    if provider == LyricsProvider::Auto {
        if prefs.cache_lyrics
            && !force_refresh
            && let Ok(Some(cached)) = db.get_cached_lyrics(&track.id)
        {
            return cached;
        }
        let data = fetch_lyrics_for_provider(
            client,
            track,
            LyricsProvider::Auto,
            &prefs.lyrics_sources,
        )
        .await;
        if prefs.cache_lyrics && data.source != LyricsSource::None {
            if let Some(prov) = data
                .provider
                .or_else(|| infer_lyrics_provider(data.source, data.attribution.as_deref()))
            {
                let _ = db.cache_lyrics_for_provider(prov, &data);
            } else {
                let _ = db.cache_lyrics(&data);
            }
        }
        return data;
    }

    if prefs.cache_lyrics
        && !force_refresh
        && let Ok(Some(cached)) = db.get_cached_lyrics_for_provider(&track.id, provider)
    {
        let _ = db.cache_lyrics(&cached);
        return cached;
    }

    let data = fetch_lyrics_for_provider(client, track, provider, &prefs.lyrics_sources).await;
    if prefs.cache_lyrics && data.source != LyricsSource::None {
        let _ = db.cache_lyrics_for_provider(provider, &data);
    }
    data
}

pub async fn fetch_lyrics(client: &InnerTubeClient, track: &Track) -> LyricsData {
    fetch_lyrics_for_provider(
        client,
        track,
        LyricsProvider::Auto,
        default_online_lyrics_order(),
    )
    .await
}

pub async fn fetch_lyrics_for_provider(
    client: &InnerTubeClient,
    track: &Track,
    provider: LyricsProvider,
    enabled_order: &[LyricsProvider],
) -> LyricsData {
    let (clean_title, clean_artists) = prepare_clean_query(track);
    let clean_artist = clean_artists.first().cloned().unwrap_or_default();

    match provider {
        LyricsProvider::Ytm => {
            return client
                .get_ytm_lyrics(&track.id)
                .await
                .ok()
                .flatten()
                .unwrap_or_else(|| empty_lyrics(&track.id, Some(LyricsProvider::Ytm)));
        }
        LyricsProvider::Lrclib => {
            return fetch_lrclib(client, track, &clean_title, &clean_artists)
                .await
                .unwrap_or_else(|| empty_lyrics(&track.id, Some(LyricsProvider::Lrclib)));
        }
        LyricsProvider::Netease => {
            if !clean_artists.is_empty()
                && let Some(ne) = fetch_netease(
                    client,
                    &track.id,
                    &clean_title,
                    &clean_artists,
                    track.duration_seconds,
                )
                .await
            {
                return ne;
            }
            return empty_lyrics(&track.id, Some(LyricsProvider::Netease));
        }
        LyricsProvider::LyricsOvh => {
            if !clean_artist.is_empty()
                && let Some(ovh) = fetch_lyrics_ovh(client, &track.id, &clean_artist, &clean_title).await
            {
                return ovh;
            }
            return empty_lyrics(&track.id, Some(LyricsProvider::LyricsOvh));
        }
        LyricsProvider::WhisperAi => {
            return empty_lyrics(&track.id, Some(LyricsProvider::WhisperAi));
        }
        LyricsProvider::Auto => {}
    }

    let order: Vec<LyricsProvider> = if enabled_order.is_empty() {
        default_online_lyrics_order().to_vec()
    } else {
        enabled_order
            .iter()
            .copied()
            .filter(|p| !matches!(p, LyricsProvider::Auto | LyricsProvider::WhisperAi))
            .collect()
    };

    if order.is_empty() {
        return empty_lyrics(&track.id, None);
    }

    let use_ytm = order.contains(&LyricsProvider::Ytm);
    let use_lrclib = order.contains(&LyricsProvider::Lrclib);

    let (ytm_res, lrc_res) = match (use_ytm, use_lrclib) {
        (true, true) => {
            let (y, l) = tokio::join!(
                client.get_ytm_lyrics(&track.id),
                fetch_lrclib(client, track, &clean_title, &clean_artists),
            );
            (y.ok().flatten(), l)
        }
        (true, false) => (client.get_ytm_lyrics(&track.id).await.ok().flatten(), None),
        (false, true) => (
            None,
            fetch_lrclib(client, track, &clean_title, &clean_artists).await,
        ),
        (false, false) => (None, None),
    };

    let mut plain_candidates: Vec<(LyricsProvider, LyricsData)> = Vec::new();
    if let Some(y) = ytm_res {
        if y.is_synced() && order.first() == Some(&LyricsProvider::Ytm) {
            return y;
        }
        plain_candidates.push((LyricsProvider::Ytm, y));
    }
    if let Some(l) = lrc_res {
        if l.is_synced() && order.first() == Some(&LyricsProvider::Lrclib) {
            return l;
        }
        plain_candidates.push((LyricsProvider::Lrclib, l));
    }

    // Check enabled sources in priority order for synced lyrics first.
    for &p in &order {
        if let Some((_, existing)) = plain_candidates.iter().find(|(prov, _)| *prov == p) {
            if existing.is_synced() {
                return existing.clone();
            }
            continue;
        }
        match p {
            LyricsProvider::Netease if !clean_artists.is_empty() => {
                if let Some(ne) = fetch_netease(
                    client,
                    &track.id,
                    &clean_title,
                    &clean_artists,
                    track.duration_seconds,
                )
                .await
                {
                    if ne.is_synced() {
                        return ne;
                    }
                    plain_candidates.push((LyricsProvider::Netease, ne));
                }
            }
            LyricsProvider::LyricsOvh if !clean_artist.is_empty() => {
                if let Some(ovh) =
                    fetch_lyrics_ovh(client, &track.id, &clean_artist, &clean_title).await
                {
                    plain_candidates.push((LyricsProvider::LyricsOvh, ovh));
                }
            }
            _ => {}
        }
    }

    for &p in &order {
        if let Some((_, cand)) = plain_candidates
            .iter()
            .find(|(prov, data)| *prov == p && has_plain_or_instrumental(data))
        {
            return cand.clone();
        }
    }

    empty_lyrics(&track.id, None)
}

fn split_artists(raw: &str) -> Vec<String> {
    let trimmed = raw.trim().trim_end_matches(" - Topic").trim();
    if trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("Unknown Artist")
        || trimmed == "Композиция"
    {
        return Vec::new();
    }
    trimmed
        .split([',', '&'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect()
}

fn normalize_title(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    s = paren_noise_regex().replace_all(&s, "").trim().to_string();
    s = bracket_noise_regex().replace_all(&s, "").trim().to_string();
    s = feat_suffix_regex().replace_all(&s, "").trim().to_string();
    if let Some((head, _)) = s.split_once(" - Official") {
        s = head.trim().to_string();
    }
    s
}

fn normalize_compare(raw: &str) -> String {
    let cleaned = normalize_title(raw);
    cleaned
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_matches(candidate: &str, target: &str) -> bool {
    let cand = normalize_compare(candidate);
    let targ = normalize_compare(target);
    if cand.is_empty() || targ.is_empty() {
        return false;
    }
    if cand == targ {
        return true;
    }
    let min_len = cand.chars().count().min(targ.chars().count());
    if min_len >= 4 && (cand.contains(&targ) || targ.contains(&cand)) {
        return true;
    }
    let cand_words: Vec<&str> = cand.split_whitespace().collect();
    let targ_words: Vec<&str> = targ.split_whitespace().collect();
    let shared = targ_words
        .iter()
        .filter(|w| cand_words.contains(w))
        .count();
    let denom = cand_words.len().max(targ_words.len());
    denom > 0 && shared * 10 >= denom * 7
}

fn artist_matches(candidate: &str, targets: &[String]) -> bool {
    if targets.is_empty() {
        return false;
    }
    let cand = normalize_compare(candidate);
    if cand.is_empty() {
        return false;
    }
    targets.iter().any(|t| {
        let targ = normalize_compare(t);
        if targ.is_empty() {
            return false;
        }
        cand == targ
            || (targ.chars().count() >= 3 && cand.contains(&targ))
            || (cand.chars().count() >= 3 && targ.contains(&cand))
    })
}

fn duration_within(target: Option<u64>, candidate_secs: Option<f64>, max_diff_secs: f64) -> bool {
    match (target.filter(|&d| d > 0), candidate_secs.filter(|&d| d > 0.0)) {
        (Some(t), Some(c)) => ((t as f64) - c).abs() <= max_diff_secs,
        _ => true,
    }
}

async fn fetch_lrclib(
    client: &InnerTubeClient,
    track: &Track,
    clean_title: &str,
    clean_artists: &[String],
) -> Option<LyricsData> {
    let http = client.http_client().await;
    if let Some(primary_artist) = clean_artists.first() {
        for title_attempt in [clean_title, track.title.as_str()] {
            if title_attempt.trim().is_empty() {
                continue;
            }
            let mut params = vec![
                ("track_name", title_attempt.to_string()),
                ("artist_name", primary_artist.clone()),
            ];
            if let Some(ref album) = track.album {
                if !album.name.trim().is_empty() {
                    params.push(("album_name", album.name.clone()));
                }
            }
            if let Some(dur) = track.duration_seconds.filter(|&d| d > 0) {
                params.push(("duration", dur.to_string()));
            }

            if let Ok(resp) = http
                .get("https://lrclib.net/api/get")
                .header("User-Agent", LRCLIB_USER_AGENT)
                .query(&params)
                .send()
                .await
                && resp.status().is_success()
                && let Ok(dto) = resp.json::<LrcLibTrackDto>().await
                && duration_within(track.duration_seconds, dto.duration, 18.0)
                && dto
                    .artist_name
                    .as_deref()
                    .is_none_or(|a| artist_matches(a, clean_artists))
                && let Some(data) = dto_to_lyrics(dto, &track.id)
            {
                return Some(data);
            }
        }
    }

    let dto = search_lrclib_multi(&http, clean_title, clean_artists, track.duration_seconds).await?;
    dto_to_lyrics(dto, &track.id)
}

async fn search_lrclib_multi(
    http: &reqwest::Client,
    clean_title: &str,
    clean_artists: &[String],
    duration_seconds: Option<u64>,
) -> Option<LrcLibTrackDto> {
    if clean_artists.is_empty() || clean_title.trim().is_empty() {
        return None;
    }

    let primary_artist = &clean_artists[0];
    let queries = vec![
        vec![
            ("track_name", clean_title.to_string()),
            ("artist_name", primary_artist.clone()),
        ],
        vec![("q", format!("{primary_artist} {clean_title}"))],
    ];

    for query in queries {
        let Ok(resp) = http
            .get("https://lrclib.net/api/search")
            .header("User-Agent", LRCLIB_USER_AGENT)
            .query(&query)
            .send()
            .await
        else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(list) = resp.json::<Vec<LrcLibTrackDto>>().await else {
            continue;
        };
        if let Some(best) = pick_best_lrclib(list, clean_title, clean_artists, duration_seconds) {
            return Some(best);
        }
    }
    None
}

fn pick_best_lrclib(
    list: Vec<LrcLibTrackDto>,
    clean_title: &str,
    clean_artists: &[String],
    duration_seconds: Option<u64>,
) -> Option<LrcLibTrackDto> {
    let target = duration_seconds.filter(|&d| d > 0).map(|d| d as f64);
    list.into_iter()
        .filter(|d| {
            let has_content = d.instrumental
                || d.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty())
                || d.plain_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            if !has_content {
                return false;
            }
            let title_ok = d
                .track_name
                .as_deref()
                .is_some_and(|t| title_matches(t, clean_title));
            let artist_ok = d
                .artist_name
                .as_deref()
                .is_some_and(|a| artist_matches(a, clean_artists));
            let dur_ok = duration_within(duration_seconds, d.duration, 15.0);
            title_ok && artist_ok && dur_ok
        })
        .min_by(|a, b| {
            let a_synced = a.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            let b_synced = b.synced_lyrics.as_deref().is_some_and(|s| !s.trim().is_empty());
            b_synced.cmp(&a_synced).then_with(|| {
                let da = match (target, a.duration) {
                    (Some(t), Some(d)) => (t - d).abs(),
                    _ => 15.0,
                };
                let db = match (target, b.duration) {
                    (Some(t), Some(d)) => (t - d).abs(),
                    _ => 15.0,
                };
                da.total_cmp(&db)
            })
        })
}

async fn fetch_netease(
    client: &InnerTubeClient,
    track_id: &str,
    clean_title: &str,
    clean_artists: &[String],
    duration_seconds: Option<u64>,
) -> Option<LyricsData> {
    let primary_artist = clean_artists.first()?;
    let http = client.http_client().await;
    let query = format!("{clean_title} {primary_artist}");

    let search_resp: NetEaseSearchResp = http
        .post("https://music.163.com/api/search/get")
        .header("Referer", "https://music.163.com/")
        .header("User-Agent", "Mozilla/5.0")
        .query(&[("s", query.as_str()), ("type", "1"), ("limit", "8")])
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;

    let songs = search_resp.result?.songs;
    let best_song = songs
        .into_iter()
        .filter(|song| {
            let name_ok = title_matches(&song.name, clean_title);
            let artist_ok = song
                .artists
                .iter()
                .any(|a| artist_matches(&a.name, clean_artists));
            let dur_secs = song.duration.map(|ms| (ms as f64) / 1000.0);
            let dur_ok = duration_within(duration_seconds, dur_secs, 15.0);
            name_ok && artist_ok && dur_ok
        })
        .min_by_key(|song| match (duration_seconds, song.duration) {
            (Some(target), Some(ms)) => ((target as i64) - ((ms / 1000) as i64)).abs(),
            _ => 15,
        })?;

    let lyric_resp: NetEaseLyricResp = http
        .get("https://music.163.com/api/song/lyric")
        .header("Referer", "https://music.163.com/")
        .header("User-Agent", "Mozilla/5.0")
        .query(&[("id", best_song.id.to_string()), ("lv", "-1".to_string())])
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;

    let raw_lrc = lyric_resp.lrc?.lyric?;
    let parsed = parse_lrc(Some(&raw_lrc));
    if !parsed.is_empty() {
        let plain = parsed
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        return Some(LyricsData {
            track_id: track_id.to_string(),
            lines: parsed,
            plain_text: Some(plain),
            source: LyricsSource::LrclibSynced,
            attribution: Some("NetEase".to_string()),
            is_instrumental: false,
            provider: Some(LyricsProvider::Netease),
        });
    }

    // Strip any malformed LRC tags (like NetEase `[00:00.00-1]`) and credit-only lines before falling back.
    let tag_re = any_lrc_tag_regex();
    let clean_lines: Vec<String> = raw_lrc
        .lines()
        .map(|l| tag_re.replace_all(l.trim(), "").trim().to_string())
        .filter(|l| !l.is_empty() && !is_credit_line(l) && !is_instrumental_marker(l))
        .collect();
    if clean_lines.is_empty() {
        return None;
    }
    let plain = clean_lines.join("\n");
    Some(LyricsData {
        track_id: track_id.to_string(),
        lines: Vec::new(),
        plain_text: Some(plain),
        source: LyricsSource::LrclibPlain,
        attribution: Some("NetEase".to_string()),
        is_instrumental: false,
        provider: Some(LyricsProvider::Netease),
    })
}

async fn fetch_lyrics_ovh(
    client: &InnerTubeClient,
    track_id: &str,
    artist: &str,
    title: &str,
) -> Option<LyricsData> {
    let http = client.http_client().await;
    let url = format!(
        "https://api.lyrics.ovh/v1/{}/{}",
        url::form_urlencoded::byte_serialize(artist.as_bytes()).collect::<String>(),
        url::form_urlencoded::byte_serialize(title.as_bytes()).collect::<String>(),
    );
    let resp = http.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: LyricsOvhResp = resp.json().await.ok()?;
    let plain = body.lyrics.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
    Some(LyricsData {
        track_id: track_id.to_string(),
        lines: Vec::new(),
        plain_text: Some(plain),
        source: LyricsSource::LrclibPlain,
        attribution: Some("Lyrics.ovh".to_string()),
        is_instrumental: false,
        provider: Some(LyricsProvider::LyricsOvh),
    })
}

fn dto_to_lyrics(dto: LrcLibTrackDto, track_id: &str) -> Option<LyricsData> {
    if dto.instrumental {
        return Some(LyricsData {
            track_id: track_id.to_string(),
            lines: Vec::new(),
            plain_text: None,
            source: LyricsSource::LrclibPlain,
            attribution: Some("LRCLIB".to_string()),
            is_instrumental: true,
            provider: Some(LyricsProvider::Lrclib),
        });
    }
    let parsed = parse_lrc(dto.synced_lyrics.as_deref());
    if !parsed.is_empty() {
        let plain = dto.plain_lyrics.unwrap_or_else(|| {
            parsed
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n")
        });
        return Some(LyricsData {
            track_id: track_id.to_string(),
            lines: parsed,
            plain_text: Some(plain),
            source: LyricsSource::LrclibSynced,
            attribution: Some("LRCLIB".to_string()),
            is_instrumental: false,
            provider: Some(LyricsProvider::Lrclib),
        });
    }
    let plain = dto.plain_lyrics.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
    Some(LyricsData {
        track_id: track_id.to_string(),
        lines: Vec::new(),
        plain_text: Some(plain),
        source: LyricsSource::LrclibPlain,
        attribution: Some("LRCLIB".to_string()),
        is_instrumental: false,
        provider: Some(LyricsProvider::Lrclib),
    })
}

fn timestamp_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[(\d{1,3}):(\d{2})(?:\.(\d{1,3}))?]").expect("valid lrc ts"))
}

fn metadata_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\[[a-zA-Z]{1,6}:[^]]*]$").expect("valid lrc meta"))
}

fn paren_noise_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)\s*\([^)]*(official|audio|lyrics|video|feat\.?|ft\.?|speed\s*up|sped\s*up|slowed|reverb|remix|live|remaster|russian\s*ver|cover|ver\.?)[^)]*\)")
            .expect("valid paren regex")
    })
}

fn bracket_noise_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\s*\[[^\]]*]").expect("valid bracket regex"))
}

fn feat_suffix_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?i)\s+(feat\.?|ft\.?)\s+.*$").expect("valid feat regex"))
}

fn any_lrc_tag_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[[^\]]*]").expect("valid any lrc tag regex"))
}

fn is_instrumental_marker(text: &str) -> bool {
    let t = text.trim();
    t.is_empty()
        || matches!(t, "♪" | "♫" | "..." | "…" | "~" | "-")
        || t.eq_ignore_ascii_case("instrumental")
        || t == "纯音乐，请欣赏"
}

fn is_credit_line(text: &str) -> bool {
    let trimmed = text.trim();
    if let Some((head, _)) = trimmed.split_once([':', '：']) {
        let key = head.trim();
        let low = key.to_ascii_lowercase();
        if matches!(
            key,
            "作词" | "作曲" | "编曲" | "制作人" | "混音" | "母带" | "和声" | "录音" | "监制"
                | "出品" | "发行" | "统筹" | "吉他" | "贝斯" | "鼓" | "钢琴" | "弦乐"
        ) || matches!(
            low.as_str(),
            "lyricist" | "lyrics" | "composer" | "arranger" | "producer" | "mixed by" | "mastered by"
                | "op" | "sp"
        ) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lrclib_picker_rejects_mismatched_artist_and_duration() {
        let wrong_artist = LrcLibTrackDto {
            track_name: Some("Static".to_string()),
            artist_name: Some("Someone Else".to_string()),
            duration: Some(150.0),
            instrumental: false,
            plain_lyrics: Some("Bulldozer crush".to_string()),
            synced_lyrics: Some("[00:10.00]Bulldozer crush".to_string()),
        };
        let right_artist = LrcLibTrackDto {
            track_name: Some("Static".to_string()),
            artist_name: Some("Ronika".to_string()),
            duration: Some(247.0),
            instrumental: false,
            plain_lyrics: Some("Actual lyrics".to_string()),
            synced_lyrics: Some("[00:10.00]Actual lyrics".to_string()),
        };

        let picked = pick_best_lrclib(
            vec![wrong_artist.clone()],
            "Static",
            &["Ronika".to_string()],
            Some(247),
        );
        assert!(picked.is_none());

        let picked_ok = pick_best_lrclib(
            vec![wrong_artist, right_artist],
            "Static",
            &["Ronika".to_string()],
            Some(247),
        );
        assert_eq!(
            picked_ok.and_then(|d| d.artist_name).as_deref(),
            Some("Ronika")
        );
    }

    #[test]
    fn lrc_parser_caps_instrumental_breaks_and_filters_credits() {
        let raw = "[00:00.00-1] 作曲 : Someone\n[00:00.00-1] 制作人 : Producer\n[00:10.00]First line\n[00:15.00]\n[00:45.00]Second line";
        let lines = parse_lrc(Some(raw));
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "First line");
        assert_eq!(lines[0].end_time_ms, Some(15_000));
        assert_eq!(lines[1].text, "Second line");

        let tag_re = any_lrc_tag_regex();
        let credit_only = "[00:00.00-1] 作曲 : Bernhard von Webenau\n[00:00.00-1] 制作人 : Luca Barro";
        let left: Vec<String> = credit_only
            .lines()
            .map(|l| tag_re.replace_all(l.trim(), "").trim().to_string())
            .filter(|l| !l.is_empty() && !is_credit_line(l) && !is_instrumental_marker(l))
            .collect();
        assert!(left.is_empty());
    }
}
