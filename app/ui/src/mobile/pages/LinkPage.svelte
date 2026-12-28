<script lang="ts">
  // Linking this phone to a computer: its code is read by the camera, or pasted.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { splitPlaceholders, t } from '../../lib/i18n.svelte';
  import { promptDialog, toastError } from '../../lib/ui.svelte';
  import { openCamera, type Camera } from '../camera';
  import Ico from '../components/Ico.svelte';
  import { localNetwork, openAppSettings } from '../native';
  import { back, become, type Entry } from '../nav.svelte';
  import { putSync } from '../sync.svelte';
  import { isAndroid } from '../system.svelte';
  import { welcome } from '../welcome.svelte';

  let { entry }: { entry: Entry } = $props();
  /** A code refused is not tried again while it stays in view; out of it this long, it is. */
  const GONE_MS = 2500;
  /** The page has slid in: the system's question comes over it, not over the page it was opened from. */
  const ARRIVED_MS = 400;

  let video: HTMLVideoElement | undefined = $state();
  let camera: Camera | null = null;
  let seen = $state<Camera['state'] | 'opening'>('opening');
  let joining = $state(false);
  /** Why the last code did not work. `again`: the same one may work now. */
  let refused = $state<{ why: string; again?: string; settings?: boolean } | null>(null);
  let last = { text: '', at: 0 };
  let here = true;
  const isCode = (text: string) => /^khairan:\/\/link#\S+$/.test(text);

  async function open() {
    if (!video) return;
    seen = 'opening';
    const opened = await openCamera(video, read).catch((e): Camera => (toastError(e), { state: 'none', close: () => {} }));
    if (!here) return opened.close();
    camera = opened;
    seen = opened.state;
  }
  function close() {
    camera?.close();
    camera = null;
  }

  function read(text: string) {
    const now = Date.now();
    const same = text === last.text && now - last.at < GONE_MS;
    if (!joining) last = { text, at: now };
    if (joining || same) return;
    if (isCode(text)) void join(text);
    else refused = { why: t('Ce n’est pas un code de Khairan. Visez celui que l’ordinateur affiche.') };
  }
  async function paste() {
    const text = await promptDialog({ title: t('Coller un code'), message: t('Sur l’ordinateur, copiez le code, puis envoyez-le à ce téléphone, par exemple dans un message à vous-même.'), label: t('Code de l’ordinateur'), confirm: t('Relier') });
    if (text?.trim()) await join(text.trim());
  }
  async function join(code: string) {
    if (joining) return;
    joining = true;
    refused = null;
    try {
      if (isCode(code) && (await localNetwork(true)) === 'denied') {
        refused = { why: t('Khairan n’a pas accès au réseau local, par où passe la synchronisation.'), again: code, settings: true };
        return;
      }
      const s = await api.deviceSyncJoin(code);
      welcome.over();
      putSync(s);
      become(entry.key, { kind: 'linked' });
    } catch (e) {
      refused = { why: e instanceof Error ? e.message : String(e), again: isCode(code) ? code : undefined };
    } finally {
      joining = false;
      last.at = Date.now();
    }
  }

  let toSettings = false;
  function settings() {
    toSettings = true;
    void openAppSettings().catch(toastError);
  }

  onMount(() => {
    const arrived = setTimeout(() => void open(), ARRIVED_MS);
    // Android takes the camera away from a page that is not shown. Asked again only after a trip to the settings:
    // the system's own question hides the page too.
    const shown = () => {
      if (document.visibilityState !== 'visible') {
        if (seen === 'on') close();
      } else if (!camera || (toSettings && seen === 'denied')) {
        if (seen === 'opening') return;
        toSettings = false;
        void open();
      }
    };
    document.addEventListener('visibilitychange', shown);
    return () => {
      here = false;
      clearTimeout(arrived);
      document.removeEventListener('visibilitychange', shown);
      close();
    };
  });
</script>

