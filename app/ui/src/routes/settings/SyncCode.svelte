<script lang="ts">
  // The code that links another device to this one, drawn for a phone and in full: the time it has left, what
  // to do there, the addresses it carries. Shown means valid: a new one is asked for when this opens, when a box changes
  // and when the computer's addresses do, and it is cancelled when this goes away (hidden, page left).
  // Without an address, the other computer is let in through the online space.
  import { onDestroy, onMount, untrack } from 'svelte';
  import { addressRows, codeWays, onlyWay, secondsLeft, type CodeWay } from '../../lib/deviceSync';
  import { cancelCode, newCode } from '../../lib/deviceSync.svelte';
  import { clockDuration } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { isWindows } from '../../lib/platform';
  import type { DeviceSyncAddress, DeviceSyncCode, DeviceSyncCodeState, DeviceSyncDevice } from '../../lib/types';
  import { copyText, toast } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import QrCode from '../../lib/components/QrCode.svelte';

  let { addresses, space, told, devices, onlinked, onclose }: {
    addresses: DeviceSyncAddress[];
    /** This computer uses an online space: another one can be linked there too. */
    space: boolean;
    /** What the core says became of the code made last. */
    told: DeviceSyncCodeState | null;
    devices: DeviceSyncDevice[];
    /** The code was used: `device` is the one it linked. */
    onlinked: (device: DeviceSyncDevice | undefined) => void;
    onclose: () => void;
  } = $props();

  let unticked = $state<CodeWay[]>([]);
  const rows = $derived(addressRows(addresses));
  const ways = $derived(codeWays(addresses, unticked));
  /** A phone comes by an address only: it does not read the online space. */
  const phone = $derived(rows.length > 0);
  /** What the code must carry; `null`: nothing would lead to this computer. */
  const carried = $derived(rows.length || space ? rows.filter((r) => ways[r.kind]).map((r) => `${r.kind} ${r.value}`).join('\n') : null);

  let code = $state<DeviceSyncCode | null>(null);
  let error = $state<string | null>(null);
  /** The code copied is not the one shown any more. */
  let replaced = $state(false);
  let copied = false;
  /** It ended before its time: tried too many times, or cancelled with the window closed. */
  let ended = $state(false);
  let now = $state(Date.now());
  const left = $derived(code ? secondsLeft(code.expires_at, now) : 0);
  const over = $derived(code !== null && (ended || left === 0));

  let asked = 0;
  async function renew() {
    const my = ++asked;
    code = null;
    error = null;
    ended = followed = false;
    try {
      const c = await newCode(ways);
      if (my !== asked) return;
      code = c;
      now = Date.now();
      replaced = copied;
      copied = false;
    } catch (e) {
      if (my === asked) error = e instanceof Error ? e.message : String(e);
    }
  }
  $effect(() => {
    if (carried !== null) untrack(() => void renew());
    else {
      // No network any more: the code leads nowhere.
      asked++;
      code = null;
    }
  });
  onMount(() => {
    const clock = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(clock);
  });
  onDestroy(cancelCode);

  // The state and the code come by two ways: until the state says that a code is shown, it is about the
  // one before.
  let followed = false;
  $effect(() => {
    const what = told;
    if (!code) return;
    if (what?.state === 'shown') followed = true;
    else if (followed) {
      followed = false;
      untrack(() => {
        if (what?.state === 'used') onlinked(devices.find((d) => d.id === what.device));
        else ended = true;
      });
    }
  });

  async function copy() {
    if (!code) return;
    if (await copyText(code.code)) {
      copied = true;
      replaced = false;
      toast(t('Code copié : collez-le dans Khairan sur l’autre appareil.'));
    } else toast(t('Le code n’a pas pu être copié.'), 'err');
  }

  let panel: HTMLElement | undefined = $state();
  onMount(() => panel?.focus());
</script>

