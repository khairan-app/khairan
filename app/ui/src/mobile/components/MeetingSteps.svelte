<script lang="ts">
  // Where a meeting without a summary is: recorded, its text written here, sent to the computer, summarised.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Meeting } from '../../lib/types';
  import { rec, resumeStopped } from '../recording.svelte';
  import { sync } from '../sync.svelte';
  import { mainDevice } from '../syncWords';
  import Ico from './Ico.svelte';

  let { meeting: m, onread }: { meeting: Meeting; onread: () => void } = $props();
  const writing = $derived(m.status !== 'done');
  const share = $derived.by(() => {
    const w = rec.state?.writing;
    return w?.meeting_id === m.id && w.total_s > 0 ? Math.min(1, w.done_s / w.total_s) : null;
  });
  const computer = $derived(sync.isOn && sync.status ? mainDevice(sync.status.devices) : null);
  const unsent = $derived(sync.isUnsent('meetings', m.id));
  /** « Arrêter » is undone for a while: the same meeting goes on. */
  let resumable = $state(false);
  $effect(() => {
    void m.status;
    void rec.meeting;
    const id = m.id;
    if (m.confidential && m.status === 'done') return void (resumable = false);
    void api.getMeetingContext(id).then((c) => id === m.id && (resumable = !!c.resumable_until), () => {});
  });
</script>

<ol class="plain steps">
  <li class="done">
    <i><Ico name="check" size={16} stroke={2.6} /></i>
    <div>
      <b>{writing ? t('Enregistrée sur ce téléphone') : t('Transcrite sur ce téléphone')}</b>
      <span class="does">
        {#if !writing}<button type="button" class="bt sm tap" data-transcript onclick={onread}><Ico name="wave" size={18} stroke={1.8} />{t('Lire la transcription')}</button>{/if}
        {#if resumable && !rec.meeting}<button type="button" class="bt sm tap" disabled={rec.asking} onclick={() => void resumeStopped(m.id)}><Ico name="mic" size={18} stroke={1.8} />{t('Reprendre l’enregistrement')}</button>{/if}
      </span>
    </div>
  </li>
  {#if writing}
    <li class="now">
      <i></i>
      <div>
        <b>{t('Transcription en cours')}</b><p>{t('Sur ce téléphone, sans rien envoyer ailleurs.')}</p>
        <span class="bar" role="progressbar" aria-label={t('Transcription en cours')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={share === null ? undefined : Math.round(share * 100)}><i style:width="{(share ?? 0) * 100}%"></i></span>
      </div>
    </li>
  {/if}
  {#if !m.confidential}
    <li class:done={!writing && !!computer && !unsent} class:now={!writing && unsent}>
      <i>{#if !writing && computer && !unsent}<Ico name="check" size={16} stroke={2.6} />{/if}</i>
      <div>
        {#if !writing && unsent && computer}
          <b>{t('En attente de votre ordinateur')}</b><p>{t('{name} est hors de portée. Le texte partira tout seul dès qu’il revient.', { name: computer.name })}</p>
        {:else}<b>{t('Texte envoyé à votre ordinateur')}</b>{/if}
      </div>
    </li>
    <li><i></i><div><b>{t('Compte rendu')}</b>{#if !writing}<p>{t('Avec l’IA choisie sur l’ordinateur, à votre demande.')}</p>{/if}</div></li>
  {/if}
</ol>

<style>
  .steps { margin: 19px var(--side) 0; }
  li { position: relative; display: grid; grid-template-columns: 28px minmax(0, 1fr); gap: 13px; padding-bottom: 20px; }
  li::before { content: ''; position: absolute; left: 13.5px; top: 30px; bottom: 2px; width: 1.5px; background: var(--line-strong); }
  li.done::before { background: var(--accent); }
  li:last-child { padding-bottom: 0; }
  li:last-child::before { display: none; }
  li > i { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; border: 1.5px solid var(--line-strong); }
  .done > i { background: var(--accent); border-color: var(--accent); color: var(--accent-ink); }
  .now > i { border: 2px solid var(--accent); }
  .now > i::after { content: ''; width: 11px; height: 11px; border-radius: 50%; background: var(--accent); }
  li > div { min-width: 0; padding-top: 2px; }
  b { display: block; font-size: 1.65rem; line-height: 1.4; font-weight: 500; color: var(--text-2); }
  :is(.done, .now) b { font-weight: 600; color: var(--text); }
  p { font-size: 1.5rem; line-height: 1.42; color: var(--text-2); }
  .does { display: flex; flex-wrap: wrap; gap: 9px; }
  .does .bt { margin-top: 9px; }
  .bar { display: block; height: 6px; margin-top: 11px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms; }
</style>
