<script lang="ts">
  // A QR code as the core draws it: one path of dark squares on a grid of `size`, without its margin,
  // added here. It fills its place. Dark on white in every theme: many readers do not see an inverted
  // code. `label` says what it is for.
  let { qr, label }: { qr: { size: number; path: string }; label: string } = $props();

  /** Light squares a reader needs on each side. */
  const MARGIN = 4;
  const side = $derived(qr.size + 2 * MARGIN);
</script>

<svg viewBox="{-MARGIN} {-MARGIN} {side} {side}" role="img" aria-label={label} shape-rendering="crispEdges"><path fill="#0d1512" d={qr.path} /></svg>

<style>
  svg { display: block; width: 100%; height: 100%; border-radius: var(--radius); background: #fff; }
</style>
