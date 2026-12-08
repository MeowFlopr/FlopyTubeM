use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::BufReader;
use std::os::raw::{c_char, c_int};
use std::path::{Component, Path, PathBuf};

use flopy_core::error::{FlopyError, FlopyResult};
use reqwest::Client;
use tokio::io::AsyncWriteExt;

const SILERO_VAD_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/silero_vad.onnx";
const UVR_VOCALS_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/source-separation-models/UVR-MDX-NET-Voc_FT.onnx";
const WIN_X64_RUNTIME_URL: &str =
    "https://github.com/k2-fsa/sherpa-onnx/releases/download/v2.0.3/sherpa-onnx-v2.0.3-win-x64-shared-MD-Release-no-tts-lib.tar.bz2";

#[repr(C)]
struct FlopySherpaVadSegment {
    start_sample: i64,
    n_samples: i32,
}

#[repr(C)]
struct FlopySherpaVadResult {
    segments: *mut FlopySherpaVadSegment,
    count: usize,
    error: *mut c_char,
}

#[repr(C)]
struct FlopySherpaUvrResult {
    mono_samples: *mut f32,
    count: usize,
    sample_rate: i32,
    error: *mut c_char,
}

#[repr(C)]
struct FlopySherpaAsrResult {
    text: *mut c_char,
    token_ms: *mut i64,
    tokens: *mut *mut c_char,
    token_count: usize,
    error: *mut c_char,
}

unsafe extern "C" {
    fn flopy_sherpa_is_available(runtime_dir: *const c_char) -> c_int;
    fn flopy_sherpa_unload_all();

    fn flopy_sherpa_vad_split(
        runtime_dir: *const c_char,
        vad_model_path: *const c_char,
        samples: *const f32,
        n_samples: usize,
        n_threads: c_int,
    ) -> *mut FlopySherpaVadResult;
    fn flopy_sherpa_free_vad_result(res: *mut FlopySherpaVadResult);

    fn flopy_sherpa_separate_vocals(
        runtime_dir: *const c_char,
        uvr_model_path: *const c_char,
        left: *const f32,
        right: *const f32,
        n_samples: usize,
        sample_rate: c_int,
        n_threads: c_int,
    ) -> *mut FlopySherpaUvrResult;
    fn flopy_sherpa_free_uvr_result(res: *mut FlopySherpaUvrResult);

    fn flopy_sherpa_transcribe_segment(
        runtime_dir: *const c_char,
        model_kind: c_int,
        model_dir: *const c_char,
        language: *const c_char,
        samples: *const f32,
        n_samples: usize,
        n_threads: c_int,
    ) -> *mut FlopySherpaAsrResult;
    fn flopy_sherpa_free_asr_result(res: *mut FlopySherpaAsrResult);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SherpaModelFamily {
    SenseVoice = 1,
    GigaAmV4 = 2,
    ParakeetTdtV3 = 3,
    Qwen3Asr = 4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonKind {
    SileroVad,
    UvrVocals,
}

impl AddonKind {
    pub fn file_name(self) -> &'static str {
        match self {
            Self::SileroVad => "silero_vad.onnx",
            Self::UvrVocals => "UVR-MDX-NET-Voc_FT.onnx",
        }
    }

    pub fn download_url(self) -> &'static str {
        match self {
            Self::SileroVad => SILERO_VAD_URL,
            Self::UvrVocals => UVR_VOCALS_URL,
        }
    }

    pub fn min_valid_bytes(self) -> u64 {
        match self {
            Self::SileroVad => 200_000,
            Self::UvrVocals => 10_000_000,
        }
    }
}

pub struct SherpaSegmentOutput {
    pub text: String,
    pub tokens: Vec<(i64, String)>,
}

pub fn runtime_dir(models_dir: &Path) -> PathBuf {
    models_dir.join("runtime")
}

pub fn addon_path(models_dir: &Path, kind: AddonKind) -> PathBuf {
    models_dir.join("addons").join(kind.file_name())
}

pub fn is_runtime_available(models_dir: &Path) -> bool {
    let rdir = runtime_dir(models_dir);
    let Ok(r_cstr) = CString::new(rdir.to_string_lossy().as_ref()) else {
        return false;
    };
    // SAFETY: r_cstr is a valid NUL-terminated string.
    unsafe { flopy_sherpa_is_available(r_cstr.as_ptr()) == 1 }
}

pub fn unload_all() {
    // SAFETY: Protected by g_sherpa_mutex in the C++ shim.
    unsafe { flopy_sherpa_unload_all() };
}

