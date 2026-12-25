<script lang="ts">
  // Adding a call app by its technical identifier (audio.call_apps), under « Avancé » (#1320).
  // The list of the apps, with their switches, is `CallApps.svelte`.
  import { tick } from 'svelte';
  import type { Settings } from '../../lib/types';
  import { callAppId, isValidBundle, parseBundles } from '../../lib/listening';
  import Icon from '../../lib/components/Icon.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { isLinux, isWindows } from '../../lib/platform';

  let { settings = $bindable() }: { settings: Settings } = $props();

  let adding = $state(false);
  let name = $state('');
  let bundleText = $state('');
  let error = $state('');
  let nameInput: HTMLInputElement | undefined = $state();

  const newId = $derived(callAppId(name, settings.audio.call_apps.map((a) => a.id)));

  async function open() {
    adding = true;
    error = '';
    // Focus once the form is rendered, never later: a delayed focus could land after the user
    // (or a test) moved to the next field and steal what they type.
    await tick();
    nameInput?.focus();
  }
  function cancel() {
    adding = false;
    name = '';
    bundleText = '';
    error = '';
  }
  function add(e: SubmitEvent) {
    e.preventDefault();
    const n = name.trim();
    const bundles = parseBundles(bundleText);
    if (!n) return void (error = t('Donnez un nom à l’app.'));
    if (!bundles.length)
      return void (error = isLinux
        ? t('Indiquez le nom du programme ou l’identifiant Flatpak de l’app (ex. zoom, us.zoom.Zoom).')
        : isWindows
          ? t('Indiquez le nom du programme de l’app (ex. zoom.exe).')
          : t('Indiquez l’identifiant de bundle de l’app (ex. com.example.app).'));
    const bad = bundles.find((b) => !isValidBundle(b));
    if (bad)
      return void (error = isLinux
        ? t('« {bad} » n’est pas un nom de programme ni un identifiant Flatpak (ex. zoom, us.zoom.Zoom).', { bad })
        : isWindows
          ? t('« {bad} » n’est pas un nom de programme (ex. zoom.exe).', { bad })
          : t('« {bad} » n’est pas un identifiant de bundle (ex. com.example.app).', { bad }));
    settings.audio.call_apps.push({ id: newId, name: n, bundles, enabled: true, browser: false });
    cancel();
  }
</script>

<div class="add">
  {#if adding}
    <form class="arow addform" onsubmit={add} aria-label={t('Ajouter une app')}>
      <span class="aic" aria-hidden="true"><Icon name="plus" size={15} /></span>
      <div class="grow col">
        <div class="inputs">
          <label class="col"><span class="small muted">{t('Nom')}</span><input class="input" bind:this={nameInput} bind:value={name} maxlength="120" placeholder="Google Chat" oninput={() => (error = '')} /></label>
          <label class="col"><span class="small muted">{isLinux ? t('Programme ou identifiant Flatpak') : isWindows ? t('Programme') : t('Identifiant de bundle')}</span><input class="input mono" bind:value={bundleText} placeholder={isLinux ? 'zoom, us.zoom.Zoom' : isWindows ? 'zoom.exe' : 'com.example.app'} spellcheck="false" autocapitalize="off" oninput={() => (error = '')} /></label>
        </div>
        <p class="tiny faint">
          {#if name.trim()}{t('Identifiant :')} <code>{newId}</code> · {/if}{isLinux
            ? t('Plusieurs valeurs possibles, séparées par des virgules : début du nom du programme (sans casse) ou de l’identifiant Flatpak / Snap. Les processus lancés par l’app sont inclus.')
            : isWindows
              ? t('Plusieurs valeurs possibles, séparées par des virgules : début du nom du programme (sans casse, ex. zoom.exe). Les processus lancés par l’app sont inclus.')
              : t('Plusieurs préfixes possibles, séparés par des virgules. Les processus auxiliaires dont le bundle commence ainsi sont inclus.')}
        </p>
        {#if error}<p class="aerr small" role="alert">{error}</p>{/if}
        <div class="row">
          <button class="btn primary sm" type="submit">{t('Ajouter')}</button>
          <button class="btn sm" type="button" onclick={cancel}>{t('Annuler')}</button>
        </div>
      </div>
    </form>
  {:else}
    <div class="arow">
      <span class="grow small muted">{t('Une app de visio absente de la liste.')}</span>
      <button class="btn sm" type="button" onclick={open}><Icon name="plus" size={13} />{t('Ajouter une app')}</button>
    </div>
  {/if}
</div>

<style>
  .add { margin-top: 8px; background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); overflow: hidden; }
  .arow { display: flex; align-items: center; gap: 12px; padding: 12px 16px; }
  .arow > .grow { min-width: 0; }
  .aic { width: 28px; height: 28px; border-radius: 8px; display: grid; place-items: center; flex: none; background: var(--accent-soft); color: var(--accent-text); }
  .addform { align-items: flex-start; background: var(--surface-2); }
  .addform .col { gap: 6px; }
  .inputs { display: grid; grid-template-columns: 1fr 1.3fr; gap: 10px; }
  .inputs .input { height: 30px; }
  .addform code { font-family: var(--mono); color: var(--text-2); }
  .aerr { color: var(--err); }
</style>
