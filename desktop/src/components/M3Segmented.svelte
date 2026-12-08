<script lang="ts">
  import { onMount, tick } from 'svelte';
  import Icon, { type IconName } from './Icon.svelte';

  export interface SegOption<T extends string = string> {
    value: T;
    label: string;
    icon?: IconName;
  }

  let {
    value,
    options,
    compact = false,
    onChange,
  }: {
    value: string;
    options: SegOption[];
    compact?: boolean;
    onChange: (val: string) => void;
  } = $props();

  let trackEl = $state<HTMLDivElement | null>(null);
  let btnEls = $state<(HTMLButtonElement | null)[]>([]);
  let pillLeft = $state(0);
  let pillTop = $state(0);
  let pillWidth = $state(0);
  let pillHeight = $state(0);
  let ready = $state(false);

  async function measure() {
    await tick();
    const idx = options.findIndex((o) => o.value === value);
    const btn = idx >= 0 ? btnEls[idx] : null;
    if (!btn || !trackEl) return;
    pillLeft = btn.offsetLeft;
    pillTop = btn.offsetTop;
    pillWidth = btn.offsetWidth;
    pillHeight = btn.offsetHeight;
    ready = true;
  }

  $effect(() => {
    void value;
    void options.length;
    void measure();
  });

  onMount(() => {
    void measure();
    if (!trackEl) return;
    const ro = new ResizeObserver(() => void measure());
    ro.observe(trackEl);
    return () => ro.disconnect();
  });
</script>

<div class="m3-seg" class:compact bind:this={trackEl} role="tablist">
  {#if ready && pillWidth > 0}
    <div
      class="seg-indicator"
      style="transform: translate3d({pillLeft}px, {pillTop}px, 0); width: {pillWidth}px; height: {pillHeight}px;"
      aria-hidden="true"
    ></div>
  {/if}
  {#each options as opt, i (opt.value)}
    {@const selected = opt.value === value}
    <button
      bind:this={btnEls[i]}
      type="button"
      role="tab"
      aria-selected={selected}
      class="seg-btn"
      class:selected
      onclick={() => onChange(opt.value)}
    >
      {#if opt.icon}
        <Icon name={opt.icon} size={compact ? 15 : 16} filled={selected} />
      {/if}
      <span>{opt.label}</span>
    </button>
  {/each}
</div>

<style>
  .m3-seg {
    position: relative;
    display: inline-flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 2px;
    width: fit-content;
    max-width: 100%;
    padding: 4px;
    border-radius: 22px;
    background: var(--md-surface-highest);
    isolation: isolate;
  }

  :root[data-surface='glass'] .m3-seg {
    background: rgba(var(--md-container-rgb), 0.44);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.14);
  }

  :root[data-theme='light'][data-surface='glass'] .m3-seg {
    background: rgba(255, 255, 255, 0.56);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.78);
  }

  .seg-indicator {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: 999px;
    background: var(--md-primary-container);
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.14);
    z-index: 0;
    pointer-events: none;
    transition:
      transform 340ms var(--spring-spatial),
      width 340ms var(--spring-spatial),
      height 300ms var(--spring-spatial),
      background-color 200ms var(--spring-effects);
  }

  :root[data-surface='glass'] .seg-indicator {
    background: color-mix(in srgb, var(--md-primary) 28%, rgba(255, 255, 255, 0.16));
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.32),
      0 3px 12px rgba(0, 0, 0, 0.18);
  }

  .seg-btn {
    position: relative;
    z-index: 1;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 7px 12px;
    border-radius: 999px;
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    color: var(--md-on-surface-variant);
    transition:
      color 180ms var(--spring-effects),
      transform 220ms var(--spring-spatial);
  }

  .m3-seg.compact .seg-btn {
    padding: 6px 12px;
    font-size: 12.5px;
  }

  .seg-btn:hover:not(.selected) {
    color: var(--md-on-surface);
  }

  .seg-btn:active {
    transform: scale(0.95);
  }

  .seg-btn.selected {
    color: var(--md-on-primary-container);
  }

  :root[data-surface='glass'] .seg-btn.selected {
    color: var(--md-on-surface);
  }
</style>
