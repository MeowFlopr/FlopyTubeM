<script lang="ts">
  import { scale } from 'svelte/transition';
  import { quintOut } from 'svelte/easing';
  import Icon from './Icon.svelte';

  let {
    value,
    onChange,
  }: {
    value: string;
    onChange: (hex: string) => void;
  } = $props();

  let open = $state(false);
  let rootEl = $state<HTMLDivElement | null>(null);
  let svBoxEl = $state<HTMLDivElement | null>(null);
  let draggingSv = $state(false);

  function hexToHsv(hex: string): [number, number, number] {
    const clean = hex.replace('#', '');
    if (clean.length !== 6) return [255, 0.65, 1];
    const r = parseInt(clean.slice(0, 2), 16) / 255;
    const g = parseInt(clean.slice(2, 4), 16) / 255;
    const b = parseInt(clean.slice(4, 6), 16) / 255;
    const max = Math.max(r, g, b);
    const min = Math.min(r, g, b);
    const d = max - min;
    let h = 0;
    if (d !== 0) {
      if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
      else if (max === g) h = ((b - r) / d + 2) * 60;
      else h = ((r - g) / d + 4) * 60;
    }
    const s = max === 0 ? 0 : d / max;
    return [Math.round(h), s, max];
  }

  function hsvToHex(h: number, s: number, v: number): string {
    const c = v * s;
    const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
    const m = v - c;
    let r = 0, g = 0, b = 0;
    if (h < 60) { r = c; g = x; }
    else if (h < 120) { r = x; g = c; }
    else if (h < 180) { g = c; b = x; }
    else if (h < 240) { g = x; b = c; }
    else if (h < 300) { r = x; b = c; }
    else { r = c; b = x; }
    const toHex = (n: number) => Math.round((n + m) * 255).toString(16).padStart(2, '0').toUpperCase();
    return `#${toHex(r)}${toHex(g)}${toHex(b)}`;
  }

  let h = $state(255);
  let s = $state(0.64);
  let v = $state(1);
  let hexInput = $state('#7C5CFF');

  $effect(() => {
    if (!draggingSv) {
      const [nh, ns, nv] = hexToHsv(value);
      h = nh;
      s = ns;
      v = nv;
      hexInput = value.toUpperCase();
    }
  });

  function emitHsv(nh: number, ns: number, nv: number) {
    h = nh;
    s = ns;
    v = nv;
    const next = hsvToHex(nh, ns, nv);
    hexInput = next;
    onChange(next);
  }

  function updateFromPointer(e: PointerEvent) {
    if (!svBoxEl) return;
    const rect = svBoxEl.getBoundingClientRect();
    const nx = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const ny = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
    emitHsv(h, nx, 1 - ny);
  }

  function handleWindowClick(e: MouseEvent) {
    if (open && rootEl && !rootEl.contains(e.target as Node)) {
      open = false;
    }
  }
</script>

<svelte:window
  onclick={handleWindowClick}
  onpointermove={(e) => draggingSv && updateFromPointer(e)}
  onpointerup={() => (draggingSv = false)}
/>

