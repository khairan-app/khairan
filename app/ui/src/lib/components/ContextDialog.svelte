<script lang="ts">
  // Context window: during the meeting (`edit`), or once listening has stopped (`ended`), where it
  // offers to write the summary now or later.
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
  import type { ReportSettings } from '../types';

  let { meetingId, mode, open = $bindable(false) }: { meetingId: string; mode: 'ended' | 'edit'; open?: boolean } = $props();

  let el: HTMLDialogElement | undefined = $state();
  let editor: ReturnType<typeof ContextEditor> | undefined = $state();
  let dontAsk = $state(false);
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
      api.getSettings().then((s) => (report = s.report)).catch(() => {});
      missing = null;
      api.getMeeting(meetingId).then((d) => missingSummaryAgent(d.meeting)).then((found) => (missing = found)).catch(() => {});
      api.getMeetingContext(meetingId).then((c) => (resumable = !!c.resumable_until)).catch(() => {});
    }
  });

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
      if (dontAsk) {
        const s = await api.getSettings();
        await api.saveSettings({ ...s, report: { ...s.report, ask_context_on_stop: false } });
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
    <ContextEditor bind:this={editor} {meetingId} compact />
    {#if mode === 'ended'}
      <label class="check small dont"><input type="checkbox" bind:checked={dontAsk} /> {t('Ne plus proposer')}</label>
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
  .dont { margin-top: 18px; color: var(--text-2); gap: 6px; }
  .dont + .actions { margin-top: 12px; }
</style>
