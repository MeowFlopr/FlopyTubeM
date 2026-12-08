<script lang="ts">
  import { scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import type { LocalPlaylistSummary, Track } from '../lib/types';
  import type { Translations } from '../lib/i18n';
  import { formatArtists, formatMs, upgradeThumbUrl } from '../lib/ipc';

  let {
    track,
    index,
    isActive = false,
    isPlaying = false,
    isDownloaded = false,
    isDownloading = false,
    t,
    localPlaylists = [],
    onPlay,
    onPlayNext,
    onAddToQueue,
    onToggleLike,
    onDownload,
    onDeleteDownload,
    onAddToPlaylist,
    onRemoveFromPlaylist,
    onOpenArtist,
  }: {
    track: Track;
    index?: number;
    isActive?: boolean;
    isPlaying?: boolean;
    isDownloaded?: boolean;
    isDownloading?: boolean;
    t: Translations;
    localPlaylists?: LocalPlaylistSummary[];
    onPlay: () => void;
    onPlayNext: () => void;
    onAddToQueue: () => void;
    onToggleLike: () => void;
    onDownload?: () => void;
    onDeleteDownload?: () => void;
    onAddToPlaylist?: (playlistId: string) => void;
    onRemoveFromPlaylist?: () => void;
    onOpenArtist?: (artistId: string | null, artistName?: string, trackId?: string, trackTitle?: string) => void;
  } = $props();

  let menuOpen = $state(false);
  let menuAnchorEl = $state<HTMLDivElement | null>(null);
  const firstArtistId = $derived(track.artists.find((a) => a.id)?.id ?? null);
  const firstArtistName = $derived(track.artists.find((a) => a.name.trim())?.name.trim() ?? '');
  const thumbUrl = $derived(upgradeThumbUrl(track.thumbnailUrl));

  function onWinClick(e: MouseEvent) {
    if (menuOpen && menuAnchorEl && !menuAnchorEl.contains(e.target as Node)) {
      menuOpen = false;
    }
  }
</script>

<svelte:window onclick={onWinClick} />

<div
  class="track-row state-layer"
  class:active={isActive}
  role="button"
  tabindex="0"
  onclick={onPlay}
  onkeydown={(e) => e.key === 'Enter' && onPlay()}
>
  {#if index !== undefined}
    <div class="col-idx">
      {#if isActive && isPlaying}
        <div class="eq-bars" aria-hidden="true">
          <span></span><span></span><span></span>
        </div>
      {:else}
        <span class="idx-num">{index + 1}</span>
      {/if}
    </div>
  {/if}

  <div class="thumb-wrap">
    {#if thumbUrl}
      <img src={thumbUrl} alt={track.title} loading="lazy" />
    {:else}
      <div class="thumb-fallback"><Icon name="musicNote" size={18} /></div>
    {/if}
    <div class="thumb-overlay">
      <Icon name={isActive && isPlaying ? 'pause' : 'play'} size={16} />
    </div>
  </div>

  <div class="col-main">
    <div class="title-line">
      <span class="tr-title line-clamp-1">{track.title}</span>
      {#if track.isExplicit}
        <span class="explicit-badge">E</span>
      {/if}
    </div>
    <div class="tr-sub line-clamp-1">
      {#if (firstArtistId || (firstArtistName && firstArtistName !== 'Unknown Artist')) && onOpenArtist}
        <button
          class="artist-link"
          onclick={(e) => {
            e.stopPropagation();
            onOpenArtist(firstArtistId, firstArtistName, track.id, track.title);
          }}
        >
          {formatArtists(track)}
        </button>
      {:else}
        <span>{formatArtists(track)}</span>
      {/if}
      {#if track.album?.name}
        <span class="sep">·</span>
        <span>{track.album.name}</span>
      {/if}
    </div>
  </div>

  <div class="col-actions">
    <button
      class="icon-btn act-btn"
      class:liked={track.likeStatus === 'LIKE'}
      onclick={(e) => {
        e.stopPropagation();
        onToggleLike();
      }}
      title={track.likeStatus === 'LIKE' ? t.unlike : t.like}
    >
      <Icon name="heart" filled={track.likeStatus === 'LIKE'} size={16} />
    </button>
    <button
      class="icon-btn act-btn"
      onclick={(e) => {
        e.stopPropagation();
        onPlayNext();
      }}
      title={t.playNext}
    >
      <Icon name="playNext" size={16} />
    </button>
    <button
      class="icon-btn act-btn"
      onclick={(e) => {
        e.stopPropagation();
        onAddToQueue();
      }}
      title={t.addToQueue}
    >
      <Icon name="queue" size={16} />
    </button>
    {#if isDownloaded && onDeleteDownload}
      <button
        class="icon-btn act-btn dl-done"
        onclick={(e) => {
          e.stopPropagation();
          onDeleteDownload();
        }}
        title={t.deleteDownload}
      >
        <Icon name="downloadDone" size={16} />
      </button>
    {:else if onDownload}
      <button
        class="icon-btn act-btn"
        disabled={isDownloading}
        onclick={(e) => {
          e.stopPropagation();
          onDownload();
        }}
        title={isDownloading ? t.downloadingTrack : t.downloadTrack}
      >
        {#if isDownloading}
          <span class="dl-spin"></span>
        {:else}
          <Icon name="download" size={16} />
        {/if}
      </button>
    {/if}
    {#if onRemoveFromPlaylist}
      <button
        class="icon-btn act-btn"
        onclick={(e) => {
          e.stopPropagation();
          onRemoveFromPlaylist();
        }}
        title={t.removeFromPlaylist}
      >
        <Icon name="trash" size={15} />
      </button>
    {:else if localPlaylists.length > 0 && onAddToPlaylist}
      <div class="menu-anchor" bind:this={menuAnchorEl}>
        <button
          class="icon-btn act-btn"
          onclick={(e) => {
            e.stopPropagation();
            menuOpen = !menuOpen;
          }}
          title={t.addToPlaylist}
        >
          <Icon name="plus" size={16} />
        </button>
        {#if menuOpen}
          <div
            class="playlist-menu surface-menu"
            transition:scale={{ duration: 160, start: 0.92, opacity: 0, easing: quintOut }}
          >
            <div class="pm-head">{t.addToPlaylist}</div>
            {#each localPlaylists as pl (pl.id)}
              <button
                class="pm-item"
                onclick={(e) => {
                  e.stopPropagation();
                  onAddToPlaylist(pl.id);
                  menuOpen = false;
                }}
              >
                <span class="line-clamp-1">{pl.title}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <div class="col-dur">
    {track.durationSeconds ? formatMs(track.durationSeconds * 1000) : '—'}
  </div>
</div>

<style>
  .track-row {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 8px 12px;
    border-radius: 16px;
    cursor: pointer;
    position: relative;
    transition: background-color 160ms var(--spring-effects);
  }

  .track-row.active {
    background: color-mix(in srgb, var(--md-primary-container) 55%, transparent);
  }

  .col-idx {
    width: 24px;
    display: flex;
    justify-content: center;
    color: var(--md-on-surface-variant);
    font-size: 12.5px;
    font-variant-numeric: tabular-nums;
  }

  .track-row.active .idx-num {
    color: var(--md-primary);
    font-weight: 700;
  }

  .eq-bars {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 14px;
  }

  .eq-bars span {
    width: 3px;
    height: 100%;
    border-radius: 2px;
    background: var(--md-primary);
    animation: pulse-eq 700ms ease-in-out infinite;
    transform-origin: bottom;
  }

  .eq-bars span:nth-child(2) {
    animation-delay: 160ms;
  }

  .eq-bars span:nth-child(3) {
    animation-delay: 310ms;
  }

  .thumb-wrap {
    position: relative;
    width: 44px;
    height: 44px;
    border-radius: 11px;
    overflow: hidden;
    flex-shrink: 0;
    background: var(--md-surface-high);
  }

  .thumb-wrap img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .thumb-fallback {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
  }

  .thumb-overlay {
    position: absolute;
    inset: 0;
    background: rgba(0, 0, 0, 0.48);
    color: #fff;
    display: flex;
    align-items: center;
    justify-content: center;
    opacity: 0;
    transition: opacity 150ms var(--spring-effects);
  }

  .track-row:hover .thumb-overlay,
  .track-row.active .thumb-overlay {
    opacity: 1;
  }

  .col-main {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .title-line {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .tr-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--md-on-surface);
  }

  .track-row.active .tr-title {
    color: var(--md-primary);
  }

  .explicit-badge {
    font-size: 9.5px;
    font-weight: 700;
    padding: 1px 4px;
    border-radius: 4px;
    background: color-mix(in srgb, var(--md-on-surface) 14%, transparent);
    color: var(--md-on-surface-variant);
  }

  .tr-sub {
    font-size: 12px;
    color: var(--md-on-surface-variant);
    display: flex;
    align-items: center;
    gap: 5px;
  }

  .artist-link:hover {
    text-decoration: underline;
    color: var(--md-on-surface);
  }

  .col-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    transition: opacity 140ms var(--spring-effects);
    position: relative;
    z-index: 2;
  }

  .track-row:hover .col-actions,
  .track-row.active .col-actions,
  .track-row:focus-within .col-actions {
    opacity: 1;
  }

  .act-btn {
    width: 32px;
    height: 32px;
  }

  .act-btn.liked {
    color: var(--md-primary);
  }

  .act-btn.liked :global(svg) {
    animation: track-heart-pop 320ms var(--ease-smooth);
  }

  @keyframes track-heart-pop {
    0% { transform: scale(0.8); }
    55% { transform: scale(1.24); }
    100% { transform: scale(1); }
  }

  .col-dur {
    width: 44px;
    text-align: right;
    font-size: 12px;
    color: var(--md-on-surface-variant);
    font-variant-numeric: tabular-nums;
  }

  .menu-anchor {
    position: relative;
  }

  .playlist-menu {
    position: absolute;
    right: 0;
    top: calc(100% + 6px);
    min-width: 190px;
    max-height: 220px;
    overflow-y: auto;
    padding: 6px;
    z-index: 60;
    display: flex;
    flex-direction: column;
    gap: 2px;
    transform-origin: top right;
  }

  .pm-head {
    font-size: 11px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
    padding: 4px 10px;
  }

  .pm-item {
    text-align: left;
    padding: 8px 10px;
    border-radius: 10px;
    font-size: 12.5px;
    color: var(--md-on-surface);
    transition: background-color 140ms var(--spring-effects);
  }

  .pm-item:hover {
    background: color-mix(in srgb, var(--md-primary) 16%, transparent);
  }

  .dl-done {
    color: var(--md-primary);
  }

  .dl-spin {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--md-primary) 25%, transparent);
    border-top-color: var(--md-primary);
    animation: spin 0.8s linear infinite;
  }
</style>
