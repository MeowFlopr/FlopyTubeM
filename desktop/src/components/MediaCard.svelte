<script lang="ts">
  import Icon from './Icon.svelte';
  import type { MediaItem, Track } from '../lib/types';
  import { formatArtists, upgradeThumbUrl } from '../lib/ipc';

  let {
    item,
    onPlayTrack,
    onOpenAlbum,
    onOpenPlaylist,
    onOpenArtist,
  }: {
    item: MediaItem;
    onPlayTrack: (t: Track) => void;
    onOpenAlbum: (browseId: string) => void;
    onOpenPlaylist: (browseId: string) => void;
    onOpenArtist: (browseId: string) => void;
  } = $props();

  const thumb = $derived(
    upgradeThumbUrl(item.kind === 'song' ? item.track.thumbnailUrl : item.thumbnailUrl),
  );
  const title = $derived(
    item.kind === 'song' ? item.track.title : item.title,
  );
  const subtitle = $derived(
    item.kind === 'song' ? formatArtists(item.track) : item.subtitle,
  );
  const isArtist = $derived(item.kind === 'artist');

  function handleActivate() {
    if (item.kind === 'song') onPlayTrack(item.track);
    else if (item.kind === 'album') onOpenAlbum(item.browseId);
    else if (item.kind === 'playlist') onOpenPlaylist(item.browseId);
    else onOpenArtist(item.browseId);
  }
</script>

<div
  class="media-card surface-tonal state-layer"
  class:artist-card={isArtist}
  role="button"
  tabindex="0"
  onclick={handleActivate}
  onkeydown={(e) => e.key === 'Enter' && handleActivate()}
>
  <div class="cover-wrap" class:round={isArtist}>
    {#if thumb}
      <img src={thumb} alt={title} loading="lazy" />
    {:else}
      <div class="cover-placeholder">
        <Icon name="musicNote" size={30} />
      </div>
    {/if}
    {#if item.kind !== 'artist'}
      <button
        class="play-fab"
        onclick={(e) => {
          e.stopPropagation();
          handleActivate();
        }}
        aria-label={title}
      >
        <Icon name="play" size={18} />
      </button>
    {/if}
  </div>

  <div class="card-meta" class:centered={isArtist}>
    <div class="card-title line-clamp-1">{title}</div>
    {#if subtitle}
      <div class="card-sub line-clamp-2">{subtitle}</div>
    {/if}
  </div>
</div>

<style>
  .media-card {
    width: 176px;
    flex-shrink: 0;
    padding: 11px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    cursor: pointer;
    border-radius: 22px;
    position: relative;
    overflow: hidden;
    transition:
      transform 320ms var(--spring-spatial),
      background-color 180ms var(--spring-effects),
      box-shadow 220ms var(--spring-effects);
  }

  .media-card:hover {
    transform: translateY(-3px);
    background: var(--md-surface-high);
    box-shadow: 0 10px 26px rgba(0, 0, 0, 0.22);
  }

  :root[data-surface='glass'] .media-card:hover {
    background: rgba(var(--md-container-rgb), 0.62);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.16),
      0 12px 28px rgba(0, 0, 0, 0.24);
  }

  .media-card:active {
    transform: scale(0.975);
  }

  .cover-wrap {
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    border-radius: 15px;
    overflow: hidden;
    background: var(--md-surface-highest);
  }

  .cover-wrap.round {
    border-radius: 50%;
  }

  .cover-wrap img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
    transition: transform 340ms var(--spring-spatial);
  }

  .media-card:hover .cover-wrap img {
    transform: scale(1.045);
  }

  .cover-placeholder {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--md-on-surface-variant);
  }

  .play-fab {
    position: absolute;
    right: 8px;
    bottom: 8px;
    width: 40px;
    height: 40px;
    border-radius: 14px;
    display: flex;
    align-items: center;
    justify-content: center;
    background: var(--md-primary-container);
    color: var(--md-on-primary-container);
    opacity: 0;
    transform: translateY(8px) scale(0.86);
    transition:
      opacity 180ms var(--spring-effects),
      transform 280ms var(--spring-spatial),
      border-radius 240ms var(--spring-spatial),
      background-color 160ms var(--spring-effects);
  }

  .media-card:hover .play-fab {
    opacity: 1;
    transform: translateY(0) scale(1);
  }

  .play-fab:hover {
    background: var(--md-primary);
    color: var(--md-on-primary);
    border-radius: 20px;
  }

  :root[data-surface='glass'] .play-fab {
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.22);
    color: #ffffff;
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.35), 0 4px 12px rgba(0, 0, 0, 0.28);
  }

  :root[data-surface='glass'] .play-fab:hover {
    background: color-mix(in srgb, var(--md-primary) 85%, #fff);
    color: var(--md-on-primary);
  }

  .card-meta {
    display: flex;
    flex-direction: column;
    gap: 3px;
    min-height: 42px;
  }

  .card-meta.centered {
    align-items: center;
    text-align: center;
  }

  .card-title {
    font-size: 13.5px;
    font-weight: 600;
    color: var(--md-on-surface);
  }

  .card-sub {
    font-size: 12px;
    line-height: 1.32;
    color: var(--md-on-surface-variant);
  }
</style>
