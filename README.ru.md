# <img src="desktop/src-tauri/icons/icon.png" alt="FlopyTubeM" width="36" valign="middle" /> FlopyTubeM

[English](README.md) | [Русский](README.ru.md)

Кроссплатформенный клиент **YouTube Music** для **Windows** и **Android**, построенный на общем ядре на Rust (`flopy-core`): нативный Rust-аудиодвижок (`flopy-audio` + Tauri 2 + Svelte 5) на десктопе и Jetpack Compose + Media3 ExoPlayer (`flopy-android` JNI) на Android.

## Основные возможности

- **Общее ядро на Rust (`flopy-core`)**:
  - Поддержка нескольких клиентов InnerTube API (`WEB_REMIX`, `ANDROID_MUSIC`, `IOS`, `TVHTML5`): главная, обзор, поиск (треки, видео, альбомы, исполнители, плейлисты и подсказки), страницы альбомов/плейлистов/исполнителей, медиатека, понравившиеся треки и радио.
  - Встроенный движок `rquickjs` для расшифровки `sig` / `n`-параметров и поддержка генерации BotGuard PO-токенов через WebView.
  - Локальная база SQLite (`rusqlite`): сохранение сессии аккаунта, настроек, локальных плейлистов, истории, позиции воспроизведения, статистики прослушиваний и загруженных треков.
  - Поддержка прокси (`System`, `HTTP`, `SOCKS5`, включая авторизацию).

- **Десктоп-версия (`desktop/` — Tauri 2 + Svelte 5 + `flopy-audio`)**:
  - Нативный потоковый аудиодвижок: HTTP Range-запросы (`reqwest`), декодирование `symphonia` (Opus/AAC/MP4/WebM) и вывод через `rodio` с выбором устройства воспроизведения.
  - Обработка звука: 5-полосный эквалайзер со встроенными и пользовательскими пресетами, Bass Boost, реверберация, расширение стерео, скорость воспроизведения, нормализация громкости, gapless и кроссфейд.
  - Интеграция с Windows SMTC (медиа-клавиши и оверлей), сворачивание в трей, мини-плеер поверх всех окон, эффекты окна Windows (Mica/blur) и воспроизведение видеоклипов через локальный медиа-прокси.
  - Скачивание треков (`MP3`, `M4A`, `Opus`) с обложками и сортировкой по папкам, а также настраиваемый дисковый кэш.

- **Android-версия (`android/` — Jetpack Compose + Media3 + `flopy-android`)**:
  - Интерфейс в стиле Material 3 Expressive с динамической палитрой из обложки трека, эффектами размытия Haze и сменой иконок приложения (`Expressive`, `Aurora`, `Vinyl`, `Frost`).
  - Фоновый `MediaSessionService` на базе `ExoPlayer` с кэшем `SimpleCache`, вырезанием тишины (`FlopySilenceTrimProcessor`), пространственным звуком (`FlopySpatialReverbProcessor`) и системными эффектами (`Equalizer`, `BassBoost`, `LoudnessEnhancer`).
  - Виджет для рабочего стола (`FlopyWidgetProvider`), режим «Картинка в картинке» (PiP) для клипов и встроенный сканер QR-кодов (`ZXing`) для сопряжения по сети.

- **Тексты песен из нескольких источников**:
  - Автоматический поиск с каскадным переключением между YouTube Music, LRCLIB, NetEase и Lyrics.ovh, настройкой приоритета источников, кэшированием LRC и ручной подстройкой сдвига тайминга.
  - Опциональный compile-time модуль `ai-lyrics` (`flopy-whisper` на базе `whisper.cpp` / `sherpa-onnx`, в стандартных релизных сборках отключён).

- **Синхронизация и передача плеера по Wi-Fi (LAN Sync)**:
  - Автообнаружение устройств в локальной сети по UDP и быстрое сопряжение по QR-коду или 6-значному PIN (`flopytubem://pair`).
  - Передача текущей очереди и позиции трека между ПК и телефоном, синхронизация пользовательских пресетов эквалайзера и локальных плейлистов, а также опциональная передача сессии аккаунта по локальной сети.

