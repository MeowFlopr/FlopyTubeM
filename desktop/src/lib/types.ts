export type LikeStatus = 'NONE' | 'LIKE' | 'DISLIKE';
export type PlaybackStatus = 'IDLE' | 'RESOLVING' | 'BUFFERING' | 'PLAYING' | 'PAUSED' | 'ENDED' | 'ERROR';
export type RepeatMode = 'OFF' | 'ALL' | 'ONE';
export type AudioQuality = 'AUTO' | 'HIGH' | 'MEDIUM' | 'LOW';
export type SearchFilter = 'ALL' | 'SONGS' | 'VIDEOS' | 'ALBUMS' | 'ARTISTS' | 'PLAYLISTS';
export type AppLanguage = 'RU' | 'EN';
export type ThemeMode = 'SYSTEM' | 'LIGHT' | 'DARK' | 'AMOLED';
export type PaletteSource = 'DYNAMIC_ALBUM_ART' | 'DEFAULT_SEED' | 'CUSTOM_SEED';
export type SurfaceStyle = 'MATERIAL3_EXPRESSIVE' | 'LIQUID_GLASS';
export type CloseBehavior = 'ASK' | 'EXIT' | 'TRAY';
export type ProxyMode = 'SYSTEM' | 'DIRECT' | 'HTTP' | 'SOCKS5';
export type LyricsSource = 'NONE' | 'YTM_TIMED' | 'YTM_PLAIN' | 'LRCLIB_SYNCED' | 'LRCLIB_PLAIN' | 'WHISPER_AI';
export type LyricsProvider = 'AUTO' | 'YTM' | 'LRCLIB' | 'NETEASE' | 'LYRICS_OVH' | 'WHISPER_AI';

export interface LyricsSourceOption {
  provider: LyricsProvider;
  cached: boolean;
  synced: boolean;
  attribution?: string | null;
}
export type AppIconStyle = 'AUTO_THEME' | 'AURORA_GLASS' | 'VINYL_STUDIO' | 'M3_EXPRESSIVE' | 'ARCTIC_FROST';
export type DownloadFormat = 'MP3' | 'ORIGINAL';
export type CacheAudioMode = 'OFF' | 'LIKED_ONLY' | 'ALL';

export interface ArtistRef {
  id?: string | null;
  name: string;
}

export interface AlbumRef {
  id?: string | null;
  name: string;
}

export interface Track {
  id: string;
  title: string;
  artists: ArtistRef[];
  album?: AlbumRef | null;
  durationSeconds?: number | null;
  thumbnailUrl?: string | null;
  isExplicit: boolean;
  likeStatus: LikeStatus;
  playlistId?: string | null;
  setVideoId?: string | null;
}

export type MediaItem =
  | { kind: 'song'; track: Track }
  | {
      kind: 'album';
      browseId: string;
      title: string;
      subtitle: string;
      thumbnailUrl?: string | null;
      year?: string | null;
      playlistId?: string | null;
    }
  | {
      kind: 'playlist';
      browseId: string;
      playlistId: string;
      title: string;
      subtitle: string;
      thumbnailUrl?: string | null;
    }
  | {
      kind: 'artist';
      browseId: string;
      title: string;
      subtitle: string;
      thumbnailUrl?: string | null;
    };

export interface BrowseSection {
  title: string;
  strapline?: string | null;
  items: MediaItem[];
  browseId?: string | null;
  params?: string | null;
}

export interface HomePage {
  sections: BrowseSection[];
  continuation?: string | null;
}

export interface PlaylistDetail {
  browseId: string;
  playlistId: string;
  title: string;
  subtitle?: string | null;
  description?: string | null;
  thumbnailUrl?: string | null;
  artists?: ArtistRef[];
  tracks: Track[];
  continuation?: string | null;
}

export interface ArtistDetail {
  browseId: string;
  name: string;
  description?: string | null;
  subscriberText?: string | null;
  thumbnailUrl?: string | null;
  sections: BrowseSection[];
}

export interface SearchPage {
  sections: BrowseSection[];
  items: MediaItem[];
  continuation?: string | null;
}

export interface AccountSession {
  cookieHeader: string;
  visitorData?: string | null;
  dataSyncId?: string | null;
  accountName?: string | null;
  accountHandle?: string | null;
  avatarUrl?: string | null;
}

export interface ResolvedStream {
  videoId: string;
  url: string;
  mimeType: string;
  itag: number;
  bitrateBps: number;
  codec: string;
  loudnessDb?: number | null;
  expiresAtEpochMs: number;
  clientUsed: string;
  userAgent: string;
  durationMs?: number | null;
}

export interface PlaybackStatePayload {
  currentTrack?: Track | null;
  queue: Track[];
  currentIndex: number;
  status: PlaybackStatus;
  positionMs: number;
  durationMs: number;
  volume: number;
  isShuffleEnabled: boolean;
  repeatMode: RepeatMode;
  activeStream?: ResolvedStream | null;
  errorMessage?: string | null;
  queueSource?: string | null;
  sleepTimerEndEpochMs?: number | null;
  sleepAfterTrack?: boolean;
}

