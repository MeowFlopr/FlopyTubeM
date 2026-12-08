<script lang="ts">
  import { scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';

  export interface SelectOption {
    value: string;
    label: string;
  }

  let {
    value,
    options,
    onChange,
  }: {
    value: string;
    options: SelectOption[];
    onChange: (val: string) => void;
  } = $props();

  let open = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);

  const selectedLabel = $derived(
    options.find((o) => o.value === value)?.label ?? value,
  );

  function handleWindowClick(e: MouseEvent) {
    if (open && rootEl && !rootEl.contains(e.target as Node)) {
      open = false;
    }
  }
</script>

<svelte:window onclick={handleWindowClick} />

<div class="m3-select" bind:this={rootEl}>
  <button
    type="button"
    class="m3-select-trigger"
    class:open
    aria-expanded={open}
    onclick={() => (open = !open)}
    onkeydown={(e) => e.key === 'Escape' && (open = false)}
  >
    <span class="m3-select-val line-clamp-1">{selectedLabel}</span>
    <span class="m3-select-chev" class:flipped={open}>
      <Icon name="chevronDown" size={16} />
    </span>
  </button>

  {#if open}
    <div
      class="m3-select-menu surface-menu"
      role="listbox"
      transition:scale={{ duration: 180, start: 0.94, opacity: 0, easing: quintOut }}
    >
      {#each options as opt (opt.value)}
        <button
          type="button"
          class="m3-select-opt"
          class:selected={opt.value === value}
          role="option"
          aria-selected={opt.value === value}
          onclick={() => {
            onChange(opt.value);
            open = false;
          }}
        >
          <span class="line-clamp-1">{opt.label}</span>
          {#if opt.value === value}
            <svg width="15" height="15" viewBox="0 0 24 24" aria-hidden="true">
              <path
                d="M9.55 17.6 4.2 12.25l1.4-1.4 3.95 3.95 8.85-8.85 1.4 1.4z"
                fill="currentColor"
              />
            </svg>
          {/if}
        </button>
      {/each}
    </div>
  {/if}
</div>

<style>
  .m3-select {
    position: relative;
    width: 100%;
  }

  .m3-select-trigger {
    width: 100%;
    height: 42px;
    padding: 0 14px;
    border-radius: 14px;
    background: var(--md-surface-highest);
    color: var(--md-on-surface);
    font-size: 13.5px;
    font-weight: 500;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    border: 1px solid transparent;
    transition:
      background-color 180ms var(--spring-effects),
      border-color 180ms var(--spring-effects);
  }

  .m3-select-trigger:hover {
    background: color-mix(in srgb, var(--md-surface-highest) 86%, var(--md-on-surface));
  }

  .m3-select-trigger.open {
    border-color: var(--md-primary);
  }

  .m3-select-val {
    text-align: left;
  }

  .m3-select-chev {
    display: inline-flex;
    color: var(--md-on-surface-variant);
    transition: transform 260ms var(--spring-spatial);
  }

  .m3-select-chev.flipped {
    transform: rotate(180deg);
  }

  .m3-select-menu {
    position: absolute;
    left: 0;
    right: 0;
    top: calc(100% + 6px);
    max-height: 240px;
    overflow-y: auto;
    padding: 6px;
    border-radius: 18px;
    z-index: 70;
    display: flex;
    flex-direction: column;
    gap: 2px;
    transform-origin: top center;
  }

  .m3-select-opt {
    width: 100%;
    padding: 9px 12px;
    border-radius: 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    text-align: left;
    font-size: 13px;
    color: var(--md-on-surface);
    transition: background-color 150ms var(--spring-effects);
  }

  .m3-select-opt:hover {
    background: color-mix(in srgb, var(--md-on-surface) 8%, transparent);
  }

  .m3-select-opt.selected {
    background: var(--md-secondary-container);
    color: var(--md-on-secondary-container);
    font-weight: 600;
  }

  :root[data-surface='glass'] .m3-select-trigger {
    background: rgba(255, 255, 255, 0.08);
    border-color: rgba(255, 255, 255, 0.14);
  }

  :root[data-surface='glass'] .m3-select-trigger:hover {
    background: rgba(255, 255, 255, 0.13);
  }

  :root[data-theme='light'][data-surface='glass'] .m3-select-trigger {
    background: rgba(255, 255, 255, 0.62);
    border-color: rgba(20, 16, 48, 0.08);
  }
</style>
