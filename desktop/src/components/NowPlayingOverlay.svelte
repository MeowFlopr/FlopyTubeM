<script lang="ts">
  import { fade, fly } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import M3Segmented from './M3Segmented.svelte';
  import M3Slider from './M3Slider.svelte';
  import type {
    ClipDisplayMode,
    CustomEqPreset,
    EqSettings,
    LyricsData,
    LyricsProvider,
    LyricsSourceOption,
    PlaybackStatePayload,
    Track,
    VideoClipInfo,
  } from '../lib/types';
  import type { Translations } from '../lib/i18n';
  import { formatArtists, formatMs, upgradeThumbUrl } from '../lib/ipc';

  let {
    open,
    playback,
    positionMs,
    durationMs,
    lyrics,
    lyricsLoading,
    lyricsSources = [],
    selectedLyricsProvider = 'AUTO',
    appLanguage = 'RU',
    lyricsOffsetMs = 0,
    isDownloaded = false,
    isDownloading = false,
    clipMode = 'artwork',
    clipInfo = null,
    clipLoading = false,
    clipError = null,
    t,
    onClose,
    onChangeClipMode,
    onTogglePlayPause,
    onPrev,
    onNext,
    onSeek,
    onVolume,
    onToggleShuffle,
    onCycleRepeat,
    onPlayQueueItem,
    onRemoveQueueItem,
    onMoveQueueItem,
    onClearQueue,
    onToggleLike,
    onDownload,
    onDeleteDownload,
    onLyricsOffsetChange,
    onRefreshLyrics,
    onSelectLyricsProvider,
    onRetryClip,
    onVideoError,
    onOpenArtist,
    onOpenAlbum,
    onStartRadio,
    eq,
    customEqPresets = [],
    onUpdateEq,
    onApplyEqLive,
    onSaveCustomPreset,
    onDeleteCustomPreset,
    onSetSleepTimer,
  }: {
    open: boolean;
    playback: PlaybackStatePayload;
    positionMs: number;
    durationMs: number;
    lyrics: LyricsData | null;
    lyricsLoading: boolean;
    lyricsSources?: LyricsSourceOption[];
    selectedLyricsProvider?: LyricsProvider;
    appLanguage?: 'RU' | 'EN';
    lyricsOffsetMs?: number;
    isDownloaded?: boolean;
    isDownloading?: boolean;
    clipMode?: ClipDisplayMode;
    clipInfo?: VideoClipInfo | null;
    clipLoading?: boolean;
    clipError?: string | null;
    t: Translations;
    onClose: () => void;
    onChangeClipMode: (mode: ClipDisplayMode) => void;
    onTogglePlayPause: () => void;
    onPrev: () => void;
    onNext: () => void;
    onSeek: (ms: number) => void;
    onVolume: (v: number) => void;
    onToggleShuffle: () => void;
    onCycleRepeat: () => void;
    onPlayQueueItem: (idx: number) => void;
    onRemoveQueueItem: (idx: number) => void;
    onMoveQueueItem: (fromIdx: number, toIdx: number) => void;
    onClearQueue: () => void;
    onToggleLike: (track: Track) => void;
    onDownload?: (track: Track) => void;
    onDeleteDownload?: (track: Track) => void;
    onLyricsOffsetChange?: (ms: number) => void;
    onRefreshLyrics?: () => void;
    onSelectLyricsProvider?: (provider: LyricsProvider, forceRefresh?: boolean) => void;
    onRetryClip?: () => void;
    onVideoError?: () => void;
    onOpenArtist: (artistId: string | null, artistName?: string, trackId?: string, trackTitle?: string) => void;
    onOpenAlbum?: (albumId: string) => void;
    onStartRadio?: (track: Track) => void;
    eq?: EqSettings;
    customEqPresets?: CustomEqPreset[];
    onUpdateEq?: (eq: EqSettings) => void;
    onApplyEqLive?: (eq: EqSettings) => void;
    onSaveCustomPreset?: (name: string) => void;
    onDeleteCustomPreset?: (id: string) => void;
    onSetSleepTimer?: (minutes: number | null, afterCurrentTrack: boolean) => void;
  } = $props();

  let activeTab = $state<'lyrics' | 'queue'>('lyrics');
  let isFullscreen = $state(false);
  let hudVisible = $state(true);
  let hudHideTimer: number | undefined;
  let sleepMenuOpen = $state(false);
  let eqMenuOpen = $state(false);
  let handoffMenuOpen = $state(false);
  let sourceMenuOpen = $state(false);
  let handoffPeers = $state<import('../lib/types').SyncPeer[]>([]);

  function providerTitle(prov: LyricsProvider): string {
    switch (prov) {
      case 'AUTO':
        return t.lyricsSourceAuto;
      case 'YTM':
        return 'YouTube Music';
      case 'LRCLIB':
        return 'LRCLIB';
      case 'NETEASE':
        return 'NetEase';
      case 'LYRICS_OVH':
        return 'Lyrics.ovh';
      case 'WHISPER_AI':
        return 'AI (Whisper)';
    }
  }

  const activeSourceChip = $derived.by(() => {
    if (lyrics && lyrics.source !== 'NONE') {
      if (lyrics.attribution) return lyrics.attribution;
      if (lyrics.provider) return providerTitle(lyrics.provider);
      return lyrics.lines.length > 0 ? t.syncedLyrics : t.plainLyrics;
    }
    return selectedLyricsProvider === 'AUTO'
      ? t.lyricsSourceTitle
      : providerTitle(selectedLyricsProvider);
  });

  let handoffStatus = $state<string | null>(null);
  let newPresetName = $state('');
  let nowTickMs = $state(Date.now());
  $effect(() => {
    if (!playback.sleepTimerEndEpochMs) return;
    nowTickMs = Date.now();
    const id = window.setInterval(() => (nowTickMs = Date.now()), 1000);
    return () => clearInterval(id);
  });
  const sleepRemainingLabel = $derived.by(() => {
    if (playback.sleepAfterTrack) return t.sleepAfterTrack;
    const end = playback.sleepTimerEndEpochMs;
    if (!end) return null;
    const remSec = Math.max(0, Math.ceil((end - nowTickMs) / 1000));
    const m = Math.floor(remSec / 60);
    const s = remSec % 60;
    return `${m}:${s.toString().padStart(2, '0')}`;
  });

  let inlineVideoEl = $state<HTMLVideoElement | null>(null);
  let fullVideoEl = $state<HTMLVideoElement | null>(null);
  let videoReady = $state(false);
  let fullVideoReady = $state(false);
  let lastSyncAdjustMs = 0;

  let draggingSeek = $state(false);
  let dragMs = $state(0);
  let lyricsContainer = $state<HTMLDivElement | null>(null);
  let lastScrolledIdx = -1;
  let userScrollLockUntil = 0;
  let scrollAnimRaf = 0;

  function nudgeLyricsOffset(deltaMs: number) {
    const next = Math.max(-10000, Math.min(10000, lyricsOffsetMs + deltaMs));
    userScrollLockUntil = 0;
    lastScrolledIdx = -1;
    onLyricsOffsetChange?.(next);
  }

  const track = $derived(playback.currentTrack ?? null);
  const artUrl = $derived(upgradeThumbUrl(track?.thumbnailUrl));
  const effDur = $derived(
    durationMs > 0
      ? durationMs
      : playback.durationMs > 0
        ? playback.durationMs
        : (playback.activeStream?.durationMs ?? 0) > 0
          ? (playback.activeStream?.durationMs ?? 0)
          : (track?.durationSeconds ?? 0) * 1000,
  );
  const displayPos = $derived(draggingSeek ? dragMs : positionMs);
  const isPlaying = $derived(playback.status === 'PLAYING');
  const isBusy = $derived(
    playback.status === 'RESOLVING' || playback.status === 'BUFFERING',
  );
  const firstArtistId = $derived(track?.artists.find((a) => a.id)?.id ?? null);
  const firstArtistName = $derived(track?.artists.find((a) => a.name.trim())?.name.trim() ?? '');
  let dragFromIdx = $state<number | null>(null);
  let dragOverIdx = $state<number | null>(null);

  function bumpFullscreenHud() {
    hudVisible = true;
    if (hudHideTimer) clearTimeout(hudHideTimer);
    if (isFullscreen && isPlaying) {
      hudHideTimer = window.setTimeout(() => {
        hudVisible = false;
      }, 2600);
    }
  }

  function enterFullscreen() {
    if (clipMode === 'artwork') {
      onChangeClipMode('video');
    }
    isFullscreen = true;
    bumpFullscreenHud();
  }

  function exitFullscreen() {
    isFullscreen = false;
    if (hudHideTimer) clearTimeout(hudHideTimer);
    hudVisible = true;
  }

  // Keep inline/fullscreen <video> elements muted and smoothly locked to audio engine clock.
  $effect(() => {
    const activeEl = isFullscreen ? fullVideoEl : clipMode === 'video' ? inlineVideoEl : null;
    if (!activeEl || !clipInfo?.streamUrl) return;

    if (isPlaying) {
      if (activeEl.paused && activeEl.readyState >= 2) {
        void activeEl.play().catch(() => {});
      }
    } else if (!activeEl.paused) {
      activeEl.pause();
    }

    const now = performance.now();
    const drift = Math.abs(activeEl.currentTime * 1000 - positionMs);
    if (activeEl.readyState >= 1 && drift > 420 && now - lastSyncAdjustMs > 380) {
      lastSyncAdjustMs = now;
      activeEl.currentTime = Math.max(0, positionMs / 1000);
    }
  });

  $effect(() => {
    const mode = clipMode;
    const url = clipInfo?.streamUrl ?? null;
    const fs = isFullscreen;
    videoReady = false;
    if (mode !== 'video' || !url || fs) {
      return;
    }
    if (inlineVideoEl && !inlineVideoEl.seeking && inlineVideoEl.readyState >= 2) {
      videoReady = true;
    }
  });

  $effect(() => {
    const url = clipInfo?.streamUrl ?? null;
    const fs = isFullscreen;
    fullVideoReady = false;
    if (!fs || !url) return;
    if (fullVideoEl && !fullVideoEl.seeking && fullVideoEl.readyState >= 2) {
      fullVideoReady = true;
    }
  });

  $effect(() => {
    if (!open || clipMode === 'artwork') {
      isFullscreen = false;
    }
  });

  function lineEffectiveEndMs(idx: number): number {
    if (!lyrics || idx < 0 || idx >= lyrics.lines.length) return effDur;
    const line = lyrics.lines[idx];
    const start = line.startTimeMs;
    const nextStart = lyrics.lines[idx + 1]?.startTimeMs ?? effDur;
    const explicitEnd = line.endTimeMs && line.endTimeMs > start ? line.endTimeMs : nextStart;
    if (explicitEnd < nextStart - 400) {
      return explicitEnd;
    }
    const gap = Math.max(0, nextStart - start);
    if (gap > 5_000) {
      const est = Math.min(8_500, Math.max(3_200, line.text.length * 130 + 1_800));
      return Math.min(nextStart, start + est);
    }
    return explicitEnd;
  }

  const isIntroInterlude = $derived.by(() => {
    if (!lyrics || !lyrics.lines.length) return false;
    const firstStart = lyrics.lines[0].startTimeMs;
    const syncedPos = positionMs + lyricsOffsetMs;
    return firstStart > 4_000 && syncedPos < firstStart;
  });

  const anchorLineIdx = $derived.by(() => {
    if (!lyrics || !lyrics.lines.length) return -1;
    const syncedPos = positionMs + lyricsOffsetMs;
    let idx = -1;
    for (let i = 0; i < lyrics.lines.length; i++) {
      if (lyrics.lines[i].startTimeMs <= syncedPos) idx = i;
      else break;
    }
    return idx;
  });

  const isInstrumentalGap = $derived.by(() => {
    if (anchorLineIdx < 0 || !lyrics) return false;
    const syncedPos = positionMs + lyricsOffsetMs;
    return syncedPos > lineEffectiveEndMs(anchorLineIdx);
  });

  const activeLineIdx = $derived(isInstrumentalGap ? -1 : anchorLineIdx);

  function smoothScrollTo(container: HTMLElement, targetTop: number, duration = 480) {
    if (scrollAnimRaf) cancelAnimationFrame(scrollAnimRaf);
    const startTop = container.scrollTop;
    const delta = targetTop - startTop;
    if (Math.abs(delta) < 1.5) return;
    const startTime = performance.now();
    const step = (now: number) => {
      const tNorm = Math.min(1, (now - startTime) / duration);
      const eased = 1 - Math.pow(1 - tNorm, 3);
      container.scrollTop = startTop + delta * eased;
      if (tNorm < 1) {
        scrollAnimRaf = requestAnimationFrame(step);
      } else {
        scrollAnimRaf = 0;
      }
    };
    scrollAnimRaf = requestAnimationFrame(step);
  }

  $effect(() => {
    if (!open || activeTab !== 'lyrics' || anchorLineIdx < 0 || !lyricsContainer) {
      lastScrolledIdx = -1;
      return;
    }
    if (anchorLineIdx === lastScrolledIdx) return;
    lastScrolledIdx = anchorLineIdx;
    if (performance.now() < userScrollLockUntil) return;
    const el = lyricsContainer.querySelector<HTMLElement>(`[data-line-idx="${anchorLineIdx}"]`);
    if (el) {
      const targetTop = Math.max(
        0,
        el.offsetTop - lyricsContainer.clientHeight * 0.38 + el.clientHeight * 0.5,
      );
      smoothScrollTo(lyricsContainer, targetTop, 480);
    }
  });

  function lineProgressPct(idx: number): number {
    if (!lyrics || idx !== activeLineIdx) return idx <= anchorLineIdx ? 100 : 0;
    const line = lyrics.lines[idx];
    const start = line.startTimeMs;
    const end = lineEffectiveEndMs(idx);
    if (end <= start) return 100;
    const syncedPos = positionMs + lyricsOffsetMs;
    return Math.max(0, Math.min(100, ((syncedPos - start) / (end - start)) * 100));
  }
