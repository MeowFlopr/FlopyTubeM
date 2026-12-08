<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import M3Segmented from './M3Segmented.svelte';
  import M3Switch from './M3Switch.svelte';
  import type { CacheAudioMode } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    open,
    initialAudioMode = 'OFF',
    initialCacheLyrics = true,
    initialPrefetchClips = false,
    initialCacheMaxMb = 512,
    t,
    onSave,
  }: {
    open: boolean;
    initialAudioMode?: CacheAudioMode;
    initialCacheLyrics?: boolean;
    initialPrefetchClips?: boolean;
    initialCacheMaxMb?: number;
    t: Translations;
    onSave: (cfg: {
      cacheAudioMode: CacheAudioMode;
      cacheLyrics: boolean;
      prefetchClips: boolean;
      cacheMaxMb: number;
    }) => void;
  } = $props();

  let audioMode = $state<CacheAudioMode>('OFF');
  let cacheLyrics = $state(true);
  let prefetchClips = $state(false);
  let cacheMaxMb = $state(512);

  $effect(() => {
    if (open) {
      audioMode = initialAudioMode;
      cacheLyrics = initialCacheLyrics;
      prefetchClips = initialPrefetchClips;
      cacheMaxMb = initialCacheMaxMb > 0 ? initialCacheMaxMb : 512;
    }
  });

  function saveCurrent() {
    onSave({
      cacheAudioMode: audioMode,
      cacheLyrics,
      prefetchClips,
      cacheMaxMb: audioMode === 'OFF' ? initialCacheMaxMb : cacheMaxMb,
    });
  }

  function disableAll() {
    onSave({
      cacheAudioMode: 'OFF',
      cacheLyrics: false,
      prefetchClips: false,
      cacheMaxMb: initialCacheMaxMb,
    });
  }
</script>

{#if open}
  <div class="modal-backdrop" role="presentation" transition:fade={{ duration: 180 }}>
    <div
      class="modal-card surface-dialog"
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
      transition:scale={{ duration: 240, start: 0.92, opacity: 0, easing: quintOut }}
    >
      <div class="dialog-head">
        <div class="dialog-icon">
          <Icon name="tune" size={20} />
        </div>
      </div>

      <h3>{t.cachePrompt.title}</h3>
      <p class="dialog-body">{t.cachePrompt.body}</p>

      <div class="cfg-block">
        <span class="cfg-lbl">{t.cachePrompt.audioLabel}</span>
        <M3Segmented
          value={audioMode}
          compact
          options={[
            { value: 'OFF', label: t.cachePrompt.audioOff },
            { value: 'LIKED_ONLY', label: t.cachePrompt.audioLiked },
            { value: 'ALL', label: t.cachePrompt.audioAll },
          ]}
          onChange={(v) => (audioMode = v as CacheAudioMode)}
        />
      </div>

      {#if audioMode !== 'OFF'}
        <div class="cfg-block">
          <span class="cfg-lbl">{t.cachePrompt.limitLabel}</span>
          <M3Segmented
            value={String(cacheMaxMb)}
            compact
            options={[
              { value: '256', label: '256 MB' },
              { value: '512', label: '512 MB' },
              { value: '1024', label: '1 GB' },
              { value: '2048', label: '2 GB' },
            ]}
            onChange={(v) => (cacheMaxMb = Number(v))}
          />
        </div>
      {/if}

      <div class="switches-list">
        <M3Switch
          checked={cacheLyrics}
          label={t.cachePrompt.lyricsLabel}
          onChange={(v) => (cacheLyrics = v)}
        />
        <M3Switch
          checked={prefetchClips}
          label={t.cachePrompt.clipsLabel}
          onChange={(v) => (prefetchClips = v)}
        />
      </div>

      <div class="remember-pill">
        <Icon name="settings" size={15} />
        <span>{t.cachePrompt.note}</span>
      </div>

      <div class="dialog-actions">
        <button class="btn-text" onclick={disableAll}>
          <span>{t.cachePrompt.disableAll}</span>
        </button>
        <button class="btn-filled" onclick={saveCurrent}>
          <span>{t.cachePrompt.save}</span>
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .modal-backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.56);
    backdrop-filter: blur(10px);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 82;
  }

  .modal-card {
    width: min(500px, 92vw);
    padding: 24px;
    border-radius: 28px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .dialog-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .dialog-icon {
    width: 42px;
    height: 42px;
    border-radius: 14px;
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  h3 {
    margin: 0;
    font-size: 21px;
    font-weight: 700;
    letter-spacing: -0.01em;
    color: var(--md-on-surface);
  }

  .dialog-body {
    margin: 0;
    font-size: 13.5px;
    line-height: 1.5;
    color: var(--md-on-surface-variant);
  }

  .cfg-block {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  .cfg-lbl {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--md-on-surface-variant);
  }

  .switches-list {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 4px 0;
  }

  .remember-pill {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    padding: 11px 13px;
    border-radius: 16px;
    background: color-mix(in srgb, var(--md-primary) 12%, transparent);
    color: var(--md-on-surface-variant);
    font-size: 12px;
    line-height: 1.45;
  }

  .remember-pill :global(svg) {
    flex-shrink: 0;
    margin-top: 2px;
    color: var(--md-primary);
  }

  .dialog-actions {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: 4px;
    flex-wrap: wrap;
  }
</style>