pub async fn download_file_streamed<F>(
    http: &Client,
    url: &str,
    dest_path: &Path,
    mut on_progress: F,
) -> FlopyResult<u64>
where
    F: FnMut(u64, Option<u64>),
{
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| FlopyError::Internal(format!("Cannot create directory: {e}")))?;
    }
    let part_path = dest_path.with_extension("part");
    let mut resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| FlopyError::Internal(format!("Download request failed: {e}")))?;
    if !resp.status().is_success() {
        return Err(FlopyError::Internal(format!(
            "Download server returned HTTP {}",
            resp.status()
        )));
    }
    let total = resp.content_length();
    let mut file = tokio::fs::File::create(&part_path)
        .await
        .map_err(|e| FlopyError::Internal(format!("Cannot create temp file: {e}")))?;
    let mut downloaded = 0u64;
    let mut last_reported = 0u64;
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| FlopyError::Internal(format!("Download stream failed: {e}")))?
    {
        file.write_all(&chunk)
            .await
            .map_err(|e| FlopyError::Internal(format!("File write failed: {e}")))?;
        downloaded += chunk.len() as u64;
        if downloaded - last_reported >= 512 * 1024 {
            last_reported = downloaded;
            on_progress(downloaded, total);
        }
    }
    file.flush()
        .await
        .map_err(|e| FlopyError::Internal(format!("File flush failed: {e}")))?;
    drop(file);
    on_progress(downloaded, total);

    if dest_path.exists() {
        let _ = tokio::fs::remove_file(dest_path).await;
    }
    tokio::fs::rename(&part_path, dest_path)
        .await
        .map_err(|e| FlopyError::Internal(format!("Failed to finalize downloaded file: {e}")))?;
    Ok(downloaded)
}

pub async fn ensure_runtime(http: &Client, models_dir: &Path) -> FlopyResult<()> {
    if is_runtime_available(models_dir) {
        return Ok(());
    }

    if cfg!(target_os = "windows") {
        let rdir = runtime_dir(models_dir);
        let archive_path = rdir.join("win-runtime.tar.bz2");
        download_file_streamed(http, WIN_X64_RUNTIME_URL, &archive_path, |_, _| {}).await?;
        let rdir_clone = rdir.clone();
        let arch_clone = archive_path.clone();
        tokio::task::spawn_blocking(move || extract_tar_bz2_dlls(&arch_clone, &rdir_clone))
            .await
            .map_err(|e| FlopyError::Internal(format!("Runtime extract join error: {e}")))?
            .map_err(FlopyError::Internal)?;
        let _ = tokio::fs::remove_file(&archive_path).await;

        if is_runtime_available(models_dir) {
            return Ok(());
        }
        return Err(FlopyError::Internal(
            "Sherpa-ONNX Windows runtime DLLs could not be loaded".to_string(),
        ));
    }

    Err(FlopyError::Internal(
        "Sherpa-ONNX native runtime library is missing in this build".to_string(),
    ))
}

pub async fn ensure_addon(http: &Client, models_dir: &Path, kind: AddonKind) -> FlopyResult<PathBuf> {
    let dest = addon_path(models_dir, kind);
    if let Ok(meta) = tokio::fs::metadata(&dest).await
        && meta.is_file()
        && meta.len() >= kind.min_valid_bytes()
    {
        return Ok(dest);
    }
    download_file_streamed(http, kind.download_url(), &dest, |_, _| {}).await?;
    Ok(dest)
}

pub fn extract_tar_bz2_stripped(archive_path: &Path, dest_dir: &Path) -> Result<u64, String> {
    if dest_dir.exists() {
        std::fs::remove_dir_all(dest_dir)
            .map_err(|e| format!("Failed to clean model dir: {e}"))?;
    }
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Failed to create model dir: {e}"))?;

    let file = File::open(archive_path).map_err(|e| format!("Cannot open archive: {e}"))?;
    let bz = bzip2_rs::DecoderReader::new(BufReader::new(file));
    let mut tar = tar::Archive::new(bz);
    let mut total_bytes = 0u64;

    let entries = tar.entries().map_err(|e| format!("Invalid tar archive: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Archive entry error: {e}"))?;
        let rel = entry
            .path()
            .map_err(|e| format!("Invalid archive path: {e}"))?
            .into_owned();

        // Strip top-level folder so files unpack directly into dest_dir.
        let mut comps = rel.components().filter(|c| matches!(c, Component::Normal(_)));
        let _first = comps.next();
        let stripped: PathBuf = comps.collect();
        if stripped.as_os_str().is_empty() {
            continue;
        }

        let target = dest_dir.join(&stripped);
        if entry.header().entry_type().is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|e| format!("Cannot create subdir {}: {e}", target.display()))?;
            continue;
        }
        if !entry.header().entry_type().is_file() {
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Cannot create parent {}: {e}", parent.display()))?;
        }
        let mut out = File::create(&target)
            .map_err(|e| format!("Cannot write {}: {e}", target.display()))?;
        let n = std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Extract copy failed for {}: {e}", target.display()))?;
        total_bytes += n;
    }

    std::fs::write(dest_dir.join(".ready"), b"ok")
        .map_err(|e| format!("Cannot write .ready marker: {e}"))?;
    Ok(total_bytes)
}

