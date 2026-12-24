<script lang="ts">
  // A read that takes time is said by a quiet line, and only once it has taken 200 ms.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  let shown = $state(false);
  onMount(() => {
    const timer = setTimeout(() => (shown = true), 200);
    return () => clearTimeout(timer);
  });
</script>

<p class="pp" style="padding-top: 18px" role="status">{shown ? t('Chargement…') : ''}</p>
