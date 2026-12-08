<script lang="ts">
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import AuthModal from './components/AuthModal.svelte';
  import CachePromptModal from './components/CachePromptModal.svelte';
  import ClosePromptModal from './components/ClosePromptModal.svelte';
  import CustomCursorOverlay from './components/CustomCursorOverlay.svelte';
  import Icon from './components/Icon.svelte';
  import MediaCard from './components/MediaCard.svelte';
  import MediaShelf from './components/MediaShelf.svelte';
  import NowPlayingOverlay from './components/NowPlayingOverlay.svelte';
  import PlayerBar from './components/PlayerBar.svelte';
  import SettingsView from './components/SettingsView.svelte';
  import StatsView from './components/StatsView.svelte';
  import TitleBar from './components/TitleBar.svelte';
  import TrackRow from './components/TrackRow.svelte';
  import WinterOverlay from './components/WinterOverlay.svelte';
  import { initBotGuardBridge } from './lib/botguard';
  import { getTranslations } from './lib/i18n';
  import { resolveAppIconUrl } from './lib/icons';
  import { formatArtists, formatListenDuration, formatMs, ipc, upgradeThumbUrl } from './lib/ipc';
  import { applyThemeTokens, extractSeedFromArtwork } from './lib/theme';
  import type {
    AccountSession,
    ArtistDetail,
    ClipDisplayMode,
    CloseBehavior,
    DownloadedTrack,
    EqSettings,
    HomePage,
    ListeningStats,
    LocalPlaylistSummary,
    LyricsData,
    LyricsProvider,
    LyricsSourceOption,
    PlaybackPositionPayload,
    PlaybackStatePayload,
    PlaylistDetail,
    SearchFilter,
    SearchPage,
    StartupResumeInfo,
    Track,
    UserPreferences,
    VideoClipInfo,
  } from './lib/types';

  type MainTab = 'home' | 'explore' | 'search' | 'library' | 'settings';
  type DetailView =
    | { kind: 'playlist'; title: string; data: PlaylistDetail | null; loading: boolean; error: string | null }
    | { kind: 'artist'; title: string; data: ArtistDetail | null; loading: boolean; error: string | null }
    | { kind: 'liked'; title: string; tracks: Track[]; loading: boolean }
    | { kind: 'history'; title: string; tracks: Track[]; loading: boolean }
    | { kind: 'downloads'; title: string; tracks: Track[]; loading: boolean }
    | { kind: 'localPlaylist'; id: string; title: string; tracks: Track[]; loading: boolean }
    | { kind: 'stats'; title: string; stats: ListeningStats | null; accountHistory: Track[]; loading: boolean };

  const defaultPrefs: UserPreferences = {
    language: 'RU',
    contentLanguage: 'ru',
    contentCountry: 'RU',
    themeMode: 'DARK',
    paletteSource: 'DYNAMIC_ALBUM_ART',
    customSeedHex: '#7C5CFF',
    surfaceStyle: 'MATERIAL3_EXPRESSIVE',
    appIcon: 'AUTO_THEME',
    windowMica: true,
    winterTheme: false,
    audioQuality: 'HIGH',
    volumeNormalization: true,
    crossfadeSeconds: 0,
    gaplessEnabled: true,
    outputDeviceName: null,
    downloadDir: null,
    downloadFormat: 'MP3',
    downloadSubfolders: true,
    downloadEmbedCover: true,
    lyricsOffsetMs: 0,
    whisperModel: 'small-q5_1',
    whisperLanguage: 'auto',
    lyricsSources: ['YTM', 'LRCLIB', 'NETEASE', 'LYRICS_OVH'],
    whisperAutoFallback: false,
    whisperUseVad: true,
    whisperVocalSeparation: false,
    whisperSmartModel: false,
    closeBehavior: 'ASK',
    closeToTray: false,
    launchAnimation: true,
    discordOrSmtc: true,
    cacheMaxMb: 512,
    cacheAudioMode: 'OFF',
    cacheLyrics: true,
    prefetchClips: false,
    cacheConfigured: false,
    autoplayRadio: true,
    eq: { enabled: false, preset: 'FLAT', bandsDb: [0, 0, 0, 0, 0], bassBoost: 0, reverbAmount: 0, spatialWidth: 0, speed: 1.0 },
    customEqPresets: [],
    proxy: { mode: 'SYSTEM', host: '', port: 8080, username: null, password: null },
  };

  let prefs = $state<UserPreferences>(defaultPrefs);
  let session = $state<AccountSession>({ cookieHeader: '' });
  let playback = $state<PlaybackStatePayload>({
    currentTrack: null,
    queue: [],
    currentIndex: -1,
    status: 'IDLE',
    positionMs: 0,
    durationMs: 0,
    volume: 1,
    isShuffleEnabled: false,
    repeatMode: 'OFF',
    activeStream: null,
    errorMessage: null,
    queueSource: null,
    sleepTimerEndEpochMs: null,
    sleepAfterTrack: false,
  });

  // Backend authoritative anchor + 60 FPS interpolated display clock (capped + buffering-aware)
  let anchorPosMs = $state(0);
  let anchorPerfMs = performance.now();
  let positionMs = $state(0);
  let durationMs = $state(0);
  let audioBuffering = $state(false);

  let outputDevices = $state<string[]>([]);
  let cacheSizeBytes = $state(0);
  let defaultDownloadDir = $state('');
  let downloadedTracks = $state<DownloadedTrack[]>([]);
  let downloadingIds = $state<Set<string>>(new Set());
  let dynamicSeed = $state<number | null>(null);

  let bootDone = $state(false);
  let showSplash = $state(true);
  let railExpanded = $state(false);
  let activeTab = $state<MainTab>('home');
  let detailStack = $state<DetailView[]>([]);
  let nowPlayingOpen = $state(false);
  let authOpen = $state(false);
  let closePromptOpen = $state(false);

  // Content states (cached across tabs)
  let homePage = $state<HomePage | null>(null);
  let homeLoading = $state(false);
  let homeError = $state<string | null>(null);

  let explorePage = $state<HomePage | null>(null);
  let exploreLoading = $state(false);
  let exploreError = $state<string | null>(null);

  let searchInput = $state('');
  let searchFilter = $state<SearchFilter>('ALL');
  let searchPage = $state<SearchPage | null>(null);
  let searchLoading = $state(false);
  let searchError = $state<string | null>(null);
  let searchSuggestions = $state<string[]>([]);
  let searchHistory = $state<string[]>([]);
  let searchInputEl = $state<HTMLInputElement | null>(null);

  let localPlaylists = $state<LocalPlaylistSummary[]>([]);
  let ytmLibrary = $state<HomePage | null>(null);
  let likedIds = $state<Set<string>>(new Set());
  let newPlaylistTitle = $state('');
  let creatingPlaylist = $state(false);

  let lyrics = $state<LyricsData | null>(null);
  let lyricsLoading = $state(false);
  let lyricsSources = $state<LyricsSourceOption[]>([]);
  let selectedLyricsProvider = $state<LyricsProvider>('AUTO');
  let lastLyricsTrackId = '';
  let lastArtworkUrl = '';

  let clipMode = $state<ClipDisplayMode>('artwork');
  let clipInfo = $state<VideoClipInfo | null>(null);
  let clipTrackId = $state<string | null>(null);
  let clipLoading = $state(false);
  let clipError = $state<string | null>(null);
  const clipCache = new Map<string, { info: VideoClipInfo | null; fetchedAt: number }>();
  const clipInflight = new Map<string, Promise<VideoClipInfo | null>>();
  const clipRetriedIds = new Set<string>();
  let liveEq = $state<EqSettings | null>(null);
  let activeClipReqId = '';
  let bgVideoEl = $state<HTMLVideoElement | null>(null);
  let bgVideoReady = $state(false);
  let bgLastSyncMs = 0;

  let farewellActive = $state(false);
  let resumePopup = $state<StartupResumeInfo | null>(null);
  let resumeTab = $state<'local' | 'remote'>('local');
  let statsSummary = $state<ListeningStats | null>(null);
  let likedTracksCache = $state<Track[]>([]);

  let railNavEl = $state<HTMLElement | null>(null);
  let railBtnEls = $state<Record<string, HTMLButtonElement | null>>({});
  let railPillTop = $state(0);
  let railPillHeight = $state(40);
  let railPillWidth = $state(56);
  let railPillLeft = $state(11);
  let railPillReady = $state(false);
  let railPillTraveling = $state(false);
  let railTravelTimer: number | undefined;

  function updateRailPill(animateTravel = true) {
    if (topDetail) {
      railPillReady = false;
      return;
    }
    const btn = railBtnEls[activeTab];
    if (!btn || !railNavEl) return;
    const navRect = railNavEl.getBoundingClientRect();
    const pillEl = btn.querySelector<HTMLElement>('.rail-pill');
    const targetRect = (railExpanded ? btn : (pillEl ?? btn)).getBoundingClientRect();
    const nextTop = targetRect.top - navRect.top;
    const nextLeft = targetRect.left - navRect.left;
    const nextW = targetRect.width;
    const nextH = targetRect.height;
    if (animateTravel && railPillReady && Math.abs(nextTop - railPillTop) > 4) {
      railPillTraveling = true;
      if (railTravelTimer) clearTimeout(railTravelTimer);
      railTravelTimer = window.setTimeout(() => {
        railPillTraveling = false;
      }, 280);
    }
    railPillTop = nextTop;
    railPillLeft = nextLeft;
    railPillWidth = nextW;
    railPillHeight = nextH;
    railPillReady = true;
  }

  $effect(() => {
    void activeTab;
    void topDetail;
    void railExpanded;
    const raf = requestAnimationFrame(() => updateRailPill(true));
    return () => cancelAnimationFrame(raf);
  });

  $effect(() => {
    const nav = railNavEl;
    if (!nav) return;
    const syncPos = () => requestAnimationFrame(() => updateRailPill(false));
    const ro = new ResizeObserver(syncPos);
    ro.observe(nav);
    nav.addEventListener('transitionend', syncPos);
    return () => {
      ro.disconnect();
      nav.removeEventListener('transitionend', syncPos);
    };
  });

  const t = $derived(getTranslations(prefs.language));
  const resolvedIconUrl = $derived(resolveAppIconUrl(prefs));
  const welcomeGreeting = $derived.by(() => {
    const nick = session.accountName || session.accountHandle || '';
    return nick ? t.greetingHello.replace('{name}', nick) : t.greetingGuest;
  });
  const downloadedIdSet = $derived(new Set(downloadedTracks.map((d) => d.track.id)));
  const effectivePlayback = $derived<PlaybackStatePayload>({
    ...playback,
    currentTrack: playback.currentTrack ? withEffectiveLike(playback.currentTrack) : null,
    queue: playback.queue.map(withEffectiveLike),
  });
  const topDetail = $derived(detailStack.length > 0 ? detailStack[detailStack.length - 1] : null);
  const stageKey = $derived(
    topDetail
      ? `detail-${detailStack.length}-${topDetail.kind}-${topDetail.title}`
      : `tab-${activeTab}`,
  );

  function syncClockAnchor(pos: number, dur?: number, buffering = false) {
    anchorPosMs = pos;
    anchorPerfMs = performance.now();
    positionMs = pos;
    audioBuffering = buffering;
    if (dur !== undefined && dur > 0) durationMs = dur;
  }

  $effect(() => {
    const tr = playback.currentTrack;
    const streamDur = playback.activeStream?.durationMs ?? 0;
    const trDur = (tr?.durationSeconds ?? 0) * 1000;
    if (playback.durationMs > 0) {
      durationMs = playback.durationMs;
    } else if (streamDur > 0) {
      durationMs = streamDur;
    } else if (trDur > 0) {
      durationMs = trDur;
    } else if (!tr) {
      durationMs = 0;
    }
  });

  $effect(() => {
    applyThemeTokens(prefs, dynamicSeed);
  });

  $effect(() => {
    const thumb = upgradeThumbUrl(playback.currentTrack?.thumbnailUrl) ?? '';
    if (thumb === lastArtworkUrl) return;
    lastArtworkUrl = thumb;
    if (!thumb) {
      dynamicSeed = null;
      return;
    }
    void extractSeedFromArtwork(thumb).then((seed) => {
      if (lastArtworkUrl === thumb && seed !== null) {
        dynamicSeed = seed;
      }
    });
  });

  function refreshLyricsSourcesFor(trackId: string) {
    void ipc
      .getLyricsSources(trackId)
      .then((list) => {
        if (lastLyricsTrackId === trackId) lyricsSources = list;
      })
      .catch(() => {});
  }

  function loadLyricsForTrack(
    cur: Track,
    forceRefresh = false,
    provider: LyricsProvider = 'AUTO',
  ) {
    lastLyricsTrackId = cur.id;
    selectedLyricsProvider = provider;
    lyricsLoading = true;
    if (!forceRefresh) lyrics = null;
    void ipc
      .getLyrics(cur, forceRefresh, provider)
      .then((res) => {
        if (lastLyricsTrackId !== cur.id) return;
        lyrics = res;
        refreshLyricsSourcesFor(cur.id);
      })
      .finally(() => {
        if (lastLyricsTrackId === cur.id) lyricsLoading = false;
      });
  }

  $effect(() => {
    const cur = playback.currentTrack;
    if (!cur || cur.id === lastLyricsTrackId) return;
    loadLyricsForTrack(cur, false);
  });

  const currentTrackId = $derived(playback.currentTrack?.id ?? null);

  async function resolveClipForTrack(
    trackId: string,
    silentPrefetch: boolean,
    forceRefresh = false,
  ) {
    const cached = !forceRefresh ? clipCache.get(trackId) : undefined;
    if (cached && Date.now() - cached.fetchedAt < 20 * 60_000) {
      if (!silentPrefetch && playback.currentTrack?.id === trackId) {
        activeClipReqId = trackId;
        clipInfo = cached.info;
        clipTrackId = cached.info ? trackId : null;
        clipLoading = false;
        clipError = cached.info ? null : t.noClipHint;
      }
      return;
    }
    if (forceRefresh) {
      clipCache.delete(trackId);
      clipInflight.delete(trackId);
    }

    if (!silentPrefetch) {
      activeClipReqId = trackId;
      clipLoading = true;
      clipError = null;
      if (clipTrackId !== trackId) {
        clipInfo = null;
        clipTrackId = null;
      }
    }

    let reqPromise = clipInflight.get(trackId);
    if (!reqPromise) {
      reqPromise = ipc
        .getVideoClipUrl(trackId, forceRefresh)
        .then((info) => {
          if (!info?.streamUrl) return null;
          const finalInfo = forceRefresh
            ? {
                ...info,
                streamUrl: `${info.streamUrl}${info.streamUrl.includes('?') ? '&' : '?'}r=${Date.now()}`,
              }
            : info;
          clipCache.set(trackId, { info: finalInfo, fetchedAt: Date.now() });
          return finalInfo;
        })
        .finally(() => {
          if (clipInflight.get(trackId) === reqPromise) {
            clipInflight.delete(trackId);
          }
        });
      clipInflight.set(trackId, reqPromise);
    }

    try {
      const finalInfo = await reqPromise;
      if (finalInfo) {
        clipCache.set(trackId, { info: finalInfo, fetchedAt: Date.now() });
        if (!silentPrefetch && activeClipReqId === trackId && playback.currentTrack?.id === trackId) {
          clipInfo = finalInfo;
          clipTrackId = trackId;
          clipError = null;
        }
      } else {
        clipCache.set(trackId, { info: null, fetchedAt: Date.now() });
        if (!silentPrefetch && activeClipReqId === trackId && playback.currentTrack?.id === trackId) {
          clipInfo = null;
          clipTrackId = null;
          clipError = t.noClipHint;
        }
      }
    } catch (err) {
      const msg = String(err);
      if (msg.includes('NO_CLIP_AVAILABLE')) {
        clipCache.set(trackId, { info: null, fetchedAt: Date.now() });
      }
      if (!silentPrefetch && activeClipReqId === trackId && playback.currentTrack?.id === trackId) {
        clipInfo = null;
        clipTrackId = null;
        clipError = msg.includes('NO_CLIP_AVAILABLE') ? t.noClipHint : (msg || t.videoUnavailable);
      }
    } finally {
      if (!silentPrefetch && activeClipReqId === trackId) {
        clipLoading = false;
      }
    }
  }

  function handleClipVideoError(trackId: string) {
    clipCache.delete(trackId);
    clipInflight.delete(trackId);
    if (!clipRetriedIds.has(trackId)) {
      clipRetriedIds.add(trackId);
      void resolveClipForTrack(trackId, false, true);
      return;
    }
    if (playback.currentTrack?.id === trackId) {
      clipInfo = null;
      clipTrackId = null;
      clipLoading = false;
      clipError = t.videoUnavailable;
    }
  }

  $effect(() => {
    const curId = currentTrackId;
    const mode = clipMode;
    const shouldPrefetch = prefs.prefetchClips;

    if (!curId) {
      activeClipReqId = '';
      clipInfo = null;
      clipTrackId = null;
      clipLoading = false;
      clipError = null;
      return;
    }

    if (mode !== 'artwork') {
      if (clipTrackId !== curId || (!clipInfo?.streamUrl && !clipLoading)) {
        void resolveClipForTrack(curId, false);
      }
      return;
    }

    if (clipTrackId !== curId) {
      clipInfo = null;
      clipTrackId = null;
      clipError = null;
      clipLoading = false;
    }

    if (!shouldPrefetch) {
      return;
    }
    // Prefetch video stream metadata quietly in background only when enabled in cache preferences.
    const timer = window.setTimeout(() => {
      if (playback.currentTrack?.id === curId) {
        void resolveClipForTrack(curId, true);
      }
    }, 450);
    return () => clearTimeout(timer);
  });

  $effect(() => {
    const activeUrl = clipMode === 'background' ? (clipInfo?.streamUrl ?? null) : null;
    bgVideoReady = false;
    if (!activeUrl) {
      return;
    }
    if (bgVideoEl && !bgVideoEl.seeking && bgVideoEl.readyState >= 2) {
      bgVideoReady = true;
    }
  });

  $effect(() => {
    if (clipMode !== 'background' || !bgVideoEl || !clipInfo?.streamUrl) return;
    const playing = playback.status === 'PLAYING';
    if (playing) {
      if (bgVideoEl.paused && bgVideoEl.readyState >= 2) {
        void bgVideoEl.play().catch(() => {});
      }
    } else if (!bgVideoEl.paused) {
      bgVideoEl.pause();
    }
    const now = performance.now();
    if (
      bgVideoEl.readyState >= 1 &&
      Math.abs(bgVideoEl.currentTime * 1000 - positionMs) > 450 &&
      now - bgLastSyncMs > 380
    ) {
      bgLastSyncMs = now;
      bgVideoEl.currentTime = Math.max(0, positionMs / 1000);
    }
  });

  // 60 FPS clock interpolation while PLAYING (frozen during buffer underruns)
  $effect(() => {
    if (playback.status !== 'PLAYING' || audioBuffering) {
      positionMs = anchorPosMs;
      return;
    }
    let rafId = 0;
    const step = () => {
      const elapsed = Math.min(800, Math.max(0, performance.now() - anchorPerfMs));
      const speed = Math.max(0.5, Math.min(2.0, prefs.eq?.speed ?? 1.0));
      const cap = durationMs > 0 ? durationMs : Number.MAX_SAFE_INTEGER;
      positionMs = Math.min(cap, anchorPosMs + elapsed * speed);
      rafId = requestAnimationFrame(step);
    };
    rafId = requestAnimationFrame(step);
    return () => cancelAnimationFrame(rafId);
  });

  onMount(() => {
    const unlisteners: UnlistenFn[] = [];

    const boot = async () => {
      const [, bs] = await Promise.all([initBotGuardBridge(), ipc.getBootstrapState()]);
      prefs = bs.preferences;
      session = bs.session;
      playback = bs.playbackState;
      syncClockAnchor(bs.playbackState.positionMs, bs.playbackState.durationMs);
      outputDevices = bs.outputDevices;
      cacheSizeBytes = bs.cacheSizeBytes;
      defaultDownloadDir = bs.defaultDownloadDir;
      bootDone = true;

      if (!prefs.launchAnimation) {
        showSplash = false;
      } else {
        setTimeout(() => (showSplash = false), 220);
      }

      void loadHome(true);
      void refreshLibraryMeta();
      void ipc.getSearchHistory().then((h) => (searchHistory = h));
      void ipc.listAudioDevices().then((devs) => (outputDevices = devs));
      void ipc.getCacheSizeBytes().then((bytes) => (cacheSizeBytes = bytes));

      void ipc.getStartupResumeInfo().then((info) => {
        if (!playback.currentTrack && (info.lastLocal || info.accountRecent)) {
          resumePopup = info;
          resumeTab = info.lastLocal ? 'local' : 'remote';
          setTimeout(() => {
            resumePopup = null;
          }, 12000);
        }
      }).catch(() => {});
    };

    void boot();

    void listen<PlaybackStatePayload>('flopy://playback-state', (e) => {
      playback = e.payload;
      syncClockAnchor(e.payload.positionMs, e.payload.durationMs, false);
    }).then((u) => unlisteners.push(u));

    void listen<PlaybackPositionPayload>('flopy://playback-pos', (e) => {
      syncClockAnchor(e.payload.positionMs, e.payload.durationMs, Boolean(e.payload.isBuffering));
    }).then((u) => unlisteners.push(u));

    void listen<AccountSession>('flopy://session-updated', (e) => {
      session = e.payload;
      authOpen = false;
      void loadHome(true);
      void refreshLibraryMeta();
    }).then((u) => unlisteners.push(u));

    void listen<DownloadedTrack[]>('flopy://downloads-updated', (e) => {
      if (Array.isArray(e.payload)) {
        downloadedTracks = e.payload;
        detailStack = detailStack.map((item) =>
          item.kind === 'downloads'
            ? { ...item, tracks: e.payload.map((d) => d.track), loading: false }
            : item,
        );
      }
    }).then((u) => unlisteners.push(u));

    void listen('flopy://close-requested', () => {
      closePromptOpen = true;
    }).then((u) => unlisteners.push(u));

    void listen('flopy://app-exiting', () => {
      farewellActive = true;
      setTimeout(() => {
        void ipc.finalizeExit();
      }, 620);
    }).then((u) => unlisteners.push(u));

    void listen<UserPreferences>('flopy://prefs-updated', (e) => {
      if (e.payload) {
        prefs = e.payload;
      }
    }).then((u) => unlisteners.push(u));

    void listen('flopy://sync-bundle-applied', () => {
      void refreshLibraryMeta();
    }).then((u) => unlisteners.push(u));

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        openSearchTab();
      } else if (e.altKey && e.key === 'ArrowLeft' && detailStack.length > 0) {
        e.preventDefault();
        popDetail();
      } else if (
        e.code === 'Space' &&
        !['INPUT', 'TEXTAREA', 'SELECT'].includes((document.activeElement?.tagName ?? '').toUpperCase())
      ) {
        if (playback.currentTrack) {
          e.preventDefault();
          void ipc.togglePlayPause();
        }
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      for (const u of unlisteners) u();
    };
  });

  async function loadHome(reset: boolean) {
    if (homeLoading) return;
    homeLoading = true;
    homeError = null;
    try {
      const next = await ipc.getHome(reset ? null : homePage?.continuation ?? null);
      if (reset || !homePage) {
        homePage = next;
      } else {
        homePage = {
          sections: [...homePage.sections, ...next.sections],
          continuation: next.continuation,
        };
      }
    } catch (err) {
      homeError = String(err);
    } finally {
      homeLoading = false;
    }
  }

  async function loadExplore() {
    if (exploreLoading) return;
    exploreLoading = true;
    exploreError = null;
    try {
      explorePage = await ipc.getExplore();
    } catch (err) {
      exploreError = String(err);
    } finally {
      exploreLoading = false;
    }
  }

  function statsWindowBounds() {
    const now = new Date();
    const dayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
    const weekStart = dayStart - 6 * 86_400_000;
    const monthStart = dayStart - 29 * 86_400_000;
    return { dayStart, weekStart, monthStart };
  }

  async function refreshLibraryMeta() {
    try {
      const { dayStart, weekStart, monthStart } = statsWindowBounds();
      const [pls, liked, ytm, dls, st] = await Promise.all([
        ipc.getLocalPlaylists(),
        ipc.getLikedSongs(),
        ipc.getLibraryPlaylists(),
        ipc.getDownloadedTracks(),
        ipc.getListeningStats(dayStart, weekStart, monthStart),
      ]);
      localPlaylists = pls;
      likedTracksCache = liked;
      likedIds = new Set(liked.map((x) => x.id));
      ytmLibrary = ytm;
      downloadedTracks = dls;
      statsSummary = st;
    } catch {
      // Non-fatal while offline
    }
  }

  function selectTab(tab: MainTab) {
    activeTab = tab;
    detailStack = [];
    nowPlayingOpen = false;
    if (tab === 'explore' && !explorePage && !exploreLoading) {
      void loadExplore();
    } else if (tab === 'library') {
      void refreshLibraryMeta();
    } else if (tab === 'settings') {
      void ipc.getCacheSizeBytes().then((bytes) => (cacheSizeBytes = bytes));
    }
  }

  function openSearchTab() {
    activeTab = 'search';
    detailStack = [];
    nowPlayingOpen = false;
    setTimeout(() => searchInputEl?.focus(), 60);
  }

  function popDetail() {
    detailStack = detailStack.slice(0, -1);
  }

  async function openPlaylistOrAlbum(browseId: string, titleHint = '') {
    nowPlayingOpen = false;
    const entry: DetailView = {
      kind: 'playlist',
      title: titleHint,
      data: null,
      loading: true,
      error: null,
    };
    detailStack = [...detailStack, entry];
    const idx = detailStack.length - 1;
    try {
      const detail = await ipc.getPlaylist(browseId);
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'playlist'
          ? { ...item, title: detail.title, data: detail, loading: false }
          : item,
      );
    } catch (err) {
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'playlist'
          ? { ...item, loading: false, error: String(err) }
          : item,
      );
    }
  }

  async function openArtist(
    browseId: string | null,
    titleHint = '',
    trackId?: string,
    trackTitle?: string,
  ) {
    nowPlayingOpen = false;
    let resolvedId = browseId;
    const cleanName = titleHint.trim();
    if (!resolvedId) {
      if (!cleanName || cleanName === 'Unknown Artist') return;
      resolvedId = await ipc
        .resolveArtistByName(cleanName, trackId ?? null, trackTitle ?? null)
        .catch(() => null);
      if (!resolvedId) return;
    }
    const entry: DetailView = {
      kind: 'artist',
      title: cleanName,
      data: null,
      loading: true,
      error: null,
    };
    detailStack = [...detailStack, entry];
    const idx = detailStack.length - 1;
    try {
      const detail = await ipc.getArtist(resolvedId);
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'artist'
          ? { ...item, title: detail.name, data: detail, loading: false }
          : item,
      );
    } catch (err) {
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'artist'
          ? { ...item, loading: false, error: String(err) }
          : item,
      );
    }
  }

  async function openLikedCollection() {
    detailStack = [...detailStack, { kind: 'liked', title: t.likedSongs, tracks: [], loading: true }];
    const idx = detailStack.length - 1;
    const tracks = await ipc.getLikedSongs();
    detailStack = detailStack.map((item, i) =>
      i === idx && item.kind === 'liked' ? { ...item, tracks, loading: false } : item,
    );
  }

  async function openHistoryCollection() {
    detailStack = [...detailStack, { kind: 'history', title: t.recentHistory, tracks: [], loading: true }];
    const idx = detailStack.length - 1;
    const tracks = await ipc.getHistory();
    detailStack = detailStack.map((item, i) =>
      i === idx && item.kind === 'history' ? { ...item, tracks, loading: false } : item,
    );
  }

  async function openDownloadsCollection() {
    detailStack = [
      ...detailStack,
      { kind: 'downloads', title: t.downloadsTitle, tracks: downloadedTracks.map((d) => d.track), loading: true },
    ];
    const idx = detailStack.length - 1;
    const rows = await ipc.getDownloadedTracks();
    downloadedTracks = rows;
    detailStack = detailStack.map((item, i) =>
      i === idx && item.kind === 'downloads'
        ? { ...item, tracks: rows.map((d) => d.track), loading: false }
        : item,
    );
  }

  async function openLocalPlaylist(pl: LocalPlaylistSummary) {
    detailStack = [
      ...detailStack,
      { kind: 'localPlaylist', id: pl.id, title: pl.title, tracks: [], loading: true },
    ];
    const idx = detailStack.length - 1;
    const tracks = await ipc.getLocalPlaylistTracks(pl.id);
    detailStack = detailStack.map((item, i) =>
      i === idx && item.kind === 'localPlaylist' ? { ...item, tracks, loading: false } : item,
    );
  }

  async function openStatsView() {
    detailStack = [
      ...detailStack,
      { kind: 'stats', title: t.stats.title, stats: statsSummary, accountHistory: [], loading: true },
    ];
    const idx = detailStack.length - 1;
    const { dayStart, weekStart, monthStart } = statsWindowBounds();
    try {
      const [stats, accountHistory] = await Promise.all([
        ipc.getListeningStats(dayStart, weekStart, monthStart),
        ipc.getAccountHistory().catch(() => [] as Track[]),
      ]);
      statsSummary = stats;
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'stats'
          ? { ...item, stats, accountHistory, loading: false }
          : item,
      );
    } catch {
      detailStack = detailStack.map((item, i) =>
        i === idx && item.kind === 'stats' ? { ...item, loading: false } : item,
      );
    }
  }

  let suggestDebounce: number | undefined;
  let searchFocused = $state(false);
  function onSearchQueryInput(val: string) {
    searchInput = val;
    if (suggestDebounce) clearTimeout(suggestDebounce);
    if (!val.trim()) {
      searchSuggestions = [];
      return;
    }
    suggestDebounce = window.setTimeout(async () => {
      const targetQuery = val;
      try {
        const res = await ipc.getSearchSuggestions(targetQuery);
        if (searchFocused && searchInput === targetQuery && !searchLoading) {
          searchSuggestions = res;
        }
      } catch {
        searchSuggestions = [];
      }
    }, 220);
  }

  async function runSearch(query = searchInput, filter = searchFilter, append = false) {
    const q = query.trim();
    if (!q) return;
    if (suggestDebounce) clearTimeout(suggestDebounce);
    searchFocused = false;
    searchInput = q;
    searchSuggestions = [];
    searchLoading = true;
    searchError = null;
    try {
      const res = await ipc.getSearch(q, filter, append ? searchPage?.continuation ?? null : null);
      if (append && searchPage) {
        searchPage = {
          sections: [...searchPage.sections, ...res.sections],
          items: [...searchPage.items, ...res.items],
          continuation: res.continuation,
        };
      } else {
        searchPage = res;
      }
      searchHistory = await ipc.getSearchHistory();
    } catch (err) {
      searchError = String(err);
    } finally {
      searchLoading = false;
    }
  }

  function withEffectiveLike(tr: Track): Track {
    return {
      ...tr,
      likeStatus: likedIds.has(tr.id) ? 'LIKE' : 'NONE',
    };
  }

  async function handleToggleLike(tr: Track) {
    const targetLiked = !likedIds.has(tr.id);
    const optimistic = new Set(likedIds);
    if (targetLiked) optimistic.add(tr.id);
    else optimistic.delete(tr.id);
    likedIds = optimistic;

    try {
      const confirmed = await ipc.setLikeTrack(tr, targetLiked);
      if (confirmed !== targetLiked) {
        const synced = new Set(likedIds);
        if (confirmed) synced.add(tr.id);
        else synced.delete(tr.id);
        likedIds = synced;
      }
    } catch {
      const reverted = new Set(likedIds);
      if (targetLiked) reverted.delete(tr.id);
      else reverted.add(tr.id);
      likedIds = reverted;
    }
  }

  async function handleDownloadTrack(tr: Track) {
    if (downloadingIds.has(tr.id)) return;
    const nextSpin = new Set(downloadingIds);
    nextSpin.add(tr.id);
    downloadingIds = nextSpin;
    try {
      await ipc.downloadTrack(tr);
      downloadedTracks = await ipc.getDownloadedTracks();
    } finally {
      const doneSpin = new Set(downloadingIds);
      doneSpin.delete(tr.id);
      downloadingIds = doneSpin;
    }
  }

  async function handleDeleteDownload(tr: Track) {
    await ipc.deleteDownloadedTrack(tr.id);
    downloadedTracks = await ipc.getDownloadedTracks();
  }

  async function handleCreatePlaylist() {
    const title = newPlaylistTitle.trim();
    if (!title) return;
    await ipc.createLocalPlaylist(title);
    newPlaylistTitle = '';
    creatingPlaylist = false;
    await refreshLibraryMeta();
  }

  let prefsSaveSeq = 0;
  async function handleUpdatePrefs(next: UserPreferences) {
    const seq = ++prefsSaveSeq;
    const prevLang = prefs.contentLanguage;
    const prevCountry = prefs.contentCountry;
    prefs = next;
    liveEq = null;
    const saved = await ipc.savePreferences(next);
    if (seq === prefsSaveSeq) {
      prefs = saved;
    }
    if (saved.contentLanguage !== prevLang || saved.contentCountry !== prevCountry) {
      void loadHome(true);
      if (explorePage) void loadExplore();
    }
  }

  async function handleResolveClose(behavior: CloseBehavior, remember: boolean) {
    closePromptOpen = false;
    if (behavior === 'EXIT') {
      farewellActive = true;
      await new Promise((r) => setTimeout(r, 620));
    }
    const updated = await ipc.resolveClosePrompt(behavior, remember);
    prefs = updated;
  }
