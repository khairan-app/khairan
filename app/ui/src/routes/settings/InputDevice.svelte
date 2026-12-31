<script lang="ts">
  // Carte « Micro » : micro par défaut du système ou un micro précis (audio.input_device).
  import { isTauri } from '../../lib/api';
  import { TRANSPORT_LABEL, defaultInputHint, defaultInputLabel, emptyListLabel, isDeviceMissing, missingInputLabel, transportIcon } from '../../lib/audio';
  import { AudioDeviceList } from '../../lib/audioDeviceList.svelte';
  import type { AudioDevice, Settings } from '../../lib/types';
  import Icon from '../../lib/components/Icon.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { isWindows } from '../../lib/platform';

  let { settings = $bindable() }: { settings: Settings } = $props();
  const list = new AudioDeviceList();
  const inputs = $derived(list.inputs);

  const empty = $derived(!list.loading && !inputs.length);
  const missing = $derived(isDeviceMissing(settings.audio.input_device, inputs));

  function choose(d: AudioDevice | null) {
    settings.audio.input_device = d?.id ?? null;
    settings.audio.input_device_name = d?.name ?? null;
  }
</script>

<h2 class="group-title">{t('Micro')}</h2>
<div class="mic" role="radiogroup" aria-label={t('Micro')} aria-disabled={empty}>
  <label class="mrow" class:sel={!settings.audio.input_device}>
    <input type="radio" name="mic" checked={!settings.audio.input_device} onchange={() => choose(null)} disabled={empty} />
    <span class="mic-ic" aria-hidden="true"><Icon name="mic" size={14} /></span>
    <span class="grow">{defaultInputLabel(inputs)}</span>
    <span class="tiny faint">{defaultInputHint(isWindows)}</span>
  </label>
  {#if missing}
    <label class="mrow sel gone">
      <input type="radio" name="mic" checked disabled />
      <span class="mic-ic" aria-hidden="true"><Icon name="warn" size={14} /></span>
      <span class="grow" role="status">{missingInputLabel(settings.audio.input_device_name, settings.audio.input_device)}</span>
    </label>
  {/if}
  {#each inputs as d (d.id)}
    <label class="mrow" class:sel={settings.audio.input_device === d.id} data-device={d.id}>
      <input type="radio" name="mic" checked={settings.audio.input_device === d.id} onchange={() => choose(d)} />
      <span class="mic-ic" aria-hidden="true"><Icon name={transportIcon(d.transport)} size={14} /></span>
      <span class="grow">{d.name}</span>
      <span class="tiny faint">{TRANSPORT_LABEL[d.transport] ? t(TRANSPORT_LABEL[d.transport]) : d.transport}{d.default ? ' · ' + t('par défaut') : ''}</span>
    </label>
  {/each}
  {#if empty}
    <p class="mrow faint small">{list.error || emptyListLabel('inputs', isTauri, list.known)}</p>
  {/if}
  <div class="mrow foot">
    <span class="grow tiny faint">{t('Appliqué tout de suite, même pendant l’écoute, sans couper la transcription.')}</span>
    <button class="btn sm" type="button" onclick={list.refresh} disabled={list.loading}><Icon name="refresh" size={13} />{t('Rafraîchir')}</button>
  </div>
</div>

<style>
  .group-title { margin: 24px 0 8px 4px; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); letter-spacing: 0.01em; }
  .mic { background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); overflow: hidden; }
  .mrow { display: flex; align-items: center; gap: 12px; padding: 10px 16px; position: relative; margin: 0; }
  .mrow + .mrow::before { content: ''; position: absolute; top: 0; left: 16px; right: 16px; border-top: 1px solid var(--line); }
  .mrow.sel { background: var(--selected); }
  .mic-ic { width: 26px; height: 26px; border-radius: 7px; display: grid; place-items: center; flex: none; background: var(--surface-2); color: var(--text-2); }
  .sel .mic-ic { background: var(--accent-soft); color: var(--accent-text); }
  .gone { color: var(--warn); background: color-mix(in srgb, var(--warn-soft) 55%, transparent); }
  .gone .mic-ic { background: var(--warn-soft); color: var(--warn); }
  .foot { padding: 8px 16px; }
</style>