- **Локализация и темы**:
  - Полный перевод интерфейса на **русский** и **английский** языки, тёмная/светлая/системная тема, выбор акцентного цвета и зимний режим со снегом.

## Структура репозитория

| Модуль | Назначение |
| --- | --- |
| [`crates/flopy-core`](crates/flopy-core) | Клиент InnerTube API, расшифровка через QuickJS, интерфейс BotGuard PO-token, база SQLite, провайдеры текстов, очередь и LAN-синхронизация |
| [`crates/flopy-audio`](crates/flopy-audio) | Десктопный аудиодвижок (`symphonia` + `rodio`), Range-стриминг, 5-полосный EQ/DSP, кроссфейд, gapless и Windows SMTC |
| [`crates/flopy-android`](crates/flopy-android) | JNI-мост между `flopy-core` и Kotlin-приложением на Android |
| [`crates/flopy-whisper`](crates/flopy-whisper) | Опциональный крейт локального распознавания и выравнивания текстов (`whisper.cpp` + `sherpa-onnx`, включается флагом `--features ai-lyrics`) |
| [`desktop`](desktop) | Бэкенд на Tauri 2 (`src-tauri`) и фронтенд на Svelte 5 + TypeScript (`src`) |
| [`android`](android) | Android-проект на Kotlin / Jetpack Compose, Media3-сервис и виджет |
| [`scripts/build_release.ps1`](scripts/build_release.ps1) | Скрипт сборки релизного архива под Windows x86_64, Android APK (ARM64) и `SHA256SUMS.txt` |

## Быстрый старт

### Скачать готовые сборки

Готовые сборки для **Windows x86_64** (`FlopyTubeM-v<версия>-windows-x86_64.zip`) и **Android arm64-v8a** (`FlopyTubeM-v<версия>-android-arm64.apk`) с контрольными суммами `SHA256SUMS.txt` доступны на странице [GitHub Releases](https://github.com/MeowFlopr/FlopyTubeM/releases/latest).

- **Windows**: Windows 10/11 (x86_64) с Microsoft Edge WebView2 Runtime (встроен в Windows 11). Распакуйте архив и запустите `FlopyTubeM.exe`.
- **Android**: Android 8.0+ (API 26+), архитектура `arm64-v8a`. Установите `.apk` (при необходимости разрешите установку из неизвестных источников).

### Сборка из исходников

#### Требования

- **Rust** (`rustup` / `cargo`, edition 2024)
- **Node.js** (18+) и `npm` (для фронтенда десктоп-версии)
- **Android** (для сборки APK): Android SDK + NDK, Rust target `aarch64-linux-android` (`rustup target add aarch64-linux-android`), JDK 21, Gradle, CMake и Python `libclang` (`pip install libclang`)

#### Клонирование (с подмодулем `whisper.cpp`)

```bash
git clone --recursive https://github.com/MeowFlopr/FlopyTubeM.git
cd FlopyTubeM
```

#### Запуск тестов

```bash
cargo test --workspace
```

#### Сборка для Windows

```powershell
cd desktop
npm install
npm run build
cd ..
cargo build --release --locked -p flopytubem-desktop --features custom-protocol
```

#### Сборка Android APK (`arm64-v8a`)

```powershell
./android/build-rust.ps1 -Profile release
cd android
gradle assembleRelease
```

#### Сборка полного релизного комплекта

```powershell
./scripts/build_release.ps1
```

Готовые файлы `FlopyTubeM-v<версия>-windows-x86_64.zip`, `FlopyTubeM-v<версия>-android-arm64.apk` и `SHA256SUMS.txt` сохраняются в `dist/`.

## Отказ от ответственности

FlopyTubeM является неофициальным сторонним клиентом и никак не связан с Google LLC или YouTube.

## Лицензия

MIT — подробнее в [LICENSE](LICENSE).
