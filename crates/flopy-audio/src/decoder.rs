use std::collections::VecDeque;
use std::num::NonZero;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait};
use flopy_core::models::EqSettings;
use rodio::source::SeekError;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions};
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Time, TimeBase};
use symphonia_opus::OpusDecoder;

const RING_SECONDS: usize = 3;
const SILENCE_THRESHOLD: f32 = 0.0025;

pub fn trim_leading_silence_frames(
    samples: &mut VecDeque<f32>,
    channels: usize,
    sample_rate: usize,
    max_trim_ms: u64,
) -> u64 {
    let ch = channels.max(1);
    let max_frames = ((sample_rate as u64 * max_trim_ms) / 1000) as usize;
    let mut trimmed_frames = 0usize;
    while trimmed_frames < max_frames && samples.len() >= ch {
        let mut frame_peak = 0.0_f32;
        for i in 0..ch {
            frame_peak = frame_peak.max(samples[i].abs());
        }
        if frame_peak > SILENCE_THRESHOLD {
            break;
        }
        for _ in 0..ch {
            samples.pop_front();
        }
        trimmed_frames += 1;
    }
    if sample_rate > 0 {
        (trimmed_frames as u64 * 1000) / sample_rate as u64
    } else {
        0
    }
}

pub fn trim_trailing_silence_frames(
    samples: &mut VecDeque<f32>,
    channels: usize,
    sample_rate: usize,
    min_keep_ms: u64,
) {
    let ch = channels.max(1);
    let min_keep_samples = ((sample_rate as u64 * min_keep_ms) / 1000) as usize * ch;
    while samples.len() > min_keep_samples && samples.len() >= ch {
        let start = samples.len() - ch;
        let mut frame_peak = 0.0_f32;
        for i in start..samples.len() {
            frame_peak = frame_peak.max(samples[i].abs());
        }
        if frame_peak > SILENCE_THRESHOLD {
            break;
        }
        for _ in 0..ch {
            samples.pop_back();
        }
    }
}

pub struct SymphoniaStreamSource {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    time_base: Option<TimeBase>,
    channels: ChannelCount,
    sample_rate: SampleRate,
    total_duration: Option<Duration>,
    sample_queue: VecDeque<f32>,
    scratch: Vec<f32>,
    last_packet_pts_ms: Option<u64>,
}

