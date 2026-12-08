<script lang="ts">
  import { listen } from '@tauri-apps/api/event';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import Icon from './Icon.svelte';
  import { getTranslations } from '../lib/i18n';
  import { formatArtists, formatMs, ipc, upgradeThumbUrl } from '../lib/ipc';
  import { applyThemeTokens, extractSeedFromArtwork } from '../lib/theme';
  import type {
    PlaybackPositionPayload,
    PlaybackStatePayload,
    UserPreferences,
  } from '../lib/types';

  const appWin = getCurrentWindow();

  let prefs = $state<UserPreferences | null>(null);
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
  let positionMs = $state(0);
  let durationMs = $state(0);
  let dynamicSeed = $state<number | null>(null);
  let lastArt = '';

  const t = $derived(getTranslations(prefs?.language ?? 'RU'));
  const track = $derived(playback.currentTrack ?? null);
  const thumbUrl = $derived(upgradeThumbUrl(track?.thumbnailUrl));
  const isPlaying = $derived(playback.status === 'PLAYING');
  const effDur = $derived(
    durationMs > 0
      ? durationMs
      : playback.durationMs > 0
        ? playback.durationMs
        : (track?.durationSeconds ?? 0) * 1000,
  );
  const progressPct = $derived(
    effDur > 0 ? Math.min(100, Math.max(0, (positionMs / effDur) * 100)) : 0,
  );

  $effect(() => {
    void ipc.getBootstrapState().then((boot) => {
      prefs = boot.preferences;
      playback = boot.playbackState;
      positionMs = boot.playbackState.positionMs;
      durationMs = boot.playbackState.durationMs;
      applyThemeTokens(boot.preferences, dynamicSeed);
    });

    const u1 = listen<PlaybackStatePayload>('flopy://playback-state', (e) => {
      playback = e.payload;
      positionMs = e.payload.positionMs;
      durationMs = e.payload.durationMs;
    });
    const u2 = listen<PlaybackPositionPayload>('flopy://playback-pos', (e) => {
      positionMs = e.payload.positionMs;
      if (e.payload.durationMs > 0) durationMs = e.payload.durationMs;
    });

    return () => {
      void u1.then((f) => f());
      void u2.then((f) => f());
    };
  });

  $effect(() => {
    if (!prefs) return;
    applyThemeTokens(prefs, dynamicSeed);
  });

  $effect(() => {
    const thumb = upgradeThumbUrl(playback.currentTrack?.thumbnailUrl);
    if (!thumb || thumb === lastArt) return;
    lastArt = thumb;
    void extractSeedFromArtwork(thumb).then((seed) => {
      if (lastArt === thumb && seed !== null) {
        dynamicSeed = seed;
      }
    });
  });
</script>

<div class="mini-shell" data-tauri-drag-region>
  <div class="mini-row" data-tauri-drag-region>
    <div class="mini-art-wrap" data-tauri-drag-region>
      {#if thumbUrl}
        <img class="mini-art" src={thumbUrl} alt={track?.title ?? ''} data-tauri-drag-region />
      {:else}
        <div class="mini-art-empty" data-tauri-drag-region><Icon name="musicNote" size={24} /></div>
      {/if}
    </div>

    <div class="mini-meta" data-tauri-drag-region>
      <div class="mini-title line-clamp-1" data-tauri-drag-region>
        {track?.title ?? t.noTracksPlaying}
      </div>
      <div class="mini-artist line-clamp-1" data-tauri-drag-region>
        {track ? formatArtists(track) : t.selectTrackHint}
      </div>

      <div class="mini-controls">
        <button class="icon-btn sm" onclick={() => void ipc.skipPrevious()} disabled={!track} title="Previous">
          <Icon name="prev" size={18} />
        </button>
        <button
          class="mini-play"
          onclick={() => void ipc.togglePlayPause()}
          disabled={!track}
          title="Play / Pause"
        >
          <Icon name={isPlaying ? 'pause' : 'play'} size={18} />
        </button>
        <button class="icon-btn sm" onclick={() => void ipc.skipNext()} disabled={!track} title="Next">
          <Icon name="next" size={18} />
        </button>
        <span class="mini-time">{formatMs(positionMs)} / {formatMs(effDur)}</span>
      </div>
    </div>

    <div class="mini-win-actions">
      <button
        class="icon-btn sm"
        onclick={() => void ipc.showMainWindow()}
        title={t.miniOpenMain}
      >
        <Icon name="fullscreen" size={15} />
      </button>
      <button
        class="icon-btn sm"
        onclick={() => void appWin.close()}
        title="Close"
      >
        <Icon name="close" size={15} />
      </button>
    </div>
  </div>

  <div class="mini-progress-track">
    <div class="mini-progress-fill" style="width: {progressPct}%;"></div>
  </div>
</div>

<style>
  .mini-shell {
    width: 100vw;
    height: 100vh;
    padding: 12px 14px 10px 14px;
    border-radius: 22px;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    background: color-mix(in srgb, rgba(var(--md-container-rgb), 0.72) 86%, rgba(var(--md-primary-rgb), 0.16));
    backdrop-filter: blur(28px) saturate(195%);
    -webkit-backdrop-filter: blur(28px) saturate(195%);
    box-shadow:
      inset 0 1px 0.5px rgba(255, 255, 255, 0.25),
      inset 0 0 0 1px rgba(255, 255, 255, 0.12),
      0 14px 32px rgba(0, 0, 0, 0.36);
    color: var(--md-on-surface);
    user-select: none;
    overflow: hidden;
  }

  .mini-row {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .mini-art-wrap {
    flex-shrink: 0;
  }

  .mini-art,
  .mini-art-empty {
    width: 66px;
    height: 66px;
    border-radius: 14px;
    object-fit: cover;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--md-surface-highest);
    box-shadow: 0 6px 16px rgba(0, 0, 0, 0.28);
  }

  .mini-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .mini-title {
    font-size: 13.5px;
    font-weight: 700;
    color: var(--md-on-surface);
  }

  .mini-artist {
    font-size: 11.5px;
    color: var(--md-on-surface-variant);
  }

  .mini-controls {
    margin-top: 4px;
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .mini-play {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--md-primary);
    color: var(--md-on-primary);
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }

  .mini-play:disabled {
    opacity: 0.4;
  }

  .mini-time {
    margin-left: 6px;
    font-size: 10.5px;
    font-variant-numeric: tabular-nums;
    color: var(--md-on-surface-variant);
  }

  .mini-win-actions {
    align-self: flex-start;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .mini-progress-track {
    width: 100%;
    height: 3.5px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--md-on-surface) 14%, transparent);
    overflow: hidden;
  }

  .mini-progress-fill {
    height: 100%;
    border-radius: 999px;
    background: linear-gradient(90deg, var(--md-primary), var(--md-tertiary));
    transition: width 140ms linear;
  }
</style>
