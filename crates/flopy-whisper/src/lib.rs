pub mod align;
mod sherpa;

use std::ffi::{CStr, CString};
use std::io::Cursor;
use std::os::raw::{c_char, c_int};
use std::path::{Path, PathBuf};

use flopy_core::db::FlopyDatabase;
use flopy_core::error::{FlopyError, FlopyResult};
use flopy_core::innertube::InnerTubeClient;
use flopy_core::models::{AudioQuality, LyricsData, LyricsLine, LyricsProvider, LyricsSource, Track};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::codecs::registry::CodecRegistry;
use symphonia::core::common::Tier;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia_opus::OpusDecoder;

use sherpa::{AddonKind, SherpaModelFamily};

const TARGET_SAMPLE_RATE: usize = 16_000;
const MAX_16K_SAMPLES: usize = TARGET_SAMPLE_RATE * 12 * 60;
const MAX_AUDIO_DOWNLOAD_BYTES: usize = 48 * 1024 * 1024;
const NO_SPEECH_FILTER_THRESHOLD: f32 = 0.74;

#[repr(C)]
struct FlopyWhisperSegment {
    t0_ms: i64,
    t1_ms: i64,
    no_speech_prob: f32,
    text: *mut c_char,
}

#[repr(C)]
struct FlopyWhisperResult {
    segments: *mut FlopyWhisperSegment,
    count: usize,
    error: *mut c_char,
}

unsafe extern "C" {
    fn flopy_whisper_transcribe(
        model_path: *const c_char,
        samples: *const f32,
        n_samples: usize,
        language: *const c_char,
        initial_prompt: *const c_char,
        n_threads: c_int,
    ) -> *mut FlopyWhisperResult;

    fn flopy_whisper_free_result(res: *mut FlopyWhisperResult);

    fn flopy_whisper_unload_model();
}