impl SymphoniaStreamSource {
    pub fn from_media_source(
        source: Box<dyn MediaSource>,
        mime_hint: Option<&str>,
    ) -> Result<Self, String> {
        let mss = MediaSourceStream::new(source, Default::default());
        let mut hint = Hint::new();
        if let Some(mime) = mime_hint {
            if mime.contains("webm") {
                hint.with_extension("webm");
            } else if mime.contains("mp4") || mime.contains("m4a") {
                hint.with_extension("m4a");
            } else if mime.contains("ogg") {
                hint.with_extension("ogg");
            }
        }

        let mut format = symphonia::default::get_probe()
            .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
            .map_err(|e| format!("Media probe failed: {e}"))?;

        let track = format
            .default_track(TrackType::Audio)
            .ok_or_else(|| "No audio track found in media stream".to_string())?;
        let track_id = track.id;
        let time_base = track.time_base;

        let codec_params = track
            .codec_params
            .as_ref()
            .and_then(|p| p.audio())
            .ok_or_else(|| "Audio track missing codec parameters".to_string())?
            .clone();

        let rate = codec_params.sample_rate.unwrap_or(48_000);
        let ch_count = codec_params
            .channels
            .as_ref()
            .map(|c| c.count() as u16)
            .unwrap_or(2);

        let total_duration = track
            .duration
            .and_then(|dur_ticks| {
                time_base
                    .and_then(|tb| tb.calc_duration(dur_ticks))
                    .map(|t| {
                        let (secs, nanos) = t.parts();
                        Duration::from_secs(secs.max(0) as u64) + Duration::from_nanos(nanos as u64)
                    })
            })
            .or_else(|| {
                track.num_frames.and_then(|frames| {
                    (rate > 0).then(|| Duration::from_secs_f64(frames as f64 / rate as f64))
                })
            });

        let codecs = build_codec_registry();
        let mut decoder = codecs
            .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
            .map_err(|e| format!("Audio decoder init failed: {e}"))?;

        let mut channels = NonZero::new(ch_count.max(1)).expect("non-zero channels");
        let mut sample_rate = NonZero::new(rate.max(1)).expect("non-zero sample rate");
        let mut sample_queue = VecDeque::with_capacity(8192);
        let mut scratch = Vec::with_capacity(4096);
        let mut last_packet_pts_ms = None;

        // Decode first audio packet up front so channel count and sample rate reflect
        // the true decoded PCM spec (important for SBR/HE-AAC or containers omitting spec).
        while let Ok(Some(packet)) = format.next_packet() {
            if packet.track_id != track_id {
                continue;
            }
            let pts_ms = time_base.and_then(|tb| {
                tb.calc_time(packet.pts).map(|t| {
                    let (secs, nanos) = t.parts();
                    (secs.max(0) as u64) * 1000 + (nanos as u64) / 1_000_000
                })
            });
            match decoder.decode(&packet) {
                Ok(decoded) => {
                    let spec = decoded.spec();
                    if let Some(r) = NonZero::new(spec.rate()) {
                        sample_rate = r;
                    }
                    if let Some(ch) = NonZero::new(spec.channels().count() as u16) {
                        channels = ch;
                    }
                    decoded.copy_to_vec_interleaved(&mut scratch);
                    sample_queue.extend(scratch.iter().copied());
                    if !sample_queue.is_empty() {
                        last_packet_pts_ms = pts_ms;
                        break;
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(_) => break,
            }
        }

        Ok(Self {
            format,
            decoder,
            track_id,
            time_base,
            channels,
            sample_rate,
            total_duration,
            sample_queue,
            scratch,
            last_packet_pts_ms,
        })
    }

    fn decode_next_packet_outcome(&mut self) -> DecodeOutcome {
        loop {
            let packet = match self.format.next_packet() {
                Ok(Some(p)) => p,
                Ok(None) => return DecodeOutcome::Eof,
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(SymphoniaError::IoError(ref io_err)) => {
                    if io_err.kind() == std::io::ErrorKind::Interrupted {
                        return DecodeOutcome::Eof;
                    }
                    let far_from_end = match (self.last_packet_pts_ms, self.total_duration) {
                        (Some(pts), Some(dur)) => {
                            let dur_ms = dur.as_millis() as u64;
                            dur_ms > 10_000 && pts.saturating_add(4_000) < dur_ms
                        }
                        _ => false,
                    };
                    if io_err.kind() != std::io::ErrorKind::UnexpectedEof || far_from_end {
                        return DecodeOutcome::RetryableIo;
                    }
                    return DecodeOutcome::Eof;
                }
                Err(_) => return DecodeOutcome::Eof,
            };

            if packet.track_id != self.track_id {
                continue;
            }

            let pts_ms = self.time_base.and_then(|tb| {
                tb.calc_time(packet.pts).map(|t| {
                    let (secs, nanos) = t.parts();
                    (secs.max(0) as u64) * 1000 + (nanos as u64) / 1_000_000
                })
            });

            match self.decoder.decode(&packet) {
                Ok(decoded) => {
                    self.scratch.clear();
                    decoded.copy_to_vec_interleaved(&mut self.scratch);
                    self.sample_queue.extend(self.scratch.iter().copied());
                    if !self.sample_queue.is_empty() {
                        if pts_ms.is_some() {
                            self.last_packet_pts_ms = pts_ms;
                        }
                        return DecodeOutcome::Packet;
                    }
                }
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(ref io_err))
                    if io_err.kind() != std::io::ErrorKind::Interrupted =>
                {
                    return DecodeOutcome::RetryableIo;
                }
                Err(_) => return DecodeOutcome::Eof,
            }
        }
    }

    fn decode_next_packet(&mut self) -> bool {
        matches!(self.decode_next_packet_outcome(), DecodeOutcome::Packet)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeOutcome {
    Packet,
    Eof,
    RetryableIo,
}

impl Iterator for SymphoniaStreamSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(sample) = self.sample_queue.pop_front() {
            return Some(sample);
        }
        if self.decode_next_packet() {
            self.sample_queue.pop_front()
        } else {
            None
        }
    }
}

impl Source for SymphoniaStreamSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let target = Time::try_from_secs_f64(pos.as_secs_f64()).ok_or(SeekError::NotSupported {
            underlying_source: "SymphoniaStreamSource",
        })?;
        self.format
            .seek(
                SeekMode::Coarse,
                SeekTo::Time {
                    time: target,
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|_| SeekError::NotSupported {
                underlying_source: "SymphoniaStreamSource",
            })?;
        self.decoder.reset();
        self.sample_queue.clear();
        self.last_packet_pts_ms = None;
        Ok(())
    }
}

