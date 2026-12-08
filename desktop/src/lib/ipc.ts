import { invoke } from '@tauri-apps/api/core';
import type {
  AccountSession,
  ArtistDetail,
  BootstrapPayload,
  CloseBehavior,
  DownloadedTrack,
  HomePage,
  ListeningStats,
  LocalPlaylistSummary,
  LyricsData,
  PlaylistDetail,
  PairClaimResult,
  PairingInfo,
  ProxyConfig,
  SearchFilter,
  SearchPage,
  StartupResumeInfo,
  SyncBundleSummary,
  SyncPeer,
  Track,
  UserPreferences,
  VideoClipInfo,
  WhisperModelStatus,
} from './types';

export const ipc = {
  getBootstrapState: () => invoke<BootstrapPayload>('get_bootstrap_state'),
  savePreferences: (prefs: UserPreferences) => invoke<UserPreferences>('save_preferences', { prefs }),
  testProxyConnection: (proxy: ProxyConfig) => invoke<string>('test_proxy_connection', { proxy }),
  clearAppCache: () => invoke<number>('clear_app_cache'),
  clearLyricsCacheOnly: () => invoke<void>('clear_lyrics_cache_only'),
  openCacheFolder: () => invoke<void>('open_cache_folder'),
  resolveArtistByName: (name: string, trackId?: string | null, trackTitle?: string | null) =>
    invoke<string | null>('resolve_artist_by_name', {
      name,
      trackId: trackId ?? null,
      trackTitle: trackTitle ?? null,
    }),

  getHome: (continuation?: string | null) =>
    invoke<HomePage>('get_home', { continuation: continuation ?? null }),
  getExplore: () => invoke<HomePage>('get_explore'),
  getSearch: (query: string, filter: SearchFilter, continuation?: string | null) =>
    invoke<SearchPage>('get_search', { query, filter, continuation: continuation ?? null }),
  getSearchSuggestions: (query: string) =>
    invoke<string[]>('get_search_suggestions', { query }),
  getSearchHistory: () => invoke<string[]>('get_search_history'),
  deleteSearchHistoryItem: (query: string) =>
    invoke<void>('delete_search_history_item', { query }),
  clearSearchHistory: () => invoke<void>('clear_search_history'),
  getPlaylist: (browseId: string, continuation?: string | null) =>
    invoke<PlaylistDetail>('get_playlist', { browseId, continuation: continuation ?? null }),
  getArtist: (browseId: string) => invoke<ArtistDetail>('get_artist', { browseId }),

  getLibraryPlaylists: () => invoke<HomePage>('get_library_playlists'),
  getLikedSongs: () => invoke<Track[]>('get_liked_songs'),
  getHistory: () => invoke<Track[]>('get_history'),
  getLocalPlaylists: () => invoke<LocalPlaylistSummary[]>('get_local_playlists'),
  createLocalPlaylist: (title: string) => invoke<string>('create_local_playlist', { title }),
  deleteLocalPlaylist: (playlistId: string) =>
    invoke<void>('delete_local_playlist', { playlistId }),
  getLocalPlaylistTracks: (playlistId: string) =>
    invoke<Track[]>('get_local_playlist_tracks', { playlistId }),
  addTrackToLocalPlaylist: (playlistId: string, track: Track) =>
    invoke<void>('add_track_to_local_playlist', { playlistId, track }),
  removeTrackFromLocalPlaylist: (playlistId: string, trackId: string) =>
    invoke<void>('remove_track_from_local_playlist', { playlistId, trackId }),
  toggleLikeTrack: (track: Track) => invoke<boolean>('toggle_like_track', { track }),
  setLikeTrack: (track: Track, liked: boolean) =>
    invoke<boolean>('set_like_track', { track, liked }),
  getListeningStats: (dayStartMs: number, weekStartMs: number, monthStartMs: number) =>
    invoke<ListeningStats>('get_listening_stats', { dayStartMs, weekStartMs, monthStartMs }),
  getStartupResumeInfo: () => invoke<StartupResumeInfo>('get_startup_resume_info'),
  getAccountHistory: () => invoke<Track[]>('get_account_history'),

  playTrack: (track: Track, contextQueue: Track[]) =>
    invoke<void>('play_track', { track, contextQueue }),
  startRadio: (track: Track) =>
    invoke<void>('start_radio', { track }),
  setSleepTimer: (minutes: number | null, afterCurrentTrack: boolean) =>
    invoke<void>('set_sleep_timer', { minutes, afterCurrentTrack }),
  playTrackAt: (track: Track, contextQueue: Track[], positionMs: number) =>
    invoke<void>('play_track_at', { track, contextQueue, positionMs }),
  finalizeExit: () => invoke<void>('finalize_exit'),
  playQueueItem: (index: number) => invoke<void>('play_queue_item', { index }),
  playNextInQueue: (track: Track) => invoke<void>('play_next_in_queue', { track }),
  addToQueueEnd: (track: Track) => invoke<void>('add_to_queue_end', { track }),
  removeFromQueue: (index: number) => invoke<void>('remove_from_queue', { index }),
  moveQueueItem: (fromIndex: number, toIndex: number) =>
    invoke<void>('move_queue_item', { fromIndex, toIndex }),
  clearInactiveQueue: () => invoke<void>('clear_inactive_queue'),
  togglePlayPause: () => invoke<void>('toggle_play_pause'),
  skipNext: () => invoke<void>('skip_next'),
  skipPrevious: () => invoke<void>('skip_previous'),
  seekTo: (positionMs: number) => invoke<void>('seek_to', { positionMs }),
  setVolume: (volume: number) => invoke<void>('set_volume', { volume }),
  toggleShuffle: () => invoke<void>('toggle_shuffle'),
  cycleRepeatMode: () => invoke<void>('cycle_repeat_mode'),

  getLyrics: (
    track: Track,
    forceRefresh = false,
    provider: import('./types').LyricsProvider = 'AUTO',
  ) => invoke<LyricsData>('get_lyrics', { track, forceRefresh, provider }),
  getLyricsSources: (trackId: string) =>
    invoke<import('./types').LyricsSourceOption[]>('get_lyrics_sources', { trackId }),
  getWhisperModels: () => invoke<WhisperModelStatus[]>('get_whisper_models'),
  downloadWhisperModel: (model: string) =>
    invoke<WhisperModelStatus>('download_whisper_model', { model }),
  deleteWhisperModel: (model: string) => invoke<void>('delete_whisper_model', { model }),
  transcribeLyricsAi: (track: Track, model?: string | null, language?: string | null) =>
    invoke<LyricsData>('transcribe_lyrics_ai', {
      track,
      model: model ?? null,
      language: language ?? null,
    }),
  alignPlainLyricsAi: (
    track: Track,
    plainText: string,
    sourceLabel?: string | null,
    model?: string | null,
    language?: string | null,
  ) =>
    invoke<LyricsData>('align_plain_lyrics_ai', {
      track,
      plainText,
      sourceLabel: sourceLabel ?? null,
      model: model ?? null,
      language: language ?? null,
    }),
  toggleMiniPlayer: () => invoke<boolean>('toggle_mini_player'),
  showMainWindow: () => invoke<void>('show_main_window'),
  listAudioDevices: () => invoke<string[]>('list_audio_devices'),
  getCacheSizeBytes: () => invoke<number>('get_cache_size_bytes'),

  pickDownloadFolder: () => invoke<string | null>('pick_download_folder'),
  getDownloadedTracks: () => invoke<DownloadedTrack[]>('get_downloaded_tracks'),
  downloadTrack: (track: Track) => invoke<DownloadedTrack>('download_track', { track }),
  deleteDownloadedTrack: (trackId: string) =>
    invoke<void>('delete_downloaded_track', { trackId }),
  openDownloadsFolder: () => invoke<void>('open_downloads_folder'),

  getVideoClipUrl: (videoId: string, forceRefresh = false) =>
    invoke<VideoClipInfo>('get_video_clip_url', { videoId, forceRefresh }),
  pauseAudioForVideo: () => invoke<void>('pause_audio_for_video'),
  resumeAudioFromVideo: (positionMs: number, shouldPlay: boolean) =>
    invoke<void>('resume_audio_from_video', { positionMs, shouldPlay }),

  openAuthWindow: () => invoke<void>('open_auth_window'),
  resolveClosePrompt: (behavior: CloseBehavior, remember: boolean) =>
    invoke<UserPreferences>('resolve_close_prompt', { behavior, remember }),
  importAuthToken: (rawInput: string) => invoke<AccountSession>('import_auth_token', { rawInput }),
  exportAuthToken: () => invoke<string>('export_auth_token'),
  logoutAccount: () => invoke<AccountSession>('logout_account'),
  getLanSyncStatus: () => invoke<SyncPeer>('get_lan_sync_status'),
  getLanPeers: () => invoke<SyncPeer[]>('get_lan_peers'),
  probeLanPeer: (host: string, port: number) => invoke<SyncPeer>('probe_lan_peer', { host, port }),
  sendPlaybackHandoff: (peerId: string) => invoke<void>('send_playback_handoff', { peerId }),
  pullPlaybackHandoff: (peerId: string) => invoke<boolean>('pull_playback_handoff', { peerId }),
  syncDataWithPeer: (peerId: string, push: boolean) =>
    invoke<SyncBundleSummary>('sync_data_with_peer', { peerId, push }),
  applyEqLive: (eq: import('./types').EqSettings) =>
    invoke<void>('apply_eq_live', { eq }),
  getPairingInfo: (refresh = false) =>
    invoke<PairingInfo>('get_pairing_info', { refresh }),
  claimPairing: (hosts: string[], port: number, code: string) =>
    invoke<PairClaimResult>('claim_pairing', { hosts, port, code }),
  pairByCode: (code: string) => invoke<PairClaimResult>('pair_by_code', { code }),
  shareAccountToPeer: (peerId: string) =>
    invoke<string>('share_account_to_peer', { peerId }),
};

