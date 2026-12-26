<script lang="ts">
  // What the microphone heard last, drawn once a quarter of a second: a canvas, for a meeting of hours.
  import { BARS, rec } from '../recording.svelte';
  let canvas: HTMLCanvasElement | undefined = $state();
  let width = $state(0);
  let height = $state(86);
  $effect(() => {
    const [bars, paused] = [rec.bars, rec.paused];
    const g = width && canvas?.getContext('2d');
    if (!canvas || !g) return;
    const k = window.devicePixelRatio || 1;
    canvas.width = Math.round(width * k);
    canvas.height = Math.round(height * k);
    g.scale(k, k);
    g.fillStyle = getComputedStyle(canvas).color;
    const step = width / BARS;
    for (let i = 0; i < BARS; i++) {
      const bar = bars[i];
      const h = bar === undefined ? 4 : Math.max(4, bar * height);
      g.globalAlpha = bar === undefined ? 0.45 : 1;
      g.beginPath();
      g.roundRect(i * step, (height - h) / 2, step * 0.5, h, step * 0.25);
      g.fill();
    }
    void paused;
  });
</script>

<div class="wave" class:paused={rec.paused} aria-hidden="true" bind:clientWidth={width} bind:clientHeight={height}><canvas bind:this={canvas} style:width="100%" style:height="100%"></canvas></div>

<style>
  .wave { margin: 12px var(--side) 0; height: var(--wave-h, 86px); color: var(--live); }
  .wave.paused { color: var(--text-2); }
  canvas { display: block; }
</style>