#[derive(Clone)]
pub struct PlaybackClock {
    position_ms: Arc<AtomicU64>,
    is_buffering: Arc<AtomicBool>,
}

impl PlaybackClock {
    pub fn position_ms(&self) -> u64 {
        self.position_ms.load(Ordering::Acquire)
    }

    pub fn is_buffering(&self) -> bool {
        self.is_buffering.load(Ordering::Acquire)
    }
}

struct RingBuffer {
    samples: VecDeque<f32>,
    max_samples: usize,
    eof: bool,
    pending_seek_ms: Option<u64>,
    seek_generation: u64,
    /// Media timestamp (ms) corresponding to the sample currently at `samples.front()`.
    head_pts_ms: u64,
    samples_since_pts_sync: u64,
}

/// Asynchronous-decode audio source that keeps all network & Symphonia work off the
/// real-time CPAL audio callback thread and exposes exact hardware-consumed media timestamps.
pub struct BufferedPcmSource {
    channels: ChannelCount,
    sample_rate: SampleRate,
    total_duration: Option<Duration>,
    ring: Arc<(Mutex<RingBuffer>, Condvar)>,
    cancelled: Arc<AtomicBool>,
    clock: PlaybackClock,
    local_generation: u64,
}

impl BufferedPcmSource {
    pub fn spawn(
        mut symphonia: SymphoniaStreamSource,
        initial_seek_ms: u64,
        trim_silence: bool,
        cancelled: Arc<AtomicBool>,
    ) -> (Self, PlaybackClock) {
        let channels = symphonia.channels;
        let sample_rate = symphonia.sample_rate;
        let total_duration = symphonia.total_duration;
        let ch_usize = channels.get() as usize;
        let rate_usize = sample_rate.get() as usize;
        let max_samples = rate_usize * ch_usize * RING_SECONDS;

        let mut start_pts_ms = 0u64;
        if initial_seek_ms > 0
            && symphonia
                .try_seek(Duration::from_millis(initial_seek_ms))
                .is_ok()
        {
            if symphonia.decode_next_packet() {
                start_pts_ms = symphonia.last_packet_pts_ms.unwrap_or(initial_seek_ms);
            } else {
                start_pts_ms = initial_seek_ms;
            }
        } else if !symphonia.sample_queue.is_empty() || symphonia.decode_next_packet() {
            start_pts_ms = symphonia.last_packet_pts_ms.unwrap_or(0);
        }

        let position_ms = Arc::new(AtomicU64::new(start_pts_ms));
        let is_buffering = Arc::new(AtomicBool::new(false));
        let clock = PlaybackClock {
            position_ms: position_ms.clone(),
            is_buffering: is_buffering.clone(),
        };

        let ring = Arc::new((
            Mutex::new(RingBuffer {
                samples: VecDeque::with_capacity(max_samples),
                max_samples,
                eof: false,
                pending_seek_ms: None,
                seek_generation: 0,
                head_pts_ms: start_pts_ms,
                samples_since_pts_sync: 0,
            }),
            Condvar::new(),
        ));

        let ring_bg = ring.clone();
        let cancel_bg = cancelled.clone();
        let pos_bg = position_ms.clone();
        let buf_bg = is_buffering.clone();
        let mut leading_trim_active = trim_silence && initial_seek_ms == 0;
        let mut leading_trimmed_ms = 0u64;
        let mut consecutive_io_retries = 0u32;

        std::thread::Builder::new()
            .name("flopy-audio-decode".to_string())
            .spawn(move || {
                let (lock, cv) = &*ring_bg;
                loop {
                    if cancel_bg.load(Ordering::Relaxed) {
                        break;
                    }

                    let seek_req = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        while guard.samples.len() >= guard.max_samples
                            && guard.pending_seek_ms.is_none()
                            && !cancel_bg.load(Ordering::Relaxed)
                        {
                            let (next_g, _) = match cv.wait_timeout(guard, Duration::from_millis(80))
                            {
                                Ok(r) => r,
                                Err(_) => return,
                            };
                            guard = next_g;
                        }
                        if cancel_bg.load(Ordering::Relaxed) {
                            break;
                        }
                        guard.pending_seek_ms.take()
                    };

                    if let Some(target_ms) = seek_req {
                        leading_trim_active = false;
                        let seek_ok = symphonia
                            .try_seek(Duration::from_millis(target_ms))
                            .is_ok();
                        let actual_ms = if seek_ok && symphonia.decode_next_packet() {
                            symphonia.last_packet_pts_ms.unwrap_or(target_ms)
                        } else {
                            target_ms
                        };
                        if let Ok(mut guard) = lock.lock() {
                            guard.samples.clear();
                            guard.eof = false;
                            guard.head_pts_ms = actual_ms;
                            guard.samples_since_pts_sync = 0;
                            guard.seek_generation = guard.seek_generation.wrapping_add(1);
                            while let Some(s) = symphonia.sample_queue.pop_front() {
                                guard.samples.push_back(s);
                            }
                            pos_bg.store(actual_ms, Ordering::Release);
                            cv.notify_all();
                        }
                        continue;
                    }

                    // Drain already decoded queue first, otherwise decode next packet off the audio thread.
                    if symphonia.sample_queue.is_empty() {
                        match symphonia.decode_next_packet_outcome() {
                            DecodeOutcome::Packet => {
                                consecutive_io_retries = 0;
                            }
                            DecodeOutcome::RetryableIo => {
                                consecutive_io_retries = consecutive_io_retries.saturating_add(1);
                                buf_bg.store(true, Ordering::Relaxed);
                                for _ in 0..8 {
                                    if cancel_bg.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    if let Ok(g) = lock.lock() {
                                        if g.pending_seek_ms.is_some() {
                                            break;
                                        }
                                    }
                                    std::thread::sleep(Duration::from_millis(100));
                                }
                                if consecutive_io_retries % 3 == 0 {
                                    if let Some(pts_ms) = symphonia.last_packet_pts_ms {
                                        let _ = symphonia.try_seek(Duration::from_millis(pts_ms));
                                    }
                                }
                                continue;
                            }
                            DecodeOutcome::Eof => {
                                if let Ok(mut guard) = lock.lock() {
                                    if trim_silence {
                                        trim_trailing_silence_frames(
                                            &mut guard.samples,
                                            ch_usize,
                                            rate_usize,
                                            120,
                                        );
                                    }
                                    guard.eof = true;
                                    cv.notify_all();
                                }
                                // Wait in case a seek happens before rodio finishes draining, or cancellation occurs.
                                let guard = match lock.lock() {
                                    Ok(g) => g,
                                    Err(_) => break,
                                };
                                let _ = cv.wait_timeout(guard, Duration::from_millis(120));
                                continue;
                            }
                        }
                    }

                    if leading_trim_active {
                        let rem_ms = 5_000u64.saturating_sub(leading_trimmed_ms);
                        if rem_ms == 0 {
                            leading_trim_active = false;
                        } else {
                            let trimmed = trim_leading_silence_frames(
                                &mut symphonia.sample_queue,
                                ch_usize,
                                rate_usize,
                                rem_ms,
                            );
                            leading_trimmed_ms += trimmed;
                            if !symphonia.sample_queue.is_empty() {
                                leading_trim_active = false;
                            } else {
                                continue;
                            }
                        }
                    }

                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(_) => break,
                    };
                    if guard.pending_seek_ms.is_some() {
                        continue;
                    }
                    let was_empty = guard.samples.is_empty();
                    while let Some(s) = symphonia.sample_queue.pop_front() {
                        guard.samples.push_back(s);
                    }
                    if was_empty && let Some(pts) = symphonia.last_packet_pts_ms {
                        let eff_pts = pts.max(leading_trimmed_ms);
                        guard.head_pts_ms = eff_pts;
                        guard.samples_since_pts_sync = 0;
                    }
                    cv.notify_all();
                }
            })
            .ok();

        // Give the decode thread a brief head start so the ring holds initial frames before CPAL pulls.
        {
            let (lock, cv) = &*ring;
            if let Ok(mut guard) = lock.lock() {
                let target_prime = (rate_usize * ch_usize) / 4; // ~250ms audio buffered
                let deadline = std::time::Instant::now() + Duration::from_millis(600);
                while guard.samples.len() < target_prime
                    && !guard.eof
                    && !cancelled.load(Ordering::Relaxed)
                {
                    let now = std::time::Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let Ok((next_g, _)) = cv.wait_timeout(guard, deadline - now) else {
                        break;
                    };
                    guard = next_g;
                }
            }
        }

        let src = Self {
            channels,
            sample_rate,
            total_duration,
            ring,
            cancelled,
            clock: clock.clone(),
            local_generation: 0,
        };
        (src, clock)
    }
}