export function upgradeThumbUrl(url?: string | null): string | null {
  if (!url) return null;
  let normalized = url.startsWith('//') ? `https:${url}` : url;
  if (normalized.includes('googleusercontent.com') || normalized.includes('ggpht.com')) {
    if (/=w\d+-h\d+[^?]*/.test(normalized)) {
      return normalized.replace(/=w\d+-h\d+[^?]*/, '=w1000-h1000-l95-rj');
    }
    if (/=s\d+/.test(normalized)) {
      return normalized.replace(/=s\d+/, '=s1000');
    }
  }
  if (normalized.includes('ytimg.com') || normalized.includes('img.youtube.com')) {
    return normalized
      .replace('/default.jpg', '/hqdefault.jpg')
      .replace('/mqdefault.jpg', '/hqdefault.jpg')
      .replace('/default.webp', '/hqdefault.webp')
      .replace('/mqdefault.webp', '/hqdefault.webp');
  }
  return normalized;
}

export function formatArtists(track: Track): string {
  const names = track.artists.map((a) => a.name.trim()).filter(Boolean);
  return names.length > 0 ? names.join(', ') : 'Unknown Artist';
}

export function formatMs(ms: number): string {
  const totalSec = Math.max(0, Math.floor(ms / 1000));
  const m = Math.floor(totalSec / 60);
  const s = totalSec % 60;
  return `${m}:${s.toString().padStart(2, '0')}`;
}

export function formatListenDuration(ms: number, lang: 'RU' | 'EN'): string {
  const totalMin = Math.floor(Math.max(0, ms) / 60_000);
  const hours = Math.floor(totalMin / 60);
  const mins = totalMin % 60;
  if (hours > 0) {
    return lang === 'RU' ? `${hours} ч ${mins} мин` : `${hours}h ${mins}m`;
  }
  if (totalMin > 0) {
    return lang === 'RU' ? `${totalMin} мин` : `${totalMin}m`;
  }
  const secs = Math.floor(Math.max(0, ms) / 1000);
  return lang === 'RU' ? `${secs} сек` : `${secs}s`;
}
