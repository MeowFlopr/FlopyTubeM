<script lang="ts">
  import Icon from './Icon.svelte';
  import M3Slider from './M3Slider.svelte';
  import type { ClipDisplayMode, PlaybackStatePayload } from '../lib/types';
  import type { Translations } from '../lib/i18n';
  import { formatArtists, formatMs, upgradeThumbUrl } from '../lib/ipc';

  let {
    playback,
    positionMs,
    durationMs,
    t,
    expanded,
    clipMode = 'artwork',
    onTogglePlayPause,
    onPrev,
    onNext,
    onSeek,
    onVolume,
    onToggleShuffle,
    onCycleRepeat,
    onToggleExpand,
    onToggleLike,
    onOpenArtist,
    onOpenAlbum,
    onResetClipMode,
    onToggleMiniPlayer,
  }: {
    playback: PlaybackStatePayload;
    positionMs: number;
    durationMs: number;
    t: Translations;
    expanded: boolean;
    clipMode?: ClipDisplayMode;
    onTogglePlayPause: () => void;
    onPrev: () => void;
    onNext: () => void;
    onSeek: (ms: number) => void;
    onVolume: (v: number) => void;
    onToggleShuffle: () => void;
    onCycleRepeat: () => void;
    onToggleExpand: () => void;
    onToggleLike: () => void;
    onOpenArtist: (artistId: string | null, artistName?: string, trackId?: string, trackTitle?: string) => void;
    onOpenAlbum?: (albumId: string) => void;
    onResetClipMode?: () => void;
    onToggleMiniPlayer?: () => void;
  } = $props();

  let draggingSeek = $state(false);
  let dragMs = $state(0);

  let track = $derived(playback.currentTrack ?? null);
  const thumbUrl = $derived(upgradeThumbUrl(track?.thumbnailUrl));
  const effectiveDuration = $derived(
    durationMs > 0
      ? durationMs
      : playback.durationMs > 0
        ? playback.durationMs
        : (playback.activeStream?.durationMs ?? 0) > 0
          ? (playback.activeStream?.durationMs ?? 0)
          : (track?.durationSeconds ?? 0) * 1000,
  );
  const displayPos = $derived(draggingSeek ? dragMs : positionMs);
  const isBusy = $derived(
    playback.status === 'RESOLVING' || playback.status === 'BUFFERING',
  );
  const isPlaying = $derived(playback.status === 'PLAYING');
  const firstArtistId = $derived(track?.artists.find((a) => a.id)?.id ?? null);
  const firstArtistName = $derived(track?.artists.find((a) => a.name.trim())?.name.trim() ?? '');
</script>