<div class="cp-wrap" bind:this={rootEl}>
  <button
    type="button"
    class="cp-trigger"
    class:open
    onclick={() => (open = !open)}
    aria-label="Custom accent color"
  >
    <span class="cp-dot" style="background: {value};"></span>
    <span class="cp-hex">{value.toUpperCase()}</span>
    <Icon name="tune" size={14} />
  </button>

  {#if open}
    <div
      class="cp-popover surface-menu"
      role="dialog"
      aria-label="Color picker"
      transition:scale={{ duration: 190, start: 0.92, opacity: 0, easing: quintOut }}
    >
      <div
        class="sv-plane"
        bind:this={svBoxEl}
        style="background-color: hsl({h}, 100%, 50%);"
        role="slider"
        tabindex="0"
        aria-label="Saturation and brightness"
        aria-valuenow={Math.round(s * 100)}
        onpointerdown={(e) => {
          draggingSv = true;
          updateFromPointer(e);
        }}
      >
        <div class="sv-white"></div>
        <div class="sv-black"></div>
        <div
          class="sv-thumb"
          style="left: {s * 100}%; top: {(1 - v) * 100}%; background: {value};"
        ></div>
      </div>

      <input
        type="range"
        class="hue-bar"
        min="0"
        max="359"
        value={h}
        aria-label="Hue"
        oninput={(e) => emitHsv(Number((e.currentTarget as HTMLInputElement).value), s, v)}
      />

      <div class="hex-row">
        <span class="hex-preview" style="background: {value};"></span>
        <input
          class="hex-field"
          value={hexInput}
          maxlength={7}
          oninput={(e) => {
            const raw = (e.currentTarget as HTMLInputElement).value.trim();
            hexInput = raw;
            if (/^#[0-9A-Fa-f]{6}$/.test(raw)) {
              const [nh, ns, nv] = hexToHsv(raw);
              h = nh; s = ns; v = nv;
              onChange(raw.toUpperCase());
            }
          }}
        />
      </div>
    </div>
  {/if}
</div>

<style>
  .cp-wrap {
    position: relative;
    display: inline-flex;
  }

  .cp-trigger {
    height: 30px;
    padding: 0 11px 0 6px;
    border-radius: 999px;
    background: var(--md-surface-highest);
    color: var(--md-on-surface);
    display: inline-flex;
    align-items: center;
    gap: 7px;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 45%, transparent);
    transition:
      transform 220ms var(--spring-spatial),
      border-color 160ms var(--spring-effects);
  }

  .cp-trigger:hover,
  .cp-trigger.open {
    border-color: var(--md-primary);
  }

  .cp-trigger:active {
    transform: scale(0.95);
  }

  .cp-dot {
    width: 18px;
    height: 18px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.25);
  }

  .cp-popover {
    position: absolute;
    left: 0;
    top: calc(100% + 8px);
    width: 236px;
    padding: 12px;
    border-radius: 22px;
    z-index: 75;
    display: flex;
    flex-direction: column;
    gap: 10px;
    transform-origin: top left;
  }

  .sv-plane {
    position: relative;
    width: 100%;
    height: 132px;
    border-radius: 14px;
    overflow: hidden;
    cursor: crosshair;
    touch-action: none;
  }

  .sv-white {
    position: absolute;
    inset: 0;
    background: linear-gradient(90deg, #fff, transparent);
  }

  .sv-black {
    position: absolute;
    inset: 0;
    background: linear-gradient(0deg, #000, transparent);
  }

  .sv-thumb {
    position: absolute;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2.5px solid #fff;
    box-shadow: 0 1px 6px rgba(0, 0, 0, 0.55);
    transform: translate(-50%, -50%);
    pointer-events: none;
  }

  .hue-bar {
    -webkit-appearance: none;
    appearance: none;
    width: 100%;
    height: 12px;
    border-radius: 999px;
    background: linear-gradient(
      90deg,
      #ff0000 0%,
      #ffff00 17%,
      #00ff00 33%,
      #00ffff 50%,
      #0000ff 67%,
      #ff00ff 83%,
      #ff0000 100%
    );
    cursor: pointer;
    outline: none;
  }

  .hue-bar::-webkit-slider-thumb {
    -webkit-appearance: none;
    appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: #fff;
    border: 2px solid rgba(0, 0, 0, 0.35);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.45);
  }

  .hex-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .hex-preview {
    width: 28px;
    height: 28px;
    border-radius: 9px;
    flex-shrink: 0;
    box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.2);
  }

  .hex-field {
    flex: 1;
    height: 32px;
    padding: 0 10px;
    border-radius: 10px;
    background: var(--md-surface-lowest);
    border: 1px solid color-mix(in srgb, var(--md-outline-variant) 50%, transparent);
    color: var(--md-on-surface);
    font-size: 12.5px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .hex-field:focus {
    border-color: var(--md-primary);
  }
</style>
