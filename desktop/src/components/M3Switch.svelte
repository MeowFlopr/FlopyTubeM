<script lang="ts">
  let {
    checked,
    label,
    onChange,
  }: {
    checked: boolean;
    label: string;
    onChange: (next: boolean) => void;
  } = $props();
</script>

<button
  type="button"
  class="m3-switch-row"
  role="switch"
  aria-checked={checked}
  onclick={() => onChange(!checked)}
>
  <span class="m3-switch-label">{label}</span>
  <span class="m3-switch-track" class:checked>
    <span class="m3-switch-thumb" class:checked>
      {#if checked}
        <svg width="14" height="14" viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M9.55 17.6 4.2 12.25l1.4-1.4 3.95 3.95 8.85-8.85 1.4 1.4z"
            fill="currentColor"
          />
        </svg>
      {:else}
        <svg width="12" height="12" viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M6.4 19 5 17.6 10.6 12 5 6.4 6.4 5l5.6 5.6L17.6 5 19 6.4 13.4 12l5.6 5.6-1.4 1.4-5.6-5.6z"
            fill="currentColor"
          />
        </svg>
      {/if}
    </span>
  </span>
</button>

<style>
  .m3-switch-row {
    width: 100%;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 8px 10px;
    margin: 0 -10px;
    border-radius: 14px;
    text-align: left;
    position: relative;
    overflow: hidden;
    transition: background-color 180ms var(--spring-effects);
  }

  .m3-switch-row:hover {
    background: color-mix(in srgb, var(--md-on-surface) 6%, transparent);
  }

  .m3-switch-label {
    font-size: 13.5px;
    font-weight: 500;
    color: var(--md-on-surface);
  }

  .m3-switch-track {
    width: 52px;
    height: 32px;
    flex-shrink: 0;
    border-radius: 999px;
    background: var(--md-surface-highest);
    border: 2px solid var(--md-outline);
    padding: 0 4px;
    display: flex;
    align-items: center;
    position: relative;
    transition:
      background-color 220ms var(--spring-effects),
      border-color 220ms var(--spring-effects);
  }

  .m3-switch-track.checked {
    background: var(--md-primary);
    border-color: var(--md-primary);
  }

  .m3-switch-thumb {
    width: 16px;
    height: 16px;
    border-radius: 999px;
    background: var(--md-outline);
    color: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: center;
    transform: translateX(2px);
    transition:
      transform 340ms var(--spring-spatial),
      width 260ms var(--spring-spatial),
      height 260ms var(--spring-spatial),
      background-color 200ms var(--spring-effects),
      color 200ms var(--spring-effects);
  }

  .m3-switch-thumb svg {
    opacity: 0;
    transform: scale(0.5);
    transition: opacity 150ms ease, transform 220ms var(--spring-spatial);
  }

  .m3-switch-thumb.checked {
    width: 24px;
    height: 24px;
    background: var(--md-on-primary);
    color: var(--md-on-primary-container);
    transform: translateX(18px);
  }

  .m3-switch-thumb.checked svg {
    opacity: 1;
    transform: scale(1);
  }

  .m3-switch-row:active .m3-switch-thumb {
    width: 28px;
    height: 28px;
  }

  .m3-switch-row:active .m3-switch-thumb:not(.checked) {
    transform: translateX(-2px);
  }

  .m3-switch-row:active .m3-switch-thumb.checked {
    transform: translateX(15px);
  }

  /* Liquid Glass capsule switch */
  :root[data-surface='glass'] .m3-switch-track {
    width: 46px;
    height: 26px;
    padding: 3px;
    border: none;
    background: rgba(255, 255, 255, 0.16);
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.24), inset 0 0 0 1px rgba(255, 255, 255, 0.14);
  }

  :root[data-surface='glass'] .m3-switch-track.checked {
    background: color-mix(in srgb, var(--md-primary) 78%, #fff 12%);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.35),
      0 2px 10px rgba(var(--md-primary-rgb), 0.32);
  }

  :root[data-surface='glass'] .m3-switch-thumb {
    width: 20px;
    height: 20px;
    background: rgba(255, 255, 255, 0.92);
    transform: translateX(0);
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.28);
    transition: transform 280ms var(--ease-smooth), width 220ms var(--ease-smooth);
  }

  :root[data-surface='glass'] .m3-switch-thumb svg {
    display: none;
  }

  :root[data-surface='glass'] .m3-switch-thumb.checked {
    width: 20px;
    height: 20px;
    background: #ffffff;
    transform: translateX(20px);
  }

  :root[data-surface='glass'] .m3-switch-row:active .m3-switch-thumb {
    width: 24px;
    height: 20px;
  }

  :root[data-surface='glass'] .m3-switch-row:active .m3-switch-thumb:not(.checked) {
    transform: translateX(0);
  }

  :root[data-surface='glass'] .m3-switch-row:active .m3-switch-thumb.checked {
    transform: translateX(16px);
  }
</style>
