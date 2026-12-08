<script lang="ts">
  import Icon from './Icon.svelte';
  import MediaCard from './MediaCard.svelte';
  import type { BrowseSection, Track } from '../lib/types';

  let {
    section,
    onPlayTrack,
    onOpenAlbum,
    onOpenPlaylist,
    onOpenArtist,
  }: {
    section: BrowseSection;
    onPlayTrack: (t: Track) => void;
    onOpenAlbum: (browseId: string) => void;
    onOpenPlaylist: (browseId: string) => void;
    onOpenArtist: (browseId: string) => void;
  } = $props();

  let rowEl = $state<HTMLDivElement | null>(null);
  let canLeft = $state(false);
  let canRight = $state(true);

  function updateEdges() {
    if (!rowEl) return;
    canLeft = rowEl.scrollLeft > 12;
    canRight = rowEl.scrollLeft + rowEl.clientWidth < rowEl.scrollWidth - 12;
  }

  function scrollByDir(dir: number) {
    if (!rowEl) return;
    const step = Math.max(360, rowEl.clientWidth * 0.72);
    rowEl.scrollBy({ left: dir * step, behavior: 'smooth' });
  }
</script>

<section class="shelf">
  <div class="shelf-head">
    <div>
      {#if section.strapline}<span class="strap">{section.strapline}</span>{/if}
      <h3>{section.title}</h3>
    </div>
    <div class="shelf-nav">
      <button
        class="shelf-arrow"
        disabled={!canLeft}
        onclick={() => scrollByDir(-1)}
        aria-label="Scroll left"
      >
        <Icon name="back" size={16} />
      </button>
      <button
        class="shelf-arrow flip"
        disabled={!canRight}
        onclick={() => scrollByDir(1)}
        aria-label="Scroll right"
      >
        <Icon name="back" size={16} />
      </button>
    </div>
  </div>

  <div class="cards-row" bind:this={rowEl} onscroll={updateEdges}>
    {#each section.items as item}
      <MediaCard
        {item}
        {onPlayTrack}
        {onOpenAlbum}
        {onOpenPlaylist}
        {onOpenArtist}
      />
    {/each}
  </div>
</section>

<style>
  .shelf {
    margin-bottom: 26px;
  }

  .shelf-head {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }

  .strap {
    display: block;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--md-primary);
    font-weight: 700;
    margin-bottom: 3px;
  }

  .shelf-head h3 {
    margin: 0;
    font-size: 21px;
    font-weight: 700;
    letter-spacing: -0.015em;
  }

  .shelf-nav {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .shelf-arrow {
    width: 32px;
    height: 32px;
    border-radius: 999px;
    background: var(--md-surface-high);
    color: var(--md-on-surface);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transition:
      transform 220ms var(--spring-spatial),
      background-color 160ms var(--spring-effects),
      opacity 160ms var(--spring-effects);
  }

  .shelf-arrow.flip :global(svg) {
    transform: rotate(180deg);
  }

  .shelf-arrow:hover:not(:disabled) {
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
    transform: scale(1.06);
  }

  .shelf-arrow:active:not(:disabled) {
    transform: scale(0.94);
  }

  .shelf-arrow:disabled {
    opacity: 0.28;
    cursor: default;
  }

  .cards-row {
    display: flex;
    gap: 14px;
    overflow-x: auto;
    padding: 4px 2px 10px 2px;
    scroll-behavior: smooth;
    scrollbar-width: none;
  }

  .cards-row::-webkit-scrollbar {
    display: none;
  }
</style>