</script>

<svelte:window
  onkeydown={(e) => {
    if (e.key === 'Escape') {
      if (isFullscreen) {
        exitFullscreen();
      } else if (open) {
        onClose();
      }
    }
  }}
/>

{#if open && track}
  <section
    class="np-overlay"
    class:bg-clip-active={clipMode === 'background'}
    class:is-fullscreen={isFullscreen}
    transition:fly={{ y: 84, duration: 340, opacity: 0, easing: quintOut }}
  >
    {#if artUrl}
      {#key artUrl}
        <div
          class="np-backdrop"
          style="background-image: url('{artUrl}');"
          transition:fade={{ duration: 420 }}
        ></div>
      {/key}
    {/if}
    <div class="np-scrim" class:video-bg={clipMode === 'background'}></div>

    <div class="np-header">
      <button class="btn-tonal" onclick={onClose}>
        <Icon name="chevronDown" size={18} />
        <span>{t.back}</span>
      </button>
      <div class="np-header-modes">
        <M3Segmented
          value={clipMode}
          compact
          options={[
            { value: 'artwork', label: t.artworkMode, icon: 'musicNote' },
            { value: 'video', label: t.videoClip, icon: 'video' },
            { value: 'background', label: t.backgroundClipMode, icon: 'sparkles' },
          ]}
          onChange={(v) => onChangeClipMode(v as ClipDisplayMode)}
        />
        {#if clipMode !== 'artwork'}
          <button
            class="icon-btn fs-header-btn"
            onclick={enterFullscreen}
            title={t.fullscreen}
          >
            <Icon name="fullscreen" size={18} />
          </button>
        {/if}
        <M3Segmented
          value={activeTab}
          compact
          options={[
            { value: 'lyrics', label: t.lyrics, icon: 'lyrics' },
            { value: 'queue', label: `${t.queue} (${playback.queue.length})`, icon: 'queue' },
          ]}
          onChange={(v) => (activeTab = v as 'lyrics' | 'queue')}
        />
        {#if onSetSleepTimer}
          <div class="hdr-pop-wrap">
            <button
              class="icon-btn fs-header-btn"
              class:active={Boolean(sleepRemainingLabel)}
              onclick={() => {
                sleepMenuOpen = !sleepMenuOpen;
                eqMenuOpen = false;
                handoffMenuOpen = false;
              }}
              title={t.sleepTimer}
            >
              <Icon name="clock" size={18} />
            </button>
            {#if sleepRemainingLabel}
              <span class="sleep-pill">{sleepRemainingLabel}</span>
            {/if}
            {#if sleepMenuOpen}
              <div class="hdr-popover surface-menu" transition:fade={{ duration: 140 }}>
                <div class="pop-title">{t.sleepTimer}</div>
                {#each [
                  [null, false, t.sleepOff],
                  [10, false, `10 ${t.sleepMinutesUnit}`],
                  [15, false, `15 ${t.sleepMinutesUnit}`],
                  [30, false, `30 ${t.sleepMinutesUnit}`],
                  [45, false, `45 ${t.sleepMinutesUnit}`],
                  [60, false, `60 ${t.sleepMinutesUnit}`],
                  [null, true, t.sleepAfterTrack],
                ] as [mins, afterTr, label]}
                  <button
                    class="pop-item"
                    onclick={() => {
                      onSetSleepTimer(mins as number | null, afterTr as boolean);
                      sleepMenuOpen = false;
                    }}
                  >
                    {label}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        {#if eq && onUpdateEq}
          <div class="hdr-pop-wrap">
            <button
              class="icon-btn fs-header-btn"
              class:active={eq.enabled || Math.abs(eq.speed - 1.0) > 0.01}
              onclick={() => {
                eqMenuOpen = !eqMenuOpen;
                sleepMenuOpen = false;
                handoffMenuOpen = false;
              }}
              title={t.equalizer}
            >
              <Icon name="tune" size={18} />
            </button>
            {#if eqMenuOpen}
              <div class="hdr-popover eq-popover surface-menu" transition:fade={{ duration: 140 }}>
                <div class="pop-title">{t.equalizer}</div>
                <label class="eq-toggle-row">
                  <span>{t.eqEnabled}</span>
                  <input
                    type="checkbox"
                    checked={eq.enabled}
                    onchange={(e) => onUpdateEq({ ...eq, enabled: (e.currentTarget as HTMLInputElement).checked })}
                  />
                </label>
                <div class="eq-presets">
                  {#each [
                    ['FLAT', [0, 0, 0, 0, 0]],
                    ['BASS', [5.5, 3.5, 0, -0.5, -1]],
                    ['VOCAL', [-1.5, 1, 3.5, 3, 1]],
                    ['ROCK', [4, 1.5, -1, 2.5, 3.5]],
                    ['CLUB', [4.5, 2.5, 0, 2, 4]],
                    ['ACOUSTIC', [2, 1, 1.5, 2.5, 2]],
                  ] as [preset, bands]}
                    <button
                      class="chip sm-chip"
                      class:selected={eq.preset.toUpperCase() === preset}
                      onclick={() =>
                        onUpdateEq({
                          ...eq,
                          enabled: true,
                          preset: preset as string,
                          bandsDb: [...(bands as number[])],
                        })}
                    >
                      {preset}
                    </button>
                  {/each}
                  {#each customEqPresets as cp (cp.id)}
                    <div class="custom-preset-chip" class:selected={eq.preset === cp.id}>
                      <button
                        class="custom-preset-btn"
                        onclick={() =>
                          onUpdateEq({
                            ...eq,
                            enabled: true,
                            preset: cp.id,
                            bandsDb: [...cp.bandsDb],
                            bassBoost: cp.bassBoost,
                            reverbAmount: cp.reverbAmount ?? 0,
                            spatialWidth: cp.spatialWidth ?? 0,
                            speed: cp.speed,
                          })}
                      >
                        {cp.name}
                      </button>
                      {#if onDeleteCustomPreset}
                        <button
                          class="custom-preset-del"
                          onclick={() => onDeleteCustomPreset(cp.id)}
                          aria-label={t.deletePlaylist}
                        >
                          <Icon name="close" size={11} />
                        </button>
                      {/if}
                    </div>
                  {/each}
                </div>
                {#if onSaveCustomPreset}
                  <div class="eq-save-row">
                    <input
                      type="text"
                      class="eq-preset-input"
                      placeholder={t.eqPresetName}
                      bind:value={newPresetName}
                      onkeydown={(e) => {
                        if (e.key === 'Enter' && newPresetName.trim()) {
                          onSaveCustomPreset(newPresetName);
                          newPresetName = '';
                        }
                      }}
                    />
                    <button
                      class="chip sm-chip eq-save-btn"
                      disabled={!newPresetName.trim()}
                      onclick={() => {
                        if (!newPresetName.trim()) return;
                        onSaveCustomPreset(newPresetName);
                        newPresetName = '';
                      }}
                    >
                      {t.eqSavePreset}
                    </button>
                  </div>
                {/if}
                <div class="eq-bands-v">
                  {#each ['60Hz', '230Hz', '910Hz', '3.6kHz', '14kHz'] as lbl, bi}
                    {@const bandVal = eq.bandsDb[bi] ?? 0}
                    <div class="eq-band-v-col">
                      <span class="eq-val">{bandVal > 0 ? `+${bandVal.toFixed(1)}` : bandVal.toFixed(1)}</span>
                      <div class="eq-v-slider-sm">
                        <M3Slider
                          vertical
                          value={bandVal}
                          min={-12}
                          max={12}
                          step={0.5}
                          ariaLabel={lbl}
                          formatTooltip={(v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`}
                          onInput={(v) => {
                            const nextBands = [...eq.bandsDb];
                            nextBands[bi] = v;
                            (onApplyEqLive ?? onUpdateEq)({ ...eq, enabled: true, preset: 'CUSTOM', bandsDb: nextBands });
                          }}
                          onChange={(v) => {
                            const nextBands = [...eq.bandsDb];
                            nextBands[bi] = v;
                            onUpdateEq({ ...eq, enabled: true, preset: 'CUSTOM', bandsDb: nextBands });
                          }}
                        />
                      </div>
                      <span class="eq-lbl">{lbl}</span>
                    </div>
                  {/each}
                </div>
                <div class="eq-band-row">
                  <span class="eq-lbl">{t.eqBassBoost}</span>
                  <M3Slider
                    compact
                    value={eq.bassBoost}
                    min={0}
                    max={1}
                    step={0.05}
                    ariaLabel={t.eqBassBoost}
                    formatTooltip={(v) => `${Math.round(v * 100)}%`}
                    onInput={(v) =>
                      (onApplyEqLive ?? onUpdateEq)({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        bassBoost: v,
                      })}
                    onChange={(v) =>
                      onUpdateEq({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        bassBoost: v,
                      })}
                  />
                  <span class="eq-val">{Math.round(eq.bassBoost * 100)}%</span>
                </div>
                <div class="eq-band-row">
                  <span class="eq-lbl">{t.eqSpatial}</span>
                  <M3Slider
                    compact
                    value={eq.spatialWidth ?? 0}
                    min={0}
                    max={1}
                    step={0.05}
                    ariaLabel={t.eqSpatial}
                    formatTooltip={(v) => `${Math.round(v * 100)}%`}
                    onInput={(v) =>
                      (onApplyEqLive ?? onUpdateEq)({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        spatialWidth: v,
                      })}
                    onChange={(v) =>
                      onUpdateEq({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        spatialWidth: v,
                      })}
                  />
                  <span class="eq-val">{Math.round((eq.spatialWidth ?? 0) * 100)}%</span>
                </div>
                <div class="eq-band-row">
                  <span class="eq-lbl">{t.eqReverb}</span>
                  <M3Slider
                    compact
                    value={eq.reverbAmount ?? 0}
                    min={0}
                    max={1}
                    step={0.05}
                    ariaLabel={t.eqReverb}
                    formatTooltip={(v) => `${Math.round(v * 100)}%`}
                    onInput={(v) =>
                      (onApplyEqLive ?? onUpdateEq)({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        reverbAmount: v,
                      })}
                    onChange={(v) =>
                      onUpdateEq({
                        ...eq,
                        enabled: true,
                        preset: 'CUSTOM',
                        reverbAmount: v,
                      })}
                  />
                  <span class="eq-val">{Math.round((eq.reverbAmount ?? 0) * 100)}%</span>
                </div>
                <div class="eq-band-row">
                  <span class="eq-lbl">{t.eqSpeed}</span>
                  <M3Slider
                    compact
                    value={eq.speed}
                    min={0.75}
                    max={1.5}
                    step={0.05}
                    ariaLabel={t.eqSpeed}
                    formatTooltip={(v) => `${v.toFixed(2)}x`}
                    onInput={(v) =>
                      (onApplyEqLive ?? onUpdateEq)({
                        ...eq,
                        speed: v,
                      })}
                    onChange={(v) =>
                      onUpdateEq({
                        ...eq,
                        speed: v,
                      })}
                  />
                  <span class="eq-val">{eq.speed.toFixed(2)}x</span>
                </div>
              </div>
            {/if}
          </div>
        {/if}
        <div class="hdr-pop-wrap">
          <button
            class="icon-btn fs-header-btn"
            class:active={handoffMenuOpen}
            onclick={async () => {
              handoffMenuOpen = !handoffMenuOpen;
              sleepMenuOpen = false;
              eqMenuOpen = false;
              handoffStatus = null;
              if (handoffMenuOpen) {
                try {
                  const { ipc } = await import('../lib/ipc');
                  handoffPeers = await ipc.getLanPeers();
                } catch {
                  handoffPeers = [];
                }
              }
            }}
            title={t.handoffTitle}
          >
            <Icon name="devices" size={18} />
          </button>
          {#if handoffMenuOpen}
            <div class="hdr-popover surface-menu" transition:fade={{ duration: 140 }}>
              <div class="pop-title">{t.handoffTitle}</div>
              {#if handoffPeers.length === 0}
                <div class="pop-empty">{t.syncNoPeers}</div>
              {:else}
                {#each handoffPeers as peer (peer.deviceId)}
                  <button
                    class="pop-item"
                    onclick={async () => {
                      try {
                        const { ipc } = await import('../lib/ipc');
                        await ipc.sendPlaybackHandoff(peer.deviceId);
                        handoffStatus = t.syncHandoffSent;
                      } catch (err) {
                        handoffStatus = String(err);
                      }
                    }}
                  >
                    <span>{peer.deviceName}</span>
                    <span class="pop-sub">{peer.ip}</span>
                  </button>
                {/each}
              {/if}
              {#if handoffStatus}
                <div class="pop-empty">{handoffStatus}</div>
              {/if}
            </div>
          {/if}
        </div>
      </div>
    </div>

    <div class="np-grid">
      <div class="np-left">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div
          class="art-frame"
          class:video-mode={clipMode === 'video' && Boolean(clipInfo?.streamUrl) && videoReady}
          ondblclick={(e) => {
            if (clipMode !== 'artwork' || effDur <= 0) return;
            const rect = e.currentTarget.getBoundingClientRect();
            const isRight = e.clientX - rect.left > rect.width * 0.5;
            const nextPos = Math.max(0, Math.min(effDur, positionMs + (isRight ? 10_000 : -10_000)));
            onSeek(nextPos);
          }}
        >
          {#if artUrl}
            <img class="art-poster" src={artUrl} alt={track.title} />
          {:else}
            <div class="art-empty"><Icon name="musicNote" size={64} /></div>
          {/if}

          {#if clipMode === 'video'}
            {#if clipInfo?.streamUrl}
              {#key clipInfo.streamUrl}
                <!-- svelte-ignore a11y_media_has_caption -->
                <video
                  bind:this={inlineVideoEl}
                  class="clip-video"
                  class:ready={videoReady}
                  src={clipInfo.streamUrl}
                  muted
                  playsinline
                  preload="auto"
                  onclick={onTogglePlayPause}
                  ondblclick={enterFullscreen}
                  onloadedmetadata={() => {
                    videoReady = false;
                    if (!inlineVideoEl) return;
                    inlineVideoEl.currentTime = Math.max(0, positionMs / 1000);
                  }}
                  onseeked={() => {
                    if (inlineVideoEl && inlineVideoEl.readyState >= 2) {
                      videoReady = true;
                    }
                  }}
                  onplaying={() => {
                    if (inlineVideoEl && !inlineVideoEl.seeking && inlineVideoEl.readyState >= 2) {
                      videoReady = true;
                    }
                  }}
                  oncanplay={() => {
                    if (inlineVideoEl && !inlineVideoEl.seeking && inlineVideoEl.readyState >= 2) {
                      videoReady = true;
                    }
                    if (inlineVideoEl && isPlaying) {
                      void inlineVideoEl.play().catch(() => {});
                    }
                  }}
                  onerror={() => {
                    videoReady = false;
                    onVideoError?.();
                  }}
                ></video>
              {/key}
              <button
                class="video-fs-fab"
                onclick={enterFullscreen}
                title={t.fullscreen}
              >
                <Icon name="fullscreen" size={17} />
              </button>
            {/if}

            {#if clipLoading && !videoReady}
              <div class="clip-status-pill" transition:fade={{ duration: 150 }}>
                <span class="spinner"></span>
                <span>{t.videoLoading}</span>
              </div>
            {:else if clipError && !clipInfo?.streamUrl}
              <div class="clip-status-pill" transition:fade={{ duration: 150 }}>
                <Icon name="video" size={14} />
                <span>{clipError}</span>
                {#if onRetryClip}
                  <button class="clip-pill-retry" onclick={onRetryClip} title={t.retry}>
                    <Icon name="refresh" size={13} />
                  </button>
                {/if}
              </div>
            {/if}
          {/if}
        </div>

        <div class="np-meta">
          <div class="np-title-row">
            <h2 class="line-clamp-2">{track.title}</h2>
            <div class="np-title-actions">
              {#if onStartRadio}
                <button
                  class="icon-btn"
                  onclick={() => onStartRadio(track)}
                  title={t.startRadio}
                >
                  <Icon name="sparkles" size={19} />
                </button>
              {/if}
              {#if isDownloaded && onDeleteDownload}
                <button
                  class="icon-btn active"
                  onclick={() => onDeleteDownload(track)}
                  title={t.deleteDownload}
                >
                  <Icon name="downloadDone" size={20} />
                </button>
              {:else if onDownload}
                <button
                  class="icon-btn"
                  disabled={isDownloading}
                  onclick={() => onDownload(track)}
                  title={isDownloading ? t.downloadingTrack : t.downloadTrack}
                >
                  {#if isDownloading}
                    <span class="dl-spin"></span>
                  {:else}
                    <Icon name="download" size={20} />
                  {/if}
                </button>
              {/if}
              <button
                class="icon-btn like-btn"
                class:liked={track.likeStatus === 'LIKE'}
                onclick={() => onToggleLike(track)}
                title={track.likeStatus === 'LIKE' ? t.unlike : t.like}
              >
                <Icon name="heart" filled={track.likeStatus === 'LIKE'} size={22} />
              </button>
            </div>
          </div>
          <div class="np-artist">
            {#if firstArtistId || (firstArtistName && firstArtistName !== 'Unknown Artist')}
              <button
                class="artist-link"
                onclick={() => {
                  onOpenArtist(firstArtistId, firstArtistName, track.id, track.title);
                  onClose();
                }}
              >
                {formatArtists(track)}
              </button>
            {:else}
              {formatArtists(track)}
            {/if}
          </div>
          {#if track.album?.name}
            <div class="np-album">
              <Icon name="album" size={14} />
              {#if track.album.id && onOpenAlbum}
                <button
                  class="album-link line-clamp-1"
                  onclick={() => {
                    onOpenAlbum(track.album!.id!);
                    onClose();
                  }}
                >
                  {track.album.name}
                </button>
              {:else}
                <span class="line-clamp-1">{track.album.name}</span>
              {/if}
            </div>
          {/if}
        </div>

        <div class="np-controls">
          <div class="seek-row">
            <span class="time-label">{formatMs(displayPos)}</span>
            <div class="seek-wrap">
              <M3Slider
                value={displayPos}
                min={0}
                max={effDur}
                step={100}
                wavy={isPlaying}
                formatTooltip={formatMs}
                disabled={effDur <= 0}
                ariaLabel="Seek"
                onInput={(v) => {
                  draggingSeek = true;
                  dragMs = v;
                }}
                onChange={(v) => {
                  draggingSeek = false;
                  onSeek(v);
                }}
              />
            </div>
            <span class="time-label">{formatMs(effDur)}</span>
          </div>

          <div class="btn-bar">
            <button
              class="icon-btn"
              class:active={playback.isShuffleEnabled}
              onclick={onToggleShuffle}
              title={t.shuffle}
            >
              <Icon name="shuffle" size={20} />
            </button>
            <button class="icon-btn lg" onclick={onPrev} title="Previous">
              <Icon name="prev" size={24} />
            </button>
            <button
              class="np-play"
              class:playing={isPlaying}
              onclick={onTogglePlayPause}
              title="Play / Pause"
            >
              {#if isBusy}
                <span class="spinner on-primary"></span>
              {:else}
                <span class="np-play-stack">
                  <span class="play-glyph" class:visible={!isPlaying}><Icon name="play" size={26} /></span>
                  <span class="pause-glyph" class:visible={isPlaying}><Icon name="pause" size={26} /></span>
                </span>
              {/if}
            </button>
            <button class="icon-btn lg" onclick={onNext} title="Next">
              <Icon name="next" size={24} />
            </button>
            <button
              class="icon-btn"
              class:active={playback.repeatMode !== 'OFF'}
              onclick={onCycleRepeat}
              title={t.repeat}
            >
              <Icon name={playback.repeatMode === 'ONE' ? 'repeatOne' : 'repeat'} size={20} />
            </button>
          </div>

          <div class="np-vol-row">
            <button
              class="icon-btn sm"
              onclick={() => onVolume(playback.volume > 0 ? 0 : 0.8)}
              title="Mute"
            >
              <Icon name={playback.volume <= 0.01 ? 'volumeMute' : 'volumeHigh'} size={16} />
            </button>
            <div class="np-vol-slider">
              <M3Slider
                value={playback.volume}
                min={0}
                max={1}
                step={0.02}
                compact
                ariaLabel="Volume"
                onInput={(v) => onVolume(v)}
                onChange={(v) => onVolume(v)}
              />
            </div>
          </div>
        </div>
      </div>

      <div
        class="np-right surface-tonal"
      >
        <div
          class="np-right-scroll scroll-y"
          role="region"
          aria-label={activeTab === 'lyrics' ? t.lyrics : t.queue}
          bind:this={lyricsContainer}
          onwheel={() => (userScrollLockUntil = performance.now() + 2600)}
          ontouchstart={() => (userScrollLockUntil = performance.now() + 2600)}
        >
          {#if activeTab === 'lyrics'}
            {#if !lyricsLoading}
              <div class="lyrics-head-row">
                <div class="lyrics-badge-wrap">
                  <div class="src-pop-wrap">
                    <button
                      type="button"
                      class="lyrics-source-pill"
                      onclick={() => (sourceMenuOpen = !sourceMenuOpen)}
                      title={t.lyricsSourceTitle}
                    >
                      <span>{activeSourceChip}</span>
                      <Icon name="chevronDown" size={14} />
                    </button>
                    {#if sourceMenuOpen}
                      <div class="lyrics-source-menu">
                        <div class="src-menu-title">{t.lyricsSourceTitle}</div>
                        {#each ['AUTO', 'YTM', 'LRCLIB', 'NETEASE', 'LYRICS_OVH'] as LyricsProvider[] as prov}
                          {@const cached = lyricsSources.find((s) => s.provider === prov)}
                          {@const active = selectedLyricsProvider === prov || (selectedLyricsProvider === 'AUTO' && lyrics?.provider === prov)}
                          <button
                            type="button"
                            class="src-menu-item"
                            class:active
                            onclick={() => {
                              sourceMenuOpen = false;
                              onSelectLyricsProvider?.(prov, false);
                            }}
                          >
                            <span>{providerTitle(prov)}</span>
                            <span class="src-menu-tags">
                              {#if cached?.cached}
                                <span class="src-tag">{cached.synced ? t.lyricsSourceSyncedTag : t.lyricsSourceCached}</span>
                              {/if}
                              {#if selectedLyricsProvider === prov}
                                <Icon name="check" size={14} />
                              {/if}
                            </span>
                          </button>
                        {/each}
                      </div>
                    {/if}
                  </div>
                  {#if onRefreshLyrics}
                    <button
                      class="icon-btn sm"
                      onclick={onRefreshLyrics}
                      title={t.refreshLyrics}
                    >
                      <Icon name="refresh" size={14} />
                    </button>
                  {/if}
                </div>
                {#if lyrics && lyrics.lines.length > 0}
                  <div class="sync-stepper" title={t.lyricsSyncTitle}>
                    <button
                      class="sync-btn"
                      onclick={() => nudgeLyricsOffset(-500)}
                      title={t.lyricsSyncEarlier}
                    >−0.5</button>
                    <button
                      class="sync-btn"
                      onclick={() => nudgeLyricsOffset(-100)}
                      title={t.lyricsSyncEarlier}
                    >−0.1</button>
                    <button
                      class="sync-val"
                      class:non-zero={lyricsOffsetMs !== 0}
                      onclick={() => nudgeLyricsOffset(-lyricsOffsetMs)}
                      title={t.lyricsSyncReset}
                    >
                      {lyricsOffsetMs >= 0
                        ? `+${(lyricsOffsetMs / 1000).toFixed(1)}s`
                        : `${(lyricsOffsetMs / 1000).toFixed(1)}s`}
                    </button>
                    <button
                      class="sync-btn"
                      onclick={() => nudgeLyricsOffset(100)}
                      title={t.lyricsSyncLater}
                    >+0.1</button>
                    <button
                      class="sync-btn"
                      onclick={() => nudgeLyricsOffset(500)}
                      title={t.lyricsSyncLater}
                    >+0.5</button>
                  </div>
                {/if}
              </div>
            {/if}
            {#if lyricsLoading}
              <div class="center-state"><span class="spinner"></span></div>
            {:else if lyrics?.isInstrumental}
              <div class="center-state muted col">
                <Icon name="musicNote" size={38} />
                <span>{t.instrumental}</span>
                <div class="lyric-interlude" aria-hidden="true">
                  <span class="interlude-dots">
                    <span></span><span></span><span></span>
                  </span>
                </div>
              </div>
            {:else if lyrics && lyrics.lines.length > 0}
              <div class="lyrics-mask">
                <div class="lyrics-list">
                  {#if isIntroInterlude}
                    <div class="lyric-interlude" aria-hidden="true">
                      <Icon name="musicNote" size={16} />
                      <span class="interlude-dots">
                        <span></span><span></span><span></span>
                      </span>
                    </div>
                  {/if}
                  {#each lyrics.lines as line, idx}
                    {@const dist = anchorLineIdx >= 0 ? Math.abs(idx - anchorLineIdx) : 99}
                    <button
                      class="lyric-line"
                      class:active={idx === activeLineIdx}
                      class:past={anchorLineIdx >= 0 && (idx < anchorLineIdx || (idx === anchorLineIdx && isInstrumentalGap))}
                      class:near={!isInstrumentalGap && dist === 1}
                      class:far={dist >= 2}
                      data-line-idx={idx}
                      onclick={() => onSeek(line.startTimeMs)}
                    >
                      <span class="lyric-text">{line.text}</span>
                      {#if idx === activeLineIdx}
                        <span
                          class="lyric-progress"
                          style="width: {lineProgressPct(idx)}%;"
                          aria-hidden="true"
                        ></span>
                      {/if}
                    </button>
                    {#if isInstrumentalGap && idx === anchorLineIdx}
                      <div class="lyric-interlude" aria-hidden="true">
                        <Icon name="musicNote" size={16} />
                        <span class="interlude-dots">
                          <span></span><span></span><span></span>
                        </span>
                      </div>
                    {/if}
                  {/each}
                </div>
              </div>
            {:else if lyrics?.plainText}
              <pre class="plain-lyrics">{lyrics.plainText}</pre>
            {:else}
              <div class="center-state muted col">
                <span>{t.noLyrics}</span>
                <div class="no-lyrics-actions">
                  {#if onRefreshLyrics}
                    <button class="btn-tonal" onclick={onRefreshLyrics}>
                      <Icon name="refresh" size={15} />
                      <span>{t.refreshLyrics}</span>
                    </button>
                  {/if}
                </div>
              </div>
            {/if}
          {:else}
            <div class="queue-head-actions">
              <div class="queue-title-col">
                <span class="lyrics-badge">{t.queue} · {playback.queue.length}</span>
                {#if playback.queueSource}
                  <span class="queue-source line-clamp-1">{t.queueSourceLabel}: {playback.queueSource}</span>
                {/if}
              </div>
              <div class="q-head-btns">
                <button
                  class="sync-btn"
                  class:active-q={playback.isShuffleEnabled}
                  onclick={onToggleShuffle}
                  title={t.shuffle}
                >
                  <Icon name="shuffle" size={14} />
                  <span>{t.shuffle}</span>
                </button>
                {#if playback.queue.length > 1}
                  <button class="sync-btn" onclick={onClearQueue} title={t.clearQueue}>
                    <Icon name="trash" size={13} />
                    <span>{t.clearQueue}</span>
                  </button>
                {/if}
              </div>
            </div>
            <div class="queue-list">
              {#each playback.queue as qTrack, idx (`${qTrack.id}-${idx}`)}
                <div
                  class="q-item state-layer"
                  class:current={idx === playback.currentIndex}
                  class:drag-over={dragOverIdx === idx && dragFromIdx !== idx}
                  draggable="true"
                  role="button"
                  tabindex="0"
                  onclick={() => onPlayQueueItem(idx)}
                  onkeydown={(e) => e.key === 'Enter' && onPlayQueueItem(idx)}
                  ondragstart={() => (dragFromIdx = idx)}
                  ondragover={(e) => {
                    e.preventDefault();
                    dragOverIdx = idx;
                  }}
                  ondragleave={() => {
                    if (dragOverIdx === idx) dragOverIdx = null;
                  }}
                  ondrop={(e) => {
                    e.preventDefault();
                    if (dragFromIdx !== null && dragFromIdx !== idx) {
                      onMoveQueueItem(dragFromIdx, idx);
                    }
                    dragFromIdx = null;
                    dragOverIdx = null;
                  }}
                  ondragend={() => {
                    dragFromIdx = null;
                    dragOverIdx = null;
                  }}
                >
                  <span class="q-idx">{idx + 1}</span>
                  {#if upgradeThumbUrl(qTrack.thumbnailUrl)}
                    <img src={upgradeThumbUrl(qTrack.thumbnailUrl)} alt="" />
                  {/if}
                  <div class="q-meta">
                    <div class="q-title line-clamp-1">{qTrack.title}</div>
                    <div class="q-sub line-clamp-1">{formatArtists(qTrack)}</div>
                  </div>
                  <div class="q-row-acts">
                    <button
                      class="icon-btn sm"
                      disabled={idx === 0}
                      onclick={(e) => {
                        e.stopPropagation();
                        onMoveQueueItem(idx, idx - 1);
                      }}
                      title={t.moveUp}
                    >
                      <Icon name="chevronUp" size={14} />
                    </button>
                    <button
                      class="icon-btn sm"
                      disabled={idx === playback.queue.length - 1}
                      onclick={(e) => {
                        e.stopPropagation();
                        onMoveQueueItem(idx, idx + 1);
                      }}
                      title={t.moveDown}
                    >
                      <Icon name="chevronDown" size={14} />
                    </button>
                    <button
                      class="icon-btn sm"
                      onclick={(e) => {
                        e.stopPropagation();
                        onRemoveQueueItem(idx);
                      }}
                    >
                      <Icon name="close" size={15} />
                    </button>
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      </div>
    </div>

    {#if isFullscreen && clipMode !== 'artwork'}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div
        class="fs-stage"
        onmousemove={bumpFullscreenHud}
        onclick={bumpFullscreenHud}
        transition:fade={{ duration: 220 }}
      >
        {#if artUrl}
          <div class="fs-backdrop" style="background-image: url('{artUrl}');"></div>
        {/if}
        {#if clipInfo?.streamUrl}
          {#key clipInfo.streamUrl}
            <!-- svelte-ignore a11y_media_has_caption -->
            <video
              bind:this={fullVideoEl}
              class="fs-video"
              class:ready={fullVideoReady}
              src={clipInfo.streamUrl}
              muted
              playsinline
              autoplay
              onclick={(e) => {
                e.stopPropagation();
                onTogglePlayPause();
                bumpFullscreenHud();
              }}
              ondblclick={(e) => {
                e.stopPropagation();
                exitFullscreen();
              }}
              onloadedmetadata={() => {
                fullVideoReady = false;
                if (fullVideoEl) {
                  fullVideoEl.currentTime = Math.max(0, positionMs / 1000);
                }
              }}
              onseeked={() => {
                if (fullVideoEl && fullVideoEl.readyState >= 2) {
                  fullVideoReady = true;
                }
              }}
              onplaying={() => {
                if (fullVideoEl && !fullVideoEl.seeking && fullVideoEl.readyState >= 2) {
                  fullVideoReady = true;
                }
              }}
              oncanplay={() => {
                if (fullVideoEl && !fullVideoEl.seeking && fullVideoEl.readyState >= 2) {
                  fullVideoReady = true;
                }
                if (fullVideoEl && isPlaying) {
                  void fullVideoEl.play().catch(() => {});
                }
              }}
              onerror={() => {
                fullVideoReady = false;
                onVideoError?.();
              }}
            ></video>
          {/key}
        {:else if clipLoading}
          <div class="clip-overlay-msg" transition:fade={{ duration: 150 }}>
            <span class="spinner"></span>
            <span>{t.videoLoading}</span>
          </div>
        {:else if clipError}
          <div class="clip-overlay-msg" transition:fade={{ duration: 150 }}>
            <Icon name="video" size={28} />
            <span>{clipError}</span>
            {#if onRetryClip}
              <button class="btn-tonal clip-retry-btn" onclick={onRetryClip}>
                <Icon name="refresh" size={15} />
                <span>{t.retry}</span>
              </button>
            {/if}
          </div>
        {/if}

        <div class="fs-hud" class:hidden={!hudVisible}>
          <div class="fs-top">
            <div class="fs-meta">
              <div class="fs-title line-clamp-1">{track.title}</div>
              <div class="fs-sub line-clamp-1">{formatArtists(track)}</div>
            </div>
            <button class="fs-exit-btn" onclick={exitFullscreen} title={t.exitFullscreen}>
              <Icon name="exitFullscreen" size={20} />
              <span>{t.exitFullscreen}</span>
            </button>
          </div>

          <div class="fs-bottom">
            <div class="seek-row">
              <span class="time-label">{formatMs(displayPos)}</span>
              <div class="seek-wrap">
                <M3Slider
                  value={displayPos}
                  min={0}
                  max={effDur}
                  step={100}
                  wavy={isPlaying}
                  formatTooltip={formatMs}
                  disabled={effDur <= 0}
                  ariaLabel="Fullscreen Seek"
                  onInput={(v) => {
                    draggingSeek = true;
                    dragMs = v;
                  }}
                  onChange={(v) => {
                    draggingSeek = false;
                    onSeek(v);
                  }}
                />
              </div>
              <span class="time-label">{formatMs(effDur)}</span>
            </div>

            <div class="fs-controls">
              <button class="icon-btn lg" onclick={onPrev}>
                <Icon name="prev" size={22} />
              </button>
              <button class="np-play fs-play" class:playing={isPlaying} onclick={onTogglePlayPause}>
                <span class="np-play-stack">
                  <span class="play-glyph" class:visible={!isPlaying}><Icon name="play" size={24} /></span>
                  <span class="pause-glyph" class:visible={isPlaying}><Icon name="pause" size={24} /></span>
                </span>
              </button>
              <button class="icon-btn lg" onclick={onNext}>
                <Icon name="next" size={22} />
              </button>
            </div>
          </div>
        </div>
      </div>
    {/if}
  </section>
{/if}

<style>
  .np-overlay {
    position: absolute;
    inset: 48px 0 0 0;
    z-index: 33;
    display: flex;
    flex-direction: column;
    padding: 16px 28px 24px 28px;
    background: var(--md-surface);
    overflow: hidden;
  }

  .np-overlay.is-fullscreen {
    inset: 0 !important;
    z-index: 95;
  }

  .np-overlay.bg-clip-active {
    background: transparent;
  }

  :root[data-surface='glass'] .np-overlay {
    inset: 0;
    padding: 68px 28px 24px 28px;
    background: rgba(var(--md-surface-rgb), 0.78);
    backdrop-filter: blur(36px) saturate(185%);
    -webkit-backdrop-filter: blur(36px) saturate(185%);
  }

  :root[data-surface='glass'] .np-overlay.bg-clip-active {
    background: rgba(0, 0, 0, 0.25);
    backdrop-filter: none;
    -webkit-backdrop-filter: none;
  }

  :root[data-theme='amoled'] .np-overlay:not(.bg-clip-active) {
    background: #000000;
  }

  .np-backdrop {
    position: absolute;
    inset: -44px;
    background-size: cover;
    background-position: center;
    filter: blur(76px) saturate(1.7) brightness(0.45);
    opacity: 0.72;
    transform: scale(1.12);
    pointer-events: none;
  }

  :root[data-theme='amoled'] .np-backdrop {
    opacity: 0.34;
    filter: blur(88px) saturate(1.4) brightness(0.32);
  }

  .np-scrim {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      180deg,
      rgba(var(--md-surface-rgb), 0.35) 0%,
      rgba(var(--md-surface-rgb), 0.86) 100%
    );
    pointer-events: none;
  }

  .np-scrim.video-bg {
    background: linear-gradient(
      180deg,
      rgba(0, 0, 0, 0.56) 0%,
      rgba(0, 0, 0, 0.80) 100%
    );
  }

  :root[data-theme='amoled'] .np-scrim {
    background: linear-gradient(
      180deg,
      rgba(0, 0, 0, 0.52) 0%,
      rgba(0, 0, 0, 0.96) 100%
    );
  }

  .np-header {
    position: relative;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 16px;
  }

  .np-header-modes {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .fs-header-btn {
    background: color-mix(in srgb, var(--md-surface-high) 76%, transparent);
    color: var(--md-on-surface);
  }

  .np-grid {
    position: relative;
    z-index: 2;
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(290px, 410px) minmax(360px, 1fr);
    gap: 32px;
    max-width: 1180px;
    width: 100%;
    margin: 0 auto;
    align-items: center;
  }

  @media (max-width: 840px) {
    .np-grid {
      grid-template-columns: 1fr;
      gap: 18px;
    }
    .art-frame {
      max-width: 220px !important;
    }
  }

  .np-left {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .art-frame {
    position: relative;
    width: 100%;
    max-width: min(350px, 42vh);
    aspect-ratio: 1;
    border-radius: 28px;
    overflow: hidden;
    align-self: center;
    background: var(--md-surface-highest);
    box-shadow: 0 24px 52px rgba(0, 0, 0, 0.42);
    transition:
      max-width 320ms var(--ease-smooth),
      aspect-ratio 320ms var(--ease-smooth),
      border-radius 280ms var(--ease-smooth);
  }

  .art-frame.video-mode {
    max-width: min(440px, 100%);
    aspect-ratio: 16 / 9;
    border-radius: 20px;
    background: var(--md-surface-highest);
  }

  .art-poster,
  .clip-video {
    width: 100%;
    height: 100%;
    display: block;
  }

  .art-poster {
    object-fit: cover;
  }

  .clip-video {
    position: absolute;
    inset: 0;
    object-fit: contain;
    background: transparent;
    cursor: pointer;
    opacity: 0;
    transition: opacity 280ms var(--ease-smooth);
  }

  .clip-video.ready {
    opacity: 1;
  }

  .video-fs-fab {
    position: absolute;
    right: 10px;
    bottom: 10px;
    width: 34px;
    height: 34px;
    border-radius: 999px;
    background: rgba(12, 12, 16, 0.64);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    color: #fff;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transform: scale(0.9);
    transition:
      opacity 180ms ease,
      transform 220ms var(--ease-smooth),
      background-color 160ms ease;
    z-index: 3;
  }

  .art-frame.video-mode:hover .video-fs-fab {
    opacity: 1;
    transform: scale(1);
  }

  .video-fs-fab:hover {
    background: rgba(12, 12, 16, 0.86);
    transform: scale(1.08) !important;
  }

  .clip-status-pill {
    position: absolute;
    left: 50%;
    bottom: 12px;
    transform: translateX(-50%);
    max-width: calc(100% - 24px);
    padding: 6px 12px;
    border-radius: 999px;
    background: rgba(14, 15, 20, 0.76);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: 0 6px 18px rgba(0, 0, 0, 0.35), inset 0 1px 0 rgba(255, 255, 255, 0.14);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: #fff;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
    z-index: 3;
  }

  .clip-pill-retry {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    color: #fff;
    transition: background-color 140ms ease;
  }

  .clip-pill-retry:hover {
    background: rgba(255, 255, 255, 0.25);
  }

  .art-empty {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
    padding: 16px;
    text-align: center;
  }

  .np-meta {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .np-title-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
  }

  .np-title-actions {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-shrink: 0;
  }

  .like-btn.liked {
    color: var(--md-primary);
  }

  .like-btn.liked :global(svg) {
    animation: np-heart-pop 340ms var(--ease-smooth);
  }

  @keyframes np-heart-pop {
    0% { transform: scale(0.82); }
    50% { transform: scale(1.24); }
    100% { transform: scale(1); }
  }

  .dl-spin {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--md-primary) 25%, transparent);
    border-top-color: var(--md-primary);
    animation: spin 0.8s linear infinite;
  }

  .np-title-row h2 {
    margin: 0;
    font-size: 22px;
    font-weight: 700;
    line-height: 1.25;
  }

  .np-artist {
    font-size: 14.5px;
    color: var(--md-on-surface-variant);
  }

  .np-album {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
    color: var(--md-on-surface-variant);
    opacity: 0.9;
    max-width: 100%;
  }

  .album-link {
    text-align: left;
    color: inherit;
    font: inherit;
  }

  .album-link:hover,
  .artist-link:hover {
    text-decoration: underline;
    color: var(--md-primary);
  }

  .np-controls {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .seek-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .seek-wrap {
    flex: 1;
    min-width: 0;
  }

  .time-label {
    font-size: 12px;
    color: var(--md-on-surface-variant);
    font-variant-numeric: tabular-nums;
    min-width: 36px;
    text-align: center;
  }

  .btn-bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 18px;
  }

  .icon-btn.lg {
    width: 44px;
    height: 44px;
  }

  .np-play {
    width: 62px;
    height: 62px;
    border-radius: 999px;
    background: var(--md-primary);
    color: var(--md-on-primary);
    display: flex;
    align-items: center;
    justify-content: center;
    transition:
      transform 300ms var(--ease-smooth),
      border-radius 380ms var(--ease-smooth),
      background-color 220ms var(--spring-effects),
      box-shadow 260ms var(--ease-smooth),
      filter 180ms var(--spring-effects);
  }

  .np-play.playing {
    border-radius: 20px;
  }

  :root[data-surface='glass'] .np-play {
    background: color-mix(in srgb, var(--md-primary) 86%, rgba(255, 255, 255, 0.2));
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.35),
      0 6px 22px rgba(var(--md-primary-rgb), 0.32);
  }

  :root[data-surface='glass'] .np-play.playing,
  :root[data-surface='glass'] .np-play:active {
    border-radius: 999px;
  }

  .np-play:hover {
    transform: scale(1.06);
    filter: brightness(1.06);
  }

  .np-play:active {
    transform: scale(0.93);
    border-radius: 16px;
  }

  .np-play-stack {
    position: relative;
    width: 26px;
    height: 26px;
    display: block;
  }

  .play-glyph,
  .pause-glyph {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transform: scale(0.62) rotate(-14deg);
    transition:
      opacity 220ms var(--ease-smooth),
      transform 280ms var(--ease-smooth);
  }

  .play-glyph.visible,
  .pause-glyph.visible {
    opacity: 1;
    transform: scale(1) rotate(0deg);
  }

  .np-vol-row {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 0 28px;
  }

  .np-vol-slider {
    width: 140px;
  }

  .spinner.on-primary {
    border-color: color-mix(in srgb, var(--md-on-primary) 28%, transparent);
    border-top-color: var(--md-on-primary);
  }

  /* Outer rounded card clips cleanly; inner scroll container keeps scrollbar away from corners */
  .np-right {
    position: relative;
    height: 100%;
    max-height: 76vh;
    border-radius: 28px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
  }

  .np-right-scroll {
    flex: 1;
    min-height: 0;
    padding: 22px 18px 22px 26px;
  }

  .np-right-scroll::-webkit-scrollbar-track {
    margin-block: 20px;
  }

  .lyrics-head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }

  .lyrics-badge-wrap {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .lyrics-badge {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--md-primary);
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }

  .clip-retry-btn {
    margin-top: 4px;
  }

  .sync-stepper {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 4px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    font-size: 11px;
    font-variant-numeric: tabular-nums;
  }

  .sync-btn,
  .sync-val {
    padding: 3px 6px;
    border-radius: 999px;
    color: var(--md-on-surface-variant);
    transition: background-color 140ms var(--spring-effects), color 140ms var(--spring-effects);
  }

  .sync-btn:hover,
  .sync-val:hover {
    background: color-mix(in srgb, var(--md-on-surface) 10%, transparent);
    color: var(--md-on-surface);
  }

  .sync-val.non-zero {
    color: var(--md-primary);
    font-weight: 700;
  }

  .lyrics-mask {
    mask-image: linear-gradient(to bottom, transparent 0%, #000 5%, #000 88%, transparent 100%);
    -webkit-mask-image: linear-gradient(to bottom, transparent 0%, #000 5%, #000 88%, transparent 100%);
  }

  .lyrics-list {
    display: flex;
    flex-direction: column;
    gap: 7px;
    padding: 16px 12px 150px 4px;
  }

  .lyric-line {
    position: relative;
    width: calc(100% - 14px);
    text-align: left;
    font-size: 20.5px;
    line-height: 1.46;
    font-weight: 600;
    letter-spacing: -0.015em;
    text-wrap: balance;
    color: color-mix(in srgb, var(--md-on-surface) 32%, transparent);
    padding: 10px 14px;
    border-radius: 16px;
    transform-origin: left center;
    filter: blur(0px);
    transition:
      color 320ms var(--ease-smooth),
      transform 380ms var(--ease-smooth),
      filter 320ms var(--ease-smooth),
      opacity 320ms var(--ease-smooth),
      box-shadow 320ms var(--ease-smooth),
      background-color 240ms ease;
  }

  .lyric-line.near {
    color: color-mix(in srgb, var(--md-on-surface) 54%, transparent);
    filter: blur(0.25px);
  }

  .lyric-line.far {
    color: color-mix(in srgb, var(--md-on-surface) 28%, transparent);
    filter: blur(0.8px);
  }

  .lyric-line.past {
    color: color-mix(in srgb, var(--md-on-surface) 28%, transparent);
    filter: blur(0.55px);
  }

  :root[data-theme='light'] .lyric-line {
    color: color-mix(in srgb, var(--md-on-surface) 38%, transparent);
  }

  :root[data-theme='light'] .lyric-line.near {
    color: color-mix(in srgb, var(--md-on-surface) 62%, transparent);
  }

  :root[data-theme='amoled'] .lyric-line {
    color: rgba(255, 255, 255, 0.28);
  }

  :root[data-theme='amoled'] .lyric-line.near {
    color: rgba(255, 255, 255, 0.56);
  }

  .np-overlay.bg-clip-active .np-right {
    background: rgba(12, 14, 20, 0.56);
    backdrop-filter: blur(24px) saturate(1.28);
    -webkit-backdrop-filter: blur(24px) saturate(1.28);
    border: 1px solid rgba(255, 255, 255, 0.14);
    color: rgba(255, 255, 255, 0.94);
  }

  .np-overlay.bg-clip-active .lyrics-badge,
  .np-overlay.bg-clip-active .sync-val.non-zero {
    color: #ffffff;
  }

  .np-overlay.bg-clip-active .sync-stepper {
    background: rgba(255, 255, 255, 0.14);
  }

  .np-overlay.bg-clip-active .sync-btn,
  .np-overlay.bg-clip-active .sync-val,
  .np-overlay.bg-clip-active .muted {
    color: rgba(255, 255, 255, 0.8);
  }

  .np-overlay.bg-clip-active .lyric-line {
    color: rgba(255, 255, 255, 0.44);
    text-shadow: 0 2px 10px rgba(0, 0, 0, 0.55);
  }

  .np-overlay.bg-clip-active .lyric-line.near {
    color: rgba(255, 255, 255, 0.72);
  }

  .np-overlay.bg-clip-active .lyric-line.active,
  :root[data-theme='light'] .np-overlay.bg-clip-active .lyric-line.active {
    color: #ffffff;
    background: color-mix(in srgb, var(--md-primary) 30%, rgba(16, 18, 26, 0.45));
    text-shadow: 0 2px 18px rgba(0, 0, 0, 0.72);
  }

  .np-overlay.bg-clip-active .plain-lyrics {
    color: rgba(255, 255, 255, 0.94);
    text-shadow: 0 2px 12px rgba(0, 0, 0, 0.6);
  }

  .lyric-line:hover {
    filter: blur(0px);
    color: var(--md-on-surface);
    background: color-mix(in srgb, var(--md-on-surface) 7%, transparent);
  }

  .lyric-line.active {
    filter: blur(0px);
    color: #ffffff;
    font-weight: 800;
    transform: scale(1.02) translateX(4px);
    background: color-mix(in srgb, var(--md-primary) 17%, transparent);
    box-shadow:
      inset 3.5px 0 0 var(--md-primary),
      0 8px 24px rgba(0, 0, 0, 0.18);
    text-shadow: 0 2px 20px rgba(var(--md-primary-rgb), 0.48);
  }

  .lyric-interlude {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    padding: 8px 14px;
    margin: 2px 0 4px 4px;
    border-radius: 999px;
    width: fit-content;
    background: color-mix(in srgb, var(--md-primary) 13%, transparent);
    color: var(--md-primary);
  }

  .interlude-dots {
    display: inline-flex;
    align-items: center;
    gap: 5px;
  }

  .interlude-dots span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    animation: interlude-bounce 1.2s ease-in-out infinite;
  }

  .interlude-dots span:nth-child(2) {
    animation-delay: 0.2s;
  }

  .interlude-dots span:nth-child(3) {
    animation-delay: 0.4s;
  }

  @keyframes interlude-bounce {
    0%, 80%, 100% {
      opacity: 0.35;
      transform: scale(0.8);
    }
    40% {
      opacity: 1;
      transform: scale(1.2);
    }
  }

  :root[data-theme='light'] .lyric-line.active {
    color: var(--md-on-surface);
  }

  .lyric-text {
    position: relative;
    z-index: 1;
  }

  .lyric-progress {
    position: absolute;
    left: 14px;
    bottom: 4px;
    height: 3px;
    max-width: calc(100% - 28px);
    border-radius: 99px;
    background: linear-gradient(90deg, var(--md-primary), var(--md-tertiary));
    opacity: 0.94;
    transition: width 140ms linear;
  }

  .plain-lyrics {
    white-space: pre-wrap;
    font-family: inherit;
    font-size: 16px;
    line-height: 1.78;
    color: var(--md-on-surface);
    margin: 12px 0 0 0;
  }

  .center-state {
    height: 100%;
    min-height: 240px;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 12px;
    font-size: 15px;
  }

  .center-state.col {
    flex-direction: column;
  }

  .no-lyrics-actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
  }

  .muted {
    color: var(--md-on-surface-variant);
  }

  .queue-head-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-bottom: 10px;
  }

  .q-head-btns {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .q-head-btns .sync-btn {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 10px;
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    font-size: 11.5px;
    font-weight: 600;
  }

  .q-head-btns .sync-btn.active-q {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
  }

  .queue-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .q-item {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 10px;
    border-radius: 14px;
    cursor: grab;
    border: 1px solid transparent;
    transition: background-color 140ms ease, border-color 140ms ease;
  }

  .q-item.drag-over {
    border-color: var(--md-primary);
    background: color-mix(in srgb, var(--md-primary) 16%, transparent);
  }

  .q-item.current {
    background: color-mix(in srgb, var(--md-primary-container) 55%, transparent);
  }

  .q-row-acts {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0.72;
    transition: opacity 150ms ease;
  }

  .q-item:hover .q-row-acts {
    opacity: 1;
  }

  .q-idx {
    width: 24px;
    text-align: center;
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .q-item img {
    width: 40px;
    height: 40px;
    border-radius: 9px;
    object-fit: cover;
  }

  .q-meta {
    flex: 1;
    min-width: 0;
  }

  .q-title {
    font-size: 13.5px;
    font-weight: 600;
  }

  .q-sub {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .icon-btn.sm {
    width: 30px;
    height: 30px;
  }

  /* Fullscreen Video Cinema Mode */
  .fs-stage {
    position: fixed;
    inset: 0;
    z-index: 95;
    background: #000;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .fs-backdrop {
    position: absolute;
    inset: -40px;
    background-size: cover;
    background-position: center;
    filter: blur(56px) saturate(1.4) brightness(0.45);
    transform: scale(1.1);
    pointer-events: none;
  }

  .fs-video {
    position: relative;
    z-index: 1;
    width: 100%;
    height: 100%;
    object-fit: contain;
    cursor: pointer;
    opacity: 0;
    transition: opacity 260ms var(--ease-smooth);
  }

  .fs-video.ready {
    opacity: 1;
  }

  .queue-title-col {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .queue-source {
    font-size: 12px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
  }

  .hdr-pop-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .sleep-pill {
    font-size: 11px;
    font-weight: 700;
    padding: 3px 8px;
    border-radius: 999px;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    font-variant-numeric: tabular-nums;
  }

  .hdr-popover {
    position: absolute;
    right: 0;
    top: calc(100% + 8px);
    min-width: 170px;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    z-index: 80;
  }

  .eq-popover {
    min-width: 310px;
    max-width: 350px;
    max-height: 76vh;
    overflow-y: auto;
    padding: 12px;
    gap: 10px;
  }

  .pop-empty {
    padding: 8px 10px;
    font-size: 12px;
    color: var(--md-on-surface-variant);
    max-width: 240px;
  }

  .pop-sub {
    font-size: 11px;
    color: var(--md-on-surface-variant);
    margin-left: 8px;
  }

  .custom-preset-chip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 3px 6px 3px 9px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    color: var(--md-on-surface);
  }

  .custom-preset-chip.selected {
    background: color-mix(in srgb, var(--md-primary) 22%, transparent);
    color: var(--md-primary);
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--md-primary) 45%, transparent);
  }

  .custom-preset-btn {
    color: inherit;
    font: inherit;
  }

  .custom-preset-del {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    opacity: 0.7;
    color: inherit;
  }

  .custom-preset-del:hover {
    opacity: 1;
  }

  .eq-save-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .eq-preset-input {
    flex: 1;
    min-width: 0;
    padding: 5px 9px;
    border-radius: 10px;
    border: 1px solid color-mix(in srgb, var(--md-outline) 35%, transparent);
    background: color-mix(in srgb, var(--md-surface) 72%, transparent);
    color: var(--md-on-surface);
    font-size: 11.5px;
  }

  .eq-save-btn:disabled {
    opacity: 0.45;
  }

  .pop-title {
    font-size: 11.5px;
    font-weight: 700;
    color: var(--md-primary);
    padding: 2px 6px 4px;
  }

  .pop-item {
    text-align: left;
    padding: 7px 10px;
    border-radius: 10px;
    font-size: 12.5px;
    color: var(--md-on-surface);
  }

  .pop-item:hover {
    background: color-mix(in srgb, var(--md-primary) 16%, transparent);
  }

  .eq-toggle-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 12.5px;
    font-weight: 600;
  }

  .eq-presets {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  .sm-chip {
    padding: 4px 8px;
    font-size: 11px;
  }

  .eq-bands-v {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 6px;
    padding: 8px 6px 6px 6px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--md-on-surface) 4%, transparent);
  }

  .eq-band-v-col {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .eq-v-slider-sm {
    height: 104px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .eq-v-slider-sm :global(.m3-slider.vertical) {
    height: 100px;
  }

  .eq-band-row {
    display: grid;
    grid-template-columns: 82px 1fr 42px;
    align-items: center;
    gap: 8px;
    font-size: 11.5px;
  }

  .eq-lbl {
    color: var(--md-on-surface-variant);
    font-weight: 600;
  }

  .eq-val {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }

  .fs-hud {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    padding: 22px 30px 28px 30px;
    background: linear-gradient(
      180deg,
      rgba(0, 0, 0, 0.72) 0%,
      transparent 22%,
      transparent 72%,
      rgba(0, 0, 0, 0.84) 100%
    );
    pointer-events: none;
    transition: opacity 280ms ease;
  }

  .fs-hud.hidden {
    opacity: 0;
  }

  .fs-top,
  .fs-bottom {
    pointer-events: auto;
  }

  .fs-hud.hidden .fs-top,
  .fs-hud.hidden .fs-bottom {
    pointer-events: none;
  }

  .fs-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  .fs-meta {
    min-width: 0;
  }

  .fs-title {
    font-size: 20px;
    font-weight: 700;
    color: #fff;
  }

  .fs-sub {
    font-size: 13.5px;
    color: rgba(255, 255, 255, 0.74);
  }

  .fs-exit-btn {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 9px 16px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    backdrop-filter: blur(16px);
    -webkit-backdrop-filter: blur(16px);
    color: #fff;
    font-size: 13px;
    font-weight: 600;
    transition: background-color 160ms ease, transform 200ms var(--ease-smooth);
  }

  .fs-exit-btn:hover {
    background: rgba(255, 255, 255, 0.24);
    transform: scale(1.03);
  }

  .fs-bottom {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 720px;
    width: 100%;
    margin: 0 auto;
  }

  .fs-controls {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 18px;
  }

  .fs-play {
    width: 54px;
    height: 54px;
  }

  .src-pop-wrap {
    position: relative;
  }

  .lyrics-source-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 5px 10px;
    border-radius: 999px;
    font-size: 11.5px;
    font-weight: 700;
    color: var(--md-primary);
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
    max-width: 190px;
  }

  .lyrics-source-pill span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .np-overlay.bg-clip-active .lyrics-source-pill {
    color: #fff;
    background: rgba(255, 255, 255, 0.16);
  }

  .lyrics-source-menu {
    position: absolute;
    top: calc(100% + 6px);
    left: 0;
    z-index: 40;
    width: 280px;
    padding: 10px;
    border-radius: 16px;
    background: var(--md-surface-container-high, #222);
    border: 1px solid var(--md-outline-variant);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.4);
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .src-menu-title {
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--md-on-surface-variant);
    padding: 2px 6px 4px;
  }

  .src-menu-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 10px;
    font-size: 12.5px;
    font-weight: 600;
    color: var(--md-on-surface);
    text-align: left;
  }

  .src-menu-item:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .src-menu-item.active {
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
  }

  .src-menu-tags {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .src-tag {
    font-size: 10px;
    padding: 2px 6px;
    border-radius: 999px;
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
  }
</style>