impl Drop for BufferedPcmSource {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.ring.1.notify_all();
    }
}

impl Iterator for BufferedPcmSource {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cancelled.load(Ordering::Relaxed) {
            return None;
        }
        let (lock, cv) = &*self.ring;
        let mut guard = lock.lock().ok()?;

        if guard.seek_generation != self.local_generation {
            self.local_generation = guard.seek_generation;
        }

        if let Some(sample) = guard.samples.pop_front() {
            self.clock.is_buffering.store(false, Ordering::Relaxed);
            guard.samples_since_pts_sync += 1;
            let samples_per_sec = self.sample_rate.get() as u64 * self.channels.get() as u64;
            if samples_per_sec > 0 && guard.samples_since_pts_sync % (samples_per_sec / 50).max(1) == 0 {
                let elapsed_ms = (guard.samples_since_pts_sync * 1000) / samples_per_sec;
                self.clock
                    .position_ms
                    .store(guard.head_pts_ms.saturating_add(elapsed_ms), Ordering::Release);
            }
            if guard.samples.len() < guard.max_samples / 2 {
                cv.notify_one();
            }
            return Some(sample);
        }

        if guard.eof {
            self.clock.is_buffering.store(false, Ordering::Relaxed);
            return None;
        }

        // Ring underrun: never block CPAL on network I/O; output silence and freeze media clock
        // until the decode thread refills the ring buffer.
        self.clock.is_buffering.store(true, Ordering::Relaxed);
        cv.notify_one();
        Some(0.0)
    }
}