export interface PlaybackPositionPayload {
  positionMs: number;
  durationMs: number;
  isBuffering?: boolean;
}

export interface LyricsLine {
  startTimeMs: number;
  endTimeMs?: number | null;
  text: string;
}

export interface LyricsData {
  trackId: string;
  lines: LyricsLine[];
  plainText?: string | null;
  source: LyricsSource;
  attribution?: string | null;
  isInstrumental: boolean;
  provider?: LyricsProvider | null;
}

export interface ProxyConfig {
  mode: ProxyMode;
  host: string;
  port: number;
  username?: string | null;
  password?: string | null;
}

export interface DownloadedTrack {
  track: Track;
  filePath: string;
  fileSizeBytes: number;
  mimeType: string;
  downloadedAt: number;
}

export interface VideoClipInfo {
  streamUrl: string;
  qualityLabel: string;
  width: number;
  height: number;
}

export interface WhisperModelStatus {
  id: string;
  displayName?: string;
  fileName: string;
  approxMb: number;
  installed: boolean;
  sizeBytes: number;
  path: string;
  recommended?: boolean;
  badge?: string;
  descriptionRu?: string;
  descriptionEn?: string;
  speedTier?: string;
  qualityTier?: string;
  languagesSummary?: string;
  engine?: string;
}

export interface CustomEqPreset {
  id: string;
  name: string;
  bandsDb: number[];
  bassBoost: number;
  reverbAmount: number;
  spatialWidth: number;
  speed: number;
}

export interface EqSettings {
  enabled: boolean;
  preset: string;
  bandsDb: number[];
  bassBoost: number;
  reverbAmount: number;
  spatialWidth: number;
  speed: number;
}

export interface UserPreferences {
  language: AppLanguage;
  contentLanguage: string;
  contentCountry: string;
  themeMode: ThemeMode;
  paletteSource: PaletteSource;
  customSeedHex: string;
  surfaceStyle: SurfaceStyle;
  windowMica: boolean;
  winterTheme: boolean;
  appIcon: AppIconStyle;
  audioQuality: AudioQuality;
  volumeNormalization: boolean;
  crossfadeSeconds: number;
  gaplessEnabled: boolean;
  outputDeviceName?: string | null;
  downloadDir?: string | null;
  downloadFormat: DownloadFormat;
  downloadSubfolders: boolean;
  downloadEmbedCover: boolean;
  lyricsOffsetMs: number;
  whisperModel: string;
  whisperLanguage: string;
  lyricsSources?: LyricsProvider[];
  whisperAutoFallback?: boolean;
  whisperUseVad?: boolean;
  whisperVocalSeparation?: boolean;
  whisperSmartModel?: boolean;
  closeBehavior: CloseBehavior;
  closeToTray: boolean;
  launchAnimation: boolean;
  discordOrSmtc: boolean;
  cacheMaxMb: number;
  cacheAudioMode: CacheAudioMode;
  cacheLyrics: boolean;
  prefetchClips: boolean;
  cacheConfigured: boolean;
  autoplayRadio: boolean;
  customCursor?: boolean;
  eq: EqSettings;
  customEqPresets: CustomEqPreset[];
  proxy: ProxyConfig;
}

export interface LocalPlaylistSummary {
  id: string;
  title: string;
  description?: string | null;
  createdAt: number;
  trackCount: number;
}

export interface BootstrapPayload {
  preferences: UserPreferences;
  session: AccountSession;
  playbackState: PlaybackStatePayload;
  outputDevices: string[];
  cacheSizeBytes: number;
  defaultDownloadDir: string;
}

export type ClipDisplayMode = 'artwork' | 'video' | 'background';

export interface LastPlaybackState {
  track: Track;
  positionMs: number;
  updatedAt: number;
}

export interface TrackPlayStat {
  track: Track;
  playCount: number;
  totalListenedMs: number;
  lastPlayedAt: number;
}

export interface ArtistPlayStat {
  name: string;
  totalListenedMs: number;
  playCount: number;
}

export interface ListeningStats {
  todayMs: number;
  weekMs: number;
  monthMs: number;
  allTimeMs: number;
  totalPlays: number;
  favoriteTrack?: TrackPlayStat | null;
  topTracks: TrackPlayStat[];
  topArtists: ArtistPlayStat[];
}

export interface StartupResumeInfo {
  lastLocal?: LastPlaybackState | null;
  accountRecent?: Track | null;
}

export interface SyncPeer {
  deviceId: string;
  deviceName: string;
  platform: string;
  ip: string;
  port: number;
  currentTrackTitle?: string | null;
  currentArtist?: string | null;
  isPlaying: boolean;
  lastSeenMs: number;
  hasAccount?: boolean;
  candidateIps?: string[];
}

export interface PairingInfo {
  code: string;
  ip: string;
  candidateIps: string[];
  port: number;
  deviceName: string;
  platform: string;
  deepLink: string;
  qrSvg: string;
  hasAccount: boolean;
  expiresAtMs: number;
}

export interface PairClaimResult {
  peer: SyncPeer;
  accountReceived: boolean;
  accountName?: string | null;
}

export interface SyncBundleSummary {
  presetsCount: number;
  playlistsCount: number;
  addedTracks: number;
}
