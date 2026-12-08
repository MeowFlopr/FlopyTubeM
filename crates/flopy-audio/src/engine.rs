use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use flopy_core::db::FlopyDatabase;
use flopy_core::innertube::InnerTubeClient;
use flopy_core::models::{
    AudioQuality, CacheAudioMode, EqSettings, LikeStatus, PlaybackStatus, RepeatMode,
    ResolvedStream, Track,
};
use flopy_core::queue::PlaybackQueue;
use rodio::{MixerDeviceSink, Player};
use serde::Serialize;
use tokio::runtime::Handle;
use tokio::sync::{Mutex, mpsc};
use tokio::task::JoinHandle;

use crate::decoder::{
    self, BufferedPcmSource, EqEffectSource, EqSharedState, PlaybackClock, SymphoniaStreamSource,
};
use crate::smtc::{SmtcCommand, SmtcController};
use crate::stream_source::HttpRangeMediaSource;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackStatePayload {
    pub current_track: Option<Track>,
    pub queue: Vec<Track>,
    pub current_index: isize,
    pub status: PlaybackStatus,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub volume: f32,
    pub is_shuffle_enabled: bool,
    pub repeat_mode: RepeatMode,
    pub active_stream: Option<ResolvedStream>,
    pub error_message: Option<String>,
    pub queue_source: Option<String>,
    pub sleep_timer_end_epoch_ms: Option<i64>,
    pub sleep_after_track: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaybackPositionPayload {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub is_buffering: bool,
}

pub trait PlaybackEventSink: Send + Sync + 'static {
    fn on_state_changed(&self, state: PlaybackStatePayload);
    fn on_position_tick(&self, tick: PlaybackPositionPayload);
    fn on_track_started(&self, track: Track);
}

struct ActivePlayer {
    sink: Arc<MixerDeviceSink>,
    player: Player,
    clock: PlaybackClock,
    cancel_stream: Arc<AtomicBool>,
    track_duration_ms: u64,
    output_latency_ms: u64,
    fade_in_started: Option<std::time::Instant>,
    fade_in_duration_ms: u64,
}

struct FadingPlayer {
    _sink: Arc<MixerDeviceSink>,
    player: Player,
    cancel_stream: Arc<AtomicBool>,
    start_volume: f32,
    started_at: std::time::Instant,
    duration_ms: u64,
}

struct PreparedTrack {
    track_id: String,
    stream: ResolvedStream,
    source: EqEffectSource<BufferedPcmSource>,
    clock: PlaybackClock,
    cancel_stream: Arc<AtomicBool>,
    track_duration_ms: u64,
}

struct EngineInner {
    queue: PlaybackQueue,
    status: PlaybackStatus,
    active_stream: Option<ResolvedStream>,
    error_message: Option<String>,
    volume: f32,
    normalization_enabled: bool,
    crossfade_seconds: u8,
    gapless_enabled: bool,
    preferred_quality: AudioQuality,
    output_device_name: Option<String>,
    cache_max_mb: u32,
    cache_audio_mode: CacheAudioMode,
    position_ms: u64,
    duration_ms: u64,
    shared_sink: Option<Arc<MixerDeviceSink>>,
    active_player: Option<ActivePlayer>,
    fading_player: Option<FadingPlayer>,
    prepared_next: Option<PreparedTrack>,
    prepare_task: Option<JoinHandle<()>>,
    resolve_task: Option<JoinHandle<()>>,
    radio_task: Option<JoinHandle<()>>,
    retried_expiry_track_id: Option<String>,
    smtc: Option<SmtcController>,
    pending_listen_ms: u64,
    last_listen_instant: Option<std::time::Instant>,
    autoplay_radio: bool,
    queue_source: Option<String>,
    radio_continuation: Option<String>,
    radio_seed_id: Option<String>,
    radio_seed_playlist_id: Option<String>,
    eq_settings: EqSettings,
    eq_shared: Arc<EqSharedState>,
    sleep_timer_end_epoch_ms: Option<i64>,
    sleep_after_track: bool,
    preloaded_track_id: Option<String>,
    preload_task: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub struct PlaybackEngine {
    innertube: InnerTubeClient,
    db: FlopyDatabase,
    sink: Arc<dyn PlaybackEventSink>,
    inner: Arc<Mutex<EngineInner>>,
    rt: Handle,
}

impl PlaybackEngine {
    pub fn new(
        innertube: InnerTubeClient,
        db: FlopyDatabase,
        sink: Arc<dyn PlaybackEventSink>,
        rt: Handle,
    ) -> Self {
        let engine = Self {
            innertube,
            db,
            sink,
            inner: Arc::new(Mutex::new(EngineInner {
                queue: PlaybackQueue::new(),
                status: PlaybackStatus::Idle,
                active_stream: None,
                error_message: None,
                volume: 1.0,
                normalization_enabled: true,
                crossfade_seconds: 0,
                gapless_enabled: true,
                preferred_quality: AudioQuality::High,
                output_device_name: None,
                cache_max_mb: 512,
                cache_audio_mode: CacheAudioMode::Off,
                position_ms: 0,
                duration_ms: 0,
                shared_sink: None,
                active_player: None,
                fading_player: None,
                prepared_next: None,
                prepare_task: None,
                resolve_task: None,
                radio_task: None,
                retried_expiry_track_id: None,
                smtc: None,
                pending_listen_ms: 0,
                last_listen_instant: None,
                autoplay_radio: true,
                queue_source: None,
                radio_continuation: None,
                radio_seed_id: None,
                radio_seed_playlist_id: None,
                eq_settings: EqSettings::default(),
                eq_shared: EqSharedState::new(&EqSettings::default()),
                sleep_timer_end_epoch_ms: None,
                sleep_after_track: false,
                preloaded_track_id: None,
                preload_task: None,
            })),
            rt,
        };
        engine.spawn_ticker();
        engine
    }

