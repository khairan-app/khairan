<script lang="ts">
  // Where a meeting without a summary is: recorded, its text written here, sent to the computer, summarised.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import type { Meeting, RecordedHere } from '../../lib/types';
  import { confirmDialog, toastError } from '../../lib/ui.svelte';
  import { askedReports, askReport, withoutWatch, type AskedReport } from '../native';
  import { second } from '../numbers';
  import { rec, resumeStopped } from '../recording.svelte';
  import { push } from '../nav.svelte';
  import { speech } from '../speech.svelte';
  import { sync } from '../sync.svelte';
  import { onWrist, readWatch, watch } from '../watch.svelte';
  import Ico from './Ico.svelte';
  import Listen from './Listen.svelte';

  let { meeting: m, onread }: { meeting: Meeting; onread: () => void } = $props();
  const writing = $derived(m.status !== 'done');
  const now = $derived(rec.state?.writing?.meeting_id === m.id ? rec.state.writing : null);
  const share = $derived(now && now.total_s > 0 ? Math.min(1, now.done_s / now.total_s) : null);
  const computer = $derived(sync.computer);
  const unsent = $derived(sync.isUnsent('meetings', m.id));
  /** « Arrêter » is undone for a while: the same meeting goes on. */
  let resumable = $state(false);
  let here = $state<RecordedHere | null>(null);
  $effect(() => {
    void m.status;
    void rec.meeting;
    void now?.meeting_id;
    void again;
    const id = m.id;
    void api.getMeetingContext(id).then((c) => {
      if (id !== m.id) return;
      resumable = !!c.resumable_until && !(m.confidential && m.status === 'done');
      here = c.recorded_here ?? null;
    }, () => {});
  });
  /** The summary asked for from here, as it stands. */
  let asked = $state.raw<AskedReport | null>(null);
  let asking = $state(false);
  // The meeting is read again when what became of it is told.
  $effect(() => void readAsked(m.id));
  const readAsked = (id: string) => askedReports().then((all) => void (id === m.id && (asked = all.find((a) => a.meeting_id === id) ?? null)), () => {});
  async function askIt() {
    asking = true;
    try {
      await askReport(m.id);
      await readAsked(m.id);
    } catch (e) {
      toastError(e);
    } finally {
      asking = false;
    }
  }
  /** What is still on the watch. */
  const waits = $derived(watch.waits(m.id));
  let leaving = $state(false);
  async function goWithout() {
    const message = t('Le texte sera écrit avec ce qui est déjà arrivé. Le reste du son sera effacé de votre montre.');
    if (!(await confirmDialog({ title: t('Faire sans la suite ?'), message, confirm: t('Faire sans la suite'), danger: true }))) return;
    leaving = true;
    await withoutWatch(m.id).catch(toastError);
    await readWatch();
    leaving = false;
  }
  let again = $state(0);
  async function retry() {
    await api.retryTranscription(m.id).catch(toastError);
    again++;
  }
</script>