impl Source for BufferedPcmSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.sample_rate
    }

    fn total_duration(&self) -> Option<Duration> {
        self.total_duration
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        let target_ms = pos.as_millis() as u64;
        let (lock, cv) = &*self.ring;
        let mut guard = lock.lock().map_err(|_| SeekError::NotSupported {
            underlying_source: "BufferedPcmSource",
        })?;
        let prev_gen = guard.seek_generation;
        guard.pending_seek_ms = Some(target_ms);
        guard.samples.clear();
        guard.eof = false;
        cv.notify_all();

        let deadline = std::time::Instant::now() + Duration::from_secs(6);
        while guard.seek_generation == prev_gen && !self.cancelled.load(Ordering::Relaxed) {
            let now = std::time::Instant::now();
            if now >= deadline {
                return Err(SeekError::NotSupported {
                    underlying_source: "BufferedPcmSource",
                });
            }
            let Ok((next_g, _)) = cv.wait_timeout(guard, deadline - now) else {
                return Err(SeekError::NotSupported {
                    underlying_source: "BufferedPcmSource",
                });
            };
            guard = next_g;
        }
        self.local_generation = guard.seek_generation;
        Ok(())
    }
}

fn build_codec_registry() -> CodecRegistry {
    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);
    registry
}

pub fn list_output_devices() -> Vec<String> {
    let host = cpal::default_host();
    let Ok(devices) = host.output_devices() else {
        return Vec::new();
    };
    devices
        .filter_map(|d| d.description().ok().map(|desc| desc.name().to_string()))
        .collect()
}

pub fn open_sink_for_device(preferred_name: Option<&str>) -> Result<MixerDeviceSink, String> {
    if let Some(name) = preferred_name.filter(|s| !s.trim().is_empty()) {
        let host = cpal::default_host();
        if let Ok(mut devices) = host.output_devices() {
            if let Some(device) = devices.find(|d| {
                d.description()
                    .ok()
                    .is_some_and(|desc| desc.name() == name)
            }) {
                if let Ok(sink) = DeviceSinkBuilder::from_device(device)
                    .and_then(|b| b.open_sink_or_fallback())
                {
                    return Ok(sink);
                }
            }
        }
    }
    DeviceSinkBuilder::open_default_sink()
        .map_err(|e| format!("Failed to open audio output device: {e}"))
}

pub fn estimate_sink_latency_ms(sink: &MixerDeviceSink) -> u64 {
    let cfg = sink.config();
    let sr = cfg.sample_rate().get() as u64;
    let cpal_ms = match cfg.buffer_size() {
        cpal::BufferSize::Fixed(frames) if sr > 0 => (*frames as u64 * 1000) / sr,
        _ => 50,
    };
    // Account for OS audio mixer / WASAPI shared-mode output pipeline buffer + UI frame render after sample pull.
    cpal_ms.saturating_add(140)
}