    pub async fn attach_smtc(&self, hwnd: Option<*mut c_void>, enabled: bool) {
        if !enabled {
            self.inner.lock().await.smtc = None;
            return;
        }
        let (tx, mut rx) = mpsc::unbounded_channel::<SmtcCommand>();
        let ctrl = SmtcController::init(hwnd, tx);
        self.inner.lock().await.smtc = Some(ctrl);

        let engine = self.clone();
        self.rt.spawn(async move {
            while let Some(cmd) = rx.recv().await {
                match cmd {
                    SmtcCommand::Play => engine.resume().await,
                    SmtcCommand::Pause => engine.pause().await,
                    SmtcCommand::Toggle => engine.toggle_play_pause().await,
                    SmtcCommand::Next => engine.skip_next().await,
                    SmtcCommand::Previous => engine.skip_previous().await,
                    SmtcCommand::Stop => engine.stop().await,
                    SmtcCommand::SeekTo(ms) => engine.seek_to(ms).await,
                    SmtcCommand::SeekBy(delta) => {
                        let cur = engine.inner.lock().await.position_ms;
                        let target = (cur as i64 + delta).max(0) as u64;
                        engine.seek_to(target).await;
                    }
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn set_audio_preferences(
        &self,
        quality: AudioQuality,
        normalization: bool,
        output_device_name: Option<String>,
        cache_max_mb: u32,
        cache_audio_mode: CacheAudioMode,
        crossfade_seconds: u8,
        gapless_enabled: bool,
    ) {
        let mut guard = self.inner.lock().await;
        guard.preferred_quality = quality;
        guard.normalization_enabled = normalization;
        guard.cache_max_mb = cache_max_mb;
        guard.cache_audio_mode = cache_audio_mode;
        guard.crossfade_seconds = if crossfade_seconds == 0 {
            0
        } else {
            crossfade_seconds.clamp(2, 8)
        };
        guard.gapless_enabled = gapless_enabled;
        let device_changed = guard.output_device_name != output_device_name;
        guard.output_device_name = output_device_name;
        if device_changed {
            guard.shared_sink = None;
            invalidate_prepared_locked(&mut guard);
        }
        apply_effective_volume(&guard);
        let should_reload = device_changed && guard.active_player.is_some();
        let pos = guard.position_ms;
        drop(guard);

        if should_reload {
            self.load_current_track(false, pos, false).await;
        }
    }

    pub async fn set_autoplay_radio(&self, enabled: bool) {
        self.inner.lock().await.autoplay_radio = enabled;
    }

    pub async fn set_eq_settings(&self, eq: EqSettings) {
        let mut guard = self.inner.lock().await;
        guard.eq_shared.update(&eq);
        guard.eq_settings = eq.clone();
        if let Some(ref active) = guard.active_player {
            active.player.set_speed(eq.speed.clamp(0.5, 2.0));
        }
    }

    pub async fn set_sleep_timer(&self, minutes: Option<u32>, after_current_track: bool) {
        let mut guard = self.inner.lock().await;
        guard.sleep_after_track = after_current_track;
        guard.sleep_timer_end_epoch_ms = minutes
            .filter(|m| *m > 0)
            .map(|m| now_epoch_ms() + (m as i64) * 60_000);
        self.emit_state(&guard);
    }

    pub async fn start_radio(&self, track: Track) {
        self.play_track_at(track, Vec::new(), 0).await;
    }

    pub async fn snapshot(&self) -> PlaybackStatePayload {
        let guard = self.inner.lock().await;
        self.build_state_payload(&guard)
    }

    pub async fn play_track(&self, track: Track, context_queue: Vec<Track>) {
        self.play_track_at(track, context_queue, 0).await;
    }

    pub async fn play_track_at(
        &self,
        track: Track,
        context_queue: Vec<Track>,
        resume_pos_ms: u64,
    ) {
        let list = if context_queue.iter().any(|t| t.id == track.id) {
            context_queue
        } else {
            vec![track.clone()]
        };
        let idx = list
            .iter()
            .position(|t| t.id == track.id)
            .unwrap_or(0);
        let fetch_radio = list.len() <= 1;
        let rd_playlist = track
            .playlist_id
            .as_deref()
            .filter(|p| p.starts_with("RD"))
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("RDAMVM{}", track.id));

        {
            let mut guard = self.inner.lock().await;
            self.flush_listening_locked(&mut guard);
            guard.queue.set_queue(list.clone(), idx);
            guard.radio_continuation = None;
            if fetch_radio {
                guard.queue_source = Some(format!("Mix: {}", track.title));
                guard.radio_seed_id = Some(track.id.clone());
                guard.radio_seed_playlist_id = Some(rd_playlist);
            } else {
                guard.queue_source = track.album.as_ref().map(|a| a.name.clone());
                guard.radio_seed_id = list.last().map(|t| t.id.clone());
                guard.radio_seed_playlist_id = None;
            }
        }
        self.load_current_track(fetch_radio, resume_pos_ms, false).await;
    }

    pub async fn play_queue_item(&self, index: usize) {
        let should_fetch_more = {
            let mut guard = self.inner.lock().await;
            if guard.queue.select_index(index).is_none() {
                return;
            }
            guard.autoplay_radio
                && guard.queue.tracks().len().saturating_sub(index) <= 3
                && guard.radio_task.is_none()
        };
        self.load_current_track(should_fetch_more, 0, false).await;
    }

    pub async fn play_next_in_queue(&self, track: Track) {
        let mut guard = self.inner.lock().await;
        guard.queue.play_next(track);
        invalidate_prepared_locked(&mut guard);
        self.emit_state(&guard);
    }

    pub async fn add_to_queue_end(&self, track: Track) {
        let was_empty = {
            let mut guard = self.inner.lock().await;
            let empty = guard.queue.current_track().is_none();
            guard.queue.add_to_queue_end(track);
            if !empty {
                invalidate_prepared_locked(&mut guard);
                self.emit_state(&guard);
            }
            empty
        };
        if was_empty {
            self.load_current_track(false, 0, false).await;
        }
    }

    pub async fn remove_from_queue(&self, index: usize) {
        let (removed_current, has_current) = {
            let mut guard = self.inner.lock().await;
            let removed = guard.queue.remove_at(index);
            let has = guard.queue.current_track().is_some();
            invalidate_prepared_locked(&mut guard);
            if !removed || !has {
                self.emit_state(&guard);
            }
            (removed, has)
        };
        if removed_current {
            if has_current {
                self.load_current_track(false, 0, false).await;
            } else {
                self.stop().await;
            }
        }
    }

    pub async fn move_queue_item(&self, from_index: usize, to_index: usize) {
        let mut guard = self.inner.lock().await;
        if guard.queue.move_item(from_index, to_index) {
            invalidate_prepared_locked(&mut guard);
            self.emit_state(&guard);
        }
    }

    pub async fn clear_inactive_queue(&self) {
        let mut guard = self.inner.lock().await;
        guard.queue.clear_inactive();
        guard.radio_continuation = None;
        invalidate_prepared_locked(&mut guard);
        if let Some(cur) = guard.queue.current_track().cloned() {
            guard.radio_seed_id = Some(cur.id.clone());
            guard.radio_seed_playlist_id = Some(format!("RDAMVM{}", cur.id));
        }
        self.emit_state(&guard);
    }

    pub async fn toggle_play_pause(&self) {
        let status = self.inner.lock().await.status;
        match status {
            PlaybackStatus::Playing | PlaybackStatus::Buffering | PlaybackStatus::Resolving => {
                self.pause().await;
            }
            PlaybackStatus::Paused => self.resume().await,
            PlaybackStatus::Ended | PlaybackStatus::Error | PlaybackStatus::Idle => {
                let has_track = self.inner.lock().await.queue.current_track().is_some();
                if has_track {
                    self.load_current_track(false, 0, false).await;
                }
            }
        }
    }

    pub async fn pause(&self) {
        let mut guard = self.inner.lock().await;
        self.flush_listening_locked(&mut guard);
        guard.last_listen_instant = None;
        clear_fading_locked(&mut guard);
        if let Some(ref mut active) = guard.active_player {
            active.fade_in_started = None;
            active.player.pause();
        }
        apply_effective_volume(&guard);
        if matches!(
            guard.status,
            PlaybackStatus::Playing | PlaybackStatus::Buffering | PlaybackStatus::Resolving
        ) {
            guard.status = PlaybackStatus::Paused;
        }
        sync_smtc(&mut guard);
        self.emit_state(&guard);
    }

    pub async fn resume(&self) {
        let expired_pos = {
            let mut guard = self.inner.lock().await;
            if let Some(ref stream) = guard.active_stream {
                if now_epoch_ms() >= stream.expires_at_epoch_ms - 30_000 {
                    Some(guard.position_ms)
                } else {
                    if let Some(ref active) = guard.active_player {
                        active.player.play();
                        guard.status = PlaybackStatus::Playing;
                        sync_smtc(&mut guard);
                        self.emit_state(&guard);
                    }
                    None
                }
            } else {
                None
            }
        };
        if let Some(pos) = expired_pos {
            self.load_current_track(false, pos, true).await;
        }
    }

    pub async fn seek_to(&self, position_ms: u64) {
        let mut guard = self.inner.lock().await;
        clear_fading_locked(&mut guard);
        let clamped = position_ms.min(guard.duration_ms.max(position_ms));
        let mut actual_pos_ms = None;
        if let Some(ref mut active) = guard.active_player {
            active.fade_in_started = None;
            if active
                .player
                .try_seek(Duration::from_millis(clamped))
                .is_ok()
            {
                let clock_pos = active.clock.position_ms();
                actual_pos_ms = Some(if clock_pos > 0 || clamped == 0 {
                    clock_pos
                } else {
                    clamped
                });
            }
        }
        apply_effective_volume(&guard);
        if let Some(pos) = actual_pos_ms {
            let latency_ms = guard
                .active_player
                .as_ref()
                .map(|a| a.output_latency_ms)
                .unwrap_or(0);
            let audible_pos = pos.saturating_sub(latency_ms);
            guard.position_ms = audible_pos;
            sync_smtc(&mut guard);
            self.sink.on_position_tick(PlaybackPositionPayload {
                position_ms: audible_pos,
                duration_ms: guard.duration_ms,
                is_buffering: false,
            });
            self.emit_state(&guard);
        }
    }

    pub async fn set_volume(&self, volume: f32) {
        let mut guard = self.inner.lock().await;
        guard.volume = volume.clamp(0.0, 1.0);
        apply_effective_volume(&guard);
        self.emit_state(&guard);
    }

    pub async fn skip_next(&self) {
        let (has_next, near_end) = {
            let mut guard = self.inner.lock().await;
            let has = guard.queue.advance_next(true).is_some();
            let cur_idx = guard.queue.current_index().max(0) as usize;
            let len = guard.queue.tracks().len();
            let near = guard.autoplay_radio && len.saturating_sub(cur_idx) <= 3;
            (has, near)
        };
        if has_next {
            self.load_current_track(near_end, 0, false).await;
        } else {
            let fetched = self.fetch_radio_append_now().await;
            let advanced = if fetched {
                let mut guard = self.inner.lock().await;
                guard.queue.advance_next(true).is_some()
            } else {
                false
            };
            if advanced {
                self.load_current_track(false, 0, false).await;
            } else {
                self.stop().await;
            }
        }
    }

    pub async fn skip_previous(&self) {
        let pos = self.inner.lock().await.position_ms;
        if pos > 3_500 {
            self.seek_to(0).await;
            return;
        }
        let has_prev = {
            let mut guard = self.inner.lock().await;
            guard.queue.step_previous().is_some()
        };
        if has_prev {
            self.load_current_track(false, 0, false).await;
        }
    }

    pub async fn toggle_shuffle(&self) {
        let mut guard = self.inner.lock().await;
        guard.queue.toggle_shuffle();
        invalidate_prepared_locked(&mut guard);
        self.emit_state(&guard);
    }

    pub async fn cycle_repeat_mode(&self) {
        let mut guard = self.inner.lock().await;
        guard.queue.cycle_repeat_mode();
        invalidate_prepared_locked(&mut guard);
        self.emit_state(&guard);
    }

    pub async fn stop(&self) {
        let mut guard = self.inner.lock().await;
        self.flush_listening_locked(&mut guard);
        guard.last_listen_instant = None;
        if let Some(task) = guard.resolve_task.take() {
            task.abort();
        }
        invalidate_prepared_locked(&mut guard);
        clear_fading_locked(&mut guard);
        if let Some(active) = guard.active_player.take() {
            active.cancel_stream.store(true, Ordering::Relaxed);
            active.player.stop();
        }
        guard.status = PlaybackStatus::Idle;
        guard.position_ms = 0;
        sync_smtc(&mut guard);
        self.emit_state(&guard);
    }

    async fn load_current_track(
        &self,
        fetch_radio: bool,
        resume_pos_ms: u64,
        force_refresh: bool,
    ) {
        self.load_current_track_with_fade(fetch_radio, resume_pos_ms, force_refresh, 0)
            .await;
    }

    async fn load_current_track_with_fade(
        &self,
        fetch_radio: bool,
        resume_pos_ms: u64,
        force_refresh: bool,
        fade_in_ms: u64,
    ) {
        let (
            track,
            quality,
            preferred_device,
            cache_max_mb,
            cache_audio_mode,
            eq_shared,
            eq_speed,
            gapless_enabled,
            existing_sink,
            prepared_hit,
        ) = {
            let mut guard = self.inner.lock().await;
            self.flush_listening_locked(&mut guard);
            guard.last_listen_instant = None;
            let Some(track) = guard.queue.current_track().cloned() else {
                return;
            };
            if let Some(task) = guard.resolve_task.take() {
                task.abort();
            }
            if fade_in_ms == 0 {
                clear_fading_locked(&mut guard);
                if let Some(active) = guard.active_player.take() {
                    active.cancel_stream.store(true, Ordering::Relaxed);
                    active.player.stop();
                }
            }
            let prepared_hit = if resume_pos_ms == 0
                && !force_refresh
                && guard
                    .prepared_next
                    .as_ref()
                    .is_some_and(|p| p.track_id == track.id)
            {
                guard.prepared_next.take()
            } else {
                invalidate_prepared_locked(&mut guard);
                None
            };

            if prepared_hit.is_some() && guard.shared_sink.is_some() {
                let sink = guard.shared_sink.clone().expect("checked");
                self.activate_prepared_locked(
                    &mut guard,
                    &track,
                    prepared_hit.expect("checked"),
                    sink,
                    fade_in_ms,
                    0,
                );
                drop(guard);
                if fetch_radio {
                    self.launch_radio_append(track).await;
                }
                self.launch_next_preload().await;
                return;
            }

            guard.retried_expiry_track_id = force_refresh.then(|| track.id.clone());
            guard.status = PlaybackStatus::Resolving;
            guard.position_ms = resume_pos_ms;
            guard.duration_ms = track.duration_seconds.unwrap_or(0) * 1000;
            guard.error_message = None;
            sync_smtc_metadata(&mut guard, &track);
            sync_smtc(&mut guard);
            self.emit_state(&guard);
            (
                track,
                guard.preferred_quality,
                guard.output_device_name.clone(),
                guard.cache_max_mb,
                guard.cache_audio_mode,
                guard.eq_shared.clone(),
                guard.eq_settings.speed.clamp(0.5, 2.0),
                guard.gapless_enabled,
                guard.shared_sink.clone(),
                prepared_hit,
            )
        };

        let engine = self.clone();
        let handle = self.rt.spawn(async move {
            let mut prepared_res = if let Some(hit) = prepared_hit {
                Ok(hit)
            } else {
                engine
                    .open_track_source(
                        &track,
                        quality,
                        cache_max_mb,
                        cache_audio_mode,
                        eq_shared,
                        resume_pos_ms,
                        gapless_enabled,
                        force_refresh,
                        true,
                    )
                    .await
            };

            if let Ok(prepared) = prepared_res {
                let sink_res = match existing_sink {
                    Some(s) => Ok(s),
                    None => {
                        let dev_name = preferred_device.clone();
                        tokio::task::spawn_blocking(move || {
                            decoder::open_sink_for_device(dev_name.as_deref()).map(Arc::new)
                        })
                        .await
                        .map_err(|e| format!("Audio sink join error: {e}"))
                        .and_then(|r| r)
                    }
                };
                match sink_res {
                    Ok(sink) => {
                        let mut guard = engine.inner.lock().await;
                        if guard.queue.current_track().map(|t| t.id.as_str()) != Some(&track.id) {
                            prepared.cancel_stream.store(true, Ordering::Relaxed);
                            return;
                        }
                        if guard.shared_sink.is_none() {
                            guard.shared_sink = Some(sink.clone());
                        }
                        let use_sink = guard.shared_sink.clone().unwrap_or(sink);
                        let _ = eq_speed;
                        engine.activate_prepared_locked(
                            &mut guard,
                            &track,
                            prepared,
                            use_sink,
                            fade_in_ms,
                            resume_pos_ms,
                        );
                        drop(guard);
                        if fetch_radio {
                            engine.launch_radio_append(track).await;
                        }
                        engine.launch_next_preload().await;
                        return;
                    }
                    Err(err_msg) => {
                        prepared.cancel_stream.store(true, Ordering::Relaxed);
                        prepared_res = Err(err_msg);
                    }
                }
            }

            if let Err(err_msg) = prepared_res {
                let mut guard = engine.inner.lock().await;
                if guard.queue.current_track().map(|t| t.id.as_str()) == Some(&track.id) {
                    guard.status = PlaybackStatus::Error;
                    guard.error_message = Some(err_msg);
                    sync_smtc(&mut guard);
                    engine.emit_state(&guard);
                }
            }
        });

        self.inner.lock().await.resolve_task = Some(handle);
    }

    #[allow(clippy::too_many_arguments)]
    async fn open_track_source(
        &self,
        track: &Track,
        quality: AudioQuality,
        cache_max_mb: u32,
        cache_audio_mode: CacheAudioMode,
        eq_shared: Arc<EqSharedState>,
        resume_pos_ms: u64,
        trim_silence: bool,
        force_refresh: bool,
        is_foreground: bool,
    ) -> Result<PreparedTrack, String> {
        if let Ok(Some(local_path)) = self.db.get_downloaded_track_path(&track.id) {
            let cancel = Arc::new(AtomicBool::new(false));
            let cancel_decode = cancel.clone();
            let eq_shared_local = eq_shared.clone();
            let track_id = track.id.clone();
            let local_res = tokio::task::spawn_blocking(move || {
                let file = std::fs::File::open(&local_path)
                    .map_err(|e| format!("Failed to open downloaded file: {e}"))?;
                let symphonia =
                    SymphoniaStreamSource::from_media_source(Box::new(file), Some(&local_path))?;
                let source_duration_ms = rodio::Source::total_duration(&symphonia)
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0);
                let (buffered, clock) = BufferedPcmSource::spawn(
                    symphonia,
                    resume_pos_ms,
                    trim_silence,
                    cancel_decode,
                );
                let eq_src = EqEffectSource::new(buffered, eq_shared_local);
                let stream = ResolvedStream {
                    video_id: track_id,
                    url: "local://offline".to_string(),
                    mime_type: "local".to_string(),
                    itag: 0,
                    bitrate_bps: 0,
                    codec: "LOCAL".to_string(),
                    loudness_db: None,
                    expires_at_epoch_ms: i64::MAX,
                    client_used: "LOCAL".to_string(),
                    user_agent: String::new(),
                    duration_ms: Some(source_duration_ms),
                    origin: None,
                    referer: None,
                };
                Ok::<_, String>((eq_src, clock, stream, source_duration_ms))
            })
            .await
            .map_err(|e| format!("Local decode join error: {e}"))
            .and_then(|r| r);

            if let Ok((source, clock, stream, track_duration_ms)) = local_res {
                return Ok(PreparedTrack {
                    track_id: track.id.clone(),
                    stream,
                    source,
                    clock,
                    cancel_stream: cancel,
                    track_duration_ms,
                });
            }
        }

        let max_attempts = if force_refresh || !is_foreground { 1 } else { 2 };
        let mut last_err = "Failed to resolve audio stream".to_string();

        for attempt in 0..max_attempts {
            let do_refresh = force_refresh || attempt > 0;
            let resolved = match self
                .innertube
                .resolve_audio_stream(&track.id, quality, do_refresh)
                .await
            {
                Ok(s) => s,
                Err(err) => {
                    last_err = err.to_string();
                    break;
                }
            };

            if is_foreground {
                let mut guard = self.inner.lock().await;
                if guard.queue.current_track().map(|t| t.id.as_str()) != Some(&track.id) {
                    return Err("Track cancelled".to_string());
                }
                if guard.duration_ms == 0
                    && let Some(dur_ms) = resolved.duration_ms
                {
                    guard.duration_ms = dur_ms;
                }
                guard.active_stream = Some(resolved.clone());
                guard.status = PlaybackStatus::Buffering;
                self.emit_state(&guard);
            }

            let http = self.innertube.http_client().await;
            let cancel = Arc::new(AtomicBool::new(false));
            let rt_handle = self.rt.clone();
            let url = resolved.url.clone();
            let ua = resolved.user_agent.clone();
            let origin = resolved.origin.clone();
            let referer = resolved.referer.clone();
            let mime = resolved.mime_type.clone();
            let cancel_decode = cancel.clone();
            let should_disk_cache = cache_max_mb > 0
                && match cache_audio_mode {
                    CacheAudioMode::Off => false,
                    CacheAudioMode::All => true,
                    CacheAudioMode::LikedOnly => self.db.is_liked(&track.id).unwrap_or(false),
                };
            let cache_key =
                should_disk_cache.then(|| format!("{}_{}", resolved.video_id, resolved.itag));
            let cache_max_bytes = if should_disk_cache {
                (cache_max_mb as u64).saturating_mul(1024 * 1024)
            } else {
                0
            };

            let open_res = async {
                let media_src = HttpRangeMediaSource::open(
                    http,
                    url,
                    ua,
                    origin,
                    referer,
                    rt_handle,
                    cancel.clone(),
                    cache_key,
                    cache_max_bytes,
                )
                .await?;

                let eq_shared_stream = eq_shared.clone();
                tokio::task::spawn_blocking(move || {
                    let symphonia = SymphoniaStreamSource::from_media_source(
                        Box::new(media_src),
                        Some(&mime),
                    )?;
                    let source_duration_ms = rodio::Source::total_duration(&symphonia)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0);
                    let (buffered, clock) = BufferedPcmSource::spawn(
                        symphonia,
                        resume_pos_ms,
                        trim_silence,
                        cancel_decode,
                    );
                    let eq_src = EqEffectSource::new(buffered, eq_shared_stream);
                    Ok::<_, String>((eq_src, clock, source_duration_ms))
                })
                .await
                .map_err(|e| format!("Audio decode join error: {e}"))?
            }
            .await;

            match open_res {
                Ok((source, clock, source_dur_ms)) => {
                    let dur_ms = if source_dur_ms > 0 {
                        source_dur_ms
                    } else {
                        resolved.duration_ms.unwrap_or(0)
                    };
                    return Ok(PreparedTrack {
                        track_id: track.id.clone(),
                        stream: resolved,
                        source,
                        clock,
                        cancel_stream: cancel,
                        track_duration_ms: dur_ms,
                    });
                }
                Err(err_msg) => {
                    cancel.store(true, Ordering::Relaxed);
                    last_err = err_msg;
                }
            }
        }

        Err(last_err)
    }

    fn activate_prepared_locked(
        &self,
        guard: &mut EngineInner,
        track: &Track,
        prepared: PreparedTrack,
        sink: Arc<MixerDeviceSink>,
        fade_in_ms: u64,
        resume_pos_ms: u64,
    ) {
        let output_latency_ms = decoder::estimate_sink_latency_ms(&sink);
        let player = Player::connect_new(sink.mixer());
        player.set_speed(guard.eq_settings.speed.clamp(0.5, 2.0));
        if fade_in_ms > 0 {
            player.set_volume(0.0);
        }
        player.append(prepared.source);

        let eff_dur = if prepared.track_duration_ms > 0 {
            prepared.track_duration_ms
        } else {
            prepared
                .stream
                .duration_ms
                .unwrap_or_else(|| track.duration_seconds.unwrap_or(0) * 1000)
        };
        let start_pos = prepared.clock.position_ms().saturating_sub(output_latency_ms);
        guard.duration_ms = eff_dur;
        guard.position_ms = if start_pos > 0 || resume_pos_ms == 0 {
            start_pos
        } else {
            resume_pos_ms
        };
        guard.status = PlaybackStatus::Playing;
        guard.active_stream = Some(prepared.stream);
        guard.active_player = Some(ActivePlayer {
            sink,
            player,
            clock: prepared.clock,
            cancel_stream: prepared.cancel_stream,
            track_duration_ms: eff_dur,
            output_latency_ms,
            fade_in_started: (fade_in_ms > 0).then(std::time::Instant::now),
            fade_in_duration_ms: fade_in_ms,
        });
        if fade_in_ms == 0 {
            apply_effective_volume(guard);
        }
        sync_smtc_metadata(guard, track);
        sync_smtc(guard);
        self.emit_state(guard);

        let _ = self.db.record_playback(track);
        let _ = self.db.record_play_start(track);
        let _ = self.db.record_listening_ms(track, 0, guard.position_ms);
        self.sink.on_track_started(track.clone());
    }

    async fn launch_next_prepare(&self) {
        let (next_track, quality, cache_max_mb, cache_audio_mode, eq_shared, gapless_enabled) = {
            let guard = self.inner.lock().await;
            let Some(next) = guard.queue.peek_next_track(false).cloned() else {
                return;
            };
            if guard
                .prepared_next
                .as_ref()
                .is_some_and(|p| p.track_id == next.id)
                || guard.prepare_task.is_some()
            {
                return;
            }
            (
                next,
                guard.preferred_quality,
                guard.cache_max_mb,
                guard.cache_audio_mode,
                guard.eq_shared.clone(),
                guard.gapless_enabled,
            )
        };

        let engine = self.clone();
        let handle = self.rt.spawn(async move {
            let res = engine
                .open_track_source(
                    &next_track,
                    quality,
                    cache_max_mb,
                    cache_audio_mode,
                    eq_shared,
                    0,
                    gapless_enabled,
                    false,
                    false,
                )
                .await;
            let mut guard = engine.inner.lock().await;
            guard.prepare_task = None;
            if let Ok(prepared) = res {
                let still_next = guard
                    .queue
                    .peek_next_track(false)
                    .is_some_and(|t| t.id == prepared.track_id);
                if still_next {
                    if let Some(old) = guard.prepared_next.take() {
                        old.cancel_stream.store(true, Ordering::Relaxed);
                    }
                    guard.prepared_next = Some(prepared);
                } else {
                    prepared.cancel_stream.store(true, Ordering::Relaxed);
                }
            }
        });
        self.inner.lock().await.prepare_task = Some(handle);
    }

    async fn fetch_radio_append_now(&self) -> bool {
        let (seed_id, seed_pl, cont, autoplay) = {
            let guard = self.inner.lock().await;
            let last_track = guard
                .queue
                .tracks()
                .last()
                .or_else(|| guard.queue.current_track());
            let sid = guard
                .radio_seed_id
                .clone()
                .or_else(|| last_track.map(|t| t.id.clone()));
            let spl = guard
                .radio_seed_playlist_id
                .clone()
                .or_else(|| sid.as_ref().map(|id| format!("RDAMVM{id}")));
            (sid, spl, guard.radio_continuation.clone(), guard.autoplay_radio)
        };
        if !autoplay {
            return false;
        }
        let Some(seed_id) = seed_id else {
            return false;
        };
        if let Ok(next_res) = self
            .innertube
            .get_next_queue(&seed_id, seed_pl.as_deref(), cont.as_deref())
            .await
        {
            let mut guard = self.inner.lock().await;
            let prev_len = guard.queue.tracks().len();
            if let Some(title) = next_res.title {
                guard.queue_source = Some(title);
            }
            guard.radio_continuation = next_res.continuation;
            guard.queue.append_radio_tracks(next_res.tracks);
            if let Some(last_id) = guard.queue.tracks().last().map(|t| t.id.clone()) {
                if guard.radio_continuation.is_none() {
                    guard.radio_seed_playlist_id = Some(format!("RDAMVM{last_id}"));
                }
                guard.radio_seed_id = Some(last_id);
            }
            self.emit_state(&guard);
            return guard.queue.tracks().len() > prev_len;
        }
        false
    }

    async fn launch_radio_append(&self, seed: Track) {
        let (seed_id, seed_pl, cont) = {
            let mut guard = self.inner.lock().await;
            if let Some(t) = guard.radio_task.take() {
                t.abort();
            }
            let sid = guard.radio_seed_id.clone().unwrap_or_else(|| seed.id.clone());
            let spl = guard
                .radio_seed_playlist_id
                .clone()
                .unwrap_or_else(|| format!("RDAMVM{sid}"));
            let c = guard.radio_continuation.clone();
            (sid, spl, c)
        };
        let engine = self.clone();
        let handle = self.rt.spawn(async move {
            let mut next_res = engine
                .innertube
                .get_next_queue(&seed_id, Some(seed_pl.as_str()), cont.as_deref())
                .await;
            let empty_after_cont = next_res.as_ref().is_ok_and(|r| r.tracks.is_empty()) && cont.is_some();
            if empty_after_cont {
                let fresh_pl = format!("RDAMVM{}", seed.id);
                next_res = engine
                    .innertube
                    .get_next_queue(&seed.id, Some(fresh_pl.as_str()), None)
                    .await;
            }
            if let Ok(next_res) = next_res {
                let mut guard = engine.inner.lock().await;
                if let Some(title) = next_res.title {
                    guard.queue_source = Some(title);
                }
                guard.radio_continuation = next_res.continuation;
                if !next_res.tracks.is_empty() {
                    guard.queue.append_radio_tracks(next_res.tracks);
                    if let Some(last) = guard.queue.tracks().last() {
                        guard.radio_seed_id = Some(last.id.clone());
                    }
                }
                guard.radio_task = None;
                engine.emit_state(&guard);
                drop(guard);
                engine.launch_next_preload().await;
            } else {
                engine.inner.lock().await.radio_task = None;
            }
        });
        self.inner.lock().await.radio_task = Some(handle);
    }

    async fn launch_next_preload(&self) {
        let (next_track_id, quality) = {
            let mut guard = self.inner.lock().await;
            let Some(next_id) = guard.queue.peek_next_track(false).map(|tr| tr.id.clone()) else {
                return;
            };
            if guard.preloaded_track_id.as_deref() == Some(next_id.as_str()) {
                return;
            }
            if let Some(t) = guard.preload_task.take() {
                t.abort();
            }
            guard.preloaded_track_id = Some(next_id.clone());
            (next_id, guard.preferred_quality)
        };
        if self.db.get_downloaded_track_path(&next_track_id).ok().flatten().is_some() {
            return;
        }
        let innertube = self.innertube.clone();
        let engine = self.clone();
        let handle = self.rt.spawn(async move {
            let _ = innertube.resolve_audio_stream(&next_track_id, quality, false).await;
            engine.inner.lock().await.preload_task = None;
        });
        self.inner.lock().await.preload_task = Some(handle);
    }

    fn spawn_ticker(&self) {
        let engine = self.clone();
        self.rt.spawn(async move {
            let mut tick_count = 0u64;
            let mut next_sleep_ms = 100u64;
            loop {
                tokio::time::sleep(Duration::from_millis(next_sleep_ms)).await;
                let mut advance_next = false;
                let mut fade_in_next_ms = 0u64;
                let mut should_prepare_next = false;

                {
                    let mut guard = engine.inner.lock().await;
                    if let Some(end_ms) = guard.sleep_timer_end_epoch_ms {
                        if now_epoch_ms() >= end_ms {
                            guard.sleep_timer_end_epoch_ms = None;
                            guard.sleep_after_track = false;
                            if guard.status == PlaybackStatus::Playing {
                                drop(guard);
                                engine.pause().await;
                                continue;
                            }
                            engine.emit_state(&guard);
                        }
                    }

                    // Advance outgoing crossfade volume curve and clean up once complete.
                    let mut drop_fading = false;
                    if let Some(ref fading) = guard.fading_player {
                        if fading.player.empty() {
                            drop_fading = true;
                        } else {
                            let elapsed = fading.started_at.elapsed().as_secs_f32() * 1000.0;
                            let dur = (fading.duration_ms as f32).max(1.0);
                            let t = (elapsed / dur).clamp(0.0, 1.0);
                            let gain = (t * std::f32::consts::FRAC_PI_2).cos();
                            fading
                                .player
                                .set_volume((fading.start_volume * gain).clamp(0.0, 1.0));
                            if t >= 1.0 {
                                drop_fading = true;
                            }
                        }
                    }
                    if drop_fading {
                        clear_fading_locked(&mut guard);
                    }

                    // Advance incoming crossfade fade-in curve if active.
                    let target_vol = effective_target_volume(&guard);
                    let mut active_fading_in = false;
                    if let Some(ref mut active) = guard.active_player {
                        if let Some(started) = active.fade_in_started {
                            let elapsed = started.elapsed().as_secs_f32() * 1000.0;
                            let dur = (active.fade_in_duration_ms as f32).max(1.0);
                            let t = (elapsed / dur).clamp(0.0, 1.0);
                            let gain = (t * std::f32::consts::FRAC_PI_2).sin();
                            active.player.set_volume((target_vol * gain).clamp(0.0, 1.0));
                            if t >= 1.0 {
                                active.fade_in_started = None;
                                active.player.set_volume(target_vol);
                            } else {
                                active_fading_in = true;
                            }
                        }
                    }
                    next_sleep_ms = if guard.fading_player.is_some() || active_fading_in {
                        50
                    } else {
                        100
                    };

                    if guard.status == PlaybackStatus::Playing {
                        let mut finished = false;
                        let mut current_pos = guard.position_ms;
                        let mut total_dur = guard.duration_ms;
                        let mut is_buffering = false;

                        if let Some(ref mut active) = guard.active_player {
                            if active.player.empty() {
                                finished = true;
                            } else {
                                is_buffering = active.clock.is_buffering();
                                current_pos = active
                                    .clock
                                    .position_ms()
                                    .saturating_sub(active.output_latency_ms);
                                if active.track_duration_ms > 0 {
                                    total_dur = active.track_duration_ms;
                                    current_pos = current_pos.min(total_dur);
                                }
                            }
                        }

                        let crossfade_ms = if guard.crossfade_seconds >= 2 {
                            (guard.crossfade_seconds as u64) * 1000
                        } else {
                            0
                        };
                        let remaining_ms = total_dur.saturating_sub(current_pos);

                        if !finished
                            && (crossfade_ms > 0 || guard.gapless_enabled)
                            && total_dur > 5_000
                            && remaining_ms <= crossfade_ms + 9_500
                            && guard.prepared_next.is_none()
                            && guard.prepare_task.is_none()
                            && guard.queue.peek_next_track(false).is_some()
                        {
                            should_prepare_next = true;
                        }

                        let trigger_crossfade = !finished
                            && crossfade_ms > 0
                            && !guard.sleep_after_track
                            && guard.queue.repeat_mode() != RepeatMode::One
                            && guard.fading_player.is_none()
                            && total_dur > crossfade_ms + 3_000
                            && remaining_ms <= crossfade_ms
                            && guard.queue.peek_next_track(false).is_some();

                        if trigger_crossfade {
                            engine.flush_listening_locked(&mut guard);
                            guard.last_listen_instant = None;
                            let cur_vol = effective_target_volume(&guard);
                            if let Some(old_active) = guard.active_player.take() {
                                old_active.player.set_volume(cur_vol);
                                guard.fading_player = Some(FadingPlayer {
                                    _sink: old_active.sink,
                                    player: old_active.player,
                                    cancel_stream: old_active.cancel_stream,
                                    start_volume: cur_vol,
                                    started_at: std::time::Instant::now(),
                                    duration_ms: crossfade_ms,
                                });
                            }
                            if let Some(next_tr) = guard.queue.advance_next(false).cloned() {
                                let prepared_hit = guard
                                    .prepared_next
                                    .take()
                                    .filter(|p| p.track_id == next_tr.id);
                                if let (Some(prepared), Some(sink)) =
                                    (prepared_hit, guard.shared_sink.clone())
                                {
                                    engine.activate_prepared_locked(
                                        &mut guard,
                                        &next_tr,
                                        prepared,
                                        sink,
                                        crossfade_ms,
                                        0,
                                    );
                                    next_sleep_ms = 50;
                                    drop(guard);
                                    let near_end = {
                                        let g = engine.inner.lock().await;
                                        let cur_idx = g.queue.current_index().max(0) as usize;
                                        let len = g.queue.tracks().len();
                                        g.autoplay_radio
                                            && len.saturating_sub(cur_idx) <= 3
                                            && g.radio_task.is_none()
                                    };
                                    if near_end {
                                        engine.launch_radio_append(next_tr).await;
                                    }
                                    engine.launch_next_preload().await;
                                    continue;
                                }
                                advance_next = true;
                                fade_in_next_ms = crossfade_ms;
                            }
                        } else if finished {
                            if guard.sleep_after_track {
                                guard.sleep_after_track = false;
                                guard.sleep_timer_end_epoch_ms = None;
                                engine.flush_listening_locked(&mut guard);
                                guard.last_listen_instant = None;
                                if let Some(active) = guard.active_player.take() {
                                    active.cancel_stream.store(true, Ordering::Relaxed);
                                    active.player.stop();
                                }
                                guard.status = PlaybackStatus::Paused;
                                guard.position_ms = guard.duration_ms;
                                sync_smtc(&mut guard);
                                engine.emit_state(&guard);
                                continue;
                            }
                            advance_next = guard.queue.advance_next(false).is_some();
                            if advance_next {
                                if let Some(cur_tr) = guard.queue.current_track().cloned() {
                                    let prepared_hit = guard
                                        .prepared_next
                                        .take()
                                        .filter(|p| p.track_id == cur_tr.id);
                                    if let (Some(prepared), Some(sink)) =
                                        (prepared_hit, guard.shared_sink.clone())
                                    {
                                        engine.activate_prepared_locked(
                                            &mut guard,
                                            &cur_tr,
                                            prepared,
                                            sink,
                                            0,
                                            0,
                                        );
                                        drop(guard);
                                        let near_end = {
                                            let g = engine.inner.lock().await;
                                            let cur_idx = g.queue.current_index().max(0) as usize;
                                            let len = g.queue.tracks().len();
                                            g.autoplay_radio
                                                && len.saturating_sub(cur_idx) <= 3
                                                && g.radio_task.is_none()
                                        };
                                        if near_end {
                                            engine.launch_radio_append(cur_tr).await;
                                        }
                                        engine.launch_next_preload().await;
                                        continue;
                                    }
                                }
                            } else {
                                let should_auto = guard.autoplay_radio && guard.queue.current_track().is_some();
                                if should_auto {
                                    drop(guard);
                                    let appended = engine.fetch_radio_append_now().await;
                                    let next_ready = if appended {
                                        let mut g2 = engine.inner.lock().await;
                                        g2.queue.advance_next(false).is_some()
                                    } else {
                                        false
                                    };
                                    if next_ready {
                                        engine.load_current_track(false, 0, false).await;
                                    } else {
                                        let mut g2 = engine.inner.lock().await;
                                        g2.status = PlaybackStatus::Ended;
                                        g2.position_ms = g2.duration_ms;
                                        sync_smtc(&mut g2);
                                        engine.emit_state(&g2);
                                    }
                                    continue;
                                }
                                guard.status = PlaybackStatus::Ended;
                                guard.position_ms = guard.duration_ms;
                                sync_smtc(&mut guard);
                                engine.emit_state(&guard);
                            }
                        } else {
                            guard.position_ms = current_pos;
                            guard.duration_ms = total_dur;
                            if !is_buffering {
                                let now = std::time::Instant::now();
                                if let Some(prev) = guard.last_listen_instant {
                                    let dt = now.duration_since(prev).as_millis().min(300) as u64;
                                    guard.pending_listen_ms += dt;
                                }
                                guard.last_listen_instant = Some(now);
                                if guard.pending_listen_ms >= 5_000 {
                                    engine.flush_listening_locked(&mut guard);
                                }
                            } else {
                                guard.last_listen_instant = None;
                            }
                            engine.sink.on_position_tick(PlaybackPositionPayload {
                                position_ms: current_pos,
                                duration_ms: total_dur,
                                is_buffering,
                            });
                            tick_count += 1;
                            if tick_count % 20 == 0 {
                                sync_smtc(&mut guard);
                            }
                        }
                    }
                }

                if should_prepare_next {
                    engine.launch_next_prepare().await;
                }

                if advance_next {
                    let near_end = {
                        let guard = engine.inner.lock().await;
                        let cur_idx = guard.queue.current_index().max(0) as usize;
                        let len = guard.queue.tracks().len();
                        guard.autoplay_radio && len.saturating_sub(cur_idx) <= 3 && guard.radio_task.is_none()
                    };
                    engine
                        .load_current_track_with_fade(near_end, 0, false, fade_in_next_ms)
                        .await;
                }
            }
        });
    }

    fn flush_listening_locked(&self, guard: &mut EngineInner) {
        let delta = std::mem::take(&mut guard.pending_listen_ms);
        if let Some(track) = guard.queue.current_track().cloned() {
            if delta > 0 {
                let _ = self.db.record_listening_ms(&track, delta, guard.position_ms);
            }
        }
    }

    fn emit_state(&self, guard: &EngineInner) {
        self.sink.on_state_changed(self.build_state_payload(guard));
    }

    fn build_state_payload(&self, guard: &EngineInner) -> PlaybackStatePayload {
        let liked_ids = self.db.get_liked_ids().unwrap_or_default();
        let mut current_track = guard.queue.current_track().cloned();
        if let Some(ref mut tr) = current_track {
            tr.like_status = if liked_ids.contains(&tr.id) {
                LikeStatus::Like
            } else {
                LikeStatus::None
            };
        }
        let mut queue = guard.queue.tracks().to_vec();
        for tr in &mut queue {
            tr.like_status = if liked_ids.contains(&tr.id) {
                LikeStatus::Like
            } else {
                LikeStatus::None
            };
        }
        PlaybackStatePayload {
            current_track,
            queue,
            current_index: guard.queue.current_index(),
            status: guard.status,
            position_ms: guard.position_ms,
            duration_ms: guard.duration_ms,
            volume: guard.volume,
            is_shuffle_enabled: guard.queue.is_shuffle_enabled(),
            repeat_mode: guard.queue.repeat_mode(),
            active_stream: guard.active_stream.clone(),
            error_message: guard.error_message.clone(),
            queue_source: guard.queue_source.clone(),
            sleep_timer_end_epoch_ms: guard.sleep_timer_end_epoch_ms,
            sleep_after_track: guard.sleep_after_track,
        }
    }
}

fn invalidate_prepared_locked(guard: &mut EngineInner) {
    if let Some(t) = guard.prepare_task.take() {
        t.abort();
    }
    if let Some(prep) = guard.prepared_next.take() {
        prep.cancel_stream.store(true, Ordering::Relaxed);
    }
}

fn clear_fading_locked(guard: &mut EngineInner) {
    if let Some(fading) = guard.fading_player.take() {
        fading.cancel_stream.store(true, Ordering::Relaxed);
        fading.player.stop();
    }
}

fn effective_target_volume(guard: &EngineInner) -> f32 {
    let norm = compute_normalization_gain(
        guard.active_stream.as_ref().and_then(|s| s.loudness_db),
        guard.normalization_enabled,
    );
    (guard.volume * norm).clamp(0.0, 1.0)
}

fn apply_effective_volume(guard: &EngineInner) {
    let Some(ref active) = guard.active_player else {
        return;
    };
    if active.fade_in_started.is_some() {
        return;
    }
    active.player.set_volume(effective_target_volume(guard));
}

pub fn compute_normalization_gain(loudness_db: Option<f64>, enabled: bool) -> f32 {
    if !enabled {
        return 1.0;
    }
    let Some(db) = loudness_db else {
        return 1.0;
    };
    // Target -14 LUFS baseline relative to YouTube's loudnessDb metadata.
    let target_db = -db.clamp(-20.0, 6.0);
    let linear = 10.0_f64.powf(target_db / 20.0);
    (linear as f32).clamp(0.25, 1.5)
}

fn sync_smtc_metadata(guard: &mut EngineInner, track: &Track) {
    let duration_ms = guard.duration_ms;
    let Some(ref mut smtc) = guard.smtc else {
        return;
    };
    smtc.set_metadata(
        &track.title,
        &track.artist_display(),
        track.album.as_ref().map(|a| a.name.as_str()),
        track.thumbnail_url.as_deref(),
        duration_ms,
    );
}

fn sync_smtc(guard: &mut EngineInner) {
    let is_playing = guard.status == PlaybackStatus::Playing;
    let stopped = matches!(guard.status, PlaybackStatus::Idle | PlaybackStatus::Ended);
    let pos = guard.position_ms;
    let Some(ref mut smtc) = guard.smtc else {
        return;
    };
    smtc.set_playback(is_playing, pos, stopped);
}

fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
