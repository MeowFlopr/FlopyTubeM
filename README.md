# <img src="desktop/src-tauri/icons/icon.png" alt="FlopyTubeM" width="36" valign="middle" /> FlopyTubeM

[English](README.md) | [Русский](README.ru.md)

A cross-platform **YouTube Music** client for **Windows Desktop** and **Android**, built around a shared Rust core (`flopy-core`) with a native Rust audio engine (`flopy-audio` + Tauri 2 + Svelte 5) on Desktop and Jetpack Compose + Media3 ExoPlayer (`flopy-android` JNI) on Android.

## Highlights

- **Shared Rust InnerTube Core (`flopy-core`)**:
  - Multi-client YouTube Music / InnerTube API (`WEB_REMIX`, `ANDROID_MUSIC`, `IOS`, `TVHTML5`) for Home, Explore, Search (Songs, Videos, Albums, Artists, Playlists + search suggestions), Playlists, Albums, Artist pages, Library, Liked Songs, and Radio.
  - Embedded `rquickjs` JavaScript deciphering (`sig` / `n`-parameter solver) and WebView-backed BotGuard PO-token generation.
  - SQLite (`rusqlite`) storage for account session, user preferences, local playlists, listening history, playback resume state, listening statistics, and offline downloads.
  - Full proxy support (`System`, `HTTP`, `SOCKS5` with optional authentication).

- **Desktop App (`desktop/` — Tauri 2 + Svelte 5 + `flopy-audio`)**:
  - Native streaming audio pipeline powered by HTTP range requests (`reqwest`), `symphonia` decoding (Opus/AAC/MP4/WebM), and `rodio` playback with selectable audio output devices.
  - Audio processing: 5-band Equalizer with built-in and custom presets, Bass Boost, Reverb, Spatial Width, Playback Speed, Loudness Normalization, Gapless playback, and Crossfade.
  - Windows System Media Transport Controls (SMTC), system tray integration with configurable close behavior, always-on-top Mini Player, Windows Mica/blur effects, and synchronized video clips via a local authenticated media proxy.
  - Track downloading (`MP3`, `M4A`, `Opus`) with subfolder organization and embedded cover art, plus configurable audio disk cache.

- **Android App (`android/` — Jetpack Compose + Media3 + `flopy-android`)**:
  - Material 3 Expressive interface with dynamic palette extraction from album artwork, Haze glass effects, and switchable launcher icons (`Expressive`, `Aurora`, `Vinyl`, `Frost`).
  - Foreground `MediaSessionService` backed by `ExoPlayer` with LRU media cache, silence trimming (`FlopySilenceTrimProcessor`), spatial/reverb processing (`FlopySpatialReverbProcessor`), and Android `Equalizer` / `BassBoost` / `LoudnessEnhancer`.
  - Home-screen playback widget (`FlopyWidgetProvider`), Picture-in-Picture mode for music videos, and built-in QR scanner (`ZXing`) for LAN pairing.

- **Multi-Source Synced Lyrics**:
  - Automatic waterfall lookup across YouTube Music, LRCLIB, NetEase, and Lyrics.ovh with configurable provider priority, LRC caching, and live timing offset adjustment.
  - Optional compile-time `ai-lyrics` Cargo feature (`flopy-whisper` via `whisper.cpp` / `sherpa-onnx`, disabled in default release builds).

- **LAN Sync & Playback Handoff**:
  - Local Wi-Fi UDP discovery and HTTP pairing via QR code or 6-digit PIN (`flopytubem://pair`).
  - Transfer the active queue and playback position between Desktop and Android, synchronize custom EQ presets and local playlists, and optionally share your authenticated session over LAN.

- **Bilingual & Customizable**:
  - Full **English** and **Russian** UI localization, Dark / Light / System themes, custom accent seed colors, and an optional Winter snow overlay.

## Repository Layout

| Component | Purpose |
| --- | --- |
| [`crates/flopy-core`](crates/flopy-core) | InnerTube API client, QuickJS deciphering, BotGuard PO-token traits, SQLite DB, lyrics providers, playback queue, and LAN sync service |
| [`crates/flopy-audio`](crates/flopy-audio) | Desktop audio engine (`symphonia` + `rodio`), HTTP range streaming, 5-band EQ/DSP, crossfade, gapless, and Windows SMTC |
| [`crates/flopy-android`](crates/flopy-android) | JNI bridge exposing `flopy-core` to the Android Kotlin app |
| [`crates/flopy-whisper`](crates/flopy-whisper) | Optional offline AI lyrics transcription/alignment crate (`whisper.cpp` + `sherpa-onnx`, enabled with `--features ai-lyrics`) |
| [`desktop`](desktop) | Tauri 2 Rust backend (`src-tauri`) + Svelte 5 TypeScript frontend (`src`) |
| [`android`](android) | Kotlin / Jetpack Compose Android project, Media3 playback service, and widget |
| [`scripts/build_release.ps1`](scripts/build_release.ps1) | Release packaging script for Windows x86_64 ZIP and Android ARM64 APK + `SHA256SUMS.txt` |

## Quick Start

### Download Prebuilt Releases

Ready-to-run builds for **Windows x86_64** (`FlopyTubeM-v<version>-windows-x86_64.zip`) and **Android arm64-v8a** (`FlopyTubeM-v<version>-android-arm64.apk`) with SHA-256 checksums are available on the [GitHub Releases](https://github.com/MeowFlopr/FlopyTubeM/releases/latest) page.

- **Windows**: Windows 10/11 (x86_64) with Microsoft Edge WebView2 Runtime (preinstalled on Windows 11). Extract the ZIP and run `FlopyTubeM.exe`.
- **Android**: Android 8.0+ (API 26+), `arm64-v8a` device. Install the `.apk` (enable *Install unknown apps* if prompted).

### Build from Source

#### Prerequisites

- **Rust** toolchain (`rustup` / `cargo`, edition 2024)
- **Node.js** (18+) and `npm` (for the Svelte desktop frontend)
- **Android** (optional, for APK builds): Android SDK + NDK, `aarch64-linux-android` Rust target (`rustup target add aarch64-linux-android`), JDK 21, Gradle, CMake, and Python `libclang` (`pip install libclang`)

#### Clone (with `whisper.cpp` submodule)

```bash
git clone --recursive https://github.com/MeowFlopr/FlopyTubeM.git
cd FlopyTubeM
```

#### Run Tests

```bash
cargo test --workspace
```

#### Build Desktop (Windows)

```powershell
cd desktop
npm install
npm run build
cd ..
cargo build --release --locked -p flopytubem-desktop --features custom-protocol
```

#### Build Android APK (`arm64-v8a`)

```powershell
./android/build-rust.ps1 -Profile release
cd android
gradle assembleRelease
```

#### Build Complete Release Artifacts

```powershell
./scripts/build_release.ps1
```

Outputs `FlopyTubeM-v<version>-windows-x86_64.zip`, `FlopyTubeM-v<version>-android-arm64.apk`, and `SHA256SUMS.txt` into `dist/`.

## Disclaimer

FlopyTubeM is an unofficial third-party client and is not affiliated with, endorsed by, or connected to Google LLC or YouTube.

## License

MIT — see [LICENSE](LICENSE).