const EQ_BAND_FREQS: [f32; 5] = [60.0, 230.0, 910.0, 3600.0, 14000.0];

pub struct EqSharedState {
    enabled: AtomicBool,
    bands_mb: [AtomicI32; 5],
    bass_boost_mb: AtomicI32,
    reverb_mb: AtomicI32,
    spatial_mb: AtomicI32,
    version: AtomicU64,
}

impl EqSharedState {
    pub fn new(initial: &EqSettings) -> Arc<Self> {
        Arc::new(Self {
            enabled: AtomicBool::new(initial.enabled),
            bands_mb: std::array::from_fn(|i| {
                AtomicI32::new((initial.bands_db[i].clamp(-12.0, 12.0) * 100.0) as i32)
            }),
            bass_boost_mb: AtomicI32::new((initial.bass_boost.clamp(0.0, 1.0) * 800.0) as i32),
            reverb_mb: AtomicI32::new((initial.reverb_amount.clamp(0.0, 1.0) * 1000.0) as i32),
            spatial_mb: AtomicI32::new((initial.spatial_width.clamp(0.0, 1.0) * 1000.0) as i32),
            version: AtomicU64::new(1),
        })
    }

    pub fn update(&self, eq: &EqSettings) {
        self.enabled.store(eq.enabled, Ordering::Relaxed);
        for (i, db) in eq.bands_db.iter().enumerate() {
            self.bands_mb[i].store((db.clamp(-12.0, 12.0) * 100.0) as i32, Ordering::Relaxed);
        }
        self.bass_boost_mb
            .store((eq.bass_boost.clamp(0.0, 1.0) * 800.0) as i32, Ordering::Relaxed);
        self.reverb_mb
            .store((eq.reverb_amount.clamp(0.0, 1.0) * 1000.0) as i32, Ordering::Relaxed);
        self.spatial_mb
            .store((eq.spatial_width.clamp(0.0, 1.0) * 1000.0) as i32, Ordering::Relaxed);
        self.version.fetch_add(1, Ordering::Release);
    }
}

#[derive(Clone, Copy)]
struct BiquadCoeffs {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

impl BiquadCoeffs {
    const IDENTITY: Self = Self {
        b0: 1.0,
        b1: 0.0,
        b2: 0.0,
        a1: 0.0,
        a2: 0.0,
    };

    fn peaking(fs: f32, f0: f32, q: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || f0 >= fs * 0.45 {
            return Self::IDENTITY;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / fs;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);
        let a0 = 1.0 + alpha / a;
        Self {
            b0: (1.0 + alpha * a) / a0,
            b1: (-2.0 * cos_w0) / a0,
            b2: (1.0 - alpha * a) / a0,
            a1: (-2.0 * cos_w0) / a0,
            a2: (1.0 - alpha / a) / a0,
        }
    }

    fn low_shelf(fs: f32, f0: f32, gain_db: f32) -> Self {
        if gain_db.abs() < 0.05 || f0 >= fs * 0.45 {
            return Self::IDENTITY;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * std::f32::consts::PI * f0 / fs;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * (sin_w0 / std::f32::consts::SQRT_2);
        let a0 = (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha;
        Self {
            b0: (a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha)) / a0,
            b1: (2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0)) / a0,
            b2: (a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha)) / a0,
            a1: (-2.0 * ((a - 1.0) + (a + 1.0) * cos_w0)) / a0,
            a2: ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha) / a0,
        }
    }
}

#[derive(Default, Clone, Copy)]
struct BiquadState {
    z1: f32,
    z2: f32,
}

impl BiquadState {
    #[inline]
    fn process(&mut self, x: f32, c: &BiquadCoeffs) -> f32 {
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

struct CombFilter {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl CombFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(8)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.idx];
        self.filter_store = out * (1.0 - damp) + self.filter_store * damp;
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.filter_store = 0.0;
    }
}

struct AllpassFilter {
    buf: Vec<f32>,
    idx: usize,
}