fn extract_tar_bz2_dlls(archive_path: &Path, dest_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| format!("Cannot create runtime dir: {e}"))?;
    let file = File::open(archive_path).map_err(|e| format!("Cannot open runtime archive: {e}"))?;
    let bz = bzip2_rs::DecoderReader::new(BufReader::new(file));
    let mut tar = tar::Archive::new(bz);
    let entries = tar.entries().map_err(|e| format!("Invalid runtime archive: {e}"))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| format!("Runtime entry error: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let name = {
            let path = entry.path().map_err(|e| format!("Invalid runtime path: {e}"))?;
            let Some(n) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            if !n.to_ascii_lowercase().ends_with(".dll") {
                continue;
            }
            n.to_string()
        };
        let target = dest_dir.join(&name);
        let mut out = File::create(&target)
            .map_err(|e| format!("Cannot write runtime DLL {}: {e}", target.display()))?;
        std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("Failed extracting DLL {name}: {e}"))?;
    }
    Ok(())
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut sum = 0u64;
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            sum += dir_size_bytes(&p);
        } else if let Ok(meta) = entry.metadata() {
            sum += meta.len();
        }
    }
    sum
}

pub fn vad_split(
    models_dir: &Path,
    vad_model_path: &Path,
    samples_16k: &[f32],
    threads: c_int,
) -> Result<Vec<(usize, usize)>, String> {
    let rdir_cstr = CString::new(runtime_dir(models_dir).to_string_lossy().as_ref())
        .map_err(|_| "Invalid runtime dir".to_string())?;
    let vad_cstr = CString::new(vad_model_path.to_string_lossy().as_ref())
        .map_err(|_| "Invalid VAD model path".to_string())?;

    // SAFETY: pointers are valid NUL-terminated C strings and samples_16k outlives the call.
    let res_ptr = unsafe {
        flopy_sherpa_vad_split(
            rdir_cstr.as_ptr(),
            vad_cstr.as_ptr(),
            samples_16k.as_ptr(),
            samples_16k.len(),
            threads,
        )
    };
    if res_ptr.is_null() {
        return Err("VAD returned null result".to_string());
    }

    let outcome = unsafe {
        let res = &*res_ptr;
        if !res.error.is_null() {
            Err(CStr::from_ptr(res.error).to_string_lossy().into_owned())
        } else if res.segments.is_null() || res.count == 0 {
            Ok(Vec::new())
        } else {
            let slice = std::slice::from_raw_parts(res.segments, res.count);
            let mut out = Vec::with_capacity(slice.len());
            for seg in slice {
                if seg.start_sample >= 0 && seg.n_samples > 0 {
                    let start = (seg.start_sample as usize).min(samples_16k.len());
                    let end = (start + (seg.n_samples as usize)).min(samples_16k.len());
                    if end > start {
                        out.push((start, end - start));
                    }
                }
            }
            Ok(out)
        }
    };
    // SAFETY: Allocated by flopy_sherpa_vad_split, freed once.
    unsafe { flopy_sherpa_free_vad_result(res_ptr) };
    outcome
}

