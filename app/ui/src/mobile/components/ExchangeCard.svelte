<script lang="ts">
  // How far the first exchange is.
  import { t } from '../../lib/i18n.svelte';
  import { sync } from '../sync.svelte';
  import { arrivedWords, awayWords, isFirst, mainDevice, progressLabel } from '../syncWords';

  const status = $derived(sync.status);
  const device = $derived(mainDevice(status?.devices ?? []));
  const progress = $derived(status?.progress ?? null);
  const over = $derived(!isFirst(status));
  const part = $derived(over ? 1 : progress ? progress.done / progress.total : 0);
</script>

<section class="cd far" aria-label={t('Première synchronisation')}>
  <div class="head"><b>{over ? t('Première synchronisation terminée') : t('Première synchronisation')}</b>{#if progress}<span>{progressLabel(progress)}</span>{/if}</div>
  <div class="bar" role="progressbar" aria-label={t('Avancement de la première synchronisation')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(part * 100)} aria-valuetext={progress ? progressLabel(progress) : undefined}><i style:width="{part * 100}%"></i></div>
  <p>
    {#if over}{arrivedWords(status?.files ?? null)}
    {:else if device?.error}{device.error}
    {:else if sync.away && device}{awayWords(device.name)}. {t('La suite arrive dès qu’il revient.')}
    {:else}{t('Vous pouvez continuer à utiliser Khairan pendant ce temps.')}{/if}
  </p>
</section>

<style>
  .far { padding: 14px 16px 15px; background: var(--accent-soft); border-color: var(--accent-line); }
  .far > * { border: 0 !important; }
  .head { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0 12px; font-size: 1.6rem; }
  .head b { font-weight: 600; }
  .bar { height: 6px; margin-top: 11px; border-radius: 9px; background: var(--accent-soft-2); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms linear; }
  p { margin-top: 10px; font-size: 1.45rem; line-height: 1.4; }
</style>