impl AllpassFilter {
    fn new(size: usize) -> Self {
        Self {
            buf: vec![0.0; size.max(8)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buf_out = self.buf[self.idx];
        let out = -input + buf_out;
        self.buf[self.idx] = input + buf_out * 0.5;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }

    fn clear(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }
}

struct ChannelReverb {
    combs: [CombFilter; 4],
    allpasses: [AllpassFilter; 2],
}

impl ChannelReverb {
    fn new(sample_rate: f32, stereo_spread: usize) -> Self {
        let scale = (sample_rate / 44_100.0).clamp(0.5, 4.0);
        let scaled = |base: usize| ((base + stereo_spread) as f32 * scale).round() as usize;
        Self {
            combs: [
                CombFilter::new(scaled(1557)),
                CombFilter::new(scaled(1617)),
                CombFilter::new(scaled(1491)),
                CombFilter::new(scaled(1422)),
            ],
            allpasses: [
                AllpassFilter::new(scaled(556)),
                AllpassFilter::new(scaled(441)),
            ],
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let scaled_in = input * 0.22;
        let mut acc = 0.0;
        for comb in &mut self.combs {
            acc += comb.process(scaled_in, 0.78, 0.32);
        }
        for ap in &mut self.allpasses {
            acc = ap.process(acc);
        }
        acc
    }

    fn clear(&mut self) {
        for comb in &mut self.combs {
            comb.clear();
        }
        for ap in &mut self.allpasses {
            ap.clear();
        }
    }
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    let ax = x.abs();
    if ax <= 0.88 {
        x
    } else {
        let sign = x.signum();
        (sign * (0.88 + (ax - 0.88).tanh() * 0.12)).clamp(-1.0, 1.0)
    }
}

pub struct EqEffectSource<S> {
    inner: S,
    shared: Arc<EqSharedState>,
    last_version: u64,
    enabled: bool,
    coeffs: [BiquadCoeffs; 6],
    states: Vec<[BiquadState; 6]>,
    reverb_amount: f32,
    spatial_width: f32,
    reverbs: Vec<ChannelReverb>,
    pending_right: Option<f32>,
    ch_idx: usize,
    channels: usize,
    sample_rate: f32,
}

impl<S: Source<Item = f32>> EqEffectSource<S> {
    pub fn new(inner: S, shared: Arc<EqSharedState>) -> Self {
        let channels = inner.channels().get().max(1) as usize;
        let sample_rate = inner.sample_rate().get().max(8_000) as f32;
        let reverbs = (0..channels)
            .map(|ch| ChannelReverb::new(sample_rate, if ch % 2 == 1 { 23 } else { 0 }))
            .collect();
        let mut src = Self {
            inner,
            shared,
            last_version: 0,
            enabled: false,
            coeffs: [BiquadCoeffs::IDENTITY; 6],
            states: vec![[BiquadState::default(); 6]; channels],
            reverb_amount: 0.0,
            spatial_width: 0.0,
            reverbs,
            pending_right: None,
            ch_idx: 0,
            channels,
            sample_rate,
        };
        src.sync_coeffs();
        src
    }

    fn sync_coeffs(&mut self) {
        let ver = self.shared.version.load(Ordering::Acquire);
        if ver == self.last_version {
            return;
        }
        self.last_version = ver;
        self.enabled = self.shared.enabled.load(Ordering::Relaxed);
        if !self.enabled {
            self.coeffs = [BiquadCoeffs::IDENTITY; 6];
            self.reverb_amount = 0.0;
            self.spatial_width = 0.0;
            return;
        }
        for i in 0..5 {
            let db = self.shared.bands_mb[i].load(Ordering::Relaxed) as f32 / 100.0;
            self.coeffs[i] = BiquadCoeffs::peaking(self.sample_rate, EQ_BAND_FREQS[i], 1.1, db);
        }
        let bass_db = self.shared.bass_boost_mb.load(Ordering::Relaxed) as f32 / 100.0;
        self.coeffs[5] = BiquadCoeffs::low_shelf(self.sample_rate, 95.0, bass_db);
        self.reverb_amount = (self.shared.reverb_mb.load(Ordering::Relaxed) as f32 / 1000.0).clamp(0.0, 1.0);
        self.spatial_width = (self.shared.spatial_mb.load(Ordering::Relaxed) as f32 / 1000.0).clamp(0.0, 1.0);
    }

    #[inline]
    fn process_eq(&mut self, ch: usize, mut sample: f32) -> f32 {
        let st = &mut self.states[ch];
        for i in 0..6 {
            sample = st[i].process(sample, &self.coeffs[i]);
        }
        sample
    }
}

impl<S: Source<Item = f32>> Iterator for EqEffectSource<S> {
    type Item = f32;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if let Some(r_out) = self.pending_right.take() {
            self.ch_idx = 0;
            return Some(r_out);
        }

        let sample = self.inner.next()?;
        if self.ch_idx == 0 {
            self.sync_coeffs();
        }

        if !self.enabled {
            self.ch_idx = (self.ch_idx + 1) % self.channels;
            return Some(sample);
        }

        if self.channels == 2 && self.ch_idx == 0 && (self.spatial_width > 0.01 || self.reverb_amount > 0.01) {
            let mut l = self.process_eq(0, sample);
            let Some(raw_r) = self.inner.next() else {
                self.ch_idx = 0;
                return Some(soft_limit(l));
            };
            let mut r = self.process_eq(1, raw_r);

            if self.spatial_width > 0.01 {
                let mid = 0.5 * (l + r) * (1.0 - self.spatial_width * 0.10);
                let side = 0.5 * (l - r) * (1.0 + self.spatial_width * 0.90);
                l = mid + side;
                r = mid - side;
            }

            if self.reverb_amount > 0.01 {
                let rev_l = self.reverbs[0].process(l);
                let rev_r = self.reverbs[1].process(r);
                let wet = self.reverb_amount * 0.36;
                let dry = 1.0 - self.reverb_amount * 0.14;
                l = dry * l + wet * (rev_l * 0.85 + rev_r * 0.15);
                r = dry * r + wet * (rev_r * 0.85 + rev_l * 0.15);
            }

            self.pending_right = Some(soft_limit(r));
            self.ch_idx = 1;
            return Some(soft_limit(l));
        }

        let ch = self.ch_idx;
        self.ch_idx = (ch + 1) % self.channels;
        let mut out = self.process_eq(ch, sample);
        if self.reverb_amount > 0.01 {
            let rev = self.reverbs[ch].process(out);
            let wet = self.reverb_amount * 0.36;
            let dry = 1.0 - self.reverb_amount * 0.14;
            out = dry * out + wet * rev;
        }
        Some(soft_limit(out))
    }
}

impl<S: Source<Item = f32>> Source for EqEffectSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        for ch_states in &mut self.states {
            *ch_states = [BiquadState::default(); 6];
        }
        for rev in &mut self.reverbs {
            rev.clear();
        }
        self.pending_right = None;
        self.ch_idx = 0;
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    #[test]
    fn eq_spatial_and_reverb_produce_finite_stereo_output() {
        let mut samples = Vec::with_capacity(4800 * 2);
        for i in 0..4800 {
            let t = i as f32 / 48_000.0;
            let l = (2.0 * std::f32::consts::PI * 440.0 * t).sin() * 0.4;
            let r = (2.0 * std::f32::consts::PI * 554.37 * t).sin() * 0.25;
            samples.push(l);
            samples.push(r);
        }
        let buf = SamplesBuffer::new(
            NonZero::new(2).unwrap(),
            NonZero::new(48_000).unwrap(),
            samples,
        );
        let eq = EqSettings {
            enabled: true,
            preset: "CUSTOM".to_string(),
            bands_db: [3.0, 1.0, -1.0, 2.0, 1.5],
            bass_boost: 0.4,
            reverb_amount: 0.65,
            spatial_width: 0.75,
            speed: 1.0,
        };
        let shared = EqSharedState::new(&eq);
        let src = EqEffectSource::new(buf, shared);
        let out: Vec<f32> = src.collect();
        assert_eq!(out.len(), 9600);
        assert!(out.iter().all(|s| s.is_finite() && *s >= -1.0 && *s <= 1.0));
        let max_amp = out.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(max_amp > 0.1);
    }

    #[test]
    fn silence_trimming_removes_leading_and_trailing_digital_silence() {
        let mut q = VecDeque::new();
        // 500ms leading silence @ 1kHz stereo
        q.extend(std::iter::repeat_n(0.0_f32, 500 * 2));
        // 400ms signal
        for _ in 0..400 {
            q.push_back(0.5);
            q.push_back(-0.5);
        }
        // 600ms trailing silence
        q.extend(std::iter::repeat_n(0.0005_f32, 600 * 2));

        let trimmed_ms = trim_leading_silence_frames(&mut q, 2, 1000, 2000);
        assert_eq!(trimmed_ms, 500);
        assert_eq!(q.front().copied(), Some(0.5));

        trim_trailing_silence_frames(&mut q, 2, 1000, 100);
        assert_eq!(q.len(), 400 * 2);
        assert_eq!(q.back().copied(), Some(-0.5));
    }
}
