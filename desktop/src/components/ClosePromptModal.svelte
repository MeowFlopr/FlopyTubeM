<script lang="ts">
  import { fade, scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';
  import type { CloseBehavior } from '../lib/types';
  import type { Translations } from '../lib/i18n';

  let {
    open,
    t,
    onChoose,
    onCancel,
  }: {
    open: boolean;
    t: Translations;
    onChoose: (behavior: CloseBehavior, remember: boolean) => void;
    onCancel: () => void;
  } = $props();
</script>

{#if open}
  <div
    class="modal-backdrop"
    role="presentation"
    onclick={onCancel}
    transition:fade={{ duration: 180 }}
  >
    <div
      class="modal-card surface-dialog"
      role="dialog"
      aria-modal="true"
      tabindex="-1"
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.key === 'Escape' && onCancel()}
      transition:scale={{ duration: 240, start: 0.92, opacity: 0, easing: quintOut }}
    >
      <div class="dialog-head">
        <div class="dialog-icon">
          <Icon name="close" size={20} />
        </div>
        <button class="icon-btn" onclick={onCancel} aria-label={t.cancel}>
          <Icon name="close" size={18} />
        </button>
      </div>

      <h3>{t.closePrompt.title}</h3>
      <p class="dialog-body">{t.closePrompt.body}</p>

      <div class="remember-pill">
        <Icon name="settings" size={15} />
        <span>{t.closePrompt.rememberNote}</span>
      </div>

      <div class="dialog-actions">
        <button class="btn-text" onclick={onCancel}>
          <span>{t.cancel}</span>
        </button>
        <div class="action-pair">
          <button class="btn-tonal" onclick={() => onChoose('TRAY', true)}>
            <span>{t.closePrompt.minimizeTray}</span>
          </button>
          <button class="btn-filled" onclick={() => onChoose('EXIT', true)}>
            <span>{t.closePrompt.exitApp}</span>
          </button>
        </div>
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
    z-index: 80;
  }

  .modal-card {
    width: min(460px, 92vw);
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

  .action-pair {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .btn-text {
    padding: 9px 14px;
    border-radius: var(--radius-pill);
    font-size: 13px;
    font-weight: 600;
    color: var(--md-primary);
    transition: background-color 160ms var(--spring-effects);
  }

  .btn-text:hover {
    background: color-mix(in srgb, var(--md-primary) 10%, transparent);
  }
</style>
