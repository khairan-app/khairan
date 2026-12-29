<script lang="ts">
  // How long ago something began, to the second: « 12:04 », and for a screen reader « 12 min 4 s », in the words of `said`.
  import { second, secondInWords } from '../numbers';

  let { from, said = (time) => time }: { from: string; said?: (time: string) => string } = $props();
  const began = $derived(Date.parse(from));
  let now = $state(Date.now());
  const gone = $derived(Math.max(0, (now - began) / 1000));

  $effect(() => {
    if (!Number.isFinite(began)) return;
    let next: ReturnType<typeof setTimeout> | undefined;
    const tick = () => {
      clearTimeout(next);
      now = Date.now();
      // As the second is over, and never while nobody looks.
      if (document.visibilityState === 'visible') next = setTimeout(tick, 1000 - ((((now - began) % 1000) + 1000) % 1000));
    };
    tick();
    document.addEventListener('visibilitychange', tick);
    return () => {
      clearTimeout(next);
      document.removeEventListener('visibilitychange', tick);
    };
  });
</script>

{#if Number.isFinite(began)}<span aria-hidden="true">{second(gone)}</span><span class="sr-only">{said(secondInWords(gone))}</span>{/if}
