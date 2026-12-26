<script lang="ts" module>
  // The icons drawn for the phone, in the line style of the app's (`lib/components/Icon.svelte`),
  // which this component also gives.
  const PHONE: Record<string, string> = {
    phonedev: 'M8.2 3.5h7.6a1.7 1.7 0 0 1 1.7 1.7v13.6a1.7 1.7 0 0 1-1.7 1.7H8.2a1.7 1.7 0 0 1-1.7-1.7V5.2a1.7 1.7 0 0 1 1.7-1.7z M10.8 17.6h2.4',
    watch: 'M8.700 6.500h6.600a2.200 2.200 0 0 1 2.200 2.200v6.600a2.200 2.200 0 0 1-2.200 2.200H8.700a2.200 2.200 0 0 1-2.200-2.200V8.700a2.200 2.200 0 0 1 2.200-2.200z M9 6.300 9.500 3.200h5l.5 3.100 M9 17.700l.5 3.100h5l.5-3.100 M12 9.800V12l1.500 1',
    wifi: 'M4 9.5a12 12 0 0 1 16 0 M6.800 12.800a7.800 7.800 0 0 1 10.400 0 M9.500 16a3.800 3.800 0 0 1 5 0 M12 19v.01',
    camera: 'M4.5 8h3L9 5.5h6L16.5 8h3a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1V9a1 1 0 0 1 1-1z M12 10a3.3 3.3 0 1 1 0 6.6 3.3 3.3 0 0 1 0-6.6z',
    clip: 'M8.5 5.5h-2v14h11v-14h-2 M8.5 4h7v3h-7z',
    up: 'M12 19V5 M6 11l6-6 6 6',
    qr: 'M4.5 4.5h5.5v5.5H4.5z M14 4.5h5.5v5.5H14z M4.5 14h5.5v5.5H4.5z M14 14h2.4v2.4H14z M19.5 14v.01 M14 19.5v.01 M19.5 19.5h-2.2v-2.2',
    chevdown: 'M6 9.5l6 6 6-6',
    back: 'M15 4.5 7.5 12l7.5 7.5',
    arrowleft: 'M19.5 12h-15 M11 5.5 4.5 12l6.5 6.5',
    bullets: 'M9 6.5h11 M9 12h11 M9 17.5h11 M4.5 6.5h.01 M4.5 12h.01 M4.5 17.5h.01',
    task: 'M6.5 4.5h11a2 2 0 0 1 2 2v11a2 2 0 0 1-2 2h-11a2 2 0 0 1-2-2v-11a2 2 0 0 1 2-2z M8.3 12.2l2.6 2.6 4.9-5.2',
    hidekb: 'M4 5.5h16v9H4z M7 8.5h.01 M10.3 8.5h.01 M13.6 8.5h.01 M17 8.5h.01 M8.5 11.7h7 M9.5 18l2.5 2 2.5-2',
    moon: 'M19.5 14.2A7.8 7.8 0 0 1 9.8 4.5a7.8 7.8 0 1 0 9.7 9.7z',
    globe: 'M12 3.5a8.5 8.5 0 1 1 0 17 8.5 8.5 0 0 1 0-17z M3.5 12h17 M12 3.5c2.4 2.4 3.4 5.3 3.4 8.5s-1 6.1-3.4 8.5c-2.4-2.4-3.4-5.3-3.4-8.5s1-6.1 3.4-8.5z',
    palette: 'M12 3.5a8.5 8.5 0 1 0 0 17c1.4 0 1.9-.9 1.6-1.9-.4-1.3.4-2.4 1.8-2.4h1.8a3.3 3.3 0 0 0 3.3-3.4c0-5.2-3.8-9.3-8.5-9.3z M8 11h.01 M11 7.7h.01 M15.3 8.4h.01',
    undo: 'M8.5 5 4.5 9l4 4 M4.500 9h9.500a5 5 0 0 1 0 10H9',
    redo: 'M15.5 5l4 4-4 4 M19.500 9H10a5 5 0 0 0 0 10h5',
  };
</script>

<script lang="ts">
  import Icon, { ICON_PATHS } from '../../lib/components/Icon.svelte';
  let { name, size = 22, stroke = 1.7 }: { name: string; size?: number; stroke?: number } = $props();
  $effect(() => {
    if (import.meta.env.DEV && !(name in PHONE) && !(name in ICON_PATHS)) console.error(`no such icon: ${name}`);
  });
</script>

{#if PHONE[name]}
  <svg class="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width={stroke} stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={PHONE[name]} /></svg>
{:else}
  <Icon {name} {size} {stroke} />
{/if}

<style>
  .icon { display: inline-block; flex: none; }
</style>
