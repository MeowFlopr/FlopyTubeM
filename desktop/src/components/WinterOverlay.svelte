<script lang="ts">
  let { enabled }: { enabled: boolean } = $props();
  let canvas = $state<HTMLCanvasElement | null>(null);

  interface Flake {
    x: number;
    y: number;
    r: number;
    speedY: number;
    speedX: number;
    alpha: number;
    phase: number;
  }

  $effect(() => {
    if (!enabled || !canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    let rafId = 0;
    let width = window.innerWidth;
    let height = window.innerHeight;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);

    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      if (!canvas) return;
      canvas.width = Math.floor(width * dpr);
      canvas.height = Math.floor(height * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    window.addEventListener('resize', resize);

    const flakes: Flake[] = Array.from({ length: 30 }, () => ({
      x: Math.random() * width,
      y: Math.random() * height,
      r: 1.2 + Math.random() * 2.3,
      speedY: 16 + Math.random() * 24,
      speedX: -6 + Math.random() * 12,
      alpha: 0.16 + Math.random() * 0.34,
      phase: Math.random() * Math.PI * 2,
    }));

    let last = performance.now();
    const onVisibility = () => {
      last = performance.now();
    };
    document.addEventListener('visibilitychange', onVisibility);

    const tick = (now: number) => {
      if (document.hidden) {
        last = now;
        rafId = requestAnimationFrame(tick);
        return;
      }
      const dt = Math.min(0.035, Math.max(0, (now - last) / 1000));
      last = now;
      ctx.clearRect(0, 0, width, height);
      const isLight = document.documentElement.dataset.theme === 'light';
      for (const f of flakes) {
        f.y += f.speedY * dt;
        f.x += (f.speedX + Math.sin(now * 0.0008 + f.phase) * 9) * dt;
        if (f.y > height + 8) {
          f.y = -8;
          f.x = Math.random() * width;
        }
        if (f.x < -8) f.x = width + 8;
        if (f.x > width + 8) f.x = -8;

        ctx.beginPath();
        ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
        ctx.fillStyle = isLight
          ? `rgba(120, 172, 235, ${f.alpha * 0.9})`
          : `rgba(224, 242, 255, ${f.alpha})`;
        ctx.fill();
      }
      rafId = requestAnimationFrame(tick);
    };

    rafId = requestAnimationFrame(tick);
    return () => {
      cancelAnimationFrame(rafId);
      window.removeEventListener('resize', resize);
      document.removeEventListener('visibilitychange', onVisibility);
    };
  });
</script>

{#if enabled}
  <div class="winter-frost-vignette" aria-hidden="true"></div>
  <canvas class="winter-snow-canvas" bind:this={canvas} aria-hidden="true"></canvas>
{/if}

<style>
  .winter-frost-vignette {
    position: fixed;
    inset: 0;
    pointer-events: none;
    z-index: 48;
    background:
      radial-gradient(circle at 0% 0%, rgba(186, 230, 253, 0.12), transparent 28%),
      radial-gradient(circle at 100% 0%, rgba(186, 230, 253, 0.1), transparent 26%),
      radial-gradient(circle at 50% 100%, rgba(165, 216, 255, 0.08), transparent 34%);
  }

  .winter-snow-canvas {
    position: fixed;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
    z-index: 49;
    contain: strict;
    will-change: transform;
  }
</style>
