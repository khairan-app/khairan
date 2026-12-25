<script lang="ts">
  // Why the project's last job failed, or why it waits: shown on the page, not only in a
  // notification that goes away (or never shows).
  import type { ProjectJob } from '../../lib/types';
  import Icon from '../../lib/components/Icon.svelte';
  import { t } from '../../lib/i18n.svelte';

  let { job, failed }: { job: ProjectJob | null | undefined; failed: string } = $props();
</script>

{#if job?.state === 'error'}
  <p class="jobnote err small" role="status"><Icon name="warn" size={13} />{t(failed, { error: job.error ?? '' })}</p>
{:else if job?.state === 'pending' && job.error}
  <p class="jobnote small faint" role="status"><Icon name="clock" size={13} />{t('En attente : {error}', { error: job.error })}</p>
{/if}

<style>
  .jobnote { display: flex; align-items: center; gap: 6px; margin: 0 0 12px; }
  .jobnote.err { color: var(--err); }
</style>