pub fn unload_cached_model() {
    // SAFETY: Protected internally by g_whisper_mutex in the C++ shim.
    unsafe { flopy_whisper_unload_model() };
    sherpa::unload_all();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WhisperModelKind {
    GigaAmV4,
    SenseVoiceInt8,
    SmallQ5,
    ParakeetTdtV3,
    Qwen3AsrInt8,
    LargeV3TurboQ5,
    MediumQ5,
    BaseQ5,
}

impl WhisperModelKind {
    pub fn all() -> [Self; 8] {
        [
            Self::GigaAmV4,
            Self::SenseVoiceInt8,
            Self::SmallQ5,
            Self::ParakeetTdtV3,
            Self::Qwen3AsrInt8,
            Self::LargeV3TurboQ5,
            Self::MediumQ5,
            Self::BaseQ5,
        ]
    }

    pub fn from_id(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "giga-am-v4-ru-en" | "giga-am-v4" | "gigaam" => Self::GigaAmV4,
            "sense-voice-int8" | "sensevoice" | "sense-voice" => Self::SenseVoiceInt8,
            "parakeet-tdt-v3-int8" | "parakeet" | "parakeet-tdt-v3" => Self::ParakeetTdtV3,
            "qwen3-asr-0.6b-int8" | "qwen3-asr" | "qwen3" => Self::Qwen3AsrInt8,
            "base-q5_1" | "base" | "tiny" | "tiny-q5_1" => Self::BaseQ5,
            "medium-q5_0" | "medium" => Self::MediumQ5,
            "large-v3-turbo-q5_0" | "large-v3-turbo" | "turbo" => Self::LargeV3TurboQ5,
            _ => Self::SmallQ5,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::GigaAmV4 => "giga-am-v4-ru-en",
            Self::SenseVoiceInt8 => "sense-voice-int8",
            Self::SmallQ5 => "small-q5_1",
            Self::ParakeetTdtV3 => "parakeet-tdt-v3-int8",
            Self::Qwen3AsrInt8 => "qwen3-asr-0.6b-int8",
            Self::LargeV3TurboQ5 => "large-v3-turbo-q5_0",
            Self::MediumQ5 => "medium-q5_0",
            Self::BaseQ5 => "base-q5_1",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::GigaAmV4 => "GigaAM v4 (RU + EN)",
            Self::SenseVoiceInt8 => "SenseVoice Small (JA / KO / EN)",
            Self::SmallQ5 => "Whisper Small (q5_1)",
            Self::ParakeetTdtV3 => "Parakeet TDT v3 (RU + EN + EU)",
            Self::Qwen3AsrInt8 => "Qwen3-ASR 0.6B (BGM / Singing)",
            Self::LargeV3TurboQ5 => "Whisper Large v3 Turbo (q5_0)",
            Self::MediumQ5 => "Whisper Medium (q5_0)",
            Self::BaseQ5 => "Whisper Base (q5_1)",
        }
    }

    pub fn sherpa_family(self) -> Option<SherpaModelFamily> {
        match self {
            Self::SenseVoiceInt8 => Some(SherpaModelFamily::SenseVoice),
            Self::GigaAmV4 => Some(SherpaModelFamily::GigaAmV4),
            Self::ParakeetTdtV3 => Some(SherpaModelFamily::ParakeetTdtV3),
            Self::Qwen3AsrInt8 => Some(SherpaModelFamily::Qwen3Asr),
            _ => None,
        }
    }

    pub fn is_sherpa(self) -> bool {
        self.sherpa_family().is_some()
    }

    pub fn engine_name(self) -> &'static str {
        if self.is_sherpa() {
            "sherpa-onnx"
        } else {
            "whisper.cpp"
        }
    }

    pub fn file_name(self) -> &'static str {
        match self {
            Self::GigaAmV4 => "giga-am-v4-ru-en",
            Self::SenseVoiceInt8 => "sense-voice-int8",
            Self::ParakeetTdtV3 => "parakeet-tdt-v3-int8",
            Self::Qwen3AsrInt8 => "qwen3-asr-0.6b-int8",
            Self::BaseQ5 => "ggml-base-q5_1.bin",
            Self::SmallQ5 => "ggml-small-q5_1.bin",
            Self::MediumQ5 => "ggml-medium-q5_0.bin",
            Self::LargeV3TurboQ5 => "ggml-large-v3-turbo-q5_0.bin",
        }
    }

    pub fn download_url(self) -> &'static str {
        match self {
            Self::GigaAmV4 => {
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-transducer-punct-giga-am-v4-ru-en-2026-11-28.tar.bz2"
            }
            Self::SenseVoiceInt8 => {
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-sense-voice-zh-en-ja-ko-yue-int8-2025-09-09.tar.bz2"
            }
            Self::ParakeetTdtV3 => {
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2"
            }
            Self::Qwen3AsrInt8 => {
                "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-qwen3-asr-0.6B-int8-2026-03-25.tar.bz2"
            }
            Self::BaseQ5 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base-q5_1.bin"
            }
            Self::SmallQ5 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin"
            }
            Self::MediumQ5 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-medium-q5_0.bin"
            }
            Self::LargeV3TurboQ5 => {
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin"
            }
        }
    }

    pub fn approx_mb(self) -> u64 {
        match self {
            Self::GigaAmV4 => 159,
            Self::SenseVoiceInt8 => 158,
            Self::SmallQ5 => 190,
            Self::ParakeetTdtV3 => 465,
            Self::Qwen3AsrInt8 => 838,
            Self::LargeV3TurboQ5 => 574,
            Self::MediumQ5 => 539,
            Self::BaseQ5 => 60,
        }
    }

    pub fn recommended(self) -> bool {
        matches!(
            self,
            Self::GigaAmV4 | Self::SenseVoiceInt8 | Self::SmallQ5 | Self::LargeV3TurboQ5
        )
    }

    pub fn badge(self) -> &'static str {
        match self {
            Self::GigaAmV4 => "BEST_RU",
            Self::SenseVoiceInt8 => "BEST_JP",
            Self::SmallQ5 => "RECOMMENDED",
            Self::ParakeetTdtV3 => "HIGH_ACCURACY",
            Self::Qwen3AsrInt8 => "BEST_MUSIC",
            Self::LargeV3TurboQ5 => "BEST_QUALITY",
            Self::MediumQ5 => "HIGH_ACCURACY",
            Self::BaseQ5 => "LIGHT",
        }
    }

    pub fn speed_tier(self) -> &'static str {
        match self {
            Self::SenseVoiceInt8 | Self::GigaAmV4 | Self::BaseQ5 => "fast",
            Self::SmallQ5 | Self::ParakeetTdtV3 | Self::LargeV3TurboQ5 => "medium",
            Self::MediumQ5 | Self::Qwen3AsrInt8 => "slow",
        }
    }

    pub fn quality_tier(self) -> &'static str {
        match self {
            Self::BaseQ5 => "basic",
            Self::SmallQ5 => "good",
            Self::GigaAmV4 | Self::SenseVoiceInt8 | Self::MediumQ5 | Self::ParakeetTdtV3 => "great",
            Self::LargeV3TurboQ5 | Self::Qwen3AsrInt8 => "best",
        }
    }

    pub fn languages_summary(self) -> &'static str {
        match self {
            Self::GigaAmV4 => "RU, EN",
            Self::SenseVoiceInt8 => "JA, KO, ZH, EN",
            Self::ParakeetTdtV3 => "RU, EN + 23 EU",
            Self::Qwen3AsrInt8 => "30+ langs (RU, JA, EN · BGM)",
            _ => "99 langs (RU, EN, JA...)",
        }
    }

    pub fn description_ru(self) -> &'static str {
        match self {
            Self::GigaAmV4 => {
                "Топ для русского и английского: очень быстрая, с пунктуацией и точными таймкодами."
            }
            Self::SenseVoiceInt8 => {
                "Топ для японского, корейского и английского: в 5–10× быстрее Whisper, отлично держит музыку."
            }
            Self::SmallQ5 => {
                "Универсальная модель для телефона: лучший баланс для всех 99 языков (RU, EN, JA и др.)."
            }
            Self::ParakeetTdtV3 => {
                "Высокая точность на русском, английском и 23 европейских языках (без японского)."
            }
            Self::Qwen3AsrInt8 => {
                "Спец. модель для пения с музыкой (RU, JA, EN). Требует мощный телефон или ПК."
            }
            Self::LargeV3TurboQ5 => {
                "Макс. качество Whisper для ПК и флагманов: 99 языков с ускоренным декодером."
            }
            Self::MediumQ5 => {
                "Высокая точность Whisper на вокале и акцентах. Для мощных телефонов и ПК."
            }
            Self::BaseQ5 => {
                "Очень лёгкая и быстрая. Для слабых телефонов, на сложной музыке может ошибаться."
            }
        }
    }

    pub fn description_en(self) -> &'static str {
        match self {
            Self::GigaAmV4 => {
                "Best for Russian & English: ultra-fast on CPU with punctuation and crisp timestamps."
            }
            Self::SenseVoiceInt8 => {
                "Best for Japanese, Korean, Chinese & English: 5–10x faster than Whisper, music-resilient."
            }
            Self::SmallQ5 => {
                "Universal phone model: best all-around balance across 99 languages (RU, EN, JA...)."
            }
            Self::ParakeetTdtV3 => {
                "High-accuracy NeMo TDT for Russian, English & 23 European languages (no Japanese)."
            }
            Self::Qwen3AsrInt8 => {
                "Trained specifically on singing with BGM (RU, JA, EN). Best for flagship phones & PC."
            }
            Self::LargeV3TurboQ5 => {
                "Max Whisper quality for PC & flagships: 99 languages with fast 4-layer decoder."
            }
            Self::MediumQ5 => {
                "High Whisper accuracy on vocals and accents. Best for flagship phones and PC."
            }
            Self::BaseQ5 => {
                "Ultra-light and fast. For older phones; lower accuracy on dense music."
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct TranscribeOptions {
    pub use_vad: bool,
    pub vocal_separation: bool,
    pub smart_model: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WhisperModelStatus {
    pub id: String,
    pub display_name: String,
    pub file_name: String,
    pub approx_mb: u64,
    pub installed: bool,
    pub size_bytes: u64,
    pub path: String,
    pub recommended: bool,
    pub badge: String,
    pub description_ru: String,
    pub description_en: String,
    pub speed_tier: String,
    pub quality_tier: String,
    pub languages_summary: String,
    pub engine: String,
}

fn is_model_installed(models_dir: &Path, kind: WhisperModelKind) -> (bool, u64) {
    let p = model_path(models_dir, kind);
    if kind.is_sherpa() {
        let ready = p.join(".ready").is_file();
        if ready {
            let bytes = sherpa::dir_size_bytes(&p);
            (bytes > 5_000_000, bytes)
        } else {
            (false, 0)
        }
    } else {
        let meta = std::fs::metadata(&p).ok();
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let installed = meta.is_some_and(|m| m.is_file() && size_bytes > 1_000_000);
        (installed, size_bytes)
    }
}

fn build_status(models_dir: &Path, kind: WhisperModelKind, installed: bool, size_bytes: u64) -> WhisperModelStatus {
    let p = model_path(models_dir, kind);
    WhisperModelStatus {
        id: kind.id().to_string(),
        display_name: kind.display_name().to_string(),
        file_name: kind.file_name().to_string(),
        approx_mb: kind.approx_mb(),
        installed,
        size_bytes,
        path: p.to_string_lossy().into_owned(),
        recommended: kind.recommended(),
        badge: kind.badge().to_string(),
        description_ru: kind.description_ru().to_string(),
        description_en: kind.description_en().to_string(),
        speed_tier: kind.speed_tier().to_string(),
        quality_tier: kind.quality_tier().to_string(),
        languages_summary: kind.languages_summary().to_string(),
        engine: kind.engine_name().to_string(),
    }
}

pub fn default_models_dir() -> PathBuf {
    dirs::data_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("FlopyTubeM")
        .join("models")
}

pub fn model_path(models_dir: &Path, kind: WhisperModelKind) -> PathBuf {
    models_dir.join(kind.file_name())
}

pub fn list_model_statuses(models_dir: &Path) -> Vec<WhisperModelStatus> {
    WhisperModelKind::all()
        .into_iter()
        .map(|kind| {
            let (installed, size_bytes) = is_model_installed(models_dir, kind);
            build_status(models_dir, kind, installed, size_bytes)
        })
        .collect()
}

pub fn delete_model(models_dir: &Path, kind: WhisperModelKind) -> FlopyResult<()> {
    unload_cached_model();
    let p = model_path(models_dir, kind);
    if p.is_dir() {
        std::fs::remove_dir_all(&p)
            .map_err(|e| FlopyError::Internal(format!("Failed to delete model dir: {e}")))?;
    } else if p.exists() {
        std::fs::remove_file(&p)
            .map_err(|e| FlopyError::Internal(format!("Failed to delete model: {e}")))?;
    }
    let part = models_dir.join(format!("{}.part", kind.file_name()));
    if part.exists() {
        let _ = std::fs::remove_file(part);
    }
    Ok(())
}

pub async fn download_model<F>(
    http: &Client,
    models_dir: &Path,
    kind: WhisperModelKind,
    on_progress: F,
) -> FlopyResult<WhisperModelStatus>
where
    F: FnMut(u64, Option<u64>),
{
    tokio::fs::create_dir_all(models_dir)
        .await
        .map_err(|e| FlopyError::Internal(format!("Cannot create models directory: {e}")))?;

    if kind.is_sherpa() {
        let archive_path = models_dir.join(format!("{}.tar.bz2", kind.id()));
        sherpa::download_file_streamed(http, kind.download_url(), &archive_path, on_progress)
            .await?;
        let dest_dir = model_path(models_dir, kind);
        let arch_clone = archive_path.clone();
        let dest_clone = dest_dir.clone();
        let extracted_bytes = tokio::task::spawn_blocking(move || {
            sherpa::extract_tar_bz2_stripped(&arch_clone, &dest_clone)
        })
        .await
        .map_err(|e| FlopyError::Internal(format!("Archive extract join error: {e}")))?
        .map_err(FlopyError::Internal)?;
        let _ = tokio::fs::remove_file(&archive_path).await;
        return Ok(build_status(models_dir, kind, true, extracted_bytes));
    }

    let final_path = model_path(models_dir, kind);
    let downloaded =
        sherpa::download_file_streamed(http, kind.download_url(), &final_path, on_progress).await?;
    Ok(build_status(models_dir, kind, true, downloaded))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScriptHint {
    Cyrillic,
    EastAsian,
    Other,
}

fn detect_track_script(track: &Track) -> ScriptHint {
    let mut text = track.title.clone();
    for a in &track.artists {
        text.push(' ');
        text.push_str(&a.name);
    }
    let mut has_cyrillic = false;
    let mut has_cjk = false;
    for ch in text.chars() {
        let code = ch as u32;
        if (0x3040..=0x30FF).contains(&code)
            || (0x4E00..=0x9FFF).contains(&code)
            || (0xAC00..=0xD7AF).contains(&code)
        {
            has_cjk = true;
        } else if (0x0400..=0x04FF).contains(&code) {
            has_cyrillic = true;
        }
    }
    if has_cjk {
        ScriptHint::EastAsian
    } else if has_cyrillic {
        ScriptHint::Cyrillic
    } else {
        ScriptHint::Other
    }
}

pub fn pick_smart_model_for_track(
    track: &Track,
    requested: WhisperModelKind,
    models_dir: &Path,
) -> WhisperModelKind {
    let candidates: &[WhisperModelKind] = match detect_track_script(track) {
        ScriptHint::EastAsian => &[
            WhisperModelKind::SenseVoiceInt8,
            WhisperModelKind::Qwen3AsrInt8,
        ],
        ScriptHint::Cyrillic => &[
            WhisperModelKind::GigaAmV4,
            WhisperModelKind::ParakeetTdtV3,
        ],
        ScriptHint::Other => return requested,
    };
    for &cand in candidates {
        if is_model_installed(models_dir, cand).0 {
            return cand;
        }
    }
    requested
}

pub async fn transcribe_track_to_lyrics(
    innertube: &InnerTubeClient,
    db: &FlopyDatabase,
    track: &Track,
    models_dir: &Path,
    kind: WhisperModelKind,
    language: &str,
    save_to_cache: bool,
) -> FlopyResult<LyricsData> {
    transcribe_track_to_lyrics_with_options(
        innertube,
        db,
        track,
        models_dir,
        kind,
        language,
        TranscribeOptions::default(),
        save_to_cache,
    )
    .await
}

pub async fn transcribe_track_to_lyrics_with_options(
    innertube: &InnerTubeClient,
    db: &FlopyDatabase,
    track: &Track,
    models_dir: &Path,
    kind: WhisperModelKind,
    language: &str,
    opts: TranscribeOptions,
    save_to_cache: bool,
) -> FlopyResult<LyricsData> {
    let effective_kind = if opts.smart_model {
        pick_smart_model_for_track(track, kind, models_dir)
    } else {
        kind
    };

    let (lines, used_kind) = run_asr_pipeline(
        innertube,
        db,
        track,
        models_dir,
        effective_kind,
        language,
        opts,
    )
    .await?;

    let plain_text = if lines.is_empty() {
        None
    } else {
        Some(
            lines
                .iter()
                .map(|l| l.text.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    };

    let data = LyricsData {
        track_id: track.id.clone(),
        is_instrumental: lines.is_empty(),
        lines,
        plain_text,
        source: LyricsSource::WhisperAi,
        attribution: Some(format!("AI · {}", used_kind.display_name())),
        provider: Some(LyricsProvider::WhisperAi),
    };

    if save_to_cache && !data.lines.is_empty() {
        let _ = db.cache_lyrics_for_provider(LyricsProvider::WhisperAi, &data);
    }

    Ok(data)
}

#[allow(clippy::too_many_arguments)]
pub async fn align_plain_lyrics_for_track(
    innertube: &InnerTubeClient,
    db: &FlopyDatabase,
    track: &Track,
    plain_text: &str,
    source_label: Option<&str>,
    models_dir: &Path,
    kind: WhisperModelKind,
    language: &str,
    opts: TranscribeOptions,
    save_to_cache: bool,
) -> FlopyResult<LyricsData> {
    if plain_text.trim().is_empty() {
        return Err(FlopyError::Internal(
            "No plain lyrics text provided to synchronize".to_string(),
        ));
    }

    let effective_kind = if opts.smart_model {
        pick_smart_model_for_track(track, kind, models_dir)
    } else {
        kind
    };

    let (asr_lines, used_kind) = run_asr_pipeline(
        innertube,
        db,
        track,
        models_dir,
        effective_kind,
        language,
        opts,
    )
    .await?;

    let dur_ms = track
        .duration_seconds
        .map(|s| (s as i64) * 1000)
        .unwrap_or(0);
    let aligned_lines = align::align_plain_lyrics_to_asr_segments(plain_text, &asr_lines, dur_ms);
    if aligned_lines.is_empty() {
        return Err(FlopyError::Internal(
            "Failed to align lyrics lines".to_string(),
        ));
    }

    let clean_plain = aligned_lines
        .iter()
        .map(|l| l.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let label = source_label
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(used_kind.display_name());

    let data = LyricsData {
        track_id: track.id.clone(),
        is_instrumental: false,
        lines: aligned_lines,
        plain_text: Some(clean_plain),
        source: LyricsSource::WhisperAi,
        attribution: Some(format!("AI Sync · {label}")),
        provider: Some(LyricsProvider::WhisperAi),
    };

    if save_to_cache {
        let _ = db.cache_lyrics_for_provider(LyricsProvider::WhisperAi, &data);
    }

    Ok(data)
}

async fn run_asr_pipeline(
    innertube: &InnerTubeClient,
    db: &FlopyDatabase,
    track: &Track,
    models_dir: &Path,
    kind: WhisperModelKind,
    language: &str,
    opts: TranscribeOptions,
) -> FlopyResult<(Vec<LyricsLine>, WhisperModelKind)> {
    if !is_model_installed(models_dir, kind).0 {
        return Err(FlopyError::Internal(format!(
            "Model '{}' is not downloaded yet",
            kind.display_name()
        )));
    }

    let http = innertube.http_client().await;
    let needs_sherpa = kind.is_sherpa() || opts.use_vad || opts.vocal_separation;
    let sherpa_ready = if needs_sherpa {
        match sherpa::ensure_runtime(&http, models_dir).await {
            Ok(()) => true,
            Err(e) if kind.is_sherpa() => return Err(e),
            Err(_) => false,
        }
    } else {
        false
    };

    let vad_path = if sherpa_ready && opts.use_vad {
        sherpa::ensure_addon(&http, models_dir, AddonKind::SileroVad)
            .await
            .ok()
    } else {
        None
    };

    let uvr_path = if sherpa_ready && opts.vocal_separation {
        Some(sherpa::ensure_addon(&http, models_dir, AddonKind::UvrVocals).await?)
    } else {
        None
    };

    let (source_bytes_or_path, mime_hint) = if let Ok(Some(local)) = db.get_downloaded_track_path(&track.id)
    {
        let p = PathBuf::from(&local);
        if p.is_file() {
            (AudioInput::File(p), Some(local))
        } else {
            fetch_audio_bytes_for_whisper(innertube, &track.id).await?
        }
    } else {
        fetch_audio_bytes_for_whisper(innertube, &track.id).await?
    };

    let models_dir_buf = models_dir.to_path_buf();
    let threads = optimal_threads();

    let pcm_16k = tokio::task::spawn_blocking(move || -> Result<Vec<f32>, String> {
        let make_source = |input: AudioInput| -> Result<Box<dyn MediaSource>, String> {
            match input {
                AudioInput::File(path) => {
                    let f = std::fs::File::open(&path)
                        .map_err(|e| format!("Failed to open audio file: {e}"))?;
                    Ok(Box::new(f))
                }
                AudioInput::Bytes(bytes) => Ok(Box::new(Cursor::new(bytes))),
            }
        };

        if let Some(ref uvr) = uvr_path {
            let (left, right, src_rate) =
                decode_to_stereo_pcm(make_source(source_bytes_or_path)?, mime_hint.as_deref())?;
            let (vocals_mono, out_rate) =
                sherpa::separate_vocals_uvr(&models_dir_buf, uvr, &left, &right, src_rate, threads)?;
            Ok(resample_to_16k(&vocals_mono, out_rate))
        } else {
            decode_to_16k_mono(make_source(source_bytes_or_path)?, mime_hint.as_deref())
        }
    })
    .await
    .map_err(|e| FlopyError::Internal(format!("Audio decode join error: {e}")))?
    .map_err(FlopyError::Internal)?;

    if pcm_16k.len() < TARGET_SAMPLE_RATE / 2 {
        return Err(FlopyError::Internal(
            "Audio stream is too short to transcribe".to_string(),
        ));
    }

    let m_path = model_path(models_dir, kind);
    let m_dir = models_dir.to_path_buf();
    let lang = language.trim().to_string();

    let lines = tokio::task::spawn_blocking(move || -> Result<Vec<LyricsLine>, String> {
        let vad_segs = match vad_path {
            Some(ref vp) => sherpa::vad_split(&m_dir, vp, &pcm_16k, threads).unwrap_or_default(),
            None => Vec::new(),
        };

        if let Some(family) = kind.sherpa_family() {
            transcribe_sherpa_with_segments(&m_dir, family, &m_path, &lang, &pcm_16k, &vad_segs, threads)
        } else if !vad_segs.is_empty() {
            transcribe_whisper_with_vad(&m_path, &lang, &pcm_16k, &vad_segs)
        } else {
            transcribe_pcm_16k(&m_path, &pcm_16k, &lang)
        }
    })
    .await
    .map_err(|e| FlopyError::Internal(format!("ASR worker join error: {e}")))?
    .map_err(FlopyError::Internal)?;

    Ok((lines, kind))
}

fn merge_vad_windows(segments: &[(usize, usize)], max_gap_samples: usize, max_win_samples: usize) -> Vec<(usize, usize)> {
    if segments.is_empty() {
        return Vec::new();
    }
    let mut merged: Vec<(usize, usize)> = Vec::new();
    let (mut cur_s, mut cur_len) = segments[0];
    for &(s, len) in &segments[1..] {
        let cur_e = cur_s + cur_len;
        let cand_end = s + len;
        if s <= cur_e + max_gap_samples && (cand_end - cur_s) <= max_win_samples {
            cur_len = cand_end - cur_s;
        } else {
            merged.push((cur_s, cur_len));
            cur_s = s;
            cur_len = len;
        }
    }
    merged.push((cur_s, cur_len));
    merged
}

fn transcribe_whisper_with_vad(
    model_file: &Path,
    language: &str,
    pcm_16k: &[f32],
    vad_segs: &[(usize, usize)],
) -> Result<Vec<LyricsLine>, String> {
    let windows = merge_vad_windows(vad_segs, TARGET_SAMPLE_RATE * 2, TARGET_SAMPLE_RATE * 25);
    let mut all_lines = Vec::new();
    for (start_sample, len) in windows {
        let end_sample = (start_sample + len).min(pcm_16k.len());
        if end_sample.saturating_sub(start_sample) < TARGET_SAMPLE_RATE / 3 {
            continue;
        }
        let base_ms = ((start_sample as f64) * 1000.0 / (TARGET_SAMPLE_RATE as f64)).round() as i64;
        let seg_lines = transcribe_pcm_16k(model_file, &pcm_16k[start_sample..end_sample], language)?;
        for mut l in seg_lines {
            l.start_time_ms += base_ms;
            l.end_time_ms = l.end_time_ms.map(|e| e + base_ms);
            all_lines.push(l);
        }
    }
    Ok(clean_and_dedupe_segments(all_lines))
}

fn transcribe_sherpa_with_segments(
    models_dir: &Path,
    family: SherpaModelFamily,
    model_dir: &Path,
    language: &str,
    pcm_16k: &[f32],
    vad_segs: &[(usize, usize)],
    threads: c_int,
) -> Result<Vec<LyricsLine>, String> {
    let raw_windows: Vec<(usize, usize)> = if vad_segs.is_empty() {
        // Chunk whole track into 12-second windows when VAD is disabled or returned nothing.
        let chunk_len = TARGET_SAMPLE_RATE * 12;
        (0..pcm_16k.len())
            .step_by(chunk_len)
            .map(|s| (s, (pcm_16k.len() - s).min(chunk_len)))
            .collect()
    } else {
        // Keep VAD windows compact (max 14s) and merge tiny fragments < 0.7s with close neighbors.
        merge_vad_windows(vad_segs, TARGET_SAMPLE_RATE / 2, TARGET_SAMPLE_RATE * 12)
    };

    let mut all_lines = Vec::new();
    for (win_start, win_len) in raw_windows {
        let sub_max = TARGET_SAMPLE_RATE * 14;
        let mut cursor = win_start;
        let win_end = (win_start + win_len).min(pcm_16k.len());
        while cursor < win_end {
            let sub_start = cursor;
            let sub_end = (sub_start + sub_max).min(win_end);
            let slice = &pcm_16k[sub_start..sub_end];
            cursor = sub_end;
            if slice.len() < TARGET_SAMPLE_RATE / 3 {
                continue;
            }
            let (norm_slice, trim_offset_ms) = preprocess_audio_for_asr(slice);
            if norm_slice.len() < TARGET_SAMPLE_RATE / 3 {
                continue;
            }
            let base_ms = ((sub_start as f64) * 1000.0 / (TARGET_SAMPLE_RATE as f64)).round() as i64
                + trim_offset_ms;
            let seg_dur_ms =
                ((norm_slice.len() as f64) * 1000.0 / TARGET_SAMPLE_RATE as f64).round() as i64;
            let res = sherpa::transcribe_segment(
                models_dir,
                family,
                model_dir,
                language,
                &norm_slice,
                threads,
            )?;
            let lines = split_sherpa_output_to_lines(res, base_ms.max(0), seg_dur_ms.max(400));
            all_lines.extend(lines);
        }
    }

    Ok(clean_and_dedupe_segments(all_lines))
}

fn split_sherpa_output_to_lines(
    output: sherpa::SherpaSegmentOutput,
    base_ms: i64,
    seg_dur_ms: i64,
) -> Vec<LyricsLine> {
    let cleaned_full = strip_inline_noise(&output.text);
    if cleaned_full.is_empty() || is_whisper_noise_segment(&cleaned_full) {
        return Vec::new();
    }

    // If token timestamps exist (GigaAM / Parakeet), split on pauses >= 450 ms or punctuation.
    if output.tokens.len() >= 4 {
        let mut lines = Vec::new();
        let mut buf = String::new();
        let mut line_start_ms: Option<i64> = None;
        let mut prev_tok_ms = 0i64;

        for (tok_ms, tok_raw) in &output.tokens {
            let tok = tok_raw.replace('\u{2581}', " ");
            let is_pause = line_start_ms.is_some()
                && (*tok_ms - prev_tok_ms >= 500 || buf.chars().count() >= 54)
                && tok.starts_with(' ');
            if is_pause {
                let text = strip_inline_noise(&buf);
                if !text.is_empty() && !is_whisper_noise_segment(&text) {
                    let s = base_ms + line_start_ms.unwrap_or(0);
                    let e = (base_ms + *tok_ms).max(s + 400);
                    lines.push(LyricsLine {
                        start_time_ms: s,
                        end_time_ms: Some(e),
                        text,
                    });
                }
                buf.clear();
                line_start_ms = None;
            }
            if line_start_ms.is_none() {
                line_start_ms = Some(*tok_ms);
            }
            buf.push_str(&tok);
            prev_tok_ms = *tok_ms;

            let trimmed = tok.trim_end();
            if (trimmed.ends_with('.') || trimmed.ends_with('!') || trimmed.ends_with('?'))
                && buf.chars().count() >= 14
            {
                let text = strip_inline_noise(&buf);
                if !text.is_empty() && !is_whisper_noise_segment(&text) {
                    let s = base_ms + line_start_ms.unwrap_or(0);
                    let e = (base_ms + prev_tok_ms + 350).max(s + 400);
                    lines.push(LyricsLine {
                        start_time_ms: s,
                        end_time_ms: Some(e),
                        text,
                    });
                }
                buf.clear();
                line_start_ms = None;
            }
        }

        let rem = strip_inline_noise(&buf);
        if !rem.is_empty() && !is_whisper_noise_segment(&rem) {
            let s = base_ms + line_start_ms.unwrap_or(0);
            let e = (base_ms + seg_dur_ms).max(s + 400);
            lines.push(LyricsLine {
                start_time_ms: s,
                end_time_ms: Some(e),
                text: rem,
            });
        }
        if !lines.is_empty() {
            return lines;
        }
    }

    vec![LyricsLine {
        start_time_ms: base_ms,
        end_time_ms: Some(base_ms + seg_dur_ms),
        text: cleaned_full,
    }]
}

enum AudioInput {
    File(PathBuf),
    Bytes(Vec<u8>),
}

async fn fetch_audio_bytes_for_whisper(
    innertube: &InnerTubeClient,
    video_id: &str,
) -> FlopyResult<(AudioInput, Option<String>)> {
    let resolved = innertube
        .resolve_audio_stream(video_id, AudioQuality::Medium, false)
        .await?;

    if let Some(cached) = try_read_desktop_cached_chunks(&resolved.video_id, resolved.itag).await {
        return Ok((AudioInput::Bytes(cached), Some(resolved.mime_type)));
    }

    let http = innertube.http_client().await;
    let mut req = http
        .get(&resolved.url)
        .header("User-Agent", &resolved.user_agent);
    if let Some(ref origin) = resolved.origin {
        req = req.header("Origin", origin);
    }
    if let Some(ref referer) = resolved.referer {
        req = req.header("Referer", referer);
    }

    let mut resp = req
        .send()
        .await
        .map_err(|e| FlopyError::Internal(format!("Audio fetch error: {e}")))?;
    if !resp.status().is_success() {
        return Err(FlopyError::Internal(format!(
            "Audio fetch returned HTTP {}",
            resp.status()
        )));
    }

    let mut buf = Vec::with_capacity(4 * 1024 * 1024);
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| FlopyError::Internal(format!("Audio stream read failed: {e}")))?
    {
        if buf.len() + chunk.len() > MAX_AUDIO_DOWNLOAD_BYTES {
            let take = MAX_AUDIO_DOWNLOAD_BYTES - buf.len();
            buf.extend_from_slice(&chunk[..take]);
            break;
        }
        buf.extend_from_slice(&chunk);
    }

    Ok((AudioInput::Bytes(buf), Some(resolved.mime_type)))
}

async fn try_read_desktop_cached_chunks(video_id: &str, itag: i32) -> Option<Vec<u8>> {
    let dir = dirs::cache_dir()
        .or_else(dirs::data_local_dir)?
        .join("FlopyTubeM")
        .join("audio_cache")
        .join(format!("{video_id}_{itag}"));
    let meta = tokio::fs::read_to_string(dir.join("meta.txt")).await.ok()?;
    let total_len = meta.trim().parse::<usize>().ok().filter(|&n| n > 0)?;
    let chunk_size = 256 * 1024;
    let num_chunks = total_len.div_ceil(chunk_size);
    let mut out = Vec::with_capacity(total_len.min(MAX_AUDIO_DOWNLOAD_BYTES));
    for idx in 0..num_chunks {
        let p = dir.join(format!("{idx:06}.chk"));
        let bytes = tokio::fs::read(&p).await.ok()?;
        out.extend_from_slice(&bytes);
        if out.len() >= MAX_AUDIO_DOWNLOAD_BYTES {
            out.truncate(MAX_AUDIO_DOWNLOAD_BYTES);
            return Some(out);
        }
    }
    (out.len() >= total_len).then_some(out)
}

fn decode_pcm_channels(
    source: Box<dyn MediaSource>,
    mime_or_path_hint: Option<&str>,
    stereo: bool,
) -> Result<(Vec<f32>, Vec<f32>, usize), String> {
    let mss = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(h) = mime_or_path_hint {
        let low = h.to_ascii_lowercase();
        if low.contains("webm") {
            hint.with_extension("webm");
        } else if low.contains("mp4") || low.contains("m4a") {
            hint.with_extension("m4a");
        } else if low.contains("ogg") || low.contains("opus") {
            hint.with_extension("ogg");
        } else if low.contains("mp3") {
            hint.with_extension("mp3");
        } else if low.contains("flac") {
            hint.with_extension("flac");
        } else if low.contains("wav") {
            hint.with_extension("wav");
        }
    }

    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| format!("Audio probe failed: {e}"))?;

    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "No audio track found".to_string())?;
    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(|| "Missing audio codec parameters".to_string())?
        .clone();

    let mut registry = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut registry);
    registry.register_audio_decoder_at_tier::<OpusDecoder>(Tier::Fallback);

    let mut decoder = registry
        .make_audio_decoder(&codec_params, &AudioDecoderOptions::default())
        .map_err(|e| format!("Audio decoder init failed: {e}"))?;

    let mut src_rate = codec_params.sample_rate.unwrap_or(48_000) as usize;
    let mut scratch = Vec::<f32>::with_capacity(8192);
    let mut ch0 = Vec::<f32>::with_capacity(src_rate * 180);
    let mut ch1 = if stereo {
        Vec::<f32>::with_capacity(src_rate * 180)
    } else {
        Vec::new()
    };
    let max_src_samples = src_rate.max(16_000) * 12 * 60;

    while let Ok(Some(packet)) = format.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(decoded) => {
                let spec = decoded.spec();
                if spec.rate() > 0 {
                    src_rate = spec.rate() as usize;
                }
                let src_channels = spec.channels().count().max(1);
                scratch.clear();
                decoded.copy_to_vec_interleaved(&mut scratch);
                if stereo {
                    for frame in scratch.chunks_exact(src_channels) {
                        let l = frame[0];
                        let r = if src_channels >= 2 { frame[1] } else { l };
                        ch0.push(l);
                        ch1.push(r);
                    }
                } else {
                    for frame in scratch.chunks_exact(src_channels) {
                        let sum: f32 = frame.iter().copied().sum();
                        ch0.push(sum / (src_channels as f32));
                    }
                }
                if ch0.len() >= max_src_samples {
                    break;
                }
            }
            Err(SymphoniaError::DecodeError(_)) => continue,
            Err(_) => break,
        }
    }

    Ok((ch0, ch1, src_rate))
}

pub fn decode_to_16k_mono(
    source: Box<dyn MediaSource>,
    mime_or_path_hint: Option<&str>,
) -> Result<Vec<f32>, String> {
    let (mono, _, src_rate) = decode_pcm_channels(source, mime_or_path_hint, false)?;
    Ok(resample_to_16k(&mono, src_rate))
}

pub fn decode_to_stereo_pcm(
    source: Box<dyn MediaSource>,
    mime_or_path_hint: Option<&str>,
) -> Result<(Vec<f32>, Vec<f32>, usize), String> {
    decode_pcm_channels(source, mime_or_path_hint, true)
}

pub fn resample_to_16k(mono: &[f32], src_rate: usize) -> Vec<f32> {
    if mono.is_empty() || src_rate == 0 {
        return Vec::new();
    }
    if src_rate == TARGET_SAMPLE_RATE {
        let len = mono.len().min(MAX_16K_SAMPLES);
        return mono[..len].to_vec();
    }

    // Simple 1-pole low-pass prefilter before downsampling to suppress aliasing above 7.2 kHz.
    let filtered: Vec<f32> = if src_rate > TARGET_SAMPLE_RATE {
        let rc = 1.0 / (2.0 * std::f32::consts::PI * 7_200.0);
        let dt = 1.0 / (src_rate as f32);
        let alpha = dt / (rc + dt);
        let mut y = 0.0_f32;
        let mut out = Vec::with_capacity(mono.len());
        for &x in mono {
            y += alpha * (x - y);
            out.push(y);
        }
        out
    } else {
        mono.to_vec()
    };

    let ratio = src_rate as f64 / TARGET_SAMPLE_RATE as f64;
    let out_len = (((filtered.len() as f64) / ratio).floor() as usize).min(MAX_16K_SAMPLES);
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx = pos.floor() as usize;
        let frac = (pos - idx as f64) as f32;
        let a = filtered[idx];
        let b = filtered.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

pub fn preprocess_audio_for_asr(samples: &[f32]) -> (Vec<f32>, i64) {
    if samples.is_empty() {
        return (Vec::new(), 0);
    }

    // 50 ms windows at 16 kHz.
    const WIN: usize = 800;
    const SILENCE_RMS: f32 = 0.004;
    const PAD_SAMPLES: usize = TARGET_SAMPLE_RATE / 4; // 250 ms

    let total_wins = samples.len().div_ceil(WIN);
    let mut first_active = None;
    let mut last_active = 0usize;

    for w in 0..total_wins {
        let start = w * WIN;
        let end = (start + WIN).min(samples.len());
        let slice = &samples[start..end];
        let sum_sq: f32 = slice.iter().map(|&s| s * s).sum();
        let rms = (sum_sq / (slice.len().max(1) as f32)).sqrt();
        if rms >= SILENCE_RMS {
            if first_active.is_none() {
                first_active = Some(w);
            }
            last_active = w;
        }
    }

    let (trim_start, trim_end) = match first_active {
        Some(first_w) => {
            let s = (first_w * WIN).saturating_sub(PAD_SAMPLES);
            let e = ((last_active + 1) * WIN + PAD_SAMPLES).min(samples.len());
            (s, e)
        }
        None => return (Vec::new(), 0),
    };

    let sliced = &samples[trim_start..trim_end];
    if sliced.is_empty() {
        return (Vec::new(), 0);
    }

    let offset_ms = ((trim_start as f64) * 1000.0 / (TARGET_SAMPLE_RATE as f64)).round() as i64;

    let mut peak = 0.0_f32;
    let mut sum_sq = 0.0_f64;
    for &s in sliced {
        let a = s.abs();
        if a > peak {
            peak = a;
        }
        sum_sq += (s as f64) * (s as f64);
    }
    let rms = ((sum_sq / (sliced.len() as f64)).sqrt()) as f32;
    let gain = if rms > 1e-5 {
        let target_gain = 0.12 / rms;
        let peak_cap = if peak > 1e-5 { 0.95 / peak } else { 1.0 };
        target_gain.min(peak_cap).clamp(0.5, 8.0)
    } else {
        1.0
    };

    let normalized: Vec<f32> = sliced
        .iter()
        .map(|&s| (s * gain).clamp(-0.98, 0.98))
        .collect();
    (normalized, offset_ms)
}

fn optimal_threads() -> c_int {
    let avail = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    if cfg!(target_os = "android") {
        // Keep GGML/ONNX inside the 4 big/medium performance cores on big.LITTLE SoCs.
        avail.clamp(2, 4) as c_int
    } else {
        avail.clamp(4, 8) as c_int
    }
}

pub fn transcribe_pcm_16k(
    model_file: &Path,
    samples_16k: &[f32],
    language: &str,
) -> Result<Vec<LyricsLine>, String> {
    let (prepared, offset_ms) = preprocess_audio_for_asr(samples_16k);
    if prepared.len() < TARGET_SAMPLE_RATE / 3 {
        return Ok(Vec::new());
    }

    let model_cstr = CString::new(model_file.to_string_lossy().as_ref())
        .map_err(|_| "Invalid model file path".to_string())?;
    let lang_norm = if language.trim().is_empty() {
        "auto"
    } else {
        language.trim()
    };
    let lang_cstr =
        CString::new(lang_norm).map_err(|_| "Invalid language code".to_string())?;
    let threads = optimal_threads();

    // SAFETY: model_cstr and lang_cstr are valid NUL-terminated C strings and prepared outlives the call.
    let res_ptr = unsafe {
        flopy_whisper_transcribe(
            model_cstr.as_ptr(),
            prepared.as_ptr(),
            prepared.len(),
            lang_cstr.as_ptr(),
            std::ptr::null(),
            threads,
        )
    };
    if res_ptr.is_null() {
        return Err("Whisper returned null result".to_string());
    }

    let outcome = unsafe {
        let res = &*res_ptr;
        if !res.error.is_null() {
            let msg = CStr::from_ptr(res.error).to_string_lossy().into_owned();
            Err(msg)
        } else if res.segments.is_null() || res.count == 0 {
            Ok(Vec::new())
        } else {
            let slice = std::slice::from_raw_parts(res.segments, res.count);
            let mut lines = Vec::with_capacity(slice.len());
            for seg in slice {
                if seg.text.is_null() || seg.no_speech_prob > NO_SPEECH_FILTER_THRESHOLD {
                    continue;
                }
                let raw = CStr::from_ptr(seg.text).to_string_lossy().trim().to_string();
                let cleaned = strip_inline_noise(&raw);
                if cleaned.is_empty() || is_whisper_noise_segment(&cleaned) {
                    continue;
                }
                let t0 = (seg.t0_ms + offset_ms).max(0);
                let t1 = (seg.t1_ms + offset_ms).max(t0 + 400);
                lines.push(LyricsLine {
                    start_time_ms: t0,
                    end_time_ms: Some(t1),
                    text: cleaned,
                });
            }
            Ok(clean_and_dedupe_segments(lines))
        }
    };

    // SAFETY: res_ptr was allocated by flopy_whisper_transcribe and is freed exactly once here.
    unsafe { flopy_whisper_free_result(res_ptr) };
    outcome
}

fn strip_inline_noise(text: &str) -> String {
    let mut s = text
        .trim()
        .trim_matches(|c| c == '♪' || c == '♫')
        .trim()
        .to_string();
    for (open, close) in [
        ("【", "】"),
        ("（", "）"),
        ("[", "]"),
        ("(", ")"),
    ] {
        while let Some(start) = s.find(open) {
            if let Some(rel_end) = s[start + open.len()..].find(close) {
                let end = start + open.len() + rel_end + close.len();
                let inner = s[start + open.len()..start + open.len() + rel_end].trim();
                let low = inner.to_lowercase();
                let is_tag = matches!(
                    low.as_str(),
                    "音楽" | "拍手" | "笑い" | "music" | "applause" | "laughter" | "музыка" | "аплодисменты"
                );
                if is_tag {
                    s.replace_range(start..end, " ");
                    continue;
                }
            }
            break;
        }
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_wrapped_tag(trimmed: &str) -> bool {
    const PAIRS: [(char, char); 9] = [
        ('[', ']'),
        ('(', ')'),
        ('*', '*'),
        ('【', '】'),
        ('（', '）'),
        ('「', '」'),
        ('『', '』'),
        ('《', '》'),
        ('〈', '〉'),
    ];
    let mut chars = trimmed.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let Some(last) = trimmed.chars().next_back() else {
        return false;
    };
    if trimmed.chars().count() < 2 {
        return false;
    }
    PAIRS.iter().any(|&(o, c)| first == o && last == c)
}

fn is_whisper_noise_segment(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    if is_wrapped_tag(trimmed) {
        return true;
    }
    if trimmed.chars().all(|c| !c.is_alphanumeric()) {
        return true;
    }
    let low = trimmed
        .to_lowercase()
        .trim_end_matches(|c: char| matches!(c, '.' | '!' | '?' | '。' | '！' | '？' | ','))
        .trim()
        .to_string();

    const BOILERPLATE: &[&str] = &[
        "субтитры сделал",
        "субтитры создавал",
        "субтитры подогнал",
        "редактор субтитров",
        "продолжение следует",
        "подписывайтесь на канал",
        "спасибо за просмотр",
        "thank you for watching",
        "thanks for watching",
        "please subscribe",
        "ご視聴ありがとうございました",
        "チャンネル登録お願いします",
        "チャンネル登録",
    ];
    BOILERPLATE.iter().any(|b| low == *b || low.starts_with(b))
}

fn normalize_for_dedupe(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn has_excessive_word_repetition(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() < 5 {
        return false;
    }
    let mut run = 1usize;
    for pair in words.windows(2) {
        if pair[0].eq_ignore_ascii_case(pair[1]) {
            run += 1;
            if run >= 4 {
                return true;
            }
        } else {
            run = 1;
        }
    }
    false
}

pub fn clean_and_dedupe_segments(lines: Vec<LyricsLine>) -> Vec<LyricsLine> {
    let mut out: Vec<LyricsLine> = Vec::with_capacity(lines.len());
    let mut prev_norm = String::new();
    let mut repeat_run = 0usize;

    for line in lines {
        if has_excessive_word_repetition(&line.text) {
            continue;
        }
        let norm = normalize_for_dedupe(&line.text);
        if norm.is_empty() {
            continue;
        }
        if norm == prev_norm {
            repeat_run += 1;
            // Allow at most 2 consecutive identical chorus lines; suppress 3+ hallucination loops.
            if repeat_run >= 3 {
                continue;
            }
        } else {
            prev_norm = norm;
            repeat_run = 1;
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k_accurately() {
        let mono = vec![0.5_f32; 48_000];
        let out = resample_to_16k(&mono, 48_000);
        assert_eq!(out.len(), 16_000);
        assert!((out[1000] - 0.5).abs() < 0.01);
    }

    #[test]
    fn filters_whisper_non_speech_and_cjk_markers() {
        assert!(is_whisper_noise_segment("[MUSIC]"));
        assert!(is_whisper_noise_segment("(Applause)"));
        assert!(is_whisper_noise_segment("【音楽】"));
        assert!(is_whisper_noise_segment("（拍手）"));
        assert!(is_whisper_noise_segment("♪ ♪"));
        assert!(is_whisper_noise_segment("Субтитры сделал DimaTorzok"));
        assert!(is_whisper_noise_segment("Thank you for watching."));
        assert!(!is_whisper_noise_segment("あなたの心だけで"));
        assert!(!is_whisper_noise_segment("Hello world"));

        assert_eq!(strip_inline_noise("【音楽】 あなたの心だけで ♪"), "あなたの心だけで");
    }

    #[test]
    fn dedupes_hallucination_loops_preserving_valid_repeats() {
        let input = vec![
            LyricsLine { start_time_ms: 1000, end_time_ms: Some(2000), text: "La la".to_string() },
            LyricsLine { start_time_ms: 2100, end_time_ms: Some(3000), text: "La la".to_string() },
            LyricsLine { start_time_ms: 3100, end_time_ms: Some(4000), text: "La la".to_string() },
            LyricsLine { start_time_ms: 4100, end_time_ms: Some(5000), text: "La la".to_string() },
            LyricsLine { start_time_ms: 5100, end_time_ms: Some(6000), text: "Next line".to_string() },
            LyricsLine { start_time_ms: 6100, end_time_ms: Some(7000), text: "я я я я я".to_string() },
        ];
        let cleaned = clean_and_dedupe_segments(input);
        assert_eq!(cleaned.len(), 3);
        assert_eq!(cleaned[0].text, "La la");
        assert_eq!(cleaned[1].text, "La la");
        assert_eq!(cleaned[2].text, "Next line");
    }

    #[test]
    fn preprocess_trims_leading_silence_with_offset_and_normalizes() {
        let mut samples = vec![0.0_f32; TARGET_SAMPLE_RATE * 2];
        samples.extend(vec![0.02_f32; TARGET_SAMPLE_RATE]);
        samples.extend(vec![0.0_f32; TARGET_SAMPLE_RATE]);

        let (out, offset_ms) = preprocess_audio_for_asr(&samples);
        assert!(!out.is_empty());
        assert!((1650..=1850).contains(&offset_ms), "unexpected offset_ms: {offset_ms}");
        let peak = out.iter().map(|s| s.abs()).fold(0.0_f32, f32::max);
        assert!(peak > 0.08, "expected normalized signal, got peak {peak}");
    }

    #[test]
    fn model_catalog_maps_legacy_and_new_ids() {
        assert_eq!(WhisperModelKind::from_id("tiny"), WhisperModelKind::BaseQ5);
        assert_eq!(WhisperModelKind::from_id("base"), WhisperModelKind::BaseQ5);
        assert_eq!(WhisperModelKind::from_id("small-q5_1"), WhisperModelKind::SmallQ5);
        assert_eq!(WhisperModelKind::from_id("giga-am-v4-ru-en"), WhisperModelKind::GigaAmV4);
        assert_eq!(WhisperModelKind::from_id("sense-voice-int8"), WhisperModelKind::SenseVoiceInt8);
        assert_eq!(WhisperModelKind::from_id("parakeet-tdt-v3-int8"), WhisperModelKind::ParakeetTdtV3);
        assert_eq!(WhisperModelKind::from_id("qwen3-asr-0.6b-int8"), WhisperModelKind::Qwen3AsrInt8);
        assert_eq!(
            WhisperModelKind::from_id("large-v3-turbo"),
            WhisperModelKind::LargeV3TurboQ5
        );
    }

    #[test]
    fn script_detection_routes_russian_and_japanese() {
        let ja_track = Track {
            id: "1".into(),
            title: "夜に駆ける".into(),
            artists: vec![],
            album: None,
            duration_seconds: None,
            thumbnail_url: None,
            is_explicit: false,
            like_status: flopy_core::models::LikeStatus::None,
            playlist_id: None,
            set_video_id: None,
        };
        let ru_track = Track {
            title: "Привет мир".into(),
            ..ja_track.clone()
        };
        assert_eq!(detect_track_script(&ja_track), ScriptHint::EastAsian);
        assert_eq!(detect_track_script(&ru_track), ScriptHint::Cyrillic);
    }
}