<div class="panel" role="group" aria-labelledby="sync-code-title" tabindex="-1" bind:this={panel} data-sync-code>
  <h3 id="sync-code-title">{phone ? t('Relier un autre appareil') : t('Relier un autre ordinateur')}</h3>
  {#if carried !== null}
    <div class="given" class:drawn={phone}>
      {#if phone}<div class="qr">{#if code && !over}<QrCode qr={code.qr} label={t('QR code à scanner avec le téléphone')} />{/if}</div>{/if}
      <div class="code">
        <p class="text" translate="no" data-code>{over ? '' : (code?.code ?? '')}</p>
        <div class="row wrap">
          <!-- One button whatever happens to the code, so that the focus stays on it. -->
          <button type="button" class="btn primary" aria-disabled={!code && !error} onclick={() => (error || over ? renew() : copy())}>
            {#if error}<Icon name="refresh" size={14} />{t('Réessayer')}{:else if over}<Icon name="refresh" size={14} />{t('Nouveau code')}{:else}<Icon name="copy" size={14} />{t('Copier le code')}{/if}
          </button>
          <button type="button" class="btn" onclick={onclose}>{t('Masquer le code')}</button>
        </div>
        <p class="said" role="status">{#if over}{t('Ce code n’est plus valable.')}{:else if replaced}{t('Le code a changé : copiez-le à nouveau.')}{/if}</p>
        {#if error}<p class="err" role="alert">{error}</p>{/if}
        {#if !error && !over}
          <p class="note">{t('Valable 10 minutes, une seule fois.')}{#if code}{' '}<span class="tnum">{t('Encore {time}.', { time: clockDuration(left) })}</span>{/if}</p>
          <p class="note">{t('Gardez ce code pour vous : il donne accès à vos notes et à vos réunions.')}</p>
        {/if}
      </div>
    </div>
    <!-- Its firewall asks when Khairan starts to listen, just before this opens. Refused, nobody reaches this computer,
         and nothing else says why: a phone is never called, it calls. -->
    {#if isWindows && phone}
      <p class="note">{t('Si Windows demande s’il faut autoriser Khairan sur le réseau, acceptez : sinon, vos autres appareils ne trouveront pas cet ordinateur. Pour changer d’avis : Sécurité Windows › Pare-feu et protection du réseau › Autoriser une application via le pare-feu.')}</p>
    {/if}
    {#if phone}
      <h4>{t('Sur un téléphone')}</h4>
      <ol>
        <li>{t('Ouvrez Khairan, puis touchez « Relier à un ordinateur ». Ce bouton est aussi dans Réglages › Synchronisation.')}</li>
        <li>{t('Scannez le QR code. S’il n’est pas lu, envoyez-vous le code et touchez « Coller un code ».')}</li>
      </ol>
      <h4>{t('Sur un autre ordinateur')}</h4>
    {/if}
    <ol>
      <li>{t('Copiez le code et envoyez-le à l’autre ordinateur, par exemple dans un message à vous-même.')}</li>
      {#if rows.length}
        <li>{t('Sur l’autre ordinateur, ouvrez Réglages › Synchronisation et activez « En direct entre vos appareils ».')}</li>
        <li>{t('Choisissez « Relier cet ordinateur à un autre », collez le code, puis « Relier ».')}</li>
      {:else}
        <li>{t('Sur l’autre ordinateur, ouvrez Réglages › Synchronisation. Dans « Par votre espace en ligne », choisissez le même dossier.')}</li>
        <li>{t('Collez-y le code, puis « Relier ». Gardez cette page ouverte jusque-là : cela peut prendre une minute ou deux.')}</li>
      {/if}
    </ol>
    {#if rows.length}
      <fieldset>
        <legend>{t('L’autre appareil joindra celui-ci par')}</legend>
        {#each rows as r (r.kind)}
          <label class="check">
            <input
              type="checkbox"
              checked={ways[r.kind]}
              disabled={onlyWay(ways, r.kind)}
              onchange={(e) => (unticked = e.currentTarget.checked ? unticked.filter((k) => k !== r.kind) : [...unticked, r.kind])}
            />
            <span>{r.label} <span class="addr">{r.value}</span></span>
          </label>
        {/each}
      </fieldset>
      {#if space}<p class="note">{t('Jamais sur le même réseau ? Choisissez d’abord le même espace en ligne sur l’autre ordinateur, puis collez-y le code.')}</p>{/if}
    {/if}
  {:else}
    <p>{t('Cet ordinateur n’est relié à aucun réseau. Connectez-le au Wi-Fi ou à Tailscale.')}</p>
    <div class="row"><button type="button" class="btn" onclick={onclose}>{t('Fermer')}</button></div>
  {/if}
</div>

<style>
  .panel { display: flex; flex-direction: column; gap: 12px; padding-top: 14px; border-top: 1px solid var(--line); outline-offset: 6px; }
  h3 { font-size: var(--fs-body); font-weight: 600; }
  h4 { margin-top: 4px; font-size: var(--fs-ui); font-weight: 600; }
  ol { margin: 0; padding-left: 20px; line-height: 1.5; }
  li + li { margin-top: 4px; }
  .given.drawn { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 22px; align-items: center; }
  /* Their places are kept while a new one is made. Large enough for a phone held where its camera focuses. */
  .qr { width: 264px; height: 264px; border: 1px solid var(--line); border-radius: var(--radius); }
  .code { display: flex; flex-direction: column; gap: 10px; }
  .text { min-height: calc(3em + 20px); padding: 9px 12px; border: 1px solid var(--line); border-radius: var(--radius); font: 12.5px / 1.5 var(--mono); overflow-wrap: anywhere; user-select: all; }
  fieldset { min-width: 0; margin: 0; padding: 0; border: 0; }
  legend { padding: 0; margin-bottom: 2px; font-size: var(--fs-ui); font-weight: 600; }
  .check { display: flex; min-height: 26px; }
  .check > span { min-width: 0; overflow-wrap: anywhere; }
  .addr { font-family: var(--mono); font-size: 12.5px; color: var(--text-2); }
  .btn[aria-disabled='true'] { opacity: 0.45; }
  .said:empty { display: none; }
  .said, .err, .note { font-size: var(--fs-ui); line-height: 1.45; }
  .said { font-weight: 500; }
  .err { color: var(--err-text); }
  .note { color: var(--text-2); }
  @media (max-width: 700px) {
    .given.drawn { grid-template-columns: minmax(0, 1fr); }
  }
</style>
