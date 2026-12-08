use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};

use crate::error::{FlopyError, FlopyResult};
use crate::models::{
    AccountSession, AlbumRef, ArtistPlayStat, ArtistRef, DownloadedTrack, LastPlaybackState,
    LikeStatus, ListeningStats, LocalPlaylistSummary, LyricsData, LyricsLine, LyricsProvider,
    LyricsSource, LyricsSourceOption, Track,
    TrackPlayStat, UserPreferences,
};

#[derive(Clone)]
pub struct FlopyDatabase {
    conn: Arc<Mutex<Connection>>,
    db_path: PathBuf,
}

impl FlopyDatabase {
    pub fn open_default() -> FlopyResult<Self> {
        let base_dir = dirs::data_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."))
            .join("FlopyTubeM");
        std::fs::create_dir_all(&base_dir)
            .map_err(|e| FlopyError::Internal(format!("Cannot create data directory: {e}")))?;
        Self::open_path(base_dir.join("flopytubem_v2.db"))
    }

    pub fn open_path(path: impl AsRef<Path>) -> FlopyResult<Self> {
        let db_path = path.as_ref().to_path_buf();
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| FlopyError::Internal(format!("Cannot create db parent dir: {e}")))?;
        }
        let conn = Connection::open(&db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        init_schema(&conn)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            db_path,
        })
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    fn lock_conn(&self) -> FlopyResult<std::sync::MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|_| FlopyError::Internal("Database mutex poisoned".to_string()))
    }

    pub fn get_session(&self) -> FlopyResult<Option<AccountSession>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT cookie_header, visitor_data, data_sync_id, account_name, account_handle, avatar_url
             FROM account_session WHERE id = 1",
            [],
            |row| {
                Ok(AccountSession {
                    cookie_header: row.get(0)?,
                    visitor_data: row.get(1)?,
                    data_sync_id: row.get(2)?,
                    account_name: row.get(3)?,
                    account_handle: row.get(4)?,
                    avatar_url: row.get(5)?,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn save_session(&self, session: &AccountSession) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO account_session
             (id, cookie_header, visitor_data, data_sync_id, account_name, account_handle, avatar_url, updated_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                session.cookie_header,
                session.visitor_data,
                session.data_sync_id,
                session.account_name,
                session.account_handle,
                session.avatar_url,
                now_epoch_ms(),
            ],
        )?;
        Ok(())
    }

    pub fn clear_session(&self) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM account_session", [])?;
        Ok(())
    }

    pub fn get_preferences(&self) -> FlopyResult<UserPreferences> {
        let conn = self.lock_conn()?;
        let raw: Option<String> = conn
            .query_row(
                "SELECT json_payload FROM preferences_v2 WHERE id = 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match raw {
            Some(json_str) => Ok(serde_json::from_str(&json_str).unwrap_or_default()),
            None => Ok(UserPreferences::default()),
        }
    }

    pub fn save_preferences(&self, prefs: &UserPreferences) -> FlopyResult<()> {
        let json_payload = serde_json::to_string(prefs)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO preferences_v2 (id, json_payload, updated_at)
             VALUES (1, ?1, ?2)",
            params![json_payload, now_epoch_ms()],
        )?;
        Ok(())
    }

    pub fn record_playback(&self, track: &Track) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO playback_history
             (track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                track.id,
                track.title,
                track.artist_display(),
                track.album.as_ref().and_then(|a| a.id.as_deref()),
                track.album.as_ref().map(|a| a.name.as_str()),
                track.duration_seconds.map(|d| d as i64),
                track.thumbnail_url.as_deref(),
                now_epoch_ms(),
            ],
        )?;
        Ok(())
    }

    pub fn get_history(&self, limit: usize) -> FlopyResult<Vec<Track>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url
             FROM playback_history ORDER BY played_at DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |row| row_to_track(row, LikeStatus::None))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn get_liked_tracks(&self) -> FlopyResult<Vec<Track>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url
             FROM liked_tracks ORDER BY liked_at DESC",
        )?;
        let rows = stmt.query_map([], |row| row_to_track(row, LikeStatus::Like))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn is_liked(&self, track_id: &str) -> FlopyResult<bool> {
        let conn = self.lock_conn()?;
        let exists: bool = conn.query_row(
            "SELECT COUNT(*) > 0 FROM liked_tracks WHERE track_id = ?1",
            [track_id],
            |row| row.get(0),
        )?;
        Ok(exists)
    }

    pub fn get_liked_ids(&self) -> FlopyResult<std::collections::HashSet<String>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare("SELECT track_id FROM liked_tracks")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<std::collections::HashSet<_>, _>>()
            .map_err(Into::into)
    }

    pub fn set_like(&self, track: &Track, liked: bool) -> FlopyResult<bool> {
        let conn = self.lock_conn()?;
        if !liked {
            conn.execute("DELETE FROM liked_tracks WHERE track_id = ?1", [&track.id])?;
            Ok(false)
        } else {
            conn.execute(
                "INSERT OR REPLACE INTO liked_tracks
                 (track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, liked_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    track.id,
                    track.title,
                    track.artist_display(),
                    track.album.as_ref().and_then(|a| a.id.as_deref()),
                    track.album.as_ref().map(|a| a.name.as_str()),
                    track.duration_seconds.map(|d| d as i64),
                    track.thumbnail_url.as_deref(),
                    now_epoch_ms(),
                ],
            )?;
            Ok(true)
        }
    }

    pub fn toggle_like(&self, track: &Track) -> FlopyResult<bool> {
        let currently_liked = self.is_liked(&track.id)?;
        self.set_like(track, !currently_liked)
    }

    pub fn record_play_start(&self, track: &Track) -> FlopyResult<()> {
        let now = now_epoch_ms();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO track_play_stats
             (track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, play_count, total_listened_ms, last_played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 0, ?8)
             ON CONFLICT(track_id) DO UPDATE SET
               title = excluded.title,
               artist_names = excluded.artist_names,
               album_id = COALESCE(excluded.album_id, track_play_stats.album_id),
               album_name = COALESCE(excluded.album_name, track_play_stats.album_name),
               duration_seconds = COALESCE(excluded.duration_seconds, track_play_stats.duration_seconds),
               thumbnail_url = COALESCE(excluded.thumbnail_url, track_play_stats.thumbnail_url),
               play_count = track_play_stats.play_count + 1,
               last_played_at = excluded.last_played_at",
            params![
                track.id,
                track.title,
                track.artist_display(),
                track.album.as_ref().and_then(|a| a.id.as_deref()),
                track.album.as_ref().map(|a| a.name.as_str()),
                track.duration_seconds.map(|d| d as i64),
                track.thumbnail_url.as_deref(),
                now,
            ],
        )?;
        Ok(())
    }

    pub fn record_listening_ms(&self, track: &Track, delta_ms: u64, position_ms: u64) -> FlopyResult<()> {
        let now = now_epoch_ms();
        let track_json = serde_json::to_string(track)?;
        let conn = self.lock_conn()?;
        if delta_ms > 0 {
            conn.execute(
                "INSERT INTO listening_events (track_id, listened_ms, recorded_at) VALUES (?1, ?2, ?3)",
                params![track.id, delta_ms as i64, now],
            )?;
            conn.execute(
                "INSERT INTO track_play_stats
                 (track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, play_count, total_listened_ms, last_played_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?9)
                 ON CONFLICT(track_id) DO UPDATE SET
                   total_listened_ms = track_play_stats.total_listened_ms + excluded.total_listened_ms,
                   last_played_at = excluded.last_played_at",
                params![
                    track.id,
                    track.title,
                    track.artist_display(),
                    track.album.as_ref().and_then(|a| a.id.as_deref()),
                    track.album.as_ref().map(|a| a.name.as_str()),
                    track.duration_seconds.map(|d| d as i64),
                    track.thumbnail_url.as_deref(),
                    delta_ms as i64,
                    now,
                ],
            )?;
        }
        conn.execute(
            "INSERT OR REPLACE INTO last_playback_state (id, track_json, position_ms, updated_at)
             VALUES (1, ?1, ?2, ?3)",
            params![track_json, position_ms as i64, now],
        )?;
        Ok(())
    }

    pub fn get_last_playback_state(&self) -> FlopyResult<Option<LastPlaybackState>> {
        let conn = self.lock_conn()?;
        let row: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT track_json, position_ms, updated_at FROM last_playback_state WHERE id = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((json_str, pos, updated_at)) = row else {
            return Ok(None);
        };
        let Ok(mut track) = serde_json::from_str::<Track>(&json_str) else {
            return Ok(None);
        };
        track.thumbnail_url = track
            .thumbnail_url
            .map(|u| crate::innertube::parsers::upgrade_thumbnail_resolution(&u));
        Ok(Some(LastPlaybackState {
            track,
            position_ms: pos.max(0) as u64,
            updated_at,
        }))
    }

    pub fn get_listening_stats(
        &self,
        day_start_ms: i64,
        week_start_ms: i64,
        month_start_ms: i64,
    ) -> FlopyResult<ListeningStats> {
        let conn = self.lock_conn()?;
        let sum_since = |since: i64| -> FlopyResult<u64> {
            let val: i64 = conn.query_row(
                "SELECT COALESCE(SUM(listened_ms), 0) FROM listening_events WHERE recorded_at >= ?1",
                [since],
                |r| r.get(0),
            )?;
            Ok(val.max(0) as u64)
        };

        let today_ms = sum_since(day_start_ms)?;
        let week_ms = sum_since(week_start_ms)?;
        let month_ms = sum_since(month_start_ms)?;
        let all_time_ms: i64 = conn.query_row(
            "SELECT COALESCE(SUM(listened_ms), 0) FROM listening_events",
            [],
            |r| r.get(0),
        )?;
        let total_plays: i64 = conn.query_row(
            "SELECT COALESCE(SUM(play_count), 0) FROM track_play_stats",
            [],
            |r| r.get(0),
        )?;

        let mut stmt = conn.prepare(
            "SELECT track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url,
                    play_count, total_listened_ms, last_played_at
             FROM track_play_stats
             WHERE total_listened_ms > 0 OR play_count > 0
             ORDER BY total_listened_ms DESC, play_count DESC
             LIMIT 10",
        )?;
        let top_tracks: Vec<TrackPlayStat> = stmt
            .query_map([], |row| {
                let track = row_to_track(row, LikeStatus::None)?;
                let play_count: i64 = row.get(7)?;
                let total_listened_ms: i64 = row.get(8)?;
                let last_played_at: i64 = row.get(9)?;
                Ok(TrackPlayStat {
                    track,
                    play_count: play_count.max(0) as u64,
                    total_listened_ms: total_listened_ms.max(0) as u64,
                    last_played_at,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let mut artist_stmt = conn.prepare(
            "SELECT artist_names, SUM(total_listened_ms) AS ms, SUM(play_count) AS pc
             FROM track_play_stats
             WHERE total_listened_ms > 0 OR play_count > 0
             GROUP BY artist_names
             ORDER BY ms DESC, pc DESC
             LIMIT 6",
        )?;
        let top_artists: Vec<ArtistPlayStat> = artist_stmt
            .query_map([], |row| {
                let name: String = row.get(0)?;
                let ms: i64 = row.get(1)?;
                let pc: i64 = row.get(2)?;
                Ok(ArtistPlayStat {
                    name,
                    total_listened_ms: ms.max(0) as u64,
                    play_count: pc.max(0) as u64,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;

        let favorite_track = top_tracks.first().cloned();
        Ok(ListeningStats {
            today_ms,
            week_ms,
            month_ms,
            all_time_ms: all_time_ms.max(0) as u64,
            total_plays: total_plays.max(0) as u64,
            favorite_track,
            top_tracks,
            top_artists,
        })
    }

    pub fn get_playlists(&self) -> FlopyResult<Vec<LocalPlaylistSummary>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT p.id, p.title, p.description, p.created_at, COUNT(t.track_id)
             FROM local_playlists p
             LEFT JOIN local_playlist_tracks t ON p.id = t.playlist_id
             GROUP BY p.id
             ORDER BY p.created_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let count: i64 = row.get(4)?;
            Ok(LocalPlaylistSummary {
                id: row.get(0)?,
                title: row.get(1)?,
                description: row.get(2)?,
                created_at: row.get(3)?,
                track_count: count.max(0) as usize,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn create_playlist(&self, title: &str, description: Option<&str>) -> FlopyResult<String> {
        let id = format!("local_{}", now_epoch_ms());
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT INTO local_playlists (id, title, description, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, title.trim(), description, now_epoch_ms()],
        )?;
        Ok(id)
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
        )?;
        conn.execute("DELETE FROM local_playlists WHERE id = ?1", [playlist_id])?;
        Ok(())
    }

    pub fn get_playlist_tracks(&self, playlist_id: &str) -> FlopyResult<Vec<Track>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url
             FROM local_playlist_tracks
             WHERE playlist_id = ?1
             ORDER BY position ASC, added_at ASC",
        )?;
        let rows = stmt.query_map([playlist_id], |row| row_to_track(row, LikeStatus::None))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn add_track_to_playlist(&self, playlist_id: &str, track: &Track) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        let count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM local_playlist_tracks WHERE playlist_id = ?1",
            [playlist_id],
            |row| row.get(0),
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO local_playlist_tracks
             (playlist_id, track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, position, added_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                playlist_id,
                track.id,
                track.title,
                track.artist_display(),
                track.album.as_ref().and_then(|a| a.id.as_deref()),
                track.album.as_ref().map(|a| a.name.as_str()),
                track.duration_seconds.map(|d| d as i64),
                track.thumbnail_url.as_deref(),
                count,
                now_epoch_ms(),
            ],
        )?;
        Ok(())
    }

    pub fn remove_track_from_playlist(&self, playlist_id: &str, track_id: &str) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "DELETE FROM local_playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )?;
        Ok(())
    }

    pub fn record_search_query(&self, query: &str) -> FlopyResult<()> {
        let clean = query.trim();
        if clean.is_empty() {
            return Ok(());
        }
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO search_history (query, searched_at) VALUES (?1, ?2)",
            params![clean, now_epoch_ms()],
        )?;
        Ok(())
    }

    pub fn get_search_history(&self, limit: usize) -> FlopyResult<Vec<String>> {
        let conn = self.lock_conn()?;
        let mut stmt =
            conn.prepare("SELECT query FROM search_history ORDER BY searched_at DESC LIMIT ?1")?;
        let rows = stmt.query_map([limit as i64], |row| row.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
    }

    pub fn delete_search_query(&self, query: &str) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM search_history WHERE query = ?1", [query])?;
        Ok(())
    }

    pub fn clear_search_history(&self) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    pub fn clear_lyrics_cache(&self) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM lyrics_cache", [])?;
        conn.execute("DELETE FROM lyrics_source_cache", [])?;
        Ok(())
    }

    pub fn get_cached_lyrics(&self, track_id: &str) -> FlopyResult<Option<LyricsData>> {
        let conn = self.lock_conn()?;
        conn.query_row(
            "SELECT track_id, source, lines_json, plain_text, attribution, is_instrumental
             FROM lyrics_cache WHERE track_id = ?1",
            [track_id],
            |row| {
                let source_raw: String = row.get(1)?;
                let lines_raw: String = row.get(2)?;
                let attribution: Option<String> = row.get(4)?;
                let is_inst: i64 = row.get(5)?;
                let lines: Vec<LyricsLine> = serde_json::from_str(&lines_raw).unwrap_or_default();
                let source: LyricsSource = serde_json::from_str(&format!("\"{source_raw}\""))
                    .unwrap_or(LyricsSource::None);
                let provider = infer_lyrics_provider(source, attribution.as_deref());
                Ok(LyricsData {
                    track_id: row.get(0)?,
                    lines,
                    plain_text: row.get(3)?,
                    source,
                    attribution,
                    is_instrumental: is_inst != 0,
                    provider,
                })
            },
        )
        .optional()
        .map_err(Into::into)
    }

    pub fn cache_lyrics(&self, lyrics: &LyricsData) -> FlopyResult<()> {
        if lyrics.source == LyricsSource::None {
            return Ok(());
        }
        let source_str = serde_json::to_string(&lyrics.source)?
            .trim_matches('"')
            .to_string();
        let lines_json = serde_json::to_string(&lyrics.lines)?;
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO lyrics_cache
             (track_id, source, lines_json, plain_text, attribution, is_instrumental, cached_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                lyrics.track_id,
                source_str,
                lines_json,
                lyrics.plain_text,
                lyrics.attribution,
                if lyrics.is_instrumental { 1i64 } else { 0i64 },
                now_epoch_ms(),
            ],
        )?;
        Ok(())
    }

    pub fn cache_lyrics_for_provider(
        &self,
        provider: LyricsProvider,
        lyrics: &LyricsData,
    ) -> FlopyResult<()> {
        if lyrics.source == LyricsSource::None || provider == LyricsProvider::Auto {
            return Ok(());
        }
        let provider_str = serde_json::to_string(&provider)?
            .trim_matches('"')
            .to_string();
        let source_str = serde_json::to_string(&lyrics.source)?
            .trim_matches('"')
            .to_string();
        let lines_json = serde_json::to_string(&lyrics.lines)?;
        let now = now_epoch_ms();
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO lyrics_source_cache
             (track_id, provider, source, lines_json, plain_text, attribution, is_instrumental, cached_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                lyrics.track_id,
                provider_str,
                source_str,
                lines_json,
                lyrics.plain_text,
                lyrics.attribution,
                if lyrics.is_instrumental { 1i64 } else { 0i64 },
                now,
            ],
        )?;
        conn.execute(
            "INSERT OR REPLACE INTO lyrics_cache
             (track_id, source, lines_json, plain_text, attribution, is_instrumental, cached_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                lyrics.track_id,
                source_str,
                lines_json,
                lyrics.plain_text,
                lyrics.attribution,
                if lyrics.is_instrumental { 1i64 } else { 0i64 },
                now,
            ],
        )?;
        Ok(())
    }

    pub fn get_cached_lyrics_for_provider(
        &self,
        track_id: &str,
        provider: LyricsProvider,
    ) -> FlopyResult<Option<LyricsData>> {
        if provider == LyricsProvider::Auto {
            return self.get_cached_lyrics(track_id);
        }
        let provider_str = serde_json::to_string(&provider)?
            .trim_matches('"')
            .to_string();
        let conn = self.lock_conn()?;
        let row = conn
            .query_row(
                "SELECT track_id, source, lines_json, plain_text, attribution, is_instrumental
                 FROM lyrics_source_cache WHERE track_id = ?1 AND provider = ?2",
                params![track_id, provider_str],
                |row| {
                    let source_raw: String = row.get(1)?;
                    let lines_raw: String = row.get(2)?;
                    let is_inst: i64 = row.get(5)?;
                    let lines: Vec<LyricsLine> =
                        serde_json::from_str(&lines_raw).unwrap_or_default();
                    let source: LyricsSource = serde_json::from_str(&format!("\"{source_raw}\""))
                        .unwrap_or(LyricsSource::None);
                    Ok(LyricsData {
                        track_id: row.get(0)?,
                        lines,
                        plain_text: row.get(3)?,
                        source,
                        attribution: row.get(4)?,
                        is_instrumental: is_inst != 0,
                        provider: Some(provider),
                    })
                },
            )
            .optional()?;
        drop(conn);
        if row.is_some() {
            return Ok(row);
        }
        if let Some(legacy) = self.get_cached_lyrics(track_id)?
            && legacy.provider == Some(provider)
        {
            return Ok(Some(legacy));
        }
        Ok(None)
    }

    pub fn list_cached_lyrics_providers(
        &self,
        track_id: &str,
    ) -> FlopyResult<Vec<LyricsSourceOption>> {
        let mut options = Vec::new();
        {
            let conn = self.lock_conn()?;
            let mut stmt = conn.prepare(
                "SELECT provider, source, lines_json, attribution
                 FROM lyrics_source_cache WHERE track_id = ?1",
            )?;
            let rows = stmt.query_map([track_id], |row| {
                let prov_raw: String = row.get(0)?;
                let source_raw: String = row.get(1)?;
                let lines_raw: String = row.get(2)?;
                let attribution: Option<String> = row.get(3)?;
                let provider: LyricsProvider = serde_json::from_str(&format!("\"{prov_raw}\""))
                    .unwrap_or(LyricsProvider::Auto);
                let source: LyricsSource = serde_json::from_str(&format!("\"{source_raw}\""))
                    .unwrap_or(LyricsSource::None);
                let lines: Vec<LyricsLine> = serde_json::from_str(&lines_raw).unwrap_or_default();
                let synced = matches!(
                    source,
                    LyricsSource::YtmTimed | LyricsSource::LrclibSynced | LyricsSource::WhisperAi
                ) && !lines.is_empty();
                Ok(LyricsSourceOption {
                    provider,
                    cached: true,
                    synced,
                    attribution,
                })
            })?;
            for r in rows {
                let opt = r?;
                if opt.provider != LyricsProvider::Auto {
                    options.push(opt);
                }
            }
        }
        if let Some(legacy) = self.get_cached_lyrics(track_id)?
            && let Some(prov) = legacy.provider
            && prov != LyricsProvider::Auto
            && !options.iter().any(|o| o.provider == prov)
        {
            options.push(LyricsSourceOption {
                provider: prov,
                cached: true,
                synced: legacy.is_synced(),
                attribution: legacy.attribution,
            });
        }
        Ok(options)
    }

    pub fn save_downloaded_track(&self, item: &DownloadedTrack) -> FlopyResult<()> {
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR REPLACE INTO downloaded_tracks
             (track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url, file_path, file_size_bytes, mime_type, downloaded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                item.track.id,
                item.track.title,
                item.track.artist_display(),
                item.track.album.as_ref().and_then(|a| a.id.as_deref()),
                item.track.album.as_ref().map(|a| a.name.as_str()),
                item.track.duration_seconds.map(|d| d as i64),
                item.track.thumbnail_url.as_deref(),
                item.file_path,
                item.file_size_bytes as i64,
                item.mime_type,
                item.downloaded_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_downloaded_tracks(&self) -> FlopyResult<Vec<DownloadedTrack>> {
        let conn = self.lock_conn()?;
        let mut stmt = conn.prepare(
            "SELECT track_id, title, artist_names, album_id, album_name, duration_seconds, thumbnail_url,
                    file_path, file_size_bytes, mime_type, downloaded_at
             FROM downloaded_tracks
             ORDER BY downloaded_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            let track = row_to_track(row, LikeStatus::None)?;
            let file_path: String = row.get(7)?;
            let file_size_bytes: i64 = row.get(8)?;
            let mime_type: String = row.get(9)?;
            let downloaded_at: i64 = row.get(10)?;
            Ok(DownloadedTrack {
                track,
                file_path,
                file_size_bytes: file_size_bytes.max(0) as u64,
                mime_type,
                downloaded_at,
            })
        })?;
        Ok(rows
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .filter(|d| std::path::Path::new(&d.file_path).is_file())
            .collect())
    }

    pub fn get_downloaded_track_path(&self, track_id: &str) -> FlopyResult<Option<String>> {
        let conn = self.lock_conn()?;
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM downloaded_tracks WHERE track_id = ?1",
                [track_id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(path.filter(|p| std::path::Path::new(p).is_file()))
    }

    pub fn remove_downloaded_track(&self, track_id: &str) -> FlopyResult<Option<String>> {
        let conn = self.lock_conn()?;
        let path: Option<String> = conn
            .query_row(
                "SELECT file_path FROM downloaded_tracks WHERE track_id = ?1",
                [track_id],
                |row| row.get(0),
            )
            .optional()?;
        conn.execute("DELETE FROM downloaded_tracks WHERE track_id = ?1", [track_id])?;
        Ok(path)
    }
}

fn init_schema(conn: &Connection) -> FlopyResult<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS account_session (
            id INTEGER NOT NULL PRIMARY KEY,
            cookie_header TEXT NOT NULL,
            visitor_data TEXT,
            data_sync_id TEXT,
            account_name TEXT,
            account_handle TEXT,
            avatar_url TEXT,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS preferences_v2 (
            id INTEGER NOT NULL PRIMARY KEY,
            json_payload TEXT NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS playback_history (
            track_id TEXT NOT NULL PRIMARY KEY,
            title TEXT NOT NULL,
            artist_names TEXT NOT NULL,
            album_id TEXT,
            album_name TEXT,
            duration_seconds INTEGER,
            thumbnail_url TEXT,
            played_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS liked_tracks (
            track_id TEXT NOT NULL PRIMARY KEY,
            title TEXT NOT NULL,
            artist_names TEXT NOT NULL,
            album_id TEXT,
            album_name TEXT,
            duration_seconds INTEGER,
            thumbnail_url TEXT,
            liked_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS local_playlists (
            id TEXT NOT NULL PRIMARY KEY,
            title TEXT NOT NULL,
            description TEXT,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS local_playlist_tracks (
            playlist_id TEXT NOT NULL,
            track_id TEXT NOT NULL,
            title TEXT NOT NULL,
            artist_names TEXT NOT NULL,
            album_id TEXT,
            album_name TEXT,
            duration_seconds INTEGER,
            thumbnail_url TEXT,
            position INTEGER NOT NULL,
            added_at INTEGER NOT NULL,
            PRIMARY KEY (playlist_id, track_id)
        );
        CREATE TABLE IF NOT EXISTS search_history (
            query TEXT NOT NULL PRIMARY KEY,
            searched_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS lyrics_cache (
            track_id TEXT NOT NULL PRIMARY KEY,
            source TEXT NOT NULL,
            lines_json TEXT NOT NULL,
            plain_text TEXT,
            attribution TEXT,
            is_instrumental INTEGER NOT NULL,
            cached_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS lyrics_source_cache (
            track_id TEXT NOT NULL,
            provider TEXT NOT NULL,
            source TEXT NOT NULL,
            lines_json TEXT NOT NULL,
            plain_text TEXT,
            attribution TEXT,
            is_instrumental INTEGER NOT NULL,
            cached_at INTEGER NOT NULL,
            PRIMARY KEY (track_id, provider)
        );
        CREATE TABLE IF NOT EXISTS downloaded_tracks (
            track_id TEXT NOT NULL PRIMARY KEY,
            title TEXT NOT NULL,
            artist_names TEXT NOT NULL,
            album_id TEXT,
            album_name TEXT,
            duration_seconds INTEGER,
            thumbnail_url TEXT,
            file_path TEXT NOT NULL,
            file_size_bytes INTEGER NOT NULL,
            mime_type TEXT NOT NULL,
            downloaded_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS listening_events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            track_id TEXT NOT NULL,
            listened_ms INTEGER NOT NULL,
            recorded_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_listening_events_recorded_at ON listening_events(recorded_at);
        CREATE TABLE IF NOT EXISTS track_play_stats (
            track_id TEXT NOT NULL PRIMARY KEY,
            title TEXT NOT NULL,
            artist_names TEXT NOT NULL,
            album_id TEXT,
            album_name TEXT,
            duration_seconds INTEGER,
            thumbnail_url TEXT,
            play_count INTEGER NOT NULL DEFAULT 0,
            total_listened_ms INTEGER NOT NULL DEFAULT 0,
            last_played_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS last_playback_state (
            id INTEGER NOT NULL PRIMARY KEY,
            track_json TEXT NOT NULL,
            position_ms INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );",
    )?;
    let user_ver: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if user_ver < 3 {
        // Clear lyrics cached by older permissive matching / malformed NetEase fallback.
        let _ = conn.execute("DELETE FROM lyrics_cache", []);
        conn.pragma_update(None, "user_version", 3)?;
    }
    Ok(())
}

fn row_to_track(row: &rusqlite::Row<'_>, like_status: LikeStatus) -> rusqlite::Result<Track> {
    let artist_names: String = row.get(2)?;
    let album_id: Option<String> = row.get(3)?;
    let album_name: Option<String> = row.get(4)?;
    let duration_seconds: Option<i64> = row.get(5)?;
    let raw_thumb: Option<String> = row.get(6)?;
    let thumbnail_url = raw_thumb.map(|u| crate::innertube::parsers::upgrade_thumbnail_resolution(&u));
    let artists = artist_names
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|name| ArtistRef {
            id: None,
            name: name.to_string(),
        })
        .collect();
    Ok(Track {
        id: row.get(0)?,
        title: row.get(1)?,
        artists,
        album: album_name.map(|name| AlbumRef {
            id: album_id,
            name,
        }),
        duration_seconds: duration_seconds.map(|d| d.max(0) as u64),
        thumbnail_url,
        is_explicit: false,
        like_status,
        playlist_id: None,
        set_video_id: None,
    })
}

pub fn infer_lyrics_provider(
    source: LyricsSource,
    attribution: Option<&str>,
) -> Option<LyricsProvider> {
    match source {
        LyricsSource::None => None,
        LyricsSource::WhisperAi => Some(LyricsProvider::WhisperAi),
        LyricsSource::YtmTimed | LyricsSource::YtmPlain => Some(LyricsProvider::Ytm),
        LyricsSource::LrclibSynced | LyricsSource::LrclibPlain => match attribution {
            Some(a) if a.eq_ignore_ascii_case("NetEase") => Some(LyricsProvider::Netease),
            Some(a) if a.eq_ignore_ascii_case("Lyrics.ovh") => Some(LyricsProvider::LyricsOvh),
            _ => Some(LyricsProvider::Lrclib),
        },
    }
}

pub fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
