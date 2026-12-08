<script lang="ts">
  let { enabled = false }: { enabled?: boolean } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let pointerEl = $state<HTMLDivElement | null>(null);

  interface Spark {
    active: boolean;
    x: number;
    y: number;
    vx: number;
    vy: number;
    life: number;
    maxLife: number;
    size: number;
  }

  interface Ripple {
    active: boolean;
    x: number;
    y: number;
    life: number;
    maxLife: number;
    maxRadius: number;
  }

  $effect(() => {
    const root = document.documentElement;
    if (!enabled) {
      root.removeAttribute('data-custom-cursor');
      return;
    }

    root.setAttribute('data-custom-cursor', 'on');
    const canvas = canvasEl;
    const pointer = pointerEl;
    if (!canvas || !pointer) {
      return () => {
        root.removeAttribute('data-custom-cursor');
      };
    }

    const ctx = canvas.getContext('2d', { alpha: true });
    if (!ctx) {
      return () => {
        root.removeAttribute('data-custom-cursor');
      };
    }

    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    let width = window.innerWidth;
    let height = window.innerHeight;

    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();

    // Fixed object pools avoid GC allocations during pointer movement.
    const sparks: Spark[] = Array.from({ length: 24 }, () => ({
      active: false, x: 0, y: 0, vx: 0, vy: 0, life: 0, maxLife: 0.38, size: 2,
    }));
    const ripples: Ripple[] = Array.from({ length: 5 }, () => ({
      active: false, x: 0, y: 0, life: 0, maxLife: 0.34, maxRadius: 24,
    }));
    let sparkCursor = 0;
    let rippleCursor = 0;

    let rafId = 0;
    let lastTime = performance.now();
    let lastTrailAt = 0;
    let lastX = -100;
    let lastY = -100;
    let primaryRgb = getComputedStyle(root).getPropertyValue('--md-primary-rgb').trim() || '255, 180, 171';

    const refreshColor = () => {
      const next = getComputedStyle(root).getPropertyValue('--md-primary-rgb').trim();
      if (next) primaryRgb = next;
    };

    const spawnSpark = (x: number, y: number, burst = false) => {
      const s = sparks[sparkCursor];
      sparkCursor = (sparkCursor + 1) % sparks.length;
      const angle = burst ? Math.random() * Math.PI * 2 : (Math.random() - 0.5) * Math.PI;
      const speed = burst ? 42 + Math.random() * 68 : 10 + Math.random() * 22;
      s.active = true;
      s.x = x;
      s.y = y;
      s.vx = Math.cos(angle) * speed;
      s.vy = Math.sin(angle) * speed;
      s.life = 0;
      s.maxLife = burst ? 0.36 : 0.28;
      s.size = burst ? 2.4 : 1.7;
    };

    const spawnRipple = (x: number, y: number) => {
      const r = ripples[rippleCursor];
      rippleCursor = (rippleCursor + 1) % ripples.length;
      r.active = true;
      r.x = x;
      r.y = y;
      r.life = 0;
      r.maxLife = 0.32;
      r.maxRadius = 22;
    };

    const ensureLoop = () => {
      if (rafId !== 0) return;
      lastTime = performance.now();
      rafId = requestAnimationFrame(tick);
    };

    const tick = (now: number) => {
      const dt = Math.min(0.04, Math.max(0.001, (now - lastTime) / 1000));
      lastTime = now;

      ctx.clearRect(0, 0, width, height);
      let anyAlive = false;

      for (const s of sparks) {
        if (!s.active) continue;
        s.life += dt;
        if (s.life >= s.maxLife) {
          s.active = false;
          continue;
        }
        anyAlive = true;
        s.x += s.vx * dt;
        s.y += s.vy * dt;
        s.vx *= 0.94;
        s.vy *= 0.94;
        const alpha = (1 - s.life / s.maxLife) * 0.65;
        ctx.beginPath();
        ctx.arc(s.x, s.y, s.size * (1 - (s.life / s.maxLife) * 0.45), 0, Math.PI * 2);
        ctx.fillStyle = `rgba(${primaryRgb}, ${alpha.toFixed(3)})`;
        ctx.fill();
      }

      for (const r of ripples) {
        if (!r.active) continue;
        r.life += dt;
        if (r.life >= r.maxLife) {
          r.active = false;
          continue;
        }
        anyAlive = true;
        const t = r.life / r.maxLife;
        const radius = 5 + r.maxRadius * (1 - Math.pow(1 - t, 2));
        const alpha = (1 - t) * 0.52;
        ctx.beginPath();
        ctx.arc(r.x, r.y, radius, 0, Math.PI * 2);
        ctx.lineWidth = 1.6 * (1 - t * 0.4);
        ctx.strokeStyle = `rgba(${primaryRgb}, ${alpha.toFixed(3)})`;
        ctx.stroke();
      }

      if (anyAlive) {
        rafId = requestAnimationFrame(tick);
      } else {
        rafId = 0;
      }
    };

    const isInteractive = (target: EventTarget | null) => {
      if (!(target instanceof Element)) return false;
      return Boolean(
        target.closest('button, a, input, select, textarea, [role="button"], [role="slider"], .track-row, .card-item'),
      );
    };

    const onPointerMove = (e: PointerEvent) => {
      pointer.style.opacity = '1';
      pointer.style.transform = `translate3d(${e.clientX}px, ${e.clientY}px, 0)`;
      pointer.classList.toggle('interactive', isInteractive(e.target));

      const dist = Math.hypot(e.clientX - lastX, e.clientY - lastY);
      const now = performance.now();
      if (dist > 14 && now - lastTrailAt > 28) {
        lastTrailAt = now;
        lastX = e.clientX;
        lastY = e.clientY;
        spawnSpark(e.clientX, e.clientY, false);
        ensureLoop();
      }
    };

    const onPointerDown = (e: PointerEvent) => {
      refreshColor();
      pointer.classList.add('pressed');
      spawnRipple(e.clientX, e.clientY);
      for (let i = 0; i < 6; i++) {
        spawnSpark(e.clientX, e.clientY, true);
      }
      ensureLoop();
    };

    const onPointerUp = () => {
      pointer.classList.remove('pressed');
    };

    const onPointerLeave = () => {
      pointer.style.opacity = '0';
    };

    window.addEventListener('resize', resize, { passive: true });
    window.addEventListener('pointermove', onPointerMove, { passive: true });
    window.addEventListener('pointerdown', onPointerDown, { passive: true });
    window.addEventListener('pointerup', onPointerUp, { passive: true });
    document.addEventListener('mouseleave', onPointerLeave, { passive: true });

    return () => {
      root.removeAttribute('data-custom-cursor');
      if (rafId) cancelAnimationFrame(rafId);
      window.removeEventListener('resize', resize);
      window.removeEventListener('pointermove', onPointerMove);
      window.removeEventListener('pointerdown', onPointerDown);
      window.removeEventListener('pointerup', onPointerUp);
      document.removeEventListener('mouseleave', onPointerLeave);
    };
  });