pub fn separate_vocals_uvr(
    models_dir: &Path,
    uvr_model_path: &Path,
    left: &[f32],
    right: &[f32],
    sample_rate: usize,
    threads: c_int,
) -> Result<(Vec<f32>, usize), String> {
    let n = left.len().min(right.len());
    if n == 0 || sample_rate == 0 {
        return Err("Empty stereo buffer for UVR".to_string());
    }
    let rdir_cstr = CString::new(runtime_dir(models_dir).to_string_lossy().as_ref())
        .map_err(|_| "Invalid runtime dir".to_string())?;
    let uvr_cstr = CString::new(uvr_model_path.to_string_lossy().as_ref())
        .map_err(|_| "Invalid UVR model path".to_string())?;

    // SAFETY: pointers valid for call duration.
    let res_ptr = unsafe {
        flopy_sherpa_separate_vocals(
            rdir_cstr.as_ptr(),
            uvr_cstr.as_ptr(),
            left.as_ptr(),
            right.as_ptr(),
            n,
            sample_rate as c_int,
            threads,
        )
    };
    if res_ptr.is_null() {
        return Err("UVR returned null result".to_string());
    }
    let outcome = unsafe {
        let res = &*res_ptr;
        if !res.error.is_null() {
            Err(CStr::from_ptr(res.error).to_string_lossy().into_owned())
        } else if res.mono_samples.is_null() || res.count == 0 {
            Err("UVR returned empty vocal stem".to_string())
        } else {
            let slice = std::slice::from_raw_parts(res.mono_samples, res.count);
            Ok((slice.to_vec(), res.sample_rate.max(8_000) as usize))
        }
    };
    // SAFETY: Allocated by flopy_sherpa_separate_vocals, freed once.
    unsafe { flopy_sherpa_free_uvr_result(res_ptr) };
    outcome
}

pub fn transcribe_segment(
    models_dir: &Path,
    family: SherpaModelFamily,
    model_dir: &Path,
    language: &str,
    samples_16k: &[f32],
    threads: c_int,
) -> Result<SherpaSegmentOutput, String> {
    let rdir_cstr = CString::new(runtime_dir(models_dir).to_string_lossy().as_ref())
        .map_err(|_| "Invalid runtime dir".to_string())?;
    let dir_cstr = CString::new(model_dir.to_string_lossy().as_ref())
        .map_err(|_| "Invalid model dir".to_string())?;
    let lang_cstr = CString::new(if language.trim().is_empty() { "auto" } else { language.trim() })
        .map_err(|_| "Invalid language".to_string())?;

    // SAFETY: all pointers valid for duration of FFI call.
    let res_ptr = unsafe {
        flopy_sherpa_transcribe_segment(
            rdir_cstr.as_ptr(),
            family as c_int,
            dir_cstr.as_ptr(),
            lang_cstr.as_ptr(),
            samples_16k.as_ptr(),
            samples_16k.len(),
            threads,
        )
    };
    if res_ptr.is_null() {
        return Err("Sherpa ASR returned null result".to_string());
    }

    let outcome = unsafe {
        let res = &*res_ptr;
        if !res.error.is_null() {
            Err(CStr::from_ptr(res.error).to_string_lossy().into_owned())
        } else {
            let raw_text = if res.text.is_null() {
                String::new()
            } else {
                CStr::from_ptr(res.text).to_string_lossy().into_owned()
            };
            let mut tokens = Vec::with_capacity(res.token_count);
            if res.token_count > 0 && !res.token_ms.is_null() && !res.tokens.is_null() {
                let ts_slice = std::slice::from_raw_parts(res.token_ms, res.token_count);
                let tok_slice = std::slice::from_raw_parts(res.tokens, res.token_count);
                for (&ms, &tp) in ts_slice.iter().zip(tok_slice.iter()) {
                    if !tp.is_null() {
                        tokens.push((ms, CStr::from_ptr(tp).to_string_lossy().into_owned()));
                    }
                }
            }
            Ok(SherpaSegmentOutput {
                text: strip_sensevoice_tags(&raw_text),
                tokens,
            })
        }
    };

    // SAFETY: Allocated by flopy_sherpa_transcribe_segment, freed once.
    unsafe { flopy_sherpa_free_asr_result(res_ptr) };
    outcome
}

pub fn strip_sensevoice_tags(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find("<|") {
        out.push_str(&rest[..start]);
        if let Some(end) = rest[start + 2..].find("|>") {
            rest = &rest[start + 2 + end + 2..];
        } else {
            out.push_str(&rest[start..]);
            rest = "";
            break;
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_sensevoice_metadata_tags() {
        assert_eq!(
            strip_sensevoice_tags("<|ja|><|NEUTRAL|><|Speech|><|withitn|>あなたの心だけで"),
            "あなたの心だけで"
        );
        assert_eq!(strip_sensevoice_tags("<|nospeech|><|BGM|>"), "");
    }

    #[test]
    fn loads_sherpa_windows_runtime_if_present() {
        if cfg!(target_os = "windows")
            && let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent().and_then(|p| p.parent())
            && dir.join("sherpa-onnx-c-api.dll").is_file()
        {
            assert!(is_runtime_available(dir));
        }
    }
}
