<script lang="ts">
  // A read that takes time is said by a quiet line, and only once it has taken 200 ms.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';

  /** What is said past two seconds: at the start, the notes of an older version are brought up to date. */
  let { long }: { long?: string } = $props();
  let since = $state<'now' | 'a moment' | 'long'>('now');
  onMount(() => {
    const timers = [setTimeout(() => (since = 'a moment'), 200), setTimeout(() => (since = 'long'), 2000)];
    return () => timers.forEach(clearTimeout);
  });
</script>

<p class="pp" style="padding-top: 18px" aria-live="polite">{since === 'now' ? '' : since === 'long' && long ? long : t('Chargement…')}</p>