</script>

{#if enabled}
  <canvas class="custom-cursor-canvas" bind:this={canvasEl} aria-hidden="true"></canvas>
  <div class="custom-cursor-pointer" bind:this={pointerEl} aria-hidden="true">
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none">
      <path
        d="M4.5 3.5L18.5 11.2L11.8 13.4L9.2 20L4.5 3.5Z"
        class="cursor-fill"
        stroke-width="1.6"
        stroke-linejoin="round"
      />
    </svg>
    <span class="cursor-ring"></span>
  </div>
{/if}

<style>
  :global(:root[data-custom-cursor='on']),
  :global(:root[data-custom-cursor='on'] *) {
    cursor: none !important;
  }

  .custom-cursor-canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 99990;
    contain: strict;
    will-change: transform;
  }

  .custom-cursor-pointer {
    position: fixed;
    left: 0;
    top: 0;
    pointer-events: none;
    z-index: 99995;
    opacity: 0;
    will-change: transform, opacity;
    margin-left: -4px;
    margin-top: -3px;
    transition: opacity 120ms ease;
  }

  .custom-cursor-pointer svg {
    display: block;
    filter: drop-shadow(0 2px 6px rgba(0, 0, 0, 0.38));
    transition: transform 140ms var(--spring-spatial, cubic-bezier(0.2, 0, 0, 1));
    transform-origin: 4px 3px;
  }

  .cursor-fill {
    fill: var(--md-primary);
    stroke: var(--md-on-primary);
  }

  .cursor-ring {
    position: absolute;
    left: 2px;
    top: 1px;
    width: 12px;
    height: 12px;
    border-radius: 999px;
    border: 1.5px solid rgba(var(--md-primary-rgb), 0.72);
    transform: translate(-50%, -50%) scale(0.4);
    opacity: 0;
    transition:
      transform 180ms var(--spring-spatial, ease),
      opacity 140ms ease;
  }

  :global(.custom-cursor-pointer.interactive) svg {
    transform: scale(1.08);
  }

  :global(.custom-cursor-pointer.interactive) .cursor-ring {
    transform: translate(-50%, -50%) scale(1.45);
    opacity: 0.75;
  }

  :global(.custom-cursor-pointer.pressed) svg {
    transform: scale(0.86);
  }
</style>