{#if here?.cut_at_s != null}
  <p class="cut"><Ico name="warn" size={18} stroke={1.8} /><span>{here.no_space ? t('Il n’y avait plus de place sur ce téléphone : l’enregistrement s’est arrêté à {time}. Tout ce qui précède est gardé.', { time: second(here.cut_at_s) }) : t('L’app s’est arrêtée à {time} de l’enregistrement. Tout ce qui précède est gardé.', { time: second(here.cut_at_s) })}</span></p>
{/if}
<ol class="plain steps">
  {#if waits}
    <li class="doing">
      <i></i>
      <div>
        <b>{onWrist(waits)}</b>
        <p>{watch.now?.full ? t('Il n’y a plus de place sur ce téléphone. Libérez-en pour recevoir la suite : elle attend sur votre montre.') : waits.going_on ? t('Le son arrive ici au fur et à mesure. Le texte sera écrit à la fin.') : t('Il arrivera dès que votre montre sera à côté de ce téléphone. Le texte sera écrit ensuite.')}</p>
        {#if !waits.going_on}<span class="does"><button type="button" class="bt sm tap" disabled={leaving} onclick={() => void goWithout()}>{t('Faire sans la suite')}</button></span>{/if}
      </div>
    </li>
  {:else}
  <li class="done">
    <i><Ico name="check" size={16} stroke={2.6} /></i>
    <div>
      <b>{writing ? (watch.recorded(m.id) ? t('Enregistrée avec votre montre') : t('Enregistrée sur ce téléphone')) : t('Transcrite sur ce téléphone')}</b>
      <span class="does">
        {#if !writing}<button type="button" class="bt sm tap" data-transcript onclick={onread}><Ico name="wave" size={18} stroke={1.8} />{t('Lire la transcription')}</button>{/if}
        {#if resumable && !rec.meeting}<button type="button" class="bt sm tap" disabled={rec.asking} onclick={() => void resumeStopped(m.id)}><Ico name="mic" size={18} stroke={1.8} />{t('Reprendre l’enregistrement')}</button>{/if}
        <Listen meeting={m} raw={!!here && here.text !== 'written'} />
      </span>
    </div>
  </li>
  {/if}
  {#if waits}{:else if writing && here?.text === 'failed'}
    <li class="bad">
      <i><Ico name="warn" size={16} stroke={2.2} /></i>
      <div>
        <b>{t('Le texte n’a pas pu être écrit')}</b><p>{t('Le son est gardé sur ce téléphone.')}{#if here.error}{' '}{here.error}{/if}</p>
        <span class="does"><button type="button" class="bt sm tap" onclick={() => void retry()}>{t('Réessayer')}</button></span>
      </div>
    </li>
  {:else if writing}
    <li class="doing">
      <i></i>
      <div>
        {#if now?.speakers}<b>{t('Qui parle, et quand')}</b><p>{t('Le texte est écrit. Les voix sont distinguées sur ce téléphone.')}</p>
        {:else if now || here?.text === 'writing'}
          <b>{t('Transcription en cours')}</b><p>{t('Sur ce téléphone, sans rien envoyer ailleurs.')}</p>
          <span class="bar" role="progressbar" aria-label={t('Transcription en cours')} aria-valuemin={0} aria-valuemax={100} aria-valuenow={share === null ? undefined : Math.round(share * 100)}><i style:width="{(share ?? 0) * 100}%"></i></span>
        {:else if speech.missing}
          <b>{t('Transcription en attente')}</b>
          <p>{speech.coming ? t('Le modèle arrive. Le son est gardé, et le texte sera écrit dès qu’il est prêt.') : t('Il manque le modèle qui écrit le texte. Le son est gardé d’ici là.')}</p>
          <span class="does"><button type="button" class="bt sm tap" onclick={() => push({ kind: 'settings', part: 'transcription' })}><Ico name="download" size={18} stroke={1.8} />{speech.coming ? t('Voir le téléchargement') : t('Télécharger le modèle')}</button></span>
        {:else}<b>{t('Transcription en attente')}</b><p>{t('Le son est gardé. Le texte sera écrit dès que ce téléphone peut le faire.')}</p>{/if}
      </div>
    </li>
  {/if}
  {#if !m.confidential && computer}
    <li class:done={!writing && !!computer && !unsent} class:doing={!writing && unsent}>
      <i>{#if !writing && computer && !unsent}<Ico name="check" size={16} stroke={2.6} />{/if}</i>
      <div>
        {#if !writing && unsent && computer}
          <b>{t('En attente de votre ordinateur')}</b><p>{t('{name} est hors de portée. Le texte partira tout seul dès qu’il revient.', { name: computer.name })}</p>
        {:else}<b>{t('Texte envoyé à votre ordinateur')}</b>{/if}
      </div>
    </li>
    <li class:doing={asked && asked.state !== 'failed'} class:bad={asked?.state === 'failed'}>
      <i>{#if asked?.state === 'failed'}<Ico name="warn" size={16} stroke={2.2} />{/if}</i>
      <div>
        {#if asked?.state === 'failed'}
          <b>{t('Le compte rendu n’a pas pu être écrit')}</b><p>{t('Ouvrez cette réunion sur « {name} » pour savoir pourquoi.', { name: asked.computer })}</p>
          <span class="does"><button type="button" class="bt sm tap" disabled={asking} onclick={() => void askIt()}>{t('Redemander')}</button></span>
        {:else if asked?.state === 'writing'}
          <b>{t('Compte rendu en cours')}</b><p>{t('{name} l’écrit avec son IA. Vous pouvez quitter Khairan : vous le trouverez ici en revenant.', { name: asked.computer })}</p>
        {:else if asked}
          <b>{t('Compte rendu demandé')}</b><p>{sync.away ? t('{name} est hors de portée. La demande partira dès qu’il revient, avec Khairan ouvert ici.', { name: asked.computer }) : t('La demande part vers « {name} ». Gardez Khairan ouvert un instant.', { name: asked.computer })}</p>
        {:else}
          <b>{t('Compte rendu')}</b>
          {#if !writing}<p>{t('Avec l’IA choisie sur l’ordinateur, à votre demande.')}</p>
          <span class="does"><button type="button" class="bt sm tap" disabled={asking} onclick={() => void askIt()}><Ico name="ask" size={18} stroke={1.8} />{t('Générer dès que possible')}</button></span>{/if}
        {/if}
      </div>
    </li>
  {:else if !m.confidential}
    <li><i></i><div><b>{t('Compte rendu')}</b><p>{t('Reliez ce téléphone à votre ordinateur pour en demander un.')}</p></div></li>
  {/if}
</ol>

<style>
  .cut { display: grid; grid-template-columns: 18px minmax(0, 1fr); gap: 10px; margin: 17px var(--side) 0; padding: 12px 14px; border-radius: 14px; background: var(--warn-soft); color: var(--warn-text); font-size: 1.5rem; line-height: 1.42; }
  .bad > i { border-color: transparent; background: var(--live-soft); color: var(--live-text); }
  .steps { margin: 19px var(--side) 0; }
  li { position: relative; display: grid; grid-template-columns: 28px minmax(0, 1fr); gap: 13px; padding-bottom: 20px; }
  li::before { content: ''; position: absolute; left: 13.5px; top: 30px; bottom: 2px; width: 1.5px; background: var(--line-strong); }
  li.done::before { background: var(--accent); }
  li:last-child { padding-bottom: 0; }
  li:last-child::before { display: none; }
  li > i { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; border: 1.5px solid var(--line-strong); }
  .done > i { background: var(--accent); border-color: var(--accent); color: var(--accent-ink); }
  .doing > i { border: 2px solid var(--accent); }
  .doing > i::after { content: ''; width: 11px; height: 11px; border-radius: 50%; background: var(--accent); }
  li > div { min-width: 0; padding-top: 2px; }
  b { display: block; font-size: 1.65rem; line-height: 1.4; font-weight: 500; color: var(--text-2); }
  :is(.done, .doing, .bad) b { font-weight: 600; color: var(--text); }
  p { font-size: 1.5rem; line-height: 1.42; color: var(--text-2); }
  /* Under each other, a finger still has the whole of each. */
  .does { display: flex; flex-wrap: wrap; gap: max(9px, calc(var(--touch) - 36px)) 9px; }
  .does:has(*) { margin-top: 9px; }
  .bar { display: block; height: 6px; margin-top: 11px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms; }
</style>