<div class="link" class:on={seen === 'on'}>
  <div class="view">
    <!-- svelte-ignore a11y_media_has_caption (the camera, without sound) -->
    <video bind:this={video} playsinline muted aria-hidden="true"></video>
    <button type="button" class="bk tap" onclick={() => back()}><Ico name={isAndroid ? 'arrowleft' : 'back'} size={isAndroid ? 24 : 23} stroke={isAndroid ? 1.9 : 2.2} />{t('Retour')}</button>
    <div class="aim">
      {#if seen === 'on'}
        <svg viewBox="0 0 262 262" fill="none" stroke="#9fe8c8" stroke-width="5" stroke-linecap="round" role="img" aria-label={t('Appareil photo : visez le code affiché à l’écran de l’ordinateur')}><path d="M4 54V26A22 22 0 0 1 26 4h28 M208 4h28a22 22 0 0 1 22 22v28 M258 208v28a22 22 0 0 1-22 22h-28 M54 258H26a22 22 0 0 1-22-22v-28" /></svg>
      {:else if seen !== 'opening'}
        <p>{seen === 'denied' ? t('Khairan n’a pas accès à l’appareil photo. Vous pouvez coller le code à la place.') : t('L’appareil photo n’est pas disponible. Vous pouvez coller le code à la place.')}</p>
        {#if seen === 'denied'}<button type="button" class="bt sm tap" onclick={settings}>{t('Ouvrir les réglages')}</button>{/if}
      {/if}
    </div>
  </div>
  <div class="how">
    <h1>{t('Relier à un ordinateur')}</h1>
    <p class="goes">{t('Vos appareils auront les mêmes notes, projets et réunions terminées. Le son et ce qui est confidentiel ne partent jamais.')}</p>
    <div class="say" aria-live="polite">
      {#if joining}
        <p class="inf"><Ico name="refresh" size={20} />{t('Connexion à l’ordinateur…')}</p>
      {:else if refused}
        <div class="inf bad">
          <Ico name="info" size={20} />
          <div>
            <p>{refused.why}</p>
            {#if refused.settings}<button type="button" class="bt sm tap" onclick={settings}>{t('Ouvrir les réglages')}</button>{/if}
            {#if refused.again}<button type="button" class="bt sm tap" onclick={() => void join(refused!.again!)}>{t('Réessayer')}</button>{/if}
          </div>
        </div>
      {/if}
    </div>
    {#if !joining && !refused}
      <ol class="plain">
        <li><i>1</i><span>{#each splitPlaceholders(t('Sur l’ordinateur, ouvrez {place}.')) as p, n (n)}{#if typeof p === 'string'}{p}{:else}<b>{t('Réglages › Synchronisation')}</b>{/if}{/each}</span></li>
        <li><i>2</i><span>{t('Activez « En direct entre vos appareils ».')}</span></li>
        <li><i>3</i><span>{t('Choisissez « Relier un autre appareil », puis visez le code.')}</span></li>
      </ol>
    {/if}
    <button type="button" class="bt paste" disabled={joining} onclick={() => void paste()}><Ico name="clip" size={20} />{t('Coller un code')}</button>
    <p class="once">{t('Le code marche une fois, pendant 10 minutes.')}</p>
  </div>
</div>

<style>
  .link { display: flex; flex-direction: column; min-height: 100%; background: #0f1513; }
  /* An iPhone draws the camera behind the page. */
  :global(.see-through) .link { background: none; }
  .view { position: relative; display: flex; flex: 1; flex-direction: column; min-height: calc(var(--safe-t) + 330px); overflow: hidden; color: #fff; }
  .view::before { content: ''; position: absolute; inset: 0; z-index: 1; background: linear-gradient(180deg, rgba(0, 0, 0, 0.55), transparent 40%, transparent 75%, rgba(0, 0, 0, 0.3)); }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; opacity: 0; }
  .on video { opacity: 1; }
  .bk { z-index: 3; display: flex !important; align-items: center; align-self: flex-start; gap: 3px; margin: calc(var(--safe-t) + 11px) 0 0 calc(var(--safe-l) + 14px) !important; font-size: 1.7rem !important; }
  .aim { z-index: 2; display: grid; flex: 1; place-content: center; justify-items: center; gap: 14px; padding: 14px 30px 60px; text-align: center; font-size: 1.6rem; line-height: 1.45; }
  .aim svg { width: min(262px, 100%); }
  /* Over the end of the camera: its round corners show it. */
  .how { position: relative; z-index: 2; margin-top: -36px; padding: 24px 22px calc(var(--safe-b) + 14px); border-radius: 36px 36px 0 0; background: var(--bg); }
  :global(.android) .how { margin-top: -28px; border-radius: 28px 28px 0 0; }
  h1 { font: 700 2.3rem / 1.26 var(--font); letter-spacing: -0.01em; overflow-wrap: anywhere; }
  .goes { margin-top: 9px; font-size: 1.5rem; line-height: 1.42; color: var(--text-2); }
  ol { display: grid; gap: 12px; margin: 15px 0 19px; font-size: min(1.65rem, calc(var(--w) * 0.083)); line-height: 1.38; }
  li { display: grid; grid-template-columns: max(26px, 2.4rem) minmax(0, 1fr); gap: 12px; }
  li i { display: grid; place-items: center; width: max(26px, 2.4rem); height: max(26px, 2.4rem); border-radius: 50%; background: var(--accent-soft-2); color: var(--accent-text); font-size: 1.4rem; font-style: normal; font-weight: 600; }
  li span { padding-top: 1px; }
  li b { font-weight: 600; }
  .say .inf { margin: 15px 0 19px; }
  .bad { background: var(--warn-soft); }
  .bad :global(.icon) { color: var(--warn-text) !important; }
  .bad .bt { margin: 10px 8px 0 0; }
  .paste { width: 100%; min-height: 50px !important; }
  .once { margin-top: 11px; text-align: center; font-size: 1.4rem; color: var(--text-2); }
</style>
