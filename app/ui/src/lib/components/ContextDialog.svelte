<script lang="ts">
  // Context window: during the meeting (`edit`), or once listening has stopped (`ended`), where it
  // offers to write the summary now or later, and asks once how the next ones are written (#1292).
  import { api } from '../api';
  import { toastError } from '../ui.svelte';
  import ContextEditor from './ContextEditor.svelte';
  import { resumeStopped, stopDialog } from '../stop.svelte';
  import { t } from '../i18n.svelte';
  import { secondsDuration } from '../format';
  import { agentName } from '../agents';
  import { capabilities } from '../capabilities.svelte';
  import { navigate } from '../router.svelte';
  import { missingSummaryAgent, type MissingSummaryAgent } from '../summaryAgent';
  import { changeSettings } from '../../routes/settings/autosave.svelte';
  import type { MeetingContext, ReportSettings } from '../types';

  let { meetingId, mode, open = $bindable(false) }: { meetingId: string; mode: 'ended' | 'edit'; open?: boolean } = $props();

  let el: HTMLDialogElement | undefined = $state();
  let editor: ReturnType<typeof ContextEditor> | undefined = $state();
  let dontAsk = $state(false);
  // The answer about the next meetings: nothing chosen beforehand, nothing saved without one.
  let choice = $state<'always' | 'ask' | null>(null);
  // Automatic writing, taken where « Ne plus proposer » says what it leaves.
  let instead = $state(false);
  // Whether the summary's agent can write; `null` while it is being checked.
  let agentReady = $state<boolean | null>(null);
  // The meeting already has context, documents or a format of its own.
  let filled = $state(false);
  const fill = (c: MeetingContext) => (filled = !!(c.text.trim() || c.files?.length || c.template));
  let busy = $state(false);
  let report = $state<ReportSettings | null>(null);
  // The core says whether the meeting may still be resumed.
  let resumable = $state(false);
  // The summary's agent is not installed (#1310): « Rédiger maintenant » cannot work.
  let missing = $state<MissingSummaryAgent | null>(null);

  $effect(() => {
    if (open && el && !el.open) el.showModal();
    else if (!open && el?.open) el.close();
  });
  $effect(() => {
    if (open && mode === 'ended') {
      report = null;
      dontAsk = false;
      choice = null;
      instead = false;
      agentReady = null;
      filled = false;
      api.getSettings().then((s) => (report = s.report)).catch(() => {});
      missing = null;
      api
        .getMeeting(meetingId)
        .then(async (d) => {
          missing = await missingSummaryAgent(d.meeting);
          agentReady = !missing && !d.meeting.confidential;
        })
        .catch(() => (agentReady = false));
      api
        .getMeetingContext(meetingId)
        .then((c) => {
          resumable = !!c.resumable_until;
          fill(c);
        })
        .catch(() => {});
    }
  });

  // Asked until it is answered, then never again; not with automatic writing already on, nor when
  // no agent could write (#1310). Shown while the agents are still being detected, which takes
  // seconds: appearing late would move the buttons under the pointer. Dropped if none can write.
  const unanswered = $derived(!!report && !report.auto_summary && !report.summary_choice_made);
  const asking = $derived(mode === 'ended' && unanswered && agentReady !== false);
  // Hidden while the question is shown.
  const offerNever = $derived(mode === 'ended' && !!report && !asking);
  const delay = $derived(report?.context_delay_s ? secondsDuration(report.context_delay_s) : '');

  const intro = $derived.by(() => {
    if (mode === 'edit') return t('Pris en compte à la rédaction du compte rendu, après la réunion.');
    if (missing) {
      const why =
        missing.others.length || capabilities.local_ready
          ? t('{agent} n’est pas installé : il ne peut pas rédiger le compte rendu.', { agent: agentName(missing.agent.id, [missing.agent]) })
          : t('{agent} n’est pas installé. Aucun agent IA n’est disponible pour rédiger le compte rendu.', { agent: agentName(missing.agent.id, [missing.agent]) });
      return `${t('L’écoute est arrêtée.')} ${why} ${t('La transcription est conservée : vous pourrez rédiger le compte rendu plus tard.')}`;
    }
    if (!report?.auto_summary)
      return t('L’écoute est arrêtée. Rien n’est obligatoire : précisez au besoin le contexte, joignez des documents ou choisissez le format, puis rédigez le compte rendu maintenant ou plus tard.');
    if (report.context_delay_s > 0)
      return t('L’écoute est arrêtée. Le compte rendu sera rédigé automatiquement {delay} après la fin ; chaque modification ici laisse au moins 30 s de plus.', { delay: secondsDuration(report.context_delay_s) });
    return t('L’écoute est arrêtée. La rédaction automatique attend que vous ayez fini ici : « Rédiger maintenant » la lance, sinon elle part dans 10 minutes.');
  });

  /** Closes the window; `then` also writes the summary now, or listens to the meeting again. */
  async function close(then?: 'write' | 'resume') {
    busy = true;
    try {
      await editor?.flush();
      // A question dropped takes its answer with it.
      const answer = asking ? choice : null;
      const always = answer === 'always' || (dontAsk && instead);
      if (dontAsk || answer) {
        // Through the Settings screen's queue: a change being made there is not overwritten.
        await changeSettings((s) => {
          if (always) s.report.auto_summary = true;
          if (always || dontAsk) s.report.ask_context_on_stop = false;
          if (always || answer) s.report.summary_choice_made = true;
        });
      }
      if (then === 'write') await api.reportNow(meetingId);
      if (then === 'resume') await resumeStopped(meetingId);
      open = false;
      if (mode === 'ended') stopDialog.closed += 1;
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); close(); }} aria-labelledby="ctxdlg-title" aria-describedby={open ? 'ctxdlg-intro' : undefined}>
  {#if open}
    <h2 id="ctxdlg-title">{mode === 'ended' ? t('Réunion terminée') : t('Contexte du compte rendu')}</h2>
    <p id="ctxdlg-intro" class="muted small intro">{intro}</p>
    {#if mode === 'ended'}
      <!-- All three are optional: folded, and as before once unfolded. -->
      <details class="more">
        <summary>{filled ? t('Contexte, documents et format : déjà renseignés') : t('Ajouter du contexte, des documents ou choisir le format')}</summary>
        <ContextEditor bind:this={editor} {meetingId} compact onchange={fill} />
      </details>
    {:else}
      <ContextEditor bind:this={editor} {meetingId} compact />
    {/if}
    {#if asking}
      <fieldset class="next small">
        <legend>{t('Pour les prochaines réunions')}</legend>
        <label class="check"><input type="radio" name="summary-choice" value="always" bind:group={choice} aria-describedby="choice-always" /> {t('Toujours rédiger le compte rendu')}</label>
        <p id="choice-always" class="faint">
          {delay
            ? t('Il est rédigé {delay} après chaque réunion, sans cette fenêtre. Le contexte s’ajoute depuis la page de la réunion.', { delay })
            : t('Il est rédigé dès la fin de chaque réunion, sans cette fenêtre. Le contexte s’ajoute depuis la page de la réunion.')}
        </p>
        <label class="check"><input type="radio" name="summary-choice" value="ask" bind:group={choice} aria-describedby="choice-ask" /> {t('Me demander à chaque fois')}</label>
        <p id="choice-ask" class="faint">{t('Cette fenêtre s’ouvre après chaque réunion, et vous décidez.')}</p>
      </fieldset>
    {/if}
    {#if offerNever}
      <label class="check small dont"><input type="checkbox" bind:checked={dontAsk} /> {t('Ne plus proposer')}</label>
      {#if dontAsk}
        <div class="after small" role="status">
          {#if report?.auto_summary}
            <p>{t('Cette fenêtre ne s’ouvrira plus. Les comptes rendus restent rédigés automatiquement.')}</p>
          {:else}
            <p>{t('Cette fenêtre ne s’ouvrira plus, et aucun compte rendu ne sera rédigé tout seul : vous le demanderez depuis la page de la réunion.')}</p>
            {#if agentReady}
              <label class="check"><input type="checkbox" bind:checked={instead} /> {t('Les rédiger plutôt automatiquement')}</label>
            {/if}
          {/if}
        </div>
      {/if}
    {/if}
    <div class="row actions">
      {#if mode === 'ended'}
        <span class="grow"></span>
        {#if resumable}
          <button class="btn ghost" onclick={() => close('resume')} disabled={busy} title={t('Arrêt par erreur ? La même réunion continue.')}>{t('Reprendre l’écoute')}</button>
        {/if}
        <!-- The window may come forward while the user types elsewhere: a stray Enter writes nothing. -->
        <!-- svelte-ignore a11y_autofocus (initial focus of a modal dialog, as the WAI-ARIA dialog pattern asks) -->
        <button class="btn" onclick={() => close()} disabled={busy} autofocus>{t('Plus tard')}</button>
        {#if missing}
          <button class="btn primary" onclick={async () => { await close(); if (!open) navigate('/settings?section=agent'); }} disabled={busy}>{t('Ouvrir Réglages → Agent IA')}</button>
        {:else}
          <button class="btn primary" onclick={() => close('write')} disabled={busy}>{t('Rédiger maintenant')}</button>
        {/if}
      {:else}
        <span class="grow"></span>
        <button class="btn primary" onclick={() => close()}>{t('Terminé')}</button>
      {/if}
    </div>
  {/if}
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    overflow: auto;
    padding: 22px 22px 18px;
    border: 1px solid var(--line);
    border-radius: 16px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }
  dialog[open] { animation: pop 180ms var(--ease); }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  @keyframes pop { from { opacity: 0; transform: translateY(6px) scale(0.98); } }
  h2 { font-size: var(--fs-h3); margin-bottom: 6px; }
  .intro { line-height: 1.5; margin-bottom: 14px; }
  .actions { margin-top: 18px; gap: 8px; align-items: center; justify-content: flex-end; flex-wrap: wrap; }
  .more > summary { cursor: pointer; min-height: 24px; line-height: 24px; font-size: var(--fs-ui); font-weight: 600; color: var(--accent-text); }
  .more[open] > summary { margin-bottom: 8px; }
  .next { margin: 16px 0 0; padding: 8px 12px 10px; border: 1px solid var(--line); border-radius: 10px; min-width: 0; }
  .next legend { padding: 0 4px; font-weight: 600; font-size: var(--fs-ui); }
  .next label { min-height: 24px; gap: 8px; }
  .next p { margin: 0 0 6px 22px; line-height: 1.4; }
  .next p:last-child { margin-bottom: 0; }
  .dont { margin-top: 18px; color: var(--text-2); gap: 6px; }
  .after { margin-top: 6px; line-height: 1.45; color: var(--text-2); }
  .after p { margin: 0 0 4px; }
  .actions { margin-top: 14px; }
</style>
