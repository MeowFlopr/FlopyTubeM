<script lang="ts">
  let {
    value,
    min = 0,
    max = 100,
    step = 1,
    disabled = false,
    compact = false,
    wavy = false,
    vertical = false,
    formatTooltip,
    ariaLabel = 'Slider',
    onInput,
    onChange,
  }: {
    value: number;
    min?: number;
    max?: number;
    step?: number;
    disabled?: boolean;
    compact?: boolean;
    wavy?: boolean;
    vertical?: boolean;
    formatTooltip?: (val: number) => string;
    ariaLabel?: string;
    onInput?: (val: number) => void;
    onChange?: (val: number) => void;
  } = $props();

  let dragging = $state(false);
  let localVal = $state(0);
  let sliderEl = $state<HTMLDivElement | null>(null);

  const effVal = $derived(dragging ? localVal : value);
  const pct = $derived(
    max > min ? Math.max(0, Math.min(100, ((effVal - min) / (max - min)) * 100)) : 0,
  );
  const showWave = $derived(wavy && !vertical && !disabled && !dragging && pct > 0.5);
  const safeMax = $derived(max > min ? max : min + 1);
  const clampedInputVal = $derived(Math.min(Math.max(effVal, min), safeMax));
  const hasZeroTick = $derived(vertical && min < 0 && max > 0);
  const zeroPct = $derived(hasZeroTick ? ((-min) / (safeMax - min)) * 100 : 0);

  function snapValue(raw: number): number {
    const clamped = Math.min(safeMax, Math.max(min, raw));
    if (step <= 0) return clamped;
    const stepped = Math.round((clamped - min) / step) * step + min;
    const rounded = Number(stepped.toFixed(4));
    return Math.min(safeMax, Math.max(min, rounded));
  }

  function valueFromVerticalPointer(clientY: number): number {
    if (!sliderEl) return effVal;
    const rect = sliderEl.getBoundingClientRect();
    if (rect.height <= 0) return effVal;
    const pad = 6;
    const usable = Math.max(1, rect.height - pad * 2);
    const ratio = Math.max(0, Math.min(1, (rect.bottom - pad - clientY) / usable));
    return snapValue(min + ratio * (safeMax - min));
  }

  function handleVerticalPointerDown(e: PointerEvent) {
    if (!vertical || disabled) return;
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    const next = valueFromVerticalPointer(e.clientY);
    dragging = true;
    localVal = next;
    onInput?.(next);
  }

  function handleVerticalPointerMove(e: PointerEvent) {
    if (!vertical || !dragging || disabled) return;
    const next = valueFromVerticalPointer(e.clientY);
    if (next !== localVal) {
      localVal = next;
      onInput?.(next);
    }
  }

  function handleVerticalPointerUp(e: PointerEvent) {
    if (!vertical || !dragging) return;
    const next = valueFromVerticalPointer(e.clientY);
    dragging = false;
    localVal = next;
    onChange?.(next);
    if ((e.currentTarget as HTMLElement).hasPointerCapture(e.pointerId)) {
      (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
    }
  }

  function handleVerticalKeyDown(e: KeyboardEvent) {
    if (!vertical || disabled) return;
    const delta = e.key === 'ArrowUp' || e.key === 'ArrowRight'
      ? step
      : e.key === 'ArrowDown' || e.key === 'ArrowLeft'
        ? -step
        : e.key === 'Home'
          ? min - effVal
          : e.key === 'End'
            ? safeMax - effVal
            : 0;
    if (delta === 0) return;
    e.preventDefault();
    const next = snapValue(effVal + delta);
    localVal = next;
    onInput?.(next);
    onChange?.(next);
  }

  // Build one seamless periodic sine wave path (wavelength 24px, repeated 64 times = 1536px)
  const WAVE_LEN = 24;
  const WAVE_PATH = Array.from({ length: 64 }, (_, i) => {
    const x0 = i * WAVE_LEN;
    const x1 = x0 + WAVE_LEN * 0.5;
    const x2 = x0 + WAVE_LEN;
    return `${i === 0 ? `M 0 6` : ''} Q ${x0 + WAVE_LEN * 0.25} 1.5, ${x1} 6 Q ${x0 + WAVE_LEN * 0.75} 10.5, ${x2} 6`;
  }).join(' ');
</script>

{#snippet trackCore()}
  {#if hasZeroTick}
    <div class="zero-tick" aria-hidden="true"></div>
  {/if}

  {#if showWave}
    <div class="wave-clip" aria-hidden="true">
      <svg class="wave-svg" width="1536" height="12" viewBox="0 0 1536 12" preserveAspectRatio="none">
        <path d={WAVE_PATH} fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" />
      </svg>
    </div>
    <div class="track-active glass-fallback" style="display:none;"></div>
  {:else}
    <div class="track-active"></div>
  {/if}

  <div class="track-inactive">
    <span class="stop-dot"></span>
  </div>
  <div class="handle"></div>

  {#if dragging && formatTooltip}
    {#if vertical}
      <div class="glass-seek-tip vertical-tip" style="bottom: calc({pct}% + 10px);">{formatTooltip(effVal)}</div>
    {:else}
      <div class="glass-seek-tip" style="left: {pct}%;">{formatTooltip(effVal)}</div>
    {/if}
  {/if}
{/snippet}

{#if vertical}
  <div
    class="m3-slider vertical"
    class:compact
    class:active={dragging}
    class:disabled
    style="--pct: {pct}%; --zero-pct: {zeroPct}%;"
    bind:this={sliderEl}
    role="slider"
    tabindex={disabled ? -1 : 0}
    aria-label={ariaLabel}
    aria-orientation="vertical"
    aria-valuemin={min}
    aria-valuemax={safeMax}
    aria-valuenow={clampedInputVal}
    onpointerdown={handleVerticalPointerDown}
    onpointermove={handleVerticalPointerMove}
    onpointerup={handleVerticalPointerUp}
    onpointercancel={handleVerticalPointerUp}
    onkeydown={handleVerticalKeyDown}
  >
    {@render trackCore()}
  </div>
{:else}
  <div
    class="m3-slider"
    class:compact
    class:active={dragging}
    class:disabled
    class:wavy={showWave}
    style="--pct: {pct}%; --zero-pct: {zeroPct}%;"
    bind:this={sliderEl}
  >
    {@render trackCore()}
    <input
      type="range"
      {min}
      max={safeMax}
      {step}
      value={clampedInputVal}
      {disabled}
      aria-label={ariaLabel}
      oninput={(e) => {
        const next = Number((e.currentTarget as HTMLInputElement).value);
        dragging = true;
        localVal = next;
        onInput?.(next);
      }}
      onchange={(e) => {
        const next = Number((e.currentTarget as HTMLInputElement).value);
        dragging = false;
        onChange?.(next);
      }}
    />
  </div>
{/if}

<style>
  /* Material 3 Expressive Slider: segmented track with gap, pill handle & GPU wavy playback track */
  .m3-slider {
    position: relative;
    width: 100%;
    height: 26px;
    display: flex;
    align-items: center;
    user-select: none;
  }

  .m3-slider.compact {
    height: 22px;
  }

  .m3-slider.disabled {
    opacity: 0.42;
    pointer-events: none;
  }

  .track-active {
    position: absolute;
    left: 0;
    width: max(0px, calc(var(--pct) - 6px));
    height: 6px;
    border-radius: 99px 4px 4px 99px;
    background: var(--md-primary);
    transition: height 200ms var(--spring-spatial);
  }

  /* Liquid Glass seek bar: translucent capsule with flowing mercury-glass sheen & droplet thumb */
  :root[data-surface='glass'] .m3-slider .wave-clip {
    display: none;
  }

  :root[data-surface='glass'] .m3-slider .track-active {
    display: block !important;
    width: calc(var(--pct));
    height: 6px;
    border-radius: 99px;
    background: linear-gradient(
      90deg,
      rgba(var(--md-primary-rgb), 0.85) 0%,
      color-mix(in srgb, var(--md-primary) 55%, #ffffff 45%) 38%,
      rgba(var(--md-tertiary-rgb), 0.92) 68%,
      rgba(var(--md-primary-rgb), 0.85) 100%
    );
    background-size: 220% 100%;
    box-shadow:
      inset 0 1px 1px rgba(255, 255, 255, 0.72),
      0 0 12px rgba(var(--md-primary-rgb), 0.42);
    transition: height 240ms var(--ease-smooth), box-shadow 220ms ease;
  }

  :root[data-surface='glass'] .m3-slider.wavy .track-active,
  :root[data-surface='glass'] .m3-slider.active .track-active {
    animation: liquid-sheen 2.4s linear infinite;
  }

  @keyframes liquid-sheen {
    0% { background-position: 0% 50%; }
    100% { background-position: 220% 50%; }
  }

  :root[data-surface='glass'] .m3-slider.compact .track-active,
  :root[data-surface='glass'] .m3-slider.compact .track-inactive {
    height: 5px;
  }

  :root[data-surface='glass'] .m3-slider:hover .track-active,
  :root[data-surface='glass'] .m3-slider:hover .track-inactive,
  :root[data-surface='glass'] .m3-slider.active .track-active,
  :root[data-surface='glass'] .m3-slider.active .track-inactive {
    height: 10px;
  }

  :root[data-surface='glass'] .m3-slider.compact:hover .track-active,
  :root[data-surface='glass'] .m3-slider.compact:hover .track-inactive,
  :root[data-surface='glass'] .m3-slider.compact.active .track-active,
  :root[data-surface='glass'] .m3-slider.compact.active .track-inactive {
    height: 8px;
  }

  :root[data-surface='glass'] .m3-slider .track-inactive {
    width: 100%;
    height: 6px;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.14);
    box-shadow:
      inset 0 1px 2px rgba(0, 0, 0, 0.25),
      inset 0 -1px 0 rgba(255, 255, 255, 0.14);
    z-index: -1;
  }

  :root[data-surface='glass'] .m3-slider .stop-dot {
    display: none;
  }

  :root[data-surface='glass'] .m3-slider .handle {
    width: 14px;
    height: 14px;
    border-radius: 999px;
    background: radial-gradient(circle at 35% 30%, #ffffff 0%, rgba(255, 255, 255, 0.82) 100%);
    backdrop-filter: blur(8px);
    -webkit-backdrop-filter: blur(8px);
    box-shadow:
      0 2px 8px rgba(0, 0, 0, 0.42),
      0 0 0 1px rgba(255, 255, 255, 0.68),
      0 0 14px rgba(var(--md-primary-rgb), 0.38);
    opacity: 0.94;
    transition:
      transform 240ms var(--ease-smooth),
      width 220ms var(--ease-smooth),
      height 220ms var(--ease-smooth),
      opacity 180ms ease;
  }

  :root[data-surface='glass'] .m3-slider:hover .handle {
    width: 16px;
    height: 16px;
    transform: translateX(-50%) scale(1.08);
    opacity: 1;
  }

  :root[data-surface='glass'] .m3-slider.active .handle {
    width: 22px;
    height: 15px;
    transform: translateX(-50%) scale(1.12);
    opacity: 1;
  }

  :root[data-surface='glass'] .m3-slider.compact .handle {
    width: 12px;
    height: 12px;
  }

  .glass-seek-tip {
    position: absolute;
    bottom: calc(100% + 6px);
    transform: translateX(-50%);
    padding: 3px 8px;
    border-radius: 999px;
    background: rgba(18, 18, 24, 0.78);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.28), 0 4px 12px rgba(0, 0, 0, 0.35);
    color: #fff;
    font-size: 11px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
    white-space: nowrap;
    z-index: 5;
  }

  .wave-clip {
    position: absolute;
    left: 0;
    width: max(0px, calc(var(--pct) - 7px));
    height: 12px;
    overflow: hidden;
    color: var(--md-primary);
    display: flex;
    align-items: center;
    mask-image: linear-gradient(90deg, #000 0%, #000 calc(100% - 4px), transparent 100%);
    -webkit-mask-image: linear-gradient(90deg, #000 0%, #000 calc(100% - 4px), transparent 100%);
  }

  .wave-svg {
    flex-shrink: 0;
    animation: m3-wave-flow 1.05s linear infinite;
    will-change: transform;
  }

  @keyframes m3-wave-flow {
    from {
      transform: translate3d(0, 0, 0);
    }
    to {
      transform: translate3d(-24px, 0, 0);
    }
  }

  .m3-slider.compact .track-active,
  .m3-slider.compact .track-inactive {
    height: 5px;
  }

  .track-inactive {
    position: absolute;
    right: 0;
    width: max(0px, calc(100% - var(--pct) - 6px));
    height: 6px;
    border-radius: 4px 99px 99px 4px;
    background: var(--md-surface-highest);
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-right: 3px;
    transition: height 200ms var(--spring-spatial);
  }

  :root[data-surface='glass'] .track-inactive {
    background: rgba(255, 255, 255, 0.22);
  }

  .stop-dot {
    width: 3px;
    height: 3px;
    border-radius: 50%;
    background: var(--md-on-surface-variant);
    opacity: 0.7;
  }

  .handle {
    position: absolute;
    left: calc(var(--pct));
    width: 4px;
    height: 18px;
    border-radius: 99px;
    background: var(--md-primary);
    transform: translateX(-50%);
    box-shadow: 0 1px 4px rgba(0, 0, 0, 0.25);
    transition:
      width 200ms var(--spring-spatial),
      height 200ms var(--spring-spatial);
    pointer-events: none;
  }

  .m3-slider.compact .handle {
    height: 15px;
  }

  .m3-slider:hover .handle,
  .m3-slider.active .handle {
    width: 3px;
    height: 22px;
  }

  .m3-slider.compact:hover .handle,
  .m3-slider.compact.active .handle {
    height: 18px;
  }

  .m3-slider:hover .track-active,
  .m3-slider:hover .track-inactive,
  .m3-slider.active .track-active,
  .m3-slider.active .track-inactive {
    height: 8px;
  }

  .m3-slider.compact:hover .track-active,
  .m3-slider.compact:hover .track-inactive,
  .m3-slider.compact.active .track-active,
  .m3-slider.compact.active .track-inactive {
    height: 7px;
  }

  .m3-slider input[type='range'] {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
    margin: 0;
  }

  /* Vertical variant (EQ bands & faders) — supports both Material 3 Expressive and Liquid Glass */
  .m3-slider.vertical {
    width: 32px;
    height: 144px;
    flex-direction: column;
    justify-content: center;
    cursor: ns-resize;
    touch-action: none;
    outline: none;
  }

  .m3-slider.vertical:focus-visible .handle {
    box-shadow: 0 0 0 3px rgba(var(--md-primary-rgb), 0.36);
  }

  .zero-tick {
    position: absolute;
    bottom: calc(var(--zero-pct));
    left: 50%;
    transform: translate(-50%, 50%);
    width: 18px;
    height: 1px;
    background: var(--md-outline-variant);
    opacity: 0.7;
    pointer-events: none;
  }

  .m3-slider.vertical .track-active {
    left: 50%;
    bottom: 0;
    top: auto;
    transform: translateX(-50%);
    width: 6px;
    height: max(0px, calc(var(--pct) - 6px));
    border-radius: 4px 4px 99px 99px;
    transition: width 200ms var(--spring-spatial);
  }

  .m3-slider.vertical .track-inactive {
    left: 50%;
    right: auto;
    top: 0;
    bottom: auto;
    transform: translateX(-50%);
    width: 6px;
    height: max(0px, calc(100% - var(--pct) - 6px));
    border-radius: 99px 99px 4px 4px;
    justify-content: flex-start;
    align-items: center;
    flex-direction: column;
    padding-right: 0;
    padding-top: 3px;
    transition: width 200ms var(--spring-spatial);
  }

  .m3-slider.vertical:hover .track-active,
  .m3-slider.vertical:hover .track-inactive,
  .m3-slider.vertical.active .track-active,
  .m3-slider.vertical.active .track-inactive {
    width: 8px;
    height: max(0px, calc(var(--pct) - 6px));
  }

  .m3-slider.vertical:hover .track-inactive,
  .m3-slider.vertical.active .track-inactive {
    height: max(0px, calc(100% - var(--pct) - 6px));
  }

  .m3-slider.vertical .handle {
    left: 50%;
    bottom: calc(var(--pct));
    width: 18px;
    height: 4px;
    transform: translate(-50%, 50%);
  }

  .m3-slider.vertical:hover .handle,
  .m3-slider.vertical.active .handle {
    width: 22px;
    height: 3.5px;
  }

  .glass-seek-tip.vertical-tip {
    left: 50%;
    transform: translateX(-50%);
  }

  /* Liquid Glass vertical slider override (must preserve genuine glass aesthetic, never M3 bar/dot) */
  :root[data-surface='glass'] .m3-slider.vertical .track-inactive {
    width: 8px;
    height: 100%;
    border-radius: 99px;
    background: rgba(255, 255, 255, 0.14);
    box-shadow:
      inset 1px 0 2px rgba(0, 0, 0, 0.25),
      inset -1px 0 0 rgba(255, 255, 255, 0.16);
    padding-top: 0;
  }

  :root[data-theme='light'][data-surface='glass'] .m3-slider.vertical .track-inactive {
    background: rgba(15, 23, 42, 0.12);
    box-shadow:
      inset 1px 0 2px rgba(15, 23, 42, 0.18),
      inset -1px 0 0 rgba(255, 255, 255, 0.55);
  }

  :root[data-surface='glass'] .m3-slider.vertical .track-active {
    display: block !important;
    width: 8px;
    height: var(--pct);
    border-radius: 99px;
    background: linear-gradient(
      0deg,
      rgba(var(--md-primary-rgb), 0.86) 0%,
      color-mix(in srgb, var(--md-primary) 55%, #ffffff 45%) 42%,
      rgba(var(--md-tertiary-rgb), 0.92) 76%,
      rgba(var(--md-primary-rgb), 0.86) 100%
    );
    background-size: 100% 220%;
    box-shadow:
      inset 1px 0 1px rgba(255, 255, 255, 0.72),
      0 0 12px rgba(var(--md-primary-rgb), 0.42);
  }

  :root[data-surface='glass'] .m3-slider.vertical.active .track-active {
    animation: liquid-sheen-v 2.2s linear infinite;
  }

  @keyframes liquid-sheen-v {
    0% { background-position: 50% 0%; }
    100% { background-position: 50% 220%; }
  }

  :root[data-surface='glass'] .m3-slider.vertical:hover .track-active,
  :root[data-surface='glass'] .m3-slider.vertical.active .track-active {
    width: 10px;
    height: var(--pct);
  }

  :root[data-surface='glass'] .m3-slider.vertical:hover .track-inactive,
  :root[data-surface='glass'] .m3-slider.vertical.active .track-inactive {
    width: 10px;
    height: 100%;
  }

  :root[data-surface='glass'] .m3-slider.vertical .handle {
    width: 15px;
    height: 15px;
    border-radius: 999px;
    transform: translate(-50%, 50%);
  }

  :root[data-surface='glass'] .m3-slider.vertical:hover .handle {
    width: 17px;
    height: 17px;
    transform: translate(-50%, 50%) scale(1.06);
  }

  :root[data-surface='glass'] .m3-slider.vertical.active .handle {
    width: 17px;
    height: 22px;
    transform: translate(-50%, 50%) scale(1.08);
  }
</style>