<footer class="player-bar surface-chrome">
  <div class="pb-left">
    {#if track}
      <button class="cover-btn" onclick={onToggleExpand} title={t.lyrics}>
        {#key thumbUrl ?? 'empty'}
          {#if thumbUrl}
            <img class="cover-img" src={thumbUrl} alt={track.title} />
          {:else}
            <div class="cover-empty"><Icon name="musicNote" size={20} /></div>
          {/if}
        {/key}
      </button>
      <div class="meta-col">
        <button class="pb-title line-clamp-1" onclick={onToggleExpand}>
          {track.title}
        </button>
        <div class="pb-artist line-clamp-1">
          {#if firstArtistId || (firstArtistName && firstArtistName !== 'Unknown Artist')}
            <button class="link-btn" onclick={() => onOpenArtist(firstArtistId, firstArtistName, track.id, track.title)}>
              {formatArtists(track)}
            </button>
          {:else}
            {formatArtists(track)}
          {/if}
          {#if track.album?.name}
            <span class="pb-dot">·</span>
            {#if track.album.id && onOpenAlbum}
              <button class="link-btn" onclick={() => onOpenAlbum(track.album!.id!)}>
                {track.album.name}
              </button>
            {:else}
              <span>{track.album.name}</span>
            {/if}
          {/if}
        </div>
      </div>
      <button
        class="icon-btn like-btn"
        class:liked={track.likeStatus === 'LIKE'}
        onclick={onToggleLike}
        title={track.likeStatus === 'LIKE' ? t.unlike : t.like}
      >
        <Icon name="heart" filled={track.likeStatus === 'LIKE'} size={19} />
      </button>
    {:else}
      <div class="cover-empty idle"><Icon name="musicNote" size={20} /></div>
      <div class="meta-col">
        <div class="pb-title">{t.noTracksPlaying}</div>
        <div class="pb-artist">{t.selectTrackHint}</div>
      </div>
    {/if}
  </div>

  <div class="pb-center">
    <div class="transport-row">
      <button
        class="icon-btn sm"
        class:active={playback.isShuffleEnabled}
        onclick={onToggleShuffle}
        title={t.shuffle}
      >
        <Icon name="shuffle" size={16} />
      </button>
      <button class="icon-btn" onclick={onPrev} disabled={!track} title="Previous">
        <Icon name="prev" size={19} />
      </button>
      <button
        class="play-fab"
        class:playing={isPlaying}
        onclick={onTogglePlayPause}
        disabled={!track}
        title="Play / Pause"
      >
        {#if isBusy}
          <span class="spinner on-primary"></span>
        {:else}
          <span class="play-icon-stack">
            <span class="play-glyph" class:visible={!isPlaying}><Icon name="play" size={20} /></span>
            <span class="pause-glyph" class:visible={isPlaying}><Icon name="pause" size={20} /></span>
          </span>
        {/if}
      </button>
      <button class="icon-btn" onclick={onNext} disabled={!track} title="Next">
        <Icon name="next" size={19} />
      </button>
      <button
        class="icon-btn sm"
        class:active={playback.repeatMode !== 'OFF'}
        onclick={onCycleRepeat}
        title={t.repeat}
      >
        <Icon name={playback.repeatMode === 'ONE' ? 'repeatOne' : 'repeat'} size={16} />
      </button>
    </div>

    <div class="seek-row">
      <span class="time-label">{formatMs(displayPos)}</span>
      <div class="seek-slider-wrap">
        <M3Slider
          value={displayPos}
          min={0}
          max={effectiveDuration}
          step={100}
          compact
          wavy={isPlaying}
          formatTooltip={formatMs}
          disabled={!track || effectiveDuration <= 0}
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
      <span class="time-label">{formatMs(effectiveDuration)}</span>
    </div>
  </div>

  <div class="pb-right">
    {#if clipMode !== 'artwork' && track && onResetClipMode}
      <button
        class="clip-pill"
        onclick={onResetClipMode}
        title={t.artworkMode}
      >
        <Icon name={clipMode === 'background' ? 'sparkles' : 'video'} size={13} />
        <span>{clipMode === 'background' ? t.backgroundClipMode : t.videoClip}</span>
        <Icon name="close" size={12} />
      </button>
    {/if}

    {#if playback.activeStream}
      <span class="stream-badge" title={playback.activeStream.clientUsed}>
        {playback.activeStream.codec.toUpperCase()} {Math.round(playback.activeStream.bitrateBps / 1000)}k
      </span>
    {/if}

    <button
      class="icon-btn sm"
      onclick={() => onVolume(playback.volume > 0 ? 0 : 0.8)}
      title="Mute"
    >
      <Icon name={playback.volume <= 0.01 ? 'volumeMute' : 'volumeHigh'} size={17} />
    </button>

    <div class="vol-wrap">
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

    {#if onToggleMiniPlayer}
      <button
        class="icon-btn sm"
        onclick={onToggleMiniPlayer}
        title={t.miniPlayer}
      >
        <Icon name="pip" size={17} />
      </button>
    {/if}

    <button
      class="icon-btn"
      class:active={expanded}
      onclick={onToggleExpand}
      disabled={!track}
      title={`${t.lyrics} & ${t.queue}`}
    >
      <Icon name={expanded ? 'chevronDown' : 'chevronUp'} size={19} />
    </button>
  </div>
</footer>

<style>
  .player-bar {
    margin: 0 12px 12px 12px;
    padding: 10px 20px;
    height: 86px;
    flex-shrink: 0;
    display: grid;
    grid-template-columns: minmax(220px, 1.1fr) minmax(320px, 1.4fr) minmax(210px, 1fr);
    align-items: center;
    gap: 18px;
    border-radius: 28px;
    z-index: 32;
    background: color-mix(in srgb, var(--md-surface-high) 86%, var(--md-primary-container) 14%);
  }

  :root[data-theme='amoled'] .player-bar {
    background: #08080b;
  }

  :root[data-surface='glass'] .player-bar {
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: 12px;
    margin: 0;
    border-radius: 32px;
    background: color-mix(
      in srgb,
      rgba(var(--md-container-rgb), 0.46) 80%,
      rgba(var(--md-primary-rgb), 0.18)
    );
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.34),
      inset 0 -1px 0 rgba(0, 0, 0, 0.22),
      0 18px 46px rgba(0, 0, 0, 0.36);
  }

  :root[data-theme='amoled'][data-surface='glass'] .player-bar {
    background: rgba(8, 8, 12, 0.78);
  }

  .like-btn.liked {
    color: var(--md-primary);
  }

  .like-btn.liked :global(svg) {
    animation: heart-pop 340ms var(--ease-smooth);
  }

  @keyframes heart-pop {
    0% { transform: scale(0.82); }
    50% { transform: scale(1.22); }
    100% { transform: scale(1); }
  }

  .pb-left {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .cover-btn,
  .cover-empty {
    width: 56px;
    height: 56px;
    border-radius: 15px;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
    transition: transform 260ms var(--spring-spatial);
  }

  .cover-btn:hover {
    transform: scale(1.05);
  }

  .cover-btn img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    animation: cover-pop 280ms var(--spring-spatial);
  }

  @keyframes cover-pop {
    from { opacity: 0; transform: scale(0.9); }
    to { opacity: 1; transform: scale(1); }
  }

  .cover-empty.idle {
    opacity: 0.65;
  }

  .meta-col {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .pb-title {
    text-align: left;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--md-on-surface);
  }

  .pb-title:hover {
    text-decoration: underline;
  }

  .pb-artist {
    font-size: 12px;
    color: var(--md-on-surface-variant);
  }

  .pb-dot {
    margin: 0 4px;
    opacity: 0.6;
  }

  .link-btn:hover {
    text-decoration: underline;
    color: var(--md-on-surface);
  }

  .pb-center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
  }

  .transport-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .icon-btn.sm {
    width: 32px;
    height: 32px;
  }

  /* Smooth shape-morphing Play/Pause FAB */
  .play-fab {
    width: 44px;
    height: 44px;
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

  .play-fab.playing {
    border-radius: 15px;
  }

  :root[data-surface='glass'] .play-fab {
    background: color-mix(in srgb, var(--md-primary) 88%, rgba(255, 255, 255, 0.24));
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.42),
      0 6px 20px rgba(var(--md-primary-rgb), 0.38);
  }

  :root[data-surface='glass'] .play-fab.playing {
    border-radius: 15px;
  }

  :root[data-surface='glass'] .play-fab:active:not(:disabled) {
    border-radius: 13px;
  }

  .play-fab:hover:not(:disabled) {
    transform: scale(1.06);
    filter: brightness(1.07);
  }

  .play-fab:active:not(:disabled) {
    transform: scale(0.93);
    border-radius: 13px;
  }

  .play-fab:disabled {
    opacity: 0.42;
    cursor: default;
  }

  .play-icon-stack {
    position: relative;
    width: 20px;
    height: 20px;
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

  .spinner.on-primary {
    border-color: color-mix(in srgb, var(--md-on-primary) 28%, transparent);
    border-top-color: var(--md-on-primary);
  }

  .seek-row {
    width: 100%;
    max-width: 480px;
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .seek-slider-wrap {
    flex: 1;
    min-width: 0;
  }

  .time-label {
    font-size: 11px;
    color: var(--md-on-surface-variant);
    font-variant-numeric: tabular-nums;
    min-width: 34px;
    text-align: center;
  }

  .pb-right {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 8px;
  }

  .vol-wrap {
    flex: 0 0 96px;
  }

  .stream-badge {
    font-size: 10.5px;
    font-weight: 700;
    padding: 4px 9px;
    border-radius: 999px;
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
    letter-spacing: 0.02em;
  }

  .clip-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border-radius: 999px;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    font-size: 11px;
    font-weight: 700;
    transition: transform 180ms var(--ease-smooth), filter 160ms ease;
  }

  .clip-pill:hover {
    filter: brightness(1.08);
    transform: scale(1.03);
  }
</style>