</script>

<div class="app-shell" class:bg-clip-on={clipMode === 'background' && bgVideoReady && Boolean(clipInfo?.streamUrl)}>
  <div class="ambient-aura"></div>
  <div class="ambient-orb-secondary"></div>

  {#if clipMode === 'background' && clipInfo?.streamUrl}
    {@const boundTrackId = clipTrackId ?? playback.currentTrack?.id ?? null}
    <div
      class="bg-video-stage"
      class:ready={bgVideoReady}
      class:browsing={!nowPlayingOpen}
      aria-hidden="true"
    >
      {#key clipInfo.streamUrl}
        <!-- svelte-ignore a11y_media_has_caption -->
        <video
          bind:this={bgVideoEl}
          src={clipInfo.streamUrl}
          muted
          loop
          playsinline
          preload="auto"
          onloadedmetadata={() => {
            bgVideoReady = false;
            if (bgVideoEl) {
              bgVideoEl.currentTime = Math.max(0, positionMs / 1000);
            }
          }}
          onseeked={() => {
            if (bgVideoEl && bgVideoEl.readyState >= 2) {
              bgVideoReady = true;
            }
          }}
          onplaying={() => {
            if (bgVideoEl && !bgVideoEl.seeking && bgVideoEl.readyState >= 2) {
              bgVideoReady = true;
            }
          }}
          oncanplay={() => {
            if (bgVideoEl && !bgVideoEl.seeking && bgVideoEl.readyState >= 2) {
              bgVideoReady = true;
            }
            if (bgVideoEl && playback.status === 'PLAYING') {
              void bgVideoEl.play().catch(() => {});
            }
          }}
          onerror={() => {
            bgVideoReady = false;
            if (boundTrackId) handleClipVideoError(boundTrackId);
          }}
        ></video>
      {/key}
      <div class="bg-video-scrim" class:browsing={!nowPlayingOpen}></div>
    </div>
  {/if}

  <WinterOverlay enabled={prefs.winterTheme} />
  <CustomCursorOverlay enabled={Boolean(prefs.customCursor)} />

  <TitleBar
    {t}
    {session}
    canGoBack={detailStack.length > 0 || nowPlayingOpen}
    winterTheme={prefs.winterTheme}
    appIconSrc={resolvedIconUrl}
    onBack={() => (nowPlayingOpen ? (nowPlayingOpen = false) : popDetail())}
    onOpenSearch={openSearchTab}
    onOpenAuth={() => (authOpen = true)}
    onToggleWinter={() => void handleUpdatePrefs({ ...prefs, winterTheme: !prefs.winterTheme })}
  />

  <div class="workspace" class:occluded={nowPlayingOpen}>
    <nav class="nav-rail surface-chrome" class:expanded={railExpanded} bind:this={railNavEl}>
      {#if railPillReady}
        <div
          class="rail-sliding-pill"
          class:traveling={railPillTraveling}
          style="transform: translate3d({railPillLeft}px, {railPillTop}px, 0); width: {railPillWidth}px; height: {railPillHeight}px;"
          aria-hidden="true"
        ></div>
      {/if}
      <button
        class="rail-toggle icon-btn"
        onclick={() => (railExpanded = !railExpanded)}
        title="Menu"
      >
        <Icon name="menu" size={19} />
      </button>

      <div class="rail-items">
        {#each [
          ['home', t.home, 'home'],
          ['explore', t.explore, 'explore'],
          ['search', t.search, 'search'],
          ['library', t.library, 'library'],
        ] as [id, label, ic]}
          {@const isSelected = activeTab === id && !topDetail}
          <button
            bind:this={railBtnEls[id]}
            class="rail-btn"
            class:selected={isSelected}
            onclick={() => selectTab(id as MainTab)}
            title={label}
          >
            <span class="rail-pill">
              <Icon name={ic as 'home'} size={21} filled={isSelected} />
            </span>
            <span class="rail-lbl line-clamp-1">{label}</span>
          </button>
        {/each}
      </div>

      <div class="rail-pl-section" class:visible={railExpanded && localPlaylists.length > 0}>
        <div class="rail-divider"></div>
        <div class="rail-pl-list scroll-y">
          {#each localPlaylists as pl (pl.id)}
            <button class="rail-pl-btn" onclick={() => openLocalPlaylist(pl)}>
              <Icon name="musicNote" size={15} />
              <span class="line-clamp-1">{pl.title}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="rail-footer">
        <button
          bind:this={railBtnEls['settings']}
          class="rail-btn"
          class:selected={activeTab === 'settings' && !topDetail}
          onclick={() => selectTab('settings')}
          title={t.settings}
        >
          <span class="rail-pill"><Icon name="settings" size={21} filled={activeTab === 'settings' && !topDetail} /></span>
          <span class="rail-lbl line-clamp-1">{t.settings}</span>
        </button>
      </div>
    </nav>

    <main class="main-stage">
      {#if playback.status === 'ERROR' && playback.errorMessage}
        <div class="err-toast" transition:fly={{ y: -12, duration: 200 }}>
          <span>{playback.errorMessage}</span>
        </div>
      {/if}

      <div class="stage-stack">
      {#key stageKey}
        <div
          class="stage-pane"
          in:fly={{ y: 16, duration: 280, opacity: 0, easing: quintOut }}
          out:fade={{ duration: 140 }}
        >
          {#if topDetail}
            <div class="detail-view scroll-y">
              {#if topDetail.kind === 'playlist'}
                {#if topDetail.loading}
                  <div class="state-center"><span class="spinner"></span></div>
                {:else if topDetail.error}
                  <div class="state-center err">{topDetail.error}</div>
                {:else if topDetail.data}
                  <div class="hero-header surface-tonal">
                    {#if upgradeThumbUrl(topDetail.data.thumbnailUrl)}
                      <img class="hero-art" src={upgradeThumbUrl(topDetail.data.thumbnailUrl)} alt={topDetail.data.title} />
                    {/if}
                    <div class="hero-info">
                      <h1>{topDetail.data.title}</h1>
                      {#if topDetail.data.artists && topDetail.data.artists.length > 0}
                        <div class="hero-artists">
                          {#each topDetail.data.artists as art, i}
                            {#if i > 0}<span class="sep">·</span>{/if}
                            <button
                              class="hero-artist-btn"
                              onclick={() => void openArtist(art.id ?? null, art.name)}
                            >
                              {art.name}
                            </button>
                          {/each}
                        </div>
                      {/if}
                      {#if topDetail.data.subtitle}
                        <p class="hero-sub">{topDetail.data.subtitle}</p>
                      {/if}
                      {#if topDetail.data.tracks.length > 0}
                        <div class="hero-actions">
                          <button
                            class="btn-filled"
                            onclick={() =>
                              topDetail.data && ipc.playTrack(topDetail.data.tracks[0], topDetail.data.tracks)}
                          >
                            <Icon name="play" size={16} />
                            <span>{t.playAll}</span>
                          </button>
                          <span class="muted-count">
                            {topDetail.data.tracks.length} {t.tracksCount}
                          </span>
                        </div>
                      {/if}
                    </div>
                  </div>
                  <div class="track-list">
                    {#each topDetail.data.tracks as track, idx (`${track.id}-${idx}`)}
                      <TrackRow
                        track={withEffectiveLike(track)}
                        index={idx}
                        isActive={playback.currentTrack?.id === track.id}
                        isPlaying={playback.status === 'PLAYING'}
                        isDownloaded={downloadedIdSet.has(track.id)}
                        isDownloading={downloadingIds.has(track.id)}
                        {t}
                        {localPlaylists}
                        onPlay={() =>
                          topDetail.data && ipc.playTrack(track, topDetail.data.tracks)}
                        onPlayNext={() => ipc.playNextInQueue(track)}
                        onAddToQueue={() => ipc.addToQueueEnd(track)}
                        onToggleLike={() => handleToggleLike(track)}
                        onDownload={() => void handleDownloadTrack(track)}
                        onDeleteDownload={() => void handleDeleteDownload(track)}
                        onAddToPlaylist={(plId) => ipc.addTrackToLocalPlaylist(plId, track)}
                        onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
                      />
                    {/each}
                  </div>
                {/if}
              {:else if topDetail.kind === 'artist'}
                {#if topDetail.loading}
                  <div class="state-center"><span class="spinner"></span></div>
                {:else if topDetail.error}
                  <div class="state-center err">{topDetail.error}</div>
                {:else if topDetail.data}
                  <div class="hero-header surface-tonal">
                    {#if upgradeThumbUrl(topDetail.data.thumbnailUrl)}
                      <img class="hero-art round" src={upgradeThumbUrl(topDetail.data.thumbnailUrl)} alt={topDetail.data.name} />
                    {/if}
                    <div class="hero-info">
                      <h1>{topDetail.data.name}</h1>
                      {#if topDetail.data.subscriberText}
                        <p class="hero-sub">{topDetail.data.subscriberText}</p>
                      {/if}
                      {#if topDetail.data.description}
                        <p class="hero-desc line-clamp-2">{topDetail.data.description}</p>
                      {/if}
                    </div>
                  </div>
                  {#each topDetail.data.sections as sec}
                    {@const songs = sec.items.filter((x) => x.kind === 'song').map((x) => x.track)}
                    {#if songs.length === sec.items.length && songs.length > 0}
                      <section class="shelf">
                        <div class="shelf-head"><h3>{sec.title}</h3></div>
                        <div class="track-list">
                          {#each songs as tr, idx (`${tr.id}-${idx}`)}
                            <TrackRow
                              track={withEffectiveLike(tr)}
                              index={idx}
                              isActive={playback.currentTrack?.id === tr.id}
                              isPlaying={playback.status === 'PLAYING'}
                              isDownloaded={downloadedIdSet.has(tr.id)}
                              isDownloading={downloadingIds.has(tr.id)}
                              {t}
                              {localPlaylists}
                              onPlay={() => ipc.playTrack(tr, songs)}
                              onPlayNext={() => ipc.playNextInQueue(tr)}
                              onAddToQueue={() => ipc.addToQueueEnd(tr)}
                              onToggleLike={() => handleToggleLike(tr)}
                              onDownload={() => void handleDownloadTrack(tr)}
                              onDeleteDownload={() => void handleDeleteDownload(tr)}
                              onAddToPlaylist={(plId) => ipc.addTrackToLocalPlaylist(plId, tr)}
                              onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
                            />
                          {/each}
                        </div>
                      </section>
                    {:else}
                      <MediaShelf
                        section={sec}
                        onPlayTrack={(tr) => ipc.playTrack(tr, [tr])}
                        onOpenAlbum={(id) => openPlaylistOrAlbum(id)}
                        onOpenPlaylist={(id) => openPlaylistOrAlbum(id)}
                        onOpenArtist={(id) => void openArtist(id)}
                      />
                    {/if}
                  {/each}
                {/if}
              {:else if topDetail.kind === 'stats'}
                <StatsView
                  stats={topDetail.stats}
                  accountHistory={topDetail.accountHistory}
                  loading={topDetail.loading}
                  lang={prefs.language}
                  {t}
                  activeTrackId={playback.currentTrack?.id ?? null}
                  isPlaying={playback.status === 'PLAYING'}
                  {downloadedIdSet}
                  {downloadingIds}
                  {localPlaylists}
                  {withEffectiveLike}
                  onPlayTrack={(tr, q) => ipc.playTrack(tr, q)}
                  onPlayNext={(tr) => ipc.playNextInQueue(tr)}
                  onAddToQueue={(tr) => ipc.addToQueueEnd(tr)}
                  onToggleLike={(tr) => handleToggleLike(tr)}
                  onDownload={(tr) => void handleDownloadTrack(tr)}
                  onDeleteDownload={(tr) => void handleDeleteDownload(tr)}
                  onAddToPlaylist={(plId, tr) => ipc.addTrackToLocalPlaylist(plId, tr)}
                  onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
                />
              {:else}
                <div class="hero-header surface-tonal">
                  <div class="hero-info">
                    <h1>{topDetail.title}</h1>
                    <div class="hero-actions">
                      {#if topDetail.tracks.length > 0}
                        <button
                          class="btn-filled"
                          onclick={() => ipc.playTrack(topDetail.tracks[0], topDetail.tracks)}
                        >
                          <Icon name="play" size={16} />
                          <span>{t.playAll}</span>
                        </button>
                      {/if}
                      <span class="muted-count">{topDetail.tracks.length} {t.tracksCount}</span>
                    </div>
                  </div>
                </div>
                {#if topDetail.loading}
                  <div class="state-center"><span class="spinner"></span></div>
                {:else if topDetail.kind === 'downloads' && topDetail.tracks.length === 0}
                  <div class="state-center muted">{t.downloadsEmpty}</div>
                {:else}
                  <div class="track-list">
                    {#each topDetail.tracks as tr, idx (`${tr.id}-${idx}`)}
                      <TrackRow
                        track={withEffectiveLike(tr)}
                        index={idx}
                        isActive={playback.currentTrack?.id === tr.id}
                        isPlaying={playback.status === 'PLAYING'}
                        isDownloaded={downloadedIdSet.has(tr.id)}
                        isDownloading={downloadingIds.has(tr.id)}
                        {t}
                        {localPlaylists}
                        onPlay={() => ipc.playTrack(tr, topDetail.tracks)}
                        onPlayNext={() => ipc.playNextInQueue(tr)}
                        onAddToQueue={() => ipc.addToQueueEnd(tr)}
                        onToggleLike={() => handleToggleLike(tr)}
                        onDownload={() => void handleDownloadTrack(tr)}
                        onDeleteDownload={() => void handleDeleteDownload(tr)}
                        onAddToPlaylist={(plId) => ipc.addTrackToLocalPlaylist(plId, tr)}
                        onRemoveFromPlaylist={topDetail.kind === 'localPlaylist'
                          ? async () => {
                              if (topDetail.kind === 'localPlaylist') {
                                await ipc.removeTrackFromLocalPlaylist(topDetail.id, tr.id);
                                const refreshed = await ipc.getLocalPlaylistTracks(topDetail.id);
                                detailStack = detailStack.map((d) =>
                                  d.kind === 'localPlaylist' && d.id === topDetail.id
                                    ? { ...d, tracks: refreshed }
                                    : d,
                                );
                                void refreshLibraryMeta();
                              }
                            }
                          : undefined}
                        onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
                      />
                    {/each}
                  </div>
                {/if}
              {/if}
            </div>
          {:else if activeTab === 'home'}
            <div class="page-scroll scroll-y">
              <div class="home-welcome surface-tonal">
                <div class="hw-left">
                  <div class="hw-greeting">{welcomeGreeting}</div>
                  {#if statsSummary && statsSummary.todayMs > 0}
                    <div class="hw-sub">
                      {t.stats.today}: {formatListenDuration(statsSummary.todayMs, prefs.language)}
                      {#if statsSummary.favoriteTrack}
                        · {t.stats.favoriteTrack}: {statsSummary.favoriteTrack.track.title}
                      {/if}
                    </div>
                  {/if}
                </div>
                <div class="hw-actions">
                  {#if likedTracksCache.length > 0}
                    <button
                      class="btn-filled hw-btn"
                      onclick={() => {
                        const rnd = likedTracksCache[Math.floor(Math.random() * likedTracksCache.length)];
                        void ipc.playTrack(rnd, likedTracksCache);
                      }}
                    >
                      <Icon name="shuffle" size={16} />
                      <span>{t.quickLiked}</span>
                    </button>
                  {/if}
                  <button class="btn-tonal hw-btn" onclick={() => void openHistoryCollection()}>
                    <Icon name="history" size={16} />
                    <span>{t.quickHistory}</span>
                  </button>
                  <button class="btn-tonal hw-btn" onclick={() => void openDownloadsCollection()}>
                    <Icon name="downloadDone" size={16} />
                    <span>{t.quickDownloads}</span>
                  </button>
                  <button class="btn-tonal hw-btn" onclick={() => selectTab('library')}>
                    <Icon name="library" size={16} />
                    <span>{t.quickPlaylists}</span>
                  </button>
                  <button class="btn-tonal hw-btn" onclick={() => void openStatsView()}>
                    <Icon name="stats" size={16} />
                    <span>{t.openStats}</span>
                  </button>
                </div>
              </div>

              {#if homeError && !homePage}
                <div class="state-center col">
                  <p>{homeError}</p>
                  <button class="btn-filled" onclick={() => loadHome(true)}>{t.retry}</button>
                </div>
              {:else if homeLoading && !homePage}
                <div class="state-center"><span class="spinner"></span></div>
              {:else if homePage}
                {#each homePage.sections as sec, secIdx}
                  {@const songItems = sec.items.filter((x) => x.kind === 'song').map((x) => x.track)}
                  {#if secIdx === 0 && songItems.length >= 4}
                    <section class="shelf">
                      <div class="shelf-head">
                        <div>
                          {#if sec.strapline}<span class="strap">{sec.strapline}</span>{/if}
                          <h3>{sec.title}</h3>
                        </div>
                      </div>
                      <div class="quick-grid">
                        {#each songItems.slice(0, 8) as qTr, qIdx (`qp-${qTr.id}-${qIdx}`)}
                          {@const eff = withEffectiveLike(qTr)}
                          <div
                            class="quick-tile surface-tonal state-layer"
                            class:active={playback.currentTrack?.id === qTr.id}
                            role="button"
                            tabindex="0"
                            onclick={() => ipc.playTrack(qTr, [qTr])}
                            onkeydown={(e) => e.key === 'Enter' && ipc.playTrack(qTr, [qTr])}
                          >
                            {#if upgradeThumbUrl(qTr.thumbnailUrl)}
                              <img class="qt-art" src={upgradeThumbUrl(qTr.thumbnailUrl)} alt="" loading="lazy" />
                            {:else}
                              <div class="qt-art empty"><Icon name="musicNote" size={18} /></div>
                            {/if}
                            <div class="qt-meta">
                              <div class="qt-title line-clamp-1">{qTr.title}</div>
                              <button
                                class="qt-artist line-clamp-1"
                                onclick={(e) => {
                                  e.stopPropagation();
                                  const aid = qTr.artists.find((a) => a.id)?.id ?? null;
                                  const aname = qTr.artists.find((a) => a.name.trim())?.name ?? '';
                                  void openArtist(aid, aname, qTr.id, qTr.title);
                                }}
                              >
                                {formatArtists(qTr)}
                              </button>
                            </div>
                            <button
                              class="icon-btn sm qt-like"
                              class:liked={eff.likeStatus === 'LIKE'}
                              onclick={(e) => {
                                e.stopPropagation();
                                void handleToggleLike(qTr);
                              }}
                              aria-label={t.like}
                            >
                              <Icon name="heart" filled={eff.likeStatus === 'LIKE'} size={15} />
                            </button>
                          </div>
                        {/each}
                      </div>
                    </section>
                  {:else}
                    <MediaShelf
                      section={sec}
                      onPlayTrack={(tr) => ipc.playTrack(tr, [tr])}
                      onOpenAlbum={(id) => openPlaylistOrAlbum(id)}
                      onOpenPlaylist={(id) => openPlaylistOrAlbum(id)}
                      onOpenArtist={(id) => void openArtist(id)}
                    />
                  {/if}
                {/each}
                {#if homePage.continuation}
                  <div class="load-more-wrap">
                    <button class="btn-tonal" onclick={() => loadHome(false)} disabled={homeLoading}>
                      {homeLoading ? '...' : t.loadMore}
                    </button>
                  </div>
                {/if}
              {/if}
            </div>
          {:else if activeTab === 'explore'}
            <div class="page-scroll scroll-y">
              {#if exploreError && !explorePage}
                <div class="state-center col">
                  <p>{exploreError}</p>
                  <button class="btn-filled" onclick={loadExplore}>{t.retry}</button>
                </div>
              {:else if exploreLoading && !explorePage}
                <div class="state-center"><span class="spinner"></span></div>
              {:else if explorePage}
                {#each explorePage.sections as sec}
                  <MediaShelf
                    section={sec}
                    onPlayTrack={(tr) => ipc.playTrack(tr, [tr])}
                    onOpenAlbum={(id) => openPlaylistOrAlbum(id)}
                    onOpenPlaylist={(id) => openPlaylistOrAlbum(id)}
                    onOpenArtist={(id) => void openArtist(id)}
                  />
                {/each}
              {/if}
            </div>
          {:else if activeTab === 'search'}
            <div class="page-scroll scroll-y">
              <div class="search-top">
                <div class="search-box surface-tonal">
                  <Icon name="search" size={18} />
                  <input
                    bind:this={searchInputEl}
                    value={searchInput}
                    onfocus={() => (searchFocused = true)}
                    onblur={() => setTimeout(() => (searchFocused = false), 180)}
                    oninput={(e) => onSearchQueryInput((e.currentTarget as HTMLInputElement).value)}
                    onkeydown={(e) => e.key === 'Enter' && runSearch()}
                    placeholder={t.searchPlaceholder}
                  />
                  {#if searchInput}
                    <button
                      class="icon-btn sm"
                      onclick={() => {
                        searchInput = '';
                        searchSuggestions = [];
                        searchPage = null;
                      }}
                    >
                      <Icon name="close" size={16} />
                    </button>
                  {/if}
                </div>

                <div class="filter-chips">
                  {#each ['ALL', 'SONGS', 'VIDEOS', 'ALBUMS', 'ARTISTS', 'PLAYLISTS'] as f}
                    <button
                      class="chip"
                      class:selected={searchFilter === f}
                      onclick={() => {
                        searchFilter = f as SearchFilter;
                        if (searchInput.trim()) void runSearch(searchInput, f as SearchFilter);
                      }}
                    >
                      {t.filters[f as SearchFilter]}
                    </button>
                  {/each}
                </div>
              </div>

              {#if searchFocused && searchSuggestions.length > 0}
                <div class="suggest-box surface-menu">
                  {#each searchSuggestions as s}
                    <button
                      class="sug-item"
                      onmousedown={(e) => {
                        e.preventDefault();
                        void runSearch(s);
                      }}
                    >
                      <Icon name="search" size={14} />
                      <span>{s}</span>
                    </button>
                  {/each}
                </div>
              {/if}

              {#if searchLoading && !searchPage}
                <div class="state-center"><span class="spinner"></span></div>
              {:else if searchError}
                <div class="state-center col">
                  <p>{searchError}</p>
                  <button class="btn-filled" onclick={() => runSearch()}>{t.retry}</button>
                </div>
              {:else if searchPage}
                {@const songResults = searchPage.items
                  .filter((x) => x.kind === 'song')
                  .map((x) => x.track)}
                {@const cardResults = searchPage.items.filter((x) => x.kind !== 'song')}

                {#if cardResults.length > 0}
                  <div class="cards-grid">
                    {#each cardResults as item}
                      <MediaCard
                        {item}
                        onPlayTrack={(tr) => ipc.playTrack(tr, [tr])}
                        onOpenAlbum={(id) => openPlaylistOrAlbum(id)}
                        onOpenPlaylist={(id) => openPlaylistOrAlbum(id)}
                        onOpenArtist={(id) => void openArtist(id)}
                      />
                    {/each}
                  </div>
                {/if}

                {#if songResults.length > 0}
                  <div class="track-list">
                    {#each songResults as tr, idx (`${tr.id}-${idx}`)}
                      <TrackRow
                        track={withEffectiveLike(tr)}
                        isActive={playback.currentTrack?.id === tr.id}
                        isPlaying={playback.status === 'PLAYING'}
                        isDownloaded={downloadedIdSet.has(tr.id)}
                        isDownloading={downloadingIds.has(tr.id)}
                        {t}
                        {localPlaylists}
                        onPlay={() => ipc.playTrack(tr, [tr])}
                        onPlayNext={() => ipc.playNextInQueue(tr)}
                        onAddToQueue={() => ipc.addToQueueEnd(tr)}
                        onToggleLike={() => handleToggleLike(tr)}
                        onDownload={() => void handleDownloadTrack(tr)}
                        onDeleteDownload={() => void handleDeleteDownload(tr)}
                        onAddToPlaylist={(plId) => ipc.addTrackToLocalPlaylist(plId, tr)}
                        onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
                      />
                    {/each}
                  </div>
                {/if}

                {#if searchPage.continuation}
                  <div class="load-more-wrap">
                    <button class="btn-tonal" onclick={() => runSearch(searchInput, searchFilter, true)}>
                      {t.loadMore}
                    </button>
                  </div>
                {/if}
              {:else if searchHistory.length > 0}
                <div class="history-box surface-tonal">
                  <div class="hist-head">
                    <h4>{t.recentSearches}</h4>
                    <button
                      class="chip"
                      onclick={async () => {
                        await ipc.clearSearchHistory();
                        searchHistory = [];
                      }}
                    >
                      {t.clearHistory}
                    </button>
                  </div>
                  <div class="hist-chips">
                    {#each searchHistory as q}
                      <div class="hist-chip">
                        <button onclick={() => runSearch(q)}>{q}</button>
                        <button
                          onclick={async () => {
                            await ipc.deleteSearchHistoryItem(q);
                            searchHistory = searchHistory.filter((x) => x !== q);
                          }}
                        >
                          <Icon name="close" size={12} />
                        </button>
                      </div>
                    {/each}
                  </div>
                </div>
              {/if}
            </div>
          {:else if activeTab === 'library'}
            <div class="page-scroll scroll-y">
              <div class="lib-cards">
                <button class="lib-hero surface-tonal state-layer" onclick={openLikedCollection}>
                  <span class="lib-icon"><Icon name="heartFilled" size={24} /></span>
                  <div>
                    <div class="lib-t">{t.likedSongs}</div>
                    <div class="lib-s">{likedIds.size} {t.tracksCount}</div>
                  </div>
                </button>
                <button class="lib-hero surface-tonal state-layer" onclick={openHistoryCollection}>
                  <span class="lib-icon sec"><Icon name="queue" size={24} /></span>
                  <div>
                    <div class="lib-t">{t.recentHistory}</div>
                  </div>
                </button>
                <button class="lib-hero surface-tonal state-layer" onclick={openDownloadsCollection}>
                  <span class="lib-icon sec"><Icon name="downloadDone" size={24} /></span>
                  <div>
                    <div class="lib-t">{t.downloadsTitle}</div>
                    <div class="lib-s">{downloadedTracks.length} {t.tracksCount}</div>
                  </div>
                </button>
                <button class="lib-hero surface-tonal state-layer" onclick={openStatsView}>
                  <span class="lib-icon"><Icon name="stats" size={24} /></span>
                  <div>
                    <div class="lib-t">{t.stats.title}</div>
                    <div class="lib-s">
                      {statsSummary
                        ? `${formatListenDuration(statsSummary.todayMs, prefs.language)} · ${formatListenDuration(statsSummary.allTimeMs, prefs.language)}`
                        : t.stats.subtitle}
                    </div>
                  </div>
                </button>
              </div>

              <section class="shelf">
                <div class="shelf-head row">
                  <h3>{t.localPlaylists}</h3>
                  <button class="btn-tonal" onclick={() => (creatingPlaylist = !creatingPlaylist)}>
                    <Icon name="plus" size={16} />
                    <span>{t.createPlaylist}</span>
                  </button>
                </div>

                {#if creatingPlaylist}
                  <div class="create-pl surface-tonal" transition:fly={{ y: -8, duration: 180 }}>
                    <input
                      placeholder={t.newPlaylistName}
                      bind:value={newPlaylistTitle}
                      onkeydown={(e) => e.key === 'Enter' && handleCreatePlaylist()}
                    />
                    <button class="btn-filled" onclick={handleCreatePlaylist}>{t.create}</button>
                    <button class="btn-tonal" onclick={() => (creatingPlaylist = false)}>{t.cancel}</button>
                  </div>
                {/if}

                <div class="pl-grid">
                  {#each localPlaylists as pl (pl.id)}
                    <div
                      class="pl-card surface-tonal state-layer"
                      role="button"
                      tabindex="0"
                      onclick={() => openLocalPlaylist(pl)}
                      onkeydown={(e) => e.key === 'Enter' && openLocalPlaylist(pl)}
                    >
                      <div class="pl-meta">
                        <div class="pl-title line-clamp-1">{pl.title}</div>
                        <div class="pl-sub">{pl.trackCount} {t.tracksCount}</div>
                      </div>
                      <button
                        class="icon-btn sm"
                        onclick={async (e) => {
                          e.stopPropagation();
                          await ipc.deleteLocalPlaylist(pl.id);
                          await refreshLibraryMeta();
                        }}
                        title={t.deletePlaylist}
                      >
                        <Icon name="trash" size={15} />
                      </button>
                    </div>
                  {/each}
                </div>
              </section>

              {#if ytmLibrary && ytmLibrary.sections.length > 0}
                {#each ytmLibrary.sections as sec}
                  <MediaShelf
                    section={{ ...sec, title: `${t.ytmPlaylists} — ${sec.title}` }}
                    onPlayTrack={(tr) => ipc.playTrack(tr, [tr])}
                    onOpenAlbum={(id) => openPlaylistOrAlbum(id)}
                    onOpenPlaylist={(id) => openPlaylistOrAlbum(id)}
                    onOpenArtist={(id) => void openArtist(id)}
                  />
                {/each}
              {/if}
            </div>
          {:else if activeTab === 'settings'}
            <SettingsView
              {prefs}
              {outputDevices}
              {cacheSizeBytes}
              {defaultDownloadDir}
              {t}
              onUpdatePrefs={handleUpdatePrefs}
              onRefreshDevices={async () => {
                outputDevices = await ipc.listAudioDevices();
              }}
              onCacheCleared={() => (cacheSizeBytes = 0)}
            />
          {/if}
        </div>
      {/key}
      </div>
    </main>
  </div>

  <PlayerBar
    playback={effectivePlayback}
    {positionMs}
    {durationMs}
    {t}
    expanded={nowPlayingOpen}
    {clipMode}
    onTogglePlayPause={() => ipc.togglePlayPause()}
    onPrev={() => ipc.skipPrevious()}
    onNext={() => ipc.skipNext()}
    onSeek={(ms) => ipc.seekTo(ms)}
    onVolume={(v) => ipc.setVolume(v)}
    onToggleShuffle={() => ipc.toggleShuffle()}
    onCycleRepeat={() => ipc.cycleRepeatMode()}
    onToggleExpand={() => (nowPlayingOpen = !nowPlayingOpen)}
    onToggleLike={() => effectivePlayback.currentTrack && handleToggleLike(effectivePlayback.currentTrack)}
    onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
    onOpenAlbum={(id) => void openPlaylistOrAlbum(id)}
    onResetClipMode={() => (clipMode = 'artwork')}
    onToggleMiniPlayer={() => void ipc.toggleMiniPlayer()}
  />

  <NowPlayingOverlay
    open={nowPlayingOpen}
    playback={effectivePlayback}
    {positionMs}
    {durationMs}
    {lyrics}
    {lyricsLoading}
    {lyricsSources}
    {selectedLyricsProvider}
    appLanguage={prefs.language}
    lyricsOffsetMs={prefs.lyricsOffsetMs}
    isDownloaded={Boolean(effectivePlayback.currentTrack && downloadedIdSet.has(effectivePlayback.currentTrack.id))}
    isDownloading={Boolean(effectivePlayback.currentTrack && downloadingIds.has(effectivePlayback.currentTrack.id))}
    {clipMode}
    {clipInfo}
    {clipLoading}
    {clipError}
    {t}
    onClose={() => (nowPlayingOpen = false)}
    onChangeClipMode={(m) => (clipMode = m)}
    onTogglePlayPause={() => ipc.togglePlayPause()}
    onPrev={() => ipc.skipPrevious()}
    onNext={() => ipc.skipNext()}
    onSeek={(ms) => ipc.seekTo(ms)}
    onVolume={(v) => ipc.setVolume(v)}
    onToggleShuffle={() => ipc.toggleShuffle()}
    onCycleRepeat={() => ipc.cycleRepeatMode()}
    onPlayQueueItem={(idx) => ipc.playQueueItem(idx)}
    onRemoveQueueItem={(idx) => ipc.removeFromQueue(idx)}
    onMoveQueueItem={(from, to) => ipc.moveQueueItem(from, to)}
    onClearQueue={() => ipc.clearInactiveQueue()}
    onToggleLike={(tr) => handleToggleLike(tr)}
    onDownload={(tr) => void handleDownloadTrack(tr)}
    onDeleteDownload={(tr) => void handleDeleteDownload(tr)}
                    onLyricsOffsetChange={(ms) => void handleUpdatePrefs({ ...prefs, lyricsOffsetMs: ms })}
    onRefreshLyrics={() => {
      if (effectivePlayback.currentTrack) {
        loadLyricsForTrack(effectivePlayback.currentTrack, true, selectedLyricsProvider);
      }
    }}
    onSelectLyricsProvider={(prov, force) => {
      if (effectivePlayback.currentTrack) {
        loadLyricsForTrack(effectivePlayback.currentTrack, Boolean(force), prov);
      }
    }}
    onRetryClip={() => {
      if (effectivePlayback.currentTrack) {
        clipRetriedIds.delete(effectivePlayback.currentTrack.id);
        void resolveClipForTrack(effectivePlayback.currentTrack.id, false, true);
      }
    }}
    onVideoError={() => {
      const targetId = clipTrackId ?? effectivePlayback.currentTrack?.id;
      if (targetId) {
        handleClipVideoError(targetId);
      }
    }}
    onOpenArtist={(id, name, tid, ttitle) => void openArtist(id, name, tid, ttitle)}
    onOpenAlbum={(id) => void openPlaylistOrAlbum(id)}
    onStartRadio={(tr) => void ipc.startRadio(tr)}
    eq={liveEq ?? prefs.eq}
    customEqPresets={prefs.customEqPresets ?? []}
    onApplyEqLive={(eq) => {
      liveEq = eq;
      void ipc.applyEqLive(eq);
    }}
    onUpdateEq={(eq) => {
      liveEq = eq;
      void handleUpdatePrefs({ ...prefs, eq });
    }}
    onSaveCustomPreset={(name) => {
      const cur = prefs.eq;
      const id = `custom_${Date.now()}`;
      const cleanName = name.trim();
      if (!cleanName) return;
      const nextPreset = {
        id,
        name: cleanName,
        bandsDb: [...cur.bandsDb],
        bassBoost: cur.bassBoost,
        reverbAmount: cur.reverbAmount ?? 0,
        spatialWidth: cur.spatialWidth ?? 0,
        speed: cur.speed,
      };
      const nextList = (prefs.customEqPresets ?? []).filter(
        (p) => p.name.toLowerCase() !== cleanName.toLowerCase(),
      );
      nextList.push(nextPreset);
      void handleUpdatePrefs({
        ...prefs,
        eq: { ...cur, enabled: true, preset: id },
        customEqPresets: nextList,
      });
    }}
    onDeleteCustomPreset={(id) => {
      const nextList = (prefs.customEqPresets ?? []).filter((p) => p.id !== id);
      const nextEq = prefs.eq.preset === id ? { ...prefs.eq, preset: 'CUSTOM' } : prefs.eq;
      void handleUpdatePrefs({ ...prefs, eq: nextEq, customEqPresets: nextList });
    }}
    onSetSleepTimer={(mins, afterTrack) => void ipc.setSleepTimer(mins, afterTrack)}
  />

  <AuthModal
    open={authOpen}
    {session}
    {t}
    onClose={() => (authOpen = false)}
    onSessionChanged={(next) => {
      session = next;
      void loadHome(true);
      void refreshLibraryMeta();
    }}
  />

  <ClosePromptModal
    open={closePromptOpen}
    {t}
    onChoose={(behavior, remember) => void handleResolveClose(behavior, remember)}
    onCancel={() => (closePromptOpen = false)}
  />

  <CachePromptModal
    open={bootDone && !showSplash && !prefs.cacheConfigured && !authOpen && !closePromptOpen}
    initialAudioMode={prefs.cacheAudioMode}
    initialCacheLyrics={prefs.cacheLyrics}
    initialPrefetchClips={prefs.prefetchClips}
    initialCacheMaxMb={prefs.cacheMaxMb}
    {t}
    onSave={(cfg) =>
      void handleUpdatePrefs({
        ...prefs,
        cacheAudioMode: cfg.cacheAudioMode,
        cacheLyrics: cfg.cacheLyrics,
        prefetchClips: cfg.prefetchClips,
        cacheMaxMb: cfg.cacheMaxMb,
        cacheConfigured: true,
      })}
  />

  {#if resumePopup && !showSplash}
    {@const hasBoth = Boolean(resumePopup.lastLocal && resumePopup.accountRecent)}
    {@const activeTrack =
      resumeTab === 'local' && resumePopup.lastLocal
        ? resumePopup.lastLocal.track
        : resumePopup.accountRecent ?? resumePopup.lastLocal?.track}
    {#if activeTrack}
      <div class="resume-toast surface-dialog" transition:fly={{ y: 20, duration: 300, easing: quintOut }}>
        <div class="rt-top-row">
          {#if hasBoth}
            <div class="rt-tabs">
              <button
                class="rt-tab"
                class:active={resumeTab === 'local'}
                onclick={() => (resumeTab = 'local')}
              >
                {t.resumeLocalTitle}
              </button>
              <button
                class="rt-tab"
                class:active={resumeTab === 'remote'}
                onclick={() => (resumeTab = 'remote')}
              >
                {t.resumeDeviceTitle}
              </button>
            </div>
          {:else}
            <span class="rt-kicker">
              {resumePopup.lastLocal ? t.resumeLocalTitle : t.resumeDeviceTitle}
            </span>
          {/if}
          <button class="icon-btn sm" onclick={() => (resumePopup = null)} aria-label={t.cancel}>
            <Icon name="close" size={14} />
          </button>
        </div>

        <div class="rt-row">
          {#if upgradeThumbUrl(activeTrack.thumbnailUrl)}
            <img class="rt-art" src={upgradeThumbUrl(activeTrack.thumbnailUrl)} alt="" />
          {:else}
            <div class="rt-art empty"><Icon name="musicNote" size={20} /></div>
          {/if}
          <div class="rt-info">
            <div class="rt-title line-clamp-1">{activeTrack.title}</div>
            <div class="rt-sub line-clamp-1">
              {formatArtists(activeTrack)}
              {#if resumeTab === 'local' && resumePopup.lastLocal}
                · {t.resumeFromPos.replace('{pos}', formatMs(resumePopup.lastLocal.positionMs))}
              {/if}
            </div>
          </div>
          <button
            class="btn-filled rt-play"
            onclick={() => {
              const target = activeTrack;
              const pos =
                resumeTab === 'local' && resumePopup?.lastLocal
                  ? resumePopup.lastLocal.positionMs
                  : 0;
              resumePopup = null;
              if (pos > 0) {
                void ipc.playTrackAt(target, [target], pos);
              } else {
                void ipc.playTrack(target, [target]);
              }
            }}
          >
            <Icon name="play" size={15} />
            <span>{t.resumeAction}</span>
          </button>
        </div>
      </div>
    {/if}
  {/if}

  {#if farewellActive}
    <div class="farewell-screen" transition:fade={{ duration: 240 }}>
      <div class="farewell-card">
        <img src={resolvedIconUrl} width="72" height="72" alt="FlopyTubeM" />
        <div class="farewell-title">{t.farewellText}</div>
        <div class="farewell-sub">{t.farewellSub}</div>
      </div>
    </div>
  {/if}

  {#if showSplash}
    <div class="splash-screen" class:fading={bootDone} transition:fade={{ duration: 280 }}>
      <div class="splash-emblem">
        <img class="splash-icon" src={resolvedIconUrl} width="86" height="86" alt="FlopyTubeM" />
        <div class="splash-title">FlopyTubeM</div>
      </div>
    </div>
  {/if}
</div>

<style>
  .workspace {
    position: relative;
    z-index: 1;
    flex: 1;
    min-height: 0;
    display: flex;
    gap: 12px;
    padding: 6px 12px 10px 12px;
    transition: opacity 220ms ease;
  }

  .workspace.occluded {
    opacity: 0;
    pointer-events: none;
  }

  :root[data-surface='glass'] .workspace {
    position: absolute;
    inset: 0;
    padding: 0;
    gap: 0;
  }

  /* Smooth M3 Expressive Navigation Rail & Floating Liquid Glass Rail */
  .nav-rail {
    position: relative;
    width: 78px;
    flex-shrink: 0;
    padding: 12px 11px;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    border-radius: 26px;
    overflow: hidden;
  }

  .rail-sliding-pill {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: var(--radius-pill);
    background: var(--md-primary-container);
    z-index: 0;
    pointer-events: none;
    transition:
      transform 340ms var(--spring-spatial),
      width 300ms var(--spring-spatial),
      height 300ms var(--spring-spatial),
      background-color 240ms var(--spring-effects);
  }

  .rail-sliding-pill.traveling {
    transform-origin: center;
    filter: brightness(1.08);
  }

  :root[data-surface='glass'] .rail-sliding-pill {
    background: color-mix(in srgb, var(--md-primary) 28%, rgba(255, 255, 255, 0.16));
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.36),
      inset 0 0 0 1px rgba(255, 255, 255, 0.16),
      0 4px 14px rgba(0, 0, 0, 0.2);
  }

  .nav-rail.expanded {
    width: 224px;
  }

  :root[data-surface='glass'] .nav-rail {
    position: absolute;
    top: 68px;
    left: 12px;
    bottom: 110px;
    z-index: 30;
    border-radius: 30px;
  }

  .rail-toggle {
    position: relative;
    z-index: 1;
    width: 56px;
    height: 40px;
    flex-shrink: 0;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .rail-items,
  .rail-footer {
    position: relative;
    z-index: 1;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .rail-footer {
    margin-top: auto;
  }

  .rail-btn {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 10px;
    height: 44px;
    padding: 0;
    border-radius: var(--radius-pill);
    color: var(--md-on-surface-variant);
    transition:
      color 180ms var(--spring-effects),
      background-color 180ms var(--spring-effects),
      transform 240ms var(--spring-spatial);
  }

  .rail-btn:active {
    transform: scale(0.95);
  }

  .rail-pill {
    width: 56px;
    height: 36px;
    border-radius: var(--radius-pill);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    position: relative;
    overflow: hidden;
    transition:
      background-color 200ms var(--spring-effects),
      color 200ms var(--spring-effects),
      transform 260ms var(--spring-spatial);
  }

  .rail-btn:hover:not(.selected) .rail-pill {
    background: color-mix(in srgb, var(--md-on-surface) 9%, transparent);
    color: var(--md-on-surface);
  }

  .rail-btn.selected .rail-pill {
    background: transparent;
    color: var(--md-on-primary-container);
    transform: scale(1.06);
  }

  .nav-rail.expanded .rail-btn.selected .rail-lbl {
    color: var(--md-on-primary-container);
    font-weight: 600;
  }

  :root[data-surface='glass'] .rail-btn.selected .rail-pill,
  :root[data-surface='glass'] .nav-rail.expanded .rail-btn.selected .rail-lbl {
    color: var(--md-on-surface);
  }

  .rail-lbl {
    font-size: 13.5px;
    color: var(--md-on-surface);
    padding-right: 12px;
    opacity: 0;
    transform: translateX(-8px);
    pointer-events: none;
    transition:
      opacity 180ms var(--spring-effects),
      transform 280ms var(--spring-spatial),
      color 180ms var(--spring-effects);
  }

  .nav-rail.expanded .rail-lbl {
    opacity: 1;
    transform: translateX(0);
    pointer-events: auto;
  }

  .rail-pl-section {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    opacity: 0;
    pointer-events: none;
    transition: opacity 200ms var(--spring-effects);
  }

  .rail-pl-section.visible {
    opacity: 1;
    pointer-events: auto;
  }

  .rail-divider {
    height: 1px;
    margin: 4px 8px 6px 8px;
    background: color-mix(in srgb, var(--md-outline-variant) 45%, transparent);
  }

  .rail-pl-list {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .rail-pl-btn {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 12px;
    border-radius: 12px;
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
    text-align: left;
    transition: background-color 160ms var(--spring-effects), color 160ms var(--spring-effects);
  }

  .rail-pl-btn:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    color: var(--md-on-surface);
  }

  .main-stage {
    position: relative;
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--md-surface);
    border-radius: 26px;
    overflow: hidden;
  }

  :root[data-theme='amoled'] .main-stage {
    background: #000000;
    border: 1px solid rgba(255, 255, 255, 0.08);
  }

  .app-shell.bg-clip-on .ambient-aura,
  .app-shell.bg-clip-on .ambient-orb-secondary {
    opacity: 0;
  }

  .app-shell.bg-clip-on .main-stage,
  :root[data-surface='glass'] .main-stage {
    background: transparent;
    border-radius: 0;
    border: none;
  }

  :root[data-surface='glass'] .page-scroll::-webkit-scrollbar-track,
  :root[data-surface='glass'] .detail-view::-webkit-scrollbar-track {
    margin-block: 68px 110px;
  }

  .bg-video-stage {
    position: fixed;
    inset: 0;
    z-index: 0;
    pointer-events: none;
    opacity: 0;
    transition: opacity 420ms var(--ease-smooth);
  }

  .bg-video-stage.ready {
    opacity: 1;
  }

  .bg-video-stage video {
    width: 100%;
    height: 100%;
    object-fit: cover;
    filter: brightness(0.62) saturate(1.1);
    transition: filter 320ms var(--ease-smooth);
  }

  .bg-video-stage.browsing video {
    filter: blur(26px) brightness(0.32) saturate(1.1);
    transform: scale(1.08);
  }

  .bg-video-scrim {
    position: absolute;
    inset: 0;
    background: radial-gradient(
      circle at 50% 45%,
      rgba(0, 0, 0, 0.34) 0%,
      rgba(0, 0, 0, 0.78) 100%
    );
  }

  .bg-video-scrim.browsing {
    background: rgba(var(--md-surface-rgb), 0.56);
    backdrop-filter: blur(18px);
    -webkit-backdrop-filter: blur(18px);
  }

  :global(.app-shell.bg-clip-on .surface-tonal) {
    background: color-mix(in srgb, var(--md-surface-high) 82%, transparent);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
  }

  :global(.app-shell.bg-clip-on .surface-chrome) {
    background: color-mix(in srgb, var(--md-surface) 84%, transparent);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
  }

  .home-welcome {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    flex-wrap: wrap;
    padding: 18px 22px;
    border-radius: 26px;
    margin-bottom: 24px;
  }

  .hw-greeting {
    font-size: 22px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .hw-sub {
    margin-top: 4px;
    font-size: 13px;
    color: var(--md-on-surface-variant);
  }

  .hw-actions {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .hw-btn {
    padding: 9px 16px;
    font-size: 13px;
  }

  .quick-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
    gap: 10px;
  }

  .quick-tile {
    display: flex;
    align-items: center;
    gap: 11px;
    padding: 8px 10px;
    border-radius: 16px;
    cursor: pointer;
    overflow: hidden;
  }

  .quick-tile.active {
    background: color-mix(in srgb, var(--md-primary-container) 55%, transparent);
  }

  .qt-art {
    width: 48px;
    height: 48px;
    border-radius: 11px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .qt-art.empty {
    background: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
  }

  .qt-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .qt-title {
    font-size: 13.5px;
    font-weight: 600;
  }

  .qt-artist {
    text-align: left;
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .qt-artist:hover {
    text-decoration: underline;
    color: var(--md-on-surface);
  }

  .qt-like.liked {
    color: var(--md-primary);
  }

  .hero-artists {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 6px;
  }

  .hero-artist-btn {
    font-size: 14px;
    font-weight: 600;
    color: var(--md-primary);
  }

  .hero-artist-btn:hover {
    text-decoration: underline;
  }

  .stage-stack {
    position: relative;
    flex: 1;
    min-height: 0;
    width: 100%;
  }

  .stage-pane {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .err-toast {
    margin: 8px 24px 0 24px;
    padding: 10px 14px;
    font-size: 12.5px;
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    border-radius: 14px;
    z-index: 10;
  }

  :root[data-surface='glass'] .err-toast {
    margin: 66px 24px 0 104px;
  }

  .page-scroll,
  .detail-view {
    flex: 1;
    min-height: 0;
    padding: 24px 28px 34px 28px;
  }

  :root[data-surface='glass'] .page-scroll,
  :root[data-surface='glass'] .detail-view {
    padding: 72px 24px 118px 104px;
  }

  .shelf {
    margin-bottom: 28px;
  }

  .shelf-head {
    margin-bottom: 12px;
  }

  .shelf-head.row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .shelf-head h3 {
    margin: 0;
    font-size: 21px;
    font-weight: 700;
  }

  .cards-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    margin-bottom: 20px;
  }

  .hero-header {
    display: flex;
    align-items: center;
    gap: 22px;
    padding: 22px;
    margin-bottom: 20px;
    border-radius: 28px;
  }

  .hero-art {
    width: 148px;
    height: 148px;
    border-radius: 20px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .hero-art.round {
    border-radius: 50%;
  }

  .hero-info h1 {
    margin: 0 0 6px 0;
    font-size: 26px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .hero-sub,
  .hero-desc {
    margin: 0 0 12px 0;
    font-size: 13.5px;
    color: var(--md-on-surface-variant);
  }

  .hero-actions {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .muted-count {
    font-size: 13px;
    color: var(--md-on-surface-variant);
  }

  .track-list {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .search-top {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 16px;
  }

  .search-box {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 16px;
    height: 48px;
    border-radius: var(--radius-pill);
  }

  .search-box input {
    flex: 1;
    background: transparent;
    border: none;
    font-size: 14.5px;
  }

  .filter-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .suggest-box {
    margin-bottom: 16px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    border-radius: 20px;
  }

  .sug-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 9px 12px;
    border-radius: 12px;
    text-align: left;
    font-size: 13.5px;
    transition: background-color 140ms var(--spring-effects);
  }

  .sug-item:hover {
    background: color-mix(in srgb, var(--md-primary) 14%, transparent);
  }

  .history-box {
    padding: 20px;
  }

  .hist-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 12px;
  }

  .hist-head h4 {
    margin: 0;
    font-size: 14.5px;
  }

  .hist-chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .hist-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 10px 6px 12px;
    border-radius: var(--radius-pill);
    background: var(--md-surface-high);
    font-size: 12.5px;
  }

  .lib-cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 14px;
    margin-bottom: 24px;
  }

  .lib-hero {
    padding: 20px;
    display: flex;
    align-items: center;
    gap: 14px;
    text-align: left;
    border-radius: 24px;
    overflow: hidden;
  }

  .lib-hero:hover {
    transform: translateY(-2px);
  }

  .lib-icon {
    width: 48px;
    height: 48px;
    border-radius: 16px;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .lib-icon.sec {
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
  }

  .lib-t {
    font-size: 15.5px;
    font-weight: 700;
  }

  .lib-s {
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
  }

  .create-pl {
    padding: 12px;
    margin-bottom: 14px;
    display: flex;
    gap: 10px;
    border-radius: 18px;
  }

  .create-pl input {
    flex: 1;
    background: var(--md-surface-lowest);
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 55%, transparent);
    border-radius: 12px;
    padding: 0 12px;
    height: 38px;
  }

  .pl-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 12px;
  }

  .pl-card {
    padding: 15px 16px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    cursor: pointer;
    border-radius: 20px;
    overflow: hidden;
  }

  .pl-title {
    font-size: 14px;
    font-weight: 600;
  }

  .pl-sub {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .state-center {
    height: 100%;
    min-height: 240px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
  }

  .state-center.col {
    flex-direction: column;
    text-align: center;
  }

  .state-center.err {
    color: var(--md-error);
  }

  .load-more-wrap {
    display: flex;
    justify-content: center;
    padding: 10px 0;
  }

  .splash-screen {
    position: fixed;
    inset: 0;
    z-index: 90;
    background: var(--md-surface);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: opacity 300ms var(--spring-effects), transform 300ms var(--spring-spatial);
  }

  .splash-screen.fading {
    opacity: 0;
    transform: scale(1.03);
    pointer-events: none;
  }

  .splash-emblem {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
    animation: splash-ring 540ms var(--spring-spatial) forwards;
  }

  .splash-title {
    font-size: 20px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--md-on-surface);
  }

  .resume-toast {
    position: fixed;
    right: 18px;
    bottom: 112px;
    width: min(390px, calc(100vw - 36px));
    padding: 13px 15px;
    border-radius: 22px;
    z-index: 56;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .rt-top-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .rt-tabs {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .rt-tab {
    font-size: 11px;
    font-weight: 700;
    padding: 4px 9px;
    border-radius: 999px;
    color: var(--md-on-surface-variant);
    background: color-mix(in srgb, var(--md-on-surface) 7%, transparent);
    transition: background-color 150ms ease, color 150ms ease;
  }

  .rt-tab.active {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
  }

  .rt-row {
    display: flex;
    align-items: center;
    gap: 11px;
  }

  .rt-art {
    width: 46px;
    height: 46px;
    border-radius: 12px;
    object-fit: cover;
    flex-shrink: 0;
  }

  .rt-art.empty {
    background: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
  }

  .rt-info {
    flex: 1;
    min-width: 0;
  }

  .rt-kicker {
    font-size: 11px;
    font-weight: 700;
    color: var(--md-primary);
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .rt-title {
    font-size: 13.5px;
    font-weight: 700;
  }

  .rt-sub {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .rt-play {
    padding: 8px 13px;
    font-size: 12.5px;
    flex-shrink: 0;
  }

  .farewell-screen {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: color-mix(in srgb, var(--md-surface) 92%, transparent);
    backdrop-filter: blur(26px);
    -webkit-backdrop-filter: blur(26px);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .farewell-card {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    animation: splash-ring 420ms var(--ease-smooth) forwards;
  }

  .farewell-card img {
    border-radius: 18px;
  }

  .farewell-title {
    font-size: 26px;
    font-weight: 800;
    letter-spacing: -0.02em;
  }

  .farewell-sub {
    font-size: 13.5px;
    color: var(--md-on-surface-variant);
  }
</style>
