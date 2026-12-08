use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LikeStatus {
    #[default]
    None,
    Like,
    Dislike,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistRef {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlbumRef {
    pub id: Option<String>,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artists: Vec<ArtistRef>,
    pub album: Option<AlbumRef>,
    pub duration_seconds: Option<u64>,
    pub thumbnail_url: Option<String>,
    pub is_explicit: bool,
    pub like_status: LikeStatus,
    pub playlist_id: Option<String>,
    pub set_video_id: Option<String>,
}

impl Track {
    pub fn artist_display(&self) -> String {
        let joined: Vec<&str> = self
            .artists
            .iter()
            .map(|a| a.name.trim())
            .filter(|s| !s.is_empty())
            .collect();
        if joined.is_empty() {
            "Unknown Artist".to_string()
        } else {
            joined.join(", ")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MediaItem {
    Song {
        track: Track,
    },
    Album {
        #[serde(rename = "browseId")]
        browse_id: String,
        title: String,
        subtitle: String,
        #[serde(rename = "thumbnailUrl")]
        thumbnail_url: Option<String>,
        year: Option<String>,
        #[serde(rename = "playlistId")]
        playlist_id: Option<String>,
    },
    Playlist {
        #[serde(rename = "browseId")]
        browse_id: String,
        #[serde(rename = "playlistId")]
        playlist_id: String,
        title: String,
        subtitle: String,
        #[serde(rename = "thumbnailUrl")]
        thumbnail_url: Option<String>,
    },
    Artist {
        #[serde(rename = "browseId")]
        browse_id: String,
        title: String,
        subtitle: String,
        #[serde(rename = "thumbnailUrl")]
        thumbnail_url: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseSection {
    pub title: String,
    pub strapline: Option<String>,
    pub items: Vec<MediaItem>,
    pub browse_id: Option<String>,
    pub params: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomePage {
    pub sections: Vec<BrowseSection>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistDetail {
    pub browse_id: String,
    pub playlist_id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub description: Option<String>,
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub artists: Vec<ArtistRef>,
    pub tracks: Vec<Track>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistDetail {
    pub browse_id: String,
    pub name: String,
    pub description: Option<String>,
    pub subscriber_text: Option<String>,
    pub thumbnail_url: Option<String>,
    pub sections: Vec<BrowseSection>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SearchFilter {
    #[default]
    All,
    Songs,
    Videos,
    Albums,
    Artists,
    Playlists,
}

impl SearchFilter {
    pub fn params(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Songs => Some("EgWKAQIIAWoKEAoQAxAEEAkQBQ%3D%3D"),
            Self::Videos => Some("EgWKAQIQAWoKEAoQAxAEEAkQBQ%3D%3D"),
            Self::Albums => Some("EgWKAQIYAWoKEAoQAxAEEAkQBQ%3D%3D"),
            Self::Artists => Some("EgWKAQIgAWoKEAoQAxAEEAkQBQ%3D%3D"),
            Self::Playlists => Some("EgWKAQIoAWoKEAoQAxAEEAkQBQ%3D%3D"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub sections: Vec<BrowseSection>,
    pub items: Vec<MediaItem>,
    pub continuation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct AccountSession {
    pub cookie_header: String,
    pub visitor_data: Option<String>,
    pub data_sync_id: Option<String>,
    pub account_name: Option<String>,
    pub account_handle: Option<String>,
    pub avatar_url: Option<String>,
}

impl AccountSession {
    pub fn extract_cookie(&self, name: &str) -> Option<String> {
        if self.cookie_header.trim().is_empty() {
            return None;
        }
        let prefix = format!("{name}=");
        self.cookie_header
            .split(';')
            .map(str::trim)
            .find_map(|part| part.strip_prefix(&prefix))
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(ToOwned::to_owned)
    }

    pub fn sapisid(&self) -> Option<String> {
        self.extract_cookie("SAPISID")
            .or_else(|| self.extract_cookie("__Secure-3PAPISID"))
            .or_else(|| self.extract_cookie("__Secure-1PAPISID"))
    }

    pub fn is_authenticated(&self) -> bool {
        !self.cookie_header.trim().is_empty() && self.sapisid().is_some()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PlaybackStatus {
    #[default]
    Idle,
    Resolving,
    Buffering,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AudioQuality {
    Auto,
    #[default]
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedStream {
    pub video_id: String,
    pub url: String,
    pub mime_type: String,
    pub itag: i32,
    pub bitrate_bps: u64,
    pub codec: String,
    pub loudness_db: Option<f64>,
    pub expires_at_epoch_ms: i64,
    pub client_used: String,
    pub user_agent: String,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LyricsSource {
    #[default]
    None,
    YtmTimed,
    YtmPlain,
    LrclibSynced,
    LrclibPlain,
    WhisperAi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum LyricsProvider {
    #[default]
    Auto,
    Ytm,
    Lrclib,
    Netease,
    LyricsOvh,
    WhisperAi,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsSourceOption {
    pub provider: LyricsProvider,
    pub cached: bool,
    pub synced: bool,
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsLine {
    pub start_time_ms: i64,
    pub end_time_ms: Option<i64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsData {
    pub track_id: String,
    pub lines: Vec<LyricsLine>,
    pub plain_text: Option<String>,
    pub source: LyricsSource,
    pub attribution: Option<String>,
    pub is_instrumental: bool,
    #[serde(default)]
    pub provider: Option<LyricsProvider>,
}

impl LyricsData {
    pub fn is_synced(&self) -> bool {
        matches!(
            self.source,
            LyricsSource::YtmTimed | LyricsSource::LrclibSynced | LyricsSource::WhisperAi
        ) && !self.lines.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppLanguage {
    #[default]
    Ru,
    En,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ThemeMode {
    System,
    Light,
    #[default]
    Dark,
    Amoled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PaletteSource {
    #[default]
    DynamicAlbumArt,
    DefaultSeed,
    CustomSeed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SurfaceStyle {
    #[default]
    Material3Expressive,
    LiquidGlass,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProxyMode {
    #[default]
    System,
    Direct,
    Http,
    Socks5,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProxyConfig {
    pub mode: ProxyMode,
    pub host: String,
    pub port: u16,
    pub username: Option<String>,
    pub password: Option<String>,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        Self {
            mode: ProxyMode::System,
            host: String::new(),
            port: 8080,
            username: None,
            password: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CloseBehavior {
    #[default]
    Ask,
    Exit,
    Tray,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AppIconStyle {
    #[default]
    AutoTheme,
    AuroraGlass,
    VinylStudio,
    M3Expressive,
    ArcticFrost,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedTrack {
    pub track: Track,
    pub file_path: String,
    pub file_size_bytes: u64,
    pub mime_type: String,
    pub downloaded_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedVideoStream {
    pub video_id: String,
    pub url: String,
    pub mime_type: String,
    pub quality_label: String,
    pub width: u32,
    pub height: u32,
    pub user_agent: String,
    pub origin: Option<String>,
    pub referer: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DownloadFormat {
    #[default]
    Mp3,
    Original,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CacheAudioMode {
    #[default]
    Off,
    LikedOnly,
    All,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomEqPreset {
    pub id: String,
    pub name: String,
    pub bands_db: [f32; 5],
    #[serde(default)]
    pub bass_boost: f32,
    #[serde(default)]
    pub reverb_amount: f32,
    #[serde(default)]
    pub spatial_width: f32,
    #[serde(default = "default_one_f32")]
    pub speed: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EqSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_eq_preset")]
    pub preset: String,
    #[serde(default)]
    pub bands_db: [f32; 5],
    #[serde(default)]
    pub bass_boost: f32,
    #[serde(default)]
    pub reverb_amount: f32,
    #[serde(default)]
    pub spatial_width: f32,
    #[serde(default = "default_one_f32")]
    pub speed: f32,
}

fn default_eq_preset() -> String {
    "FLAT".to_string()
}

fn default_one_f32() -> f32 {
    1.0
}

impl Default for EqSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: default_eq_preset(),
            bands_db: [0.0; 5],
            bass_boost: 0.0,
            reverb_amount: 0.0,
            spatial_width: 0.0,
            speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPreferences {
    pub language: AppLanguage,
    pub content_language: String,
    pub content_country: String,
    pub theme_mode: ThemeMode,
    pub palette_source: PaletteSource,
    pub custom_seed_hex: String,
    pub surface_style: SurfaceStyle,
    pub window_mica: bool,
    #[serde(default)]
    pub winter_theme: bool,
    #[serde(default)]
    pub app_icon: AppIconStyle,
    pub audio_quality: AudioQuality,
    pub volume_normalization: bool,
    #[serde(default)]
    pub crossfade_seconds: u8,
    #[serde(default = "default_true")]
    pub gapless_enabled: bool,
    pub output_device_name: Option<String>,
    #[serde(default)]
    pub download_dir: Option<String>,
    #[serde(default)]
    pub download_format: DownloadFormat,
    #[serde(default = "default_true")]
    pub download_subfolders: bool,
    #[serde(default = "default_true")]
    pub download_embed_cover: bool,
    #[serde(default)]
    pub lyrics_offset_ms: i32,
    #[serde(default = "default_whisper_model")]
    pub whisper_model: String,
    #[serde(default = "default_whisper_lang")]
    pub whisper_language: String,
    #[serde(default = "default_lyrics_sources")]
    pub lyrics_sources: Vec<LyricsProvider>,
    #[serde(default)]
    pub whisper_auto_fallback: bool,
    #[serde(default = "default_true")]
    pub whisper_use_vad: bool,
    #[serde(default)]
    pub whisper_vocal_separation: bool,
    #[serde(default)]
    pub whisper_smart_model: bool,
    #[serde(default)]
    pub close_behavior: CloseBehavior,
    pub close_to_tray: bool,
    pub launch_animation: bool,
    pub discord_or_smtc: bool,
    pub cache_max_mb: u32,
    #[serde(default)]
    pub cache_audio_mode: CacheAudioMode,
    #[serde(default = "default_true")]
    pub cache_lyrics: bool,
    #[serde(default)]
    pub prefetch_clips: bool,
    #[serde(default)]
    pub cache_configured: bool,
    #[serde(default = "default_true")]
    pub autoplay_radio: bool,
    #[serde(default)]
    pub custom_cursor: bool,
    #[serde(default)]
    pub eq: EqSettings,
    #[serde(default)]
    pub custom_eq_presets: Vec<CustomEqPreset>,
    pub proxy: ProxyConfig,
}

fn default_true() -> bool {
    true
}

fn default_whisper_model() -> String {
    "small-q5_1".to_string()
}

fn default_whisper_lang() -> String {
    "auto".to_string()
}

fn default_lyrics_sources() -> Vec<LyricsProvider> {
    vec![
        LyricsProvider::Ytm,
        LyricsProvider::Lrclib,
        LyricsProvider::Netease,
        LyricsProvider::LyricsOvh,
    ]
}

impl Default for UserPreferences {
    fn default() -> Self {
        Self {
            language: AppLanguage::Ru,
            content_language: "ru".to_string(),
            content_country: "RU".to_string(),
            theme_mode: ThemeMode::Dark,
            palette_source: PaletteSource::DynamicAlbumArt,
            custom_seed_hex: "#7C5CFF".to_string(),
            surface_style: SurfaceStyle::Material3Expressive,
            window_mica: true,
            winter_theme: false,
            app_icon: AppIconStyle::AutoTheme,
            audio_quality: AudioQuality::High,
            volume_normalization: true,
            crossfade_seconds: 0,
            gapless_enabled: true,
            output_device_name: None,
            download_dir: None,
            download_format: DownloadFormat::Mp3,
            download_subfolders: true,
            download_embed_cover: true,
            lyrics_offset_ms: 0,
            whisper_model: default_whisper_model(),
            whisper_language: default_whisper_lang(),
            lyrics_sources: default_lyrics_sources(),
            whisper_auto_fallback: false,
            whisper_use_vad: true,
            whisper_vocal_separation: false,
            whisper_smart_model: false,
            close_behavior: CloseBehavior::Ask,
            close_to_tray: false,
            launch_animation: true,
            discord_or_smtc: true,
            cache_max_mb: 512,
            cache_audio_mode: CacheAudioMode::Off,
            cache_lyrics: true,
            prefetch_clips: false,
            cache_configured: false,
            autoplay_radio: true,
            custom_cursor: false,
            eq: EqSettings::default(),
            custom_eq_presets: Vec::new(),
            proxy: ProxyConfig::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPlaylistSummary {
    pub id: String,
    pub title: String,
    pub description: Option<String>,
    pub created_at: i64,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LastPlaybackState {
    pub track: Track,
    pub position_ms: u64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPlayStat {
    pub track: Track,
    pub play_count: u64,
    pub total_listened_ms: u64,
    pub last_played_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPlayStat {
    pub name: String,
    pub total_listened_ms: u64,
    pub play_count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningStats {
    pub today_ms: u64,
    pub week_ms: u64,
    pub month_ms: u64,
    pub all_time_ms: u64,
    pub total_plays: u64,
    pub favorite_track: Option<TrackPlayStat>,
    pub top_tracks: Vec<TrackPlayStat>,
    pub top_artists: Vec<ArtistPlayStat>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupResumeInfo {
    pub last_local: Option<LastPlaybackState>,
    pub account_recent: Option<Track>,
}
