<script module lang="ts">
  export type OutlinePart = { label: string; count?: string; find: (root: HTMLElement) => HTMLElement | null };
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import AgentGate from '../../lib/components/AgentGate.svelte';
  import AwaitedText from './AwaitedText.svelte';
  import TranslateMenu from './TranslateMenu.svelte';
  import TranslationBar from './TranslationBar.svelte';
  import PlannedPoints from './PlannedPoints.svelte';
  import { Translation } from '../../lib/translation.svelte';
  import { actionChange, onActionUndone } from '../../lib/actionUndo';
  import { api, openExternal } from '../../lib/api';
  import type { MeetingDetail, Report } from '../../lib/types';
  import { time, shortDate } from '../../lib/format';
  import { confirmDialog, copyText, slug, toast, toastError } from '../../lib/ui.svelte';
  import { copyRich, plainText, printDocument, reportHtml, saveExport, type ExportFormat } from '../../lib/exporting';
  import { stenoShareItem } from '../../lib/stenoFiles.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';
  import { initial, ownerName, speakerColor, speakerName } from '../../lib/components/speakers';
  import { isEmptyBody, notesMarkdown, splitReport } from '../../lib/report';
  import { languageName } from '../../lib/languages';
  import { reportLang } from '../../lib/contentLang.svelte';
  import Markdown from '../../lib/components/Markdown.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { isReadOnly } from '../../lib/readOnly';
  import Backlinks from '../../lib/components/Backlinks.svelte';
  import AgentLogo from '../../lib/components/AgentLogo.svelte';
  import ActionSuggestion from '../../lib/components/ActionSuggestion.svelte';
  import SourceLinks from '../../lib/components/SourceLinks.svelte';
  import EditButton from '../../lib/components/EditButton.svelte';
  import ItemEditor from '../../lib/components/ItemEditor.svelte';
  import { Corrections } from '../../lib/corrections.svelte';
  import { decisionItems, hasSource, matchDecisions } from '../../lib/sources';
  import { agentName } from '../../lib/agents';
  import ContextEditor from '../../lib/components/ContextEditor.svelte';
  import { stopDialog } from '../../lib/stop.svelte';
  import ParticipantsEditor from '../../lib/components/ParticipantsEditor.svelte';
  import type { Action, AgentInfo, JobFailure, MeetingContext, QuotaWait, RecordedHere } from '../../lib/types';
  import { t, tk, tn } from '../../lib/i18n.svelte';
  import { capabilities } from '../../lib/capabilities.svelte';
  import { missingSummaryAgent, type MissingSummaryAgent } from '../../lib/summaryAgent';
  import { href, navigate } from '../../lib/router.svelte';

  // `awaited`: the text of the meeting is still to be written from its recording.
  // `outline`: the parts of the summary shown, for the page's row of links (#1253).
  let { detail, awaited = null, reload, outline = $bindable([]) }: {
    detail: MeetingDetail;
    awaited?: RecordedHere | null;
    reload: () => Promise<void>;
    outline?: OutlinePart[];
  } = $props();

  const m = $derived(detail.meeting);
  const readOnly = isReadOnly();
  let version = $state<number | null>(null);
  let shown = $state<Report | null>(null);
  // Asked here and not yet confirmed by the core: from then on, the core's job state says what runs.
  let pending = $state<null | 'correlate' | 'regenerate'>(null);
  // Read from the core (`MeetingContext`): it survives leaving the tab and ends with the job.
  let inProgress = $state<('report' | 'correlate')[]>([]);
  let failure = $state<JobFailure | null>(null);
  const busy = $derived(pending ?? (inProgress.includes('report') ? 'regenerate' : inProgress.includes('correlate') ? 'correlate' : null));

  const current = $derived(detail.report);
  const report = $derived(version && shown && shown.version === version ? shown : current);
  // The summary as read and shared: the current one with its decisions and actions as corrected
  // (#1290). The editor and the older versions show the text as written.
  // A translation of the current summary, when the user picked one (#1028): shown, copied and saved
  // in its place, read-only.
  const translation = new Translation(() => detail);
  const translated = $derived(version ? null : translation.shown);
  const original = $derived((!version && detail.corrected_report) || report?.markdown || '');
  const text = $derived(translated ? translation.text : original);
  const corrections = new Corrections(() => reload());
  // Listening to the meeting again: nothing to correct until it stops.
  const canCorrect = $derived(!readOnly && !version && !translated && m.status !== 'live');

  async function pickVersion(v: number) {
    translation.show(null);
    if (!current || v === current.version) {
      version = null;
      return;
    }
    try {
      shown = await api.getReportVersion(m.id, v);
      version = v;
    } catch (e) {
      toastError(e);
    }
  }

  // The current text written by hand (issue #1026): `draft` is what the user types, `editing` says
  // whether the editor is open. Only the current version can be edited, never an older one.
  let editing = $state(false);
  let draft = $state('');
  let saving = $state(false);
  // The version the draft started from: a new one written meanwhile (a regeneration started
  // elsewhere) is said before saving, so the draft does not replace it unseen.
  let editBase = 0;
  const canEdit = $derived(!!current && !version && !busy && m.status !== 'live');

  function startEdit() {
    if (!current) return;
    draft = current.markdown;
    editBase = current.version;
    editing = true;
  }
  function cancelEdit() {
    editing = false;
    draft = '';
  }
  async function saveEdit() {
    if (!current) return;
    if (draft === current.markdown) {
      cancelEdit();
      return;
    }
    if (current.version !== editBase && !(await confirmDialog({
      title: t('Enregistrer malgré la nouvelle version ?'),
      message: t('Une nouvelle version du compte rendu a été écrite pendant votre modification. Votre texte la remplacera comme version courante ; elle reste dans l’historique.'),
      confirm: t('Enregistrer'),
    }))) return;
    saving = true;
    try {
      await api.editReport(m.id, draft);
      cancelEdit();
      toast(t('Compte rendu modifié : nouvelle version enregistrée.'));
      await reload();
    } catch (e) {
      toastError(e);
    } finally {
      saving = false;
    }
  }
  // Restores an older version as the current one: a copy, added as the newest version.
  async function restoreVersion() {
    if (!version) return;
    const restored = version;
    try {
      await api.restoreReportVersion(m.id, restored);
      version = null;
      toast(t('Version {v} restaurée : elle devient la version courante.', { v: restored }));
      await reload();
    } catch (e) {
      toastError(e);
    }
  }

  const canCorrelate = $derived(!m.confidential && m.correlation !== 'off' && !!current && m.status !== 'live');
  const correlateHint = $derived(
    m.confidential ? t('Réunion confidentielle : aucun appel à une IA qui quitte l’ordinateur.')
      : m.correlation === 'off' ? t('Vérification avec le code et les outils désactivée pour cette réunion.')
      : !current ? t('Il faut d’abord un compte rendu.')
      : t('Vérifier avec le code et les outils : le compte rendu est croisé avec le code et les connecteurs cochés')
  );

  async function correlate() {
    // A correlation writes a new version from this text too: the same question as a regeneration.
    if (current?.edited && !(await confirmDialog({
      title: t('Vérifier avec le code et les outils, et remplacer vos modifications ?'),
      message: t('Ce compte rendu contient vos modifications. La vérification en écrit une nouvelle version, à partir de ce texte, avec les liens vers le code et les outils ; votre version reste dans l’historique.'),
      confirm: t('Vérifier avec le code'),
    }))) return;
    try {
      pending = 'correlate';
      version = null;
      await api.correlate(m.id);
      toast(t('Vérification avec le code et les outils lancée : le compte rendu passera en version suivante.'));
      await refreshSchedule();
    } catch (e) {
      toastError(e);
    } finally {
      pending = null;
    }
  }
  async function regenerate() {
    try {
      pending = 'regenerate';
      version = null;
      await api.regenerateReport(m.id);
      toast(current ? t('Régénération lancée.') : t('Rédaction lancée.'));
      await refreshSchedule();
    } catch (e) {
      toastError(e);
    } finally {
      pending = null;
    }
  }
  // When « Régénérer » cannot run, for its button and for the message about the project (#1294).
  const cannotRegenerate = () => (m.confidential && !capabilities.confidential_summary) || !!busy || m.status === 'live';
  export const canRegenerate = () => !cannotRegenerate();
  // Regenerating writes a new version over the current one. When that one is the user's own text,
  // it is said first: the text stays in the history, but the page would show the agent's.
  export async function regenerateChecked(): Promise<boolean> {
    if (current?.edited && !(await confirmDialog({
      title: t('Régénérer et remplacer vos modifications ?'),
      message: t('Ce compte rendu contient vos modifications. L’agent en écrit un nouveau, qui devient la version courante ; votre version reste dans l’historique.'),
      confirm: t('Régénérer'),
    }))) return false;
    await regenerate();
    return true;
  }
  const docTitle = $derived(m.title ?? t('Réunion'));
  const docDate = $derived(t('{date} à {time}', { date: shortDate(m.started_at), time: time(m.started_at) }));
  const baseName = $derived(`${m.started_at.slice(0, 10)}-${slug(m.title ?? m.id)}`);

  /** Copie mise en forme : se colle telle quelle dans Teams, Slack, Outlook ou Gmail. */
  async function copy() {
    if (!report) return;
    const ok = await copyRich(reportHtml(docTitle, docDate, text), `${docTitle} — ${docDate}\n\n${plainText(text)}`);
    if (ok) toast(t('Compte rendu copié : collez-le dans Teams, Slack ou un mail.'));
    else toastError(t('Copie impossible.'));
  }
  async function copyMarkdown() {
    if (report && (await copyText(text))) toast(t('Markdown copié.'));
  }
  async function save(format: ExportFormat) {
    try {
      // The transcript is not translated: only the files holding the summary take the language.
      const withSummary = format === 'markdown' || format === 'docx';
      const language = withSummary ? (translated ?? undefined) : undefined;
      const name = withSummary ? [baseName, language].filter(Boolean).join('-') : `${baseName}-transcription`;
      const where = await saveExport(m.id, format, name, language);
      if (where) toast(t('Enregistré : {file}', { file: where.split(/[\\/]/).pop() ?? '' }));
    } catch (e) {
      toastError(e);
    }
  }
  async function print() {
    if (!report) return;
    try {
      // The notes as typed follow the summary, as in the Markdown export.
      const notes = notesMarkdown(detail.notes, t('Notes prises pendant la réunion'), t('Moment marqué'));
      await printDocument(reportHtml(docTitle, docDate, text + notes));
    } catch (e) {
      toastError(e);
    }
  }
  // The entries that hold the summary name the language shown, in their hint: short, so that the
  // labels stay readable in a narrow window.
  const inLanguage = (hint?: string) => (translated ? [hint, languageName(translated)].filter(Boolean).join(' · ') : undefined);
  const exportItems: MenuItem[] = $derived([
    { label: t('Copier pour Teams, Slack ou un mail'), icon: 'copy', hint: inLanguage() ?? t('mis en forme'), action: copy },
    { label: t('Copier le markdown'), icon: 'copy', hint: inLanguage(), action: copyMarkdown },
    { label: t('Imprimer ou enregistrer en PDF…'), icon: 'printer', hint: inLanguage(), action: print, separatorBefore: true },
    { label: t('Enregistrer en Markdown…'), icon: 'download', hint: inLanguage('.md') ?? t('.md, avec la transcription'), action: () => save('markdown') },
    { label: t('Enregistrer en Word…'), icon: 'download', hint: inLanguage('.docx') ?? '.docx', action: () => save('docx') },
    { label: t('Transcription en texte…'), icon: 'download', hint: '.txt', action: () => save('txt'), separatorBefore: true },
    { label: t('Sous-titres SRT…'), icon: 'download', hint: '.srt', action: () => save('srt') },
    { label: t('Sous-titres WebVTT…'), icon: 'download', hint: '.vtt', action: () => save('vtt') },
    stenoShareItem(m),
  ]);

  // The status the user last gave each action, until the core has it and the page has reloaded:
  // a reload answered between two quick clicks carries the first one and must not tick the box
  // back. Writes for one action run one at a time, in click order, so the last click wins.
  let wanted = $state<Record<number, Action['status']>>({});
  const writes = new Map<number, Promise<void>>();
  const statusOf = (a: Action) => wanted[a.id] ?? a.status;
  function toggleAction(id: number, done: boolean) {
    const status = done ? 'done' : 'open';
    wanted[id] = status;
    const write = (writes.get(id) ?? Promise.resolve()).then(async () => {
      try {
        await api.setActionStatus(id, status);
        await reload();
      } catch (e) {
        toastError(e);
      }
    });
    writes.set(id, write);
    void write.then(() => {
      if (writes.get(id) !== write) return;
      writes.delete(id);
      delete wanted[id];
    });
  }

  // What this meeting says is done among the actions earlier ones left open (#1664).
  const saidDone = $derived(readOnly || version || translated ? [] : (detail.actions_said_done ?? []));
  async function tickEarlier(a: Action) {
    const offerUndo = actionChange(a, true);
    await api.setActionStatus(a.id, 'done');
    offerUndo();
    await reload();
  }
  onMount(() => onActionUndone(() => reload()));

  // Mise en page : « En bref » en tête, Décisions et Actions en cartes, le reste en document.
  const parts = $derived(report ? splitReport(text) : null);
  const brief = $derived(parts?.brief && !isEmptyBody(parts.brief.body) ? parts.brief : null);
  const changes = $derived(parts?.changes && !isEmptyBody(parts.changes.body) ? parts.changes : null);

  // Contexte : résumé dans l'en-tête du panneau ; un changement invite à régénérer.
  let ctx = $state<MeetingContext | null>(null);
  const ctxSummary = $derived.by(() => {
    if (!ctx) return '';
    const bits: string[] = [];
    if (ctx.text.trim()) bits.push(t('contexte'));
    if (ctx.files.length) bits.push(tn(ctx.files.length, '{n} document', '{n} documents'));
    if (ctx.template) bits.push(t('format choisi'));
    return bits.join(' · ');
  });
  let ctxDirty = $state(false);
  // The line that says so sticks to the bottom of the screen: the field being typed in when it
  // appears is scrolled clear of it (`scroll-margin-bottom` below).
  let redoLine: HTMLElement | undefined = $state();
  $effect(() => {
    const field = document.activeElement;
    if (redoLine?.parentElement?.contains(field)) field?.scrollIntoView?.({ block: 'nearest' });
  });
  // Délai avant la rédaction (pour ajouter du contexte) : compte à rebours et « Rédiger maintenant ».
  let reportAt = $state<number | null>(null);
  let nowMs = $state(Date.now());
  const remaining = $derived(reportAt ? Math.max(0, Math.ceil((reportAt - nowMs) / 1000)) : 0);
  const countdown = $derived(`${Math.floor(remaining / 60)}:${String(remaining % 60).padStart(2, '0')}`);
  async function refreshSchedule() {
    try {
      const c = await api.getMeetingContext(m.id);
      reportAt = c.report_at ? Date.parse(c.report_at) : null;
      quota = c.quota ?? null;
      readJobs(c);
    } catch {
      reportAt = null;
    }
  }
  // Quota de l'agent épuisé : le compte rendu (ou la corrélation) attend, « Réessayer maintenant ».
  let quota = $state<QuotaWait | null>(null);
  const quotaText = $derived.by(() => {
    if (!quota) return '';
    const sameDay = new Date(quota.until).toDateString() === new Date().toDateString();
    return sameDay
      ? t('Quota de {agent} épuisé : nouvel essai automatique à {time}.', { agent: quota.agent, time: time(quota.until) })
      : t('Quota de {agent} épuisé : nouvel essai automatique le {date} à {time}.', { agent: quota.agent, date: shortDate(quota.until), time: time(quota.until) });
  });
  async function retryNow() {
    try {
      await api.reportNow(m.id);
      quota = null;
    } catch (e) {
      toastError(e);
    }
  }
  // « Utiliser Codex pour ce compte rendu ? » : les autres agents installés, au choix de l'utilisateur, cette fois seulement.
  let agents = $state<AgentInfo[]>([]);
  $effect(() => {
    if (quota && !agents.length) api.detectAgents().then((a) => (agents = a)).catch(() => {});
  });
  // The local AI only writes summaries: never offered for a correlation.
  const alternatives = $derived(
    quota
      ? agents.filter((a) => a.installed && !a.error && a.id !== 'custom' && a.name !== quota?.agent && !(a.id === 'local' && quota?.kind !== 'report'))
      : [],
  );
  async function useAgent(a: Pick<AgentInfo, 'id'>) {
    try {
      await api.retryWithAgent(m.id, a.id);
      quota = null;
      failure = null;
      toast(t('{agent} rédige le compte rendu.', { agent: agentName(a.id, agents) }));
      await refreshSchedule();
    } catch (e) {
      toastError(e);
    }
  }
  // The summary failed and its agent is not installed (#1310): « Réessayer » alone cannot work.
  let missing = $state<MissingSummaryAgent | null>(null);
  $effect(() => {
    missing = null;
    if (failure?.kind !== 'report') return;
    let stale = false;
    missingSummaryAgent(m)
      .then((found) => {
        if (!stale) missing = found;
      })
      .catch(() => {});
    return () => (stale = true);
  });
  $effect(() => {
    if (!reportAt) return;
    const timer = setInterval(() => {
      nowMs = Date.now();
      if (reportAt && nowMs >= reportAt) refreshSchedule();
    }, 1000);
    return () => clearInterval(timer);
  });
  async function writeNow() {
    try {
      await api.reportNow(m.id);
      reportAt = null;
    } catch (e) {
      toastError(e);
    }
  }
  function readJobs(c: MeetingContext) {
    inProgress = c.in_progress ?? [];
    failure = c.failure ?? null;
  }
  function onContext(c: MeetingContext, user = true) {
    ctx = c;
    if (user) {
      ctxDirty = !!current;
      refreshSchedule();
    }
  }
  // Reads `m.id` on purpose: it runs again each time the page reloads `detail` (a new object), which
  // is how the tab learns that a summary or correlation job ended or failed.
  // It also runs when the window after a stop closes.
  $effect(() => {
    void stopDialog.closed;
    api.getMeetingContext(m.id).then((c) => {
      onContext(c, false);
      reportAt = c.report_at ? Date.parse(c.report_at) : null;
      quota = c.quota ?? null;
      readJobs(c);
      nowMs = Date.now();
    }).catch(() => {});
  });
  const decisions = $derived(parts?.decisions && !isEmptyBody(parts.decisions.body) ? parts.decisions : null);
  // The decisions as a list of items, each with the controls of its row (source, correction): only
  // for the current version, when every item is a plain list item and at least one matches a row
  // (same text). Otherwise the body is shown as written.
  const decisionRows = $derived.by(() => {
    if (version || translated || !decisions) return null;
    const items = decisionItems(decisions.body);
    if (!items) return null;
    const rows = matchDecisions(items, detail.decisions);
    if (!rows.some((r) => r)) return null;
    return items.map((text, i) => ({ text, row: rows[i] }));
  });
  // A decision the text words differently has no pencil beside it: the card then offers the list of
  // decisions as they are kept, each to correct.
  const unmatched = $derived(canCorrect && detail.decisions.some((d) => !d.replaced_in && !decisionRows?.some((r) => r.row?.id === d.id)));
  let correcting = $state(false);
  const ownerNames = $derived([...new Set([...detail.speakers.map((s) => speakerName(s.label, detail.speakers)), ...detail.actions.flatMap((a) => (a.owner ? [speakerName(a.owner, detail.speakers)] : []))])]);
  const mdActions = $derived(parts?.actions && !isEmptyBody(parts.actions.body) ? parts.actions : null);
  /** Actions extraites (cases à cocher) : seulement pour la version courante du compte rendu. */
  const liveActions = $derived(!version && !translated && detail.actions.length ? detail.actions : null);
  const openCount = $derived(detail.actions.filter((a) => statusOf(a) !== 'done').length);
  const countItems = (md: string) => md.split('\n').filter((l) => /^\s*([-*+]|\d+\.)\s+\S/.test(l)).length;

  // « Questions ouvertes » has no card: its heading is found in the rest of the text, by the name
  // the split keeps (the English one in a comment gives away a summary in another language, #230).
  const questions = $derived.by(() => {
    const heading = /^##\s+(.*?)\s*#*\s*$/gm;
    for (const [, raw] of text.matchAll(heading)) {
      if (!/questions? ouvertes?|open questions?/i.test(raw)) continue;
      return raw.replace(/<!--.*?-->/, '').trim() || raw.replace(/<!--|-->/g, '').trim();
    }
    return null;
  });
  $effect(() => {
    const found: OutlinePart[] = [];
    if (!editing && report) {
      const card = (id: string) => (root: HTMLElement) => root.querySelector<HTMLElement>(`[aria-labelledby="${id}"]`);
      const n = decisions ? countItems(decisions.body) : 0;
      if (decisions) found.push({ label: t('Décisions'), count: n ? String(n) : undefined, find: card('rp-dec') });
      if (liveActions) found.push({ label: t('Actions'), count: `${liveActions.length - openCount}/${liveActions.length}`, find: card('rp-act') });
      else if (mdActions) found.push({ label: t('Actions'), find: card('rp-act') });
      const name = questions;
      if (name) {
        found.push({
          label: t('Questions ouvertes'),
          find: (root) => [...root.querySelectorAll<HTMLElement>('.report .doc h2')].find((h) => h.textContent?.trim() === name) ?? null,
        });
      }
    }
    outline = found;
  });

  const KIND: Record<string, string> = { code: tk('Code'), jira: 'Jira', confluence: 'Confluence', datadog: 'Datadog', gitlab: 'GitLab' };
</script>

{#snippet waysForward(found: MissingSummaryAgent)}
  <p class="small">{t('{agent} n’est pas installé. La transcription est conservée : vous pourrez rédiger le compte rendu plus tard.', { agent: agentName(found.agent.id, [found.agent]) })}</p>
  <div class="row alts">
    <button class="btn primary" onclick={() => navigate('/settings?section=agent')}>{t('Ouvrir Réglages → Agent IA')}</button>
    {#each found.others as a (a.id)}
      <button class="btn" onclick={() => useAgent(a)}>{t('Utiliser {agent} pour ce compte rendu', { agent: agentName(a.id, found.others) })}</button>
    {/each}
    {#if capabilities.local_ready && !found.confidential}
      <button class="btn" onclick={() => useAgent({ id: 'local' })}>{t('Rédiger avec l’IA locale')}</button>
    {/if}
    <button class="btn ghost" onclick={regenerate}>{t('Réessayer')}</button>
  </div>
  {#if !capabilities.local_ready}
    <p class="small"><a href="#/settings?section=agent">{t('Choisir un modèle d’IA locale')}</a></p>
  {/if}
{/snippet}

<div class="wrap" class:bare={readOnly}>
  <PlannedPoints {detail} />
  {#if report}
    {#if !readOnly}<div class="toolbar row">
      {#if editing}
        <span class="grow small muted">{t('Modification du compte rendu')}</span>
        <button class="btn sm" onclick={cancelEdit} disabled={saving}>{t('Annuler')}</button>
        <button class="btn sm primary" onclick={saveEdit} disabled={saving || !draft.trim()}>{saving ? t('Enregistrement…') : t('Enregistrer la modification')}</button>
      {:else}
        {#if detail.report_versions.length > 1}
          <select class="input ver" value={report.version} onchange={(e) => pickVersion(Number(e.currentTarget.value))} aria-label={t('Version du compte rendu')}>
            {#each [...detail.report_versions].reverse() as v (v.version)}
              <option value={v.version}>{t('Version {v}', { v: v.version })}{v.correlated ? ` · ${t('code vérifié')}` : ''}{v.edited ? ` · ${t('modifiée à la main')}` : ''} · {shortDate(v.generated_at)} {time(v.generated_at)}</option>
            {/each}
          </select>
        {/if}
        {#if version}<span class="old">{t('Ancienne version')}</span>{/if}
        <span class="grow"></span>
        {#if version}
          <button class="btn sm" onclick={restoreVersion} disabled={!!busy || m.status === 'live'} title={t('Rendre cette version courante : elle est recopiée comme nouvelle version')}>{t('Restaurer cette version')}</button>
        {:else}
          {#if translated}
            <span class="small muted" title={t('Une traduction ne se modifie pas : modifiez l’original.')}>{t('Lecture seule')}</span>
          {:else}
            <button class="btn sm" onclick={startEdit} disabled={!canEdit} title={t('Corriger le texte du compte rendu à la main (nouvelle version)')}><Icon name="pencil" size={14} />{t('Modifier')}</button>
          {/if}
          <TranslateMenu meetingId={m.id} translations={detail.translations} {reload} />
        {/if}
        <AgentGate align="end">
          {#snippet children(off)}
            <button class="btn sm" onclick={correlate} disabled={off || !canCorrelate || !!busy} title={off ? undefined : correlateHint}
              aria-label={busy === 'correlate' ? t('Vérification avec le code et les outils en cours…') : t('Vérifier avec le code et les outils')}>
              {#if busy === 'correlate'}<span class="spin" aria-hidden="true"></span>{:else}<Icon name="link2" size={14} />{/if}{busy === 'correlate' ? t('Vérification…') : t('Vérifier avec le code')}
            </button>
          {/snippet}
        </AgentGate>
        <button class="btn sm" onclick={regenerateChecked} disabled={cannotRegenerate()} title={m.confidential ? t('Relancer le compte rendu avec l’IA locale (nouvelle version)') : t('Relancer le compte rendu (nouvelle version)')}>
          {#if busy === 'regenerate'}<span class="spin" aria-hidden="true"></span>{:else}<Icon name="refresh" size={14} />{/if}{busy === 'regenerate' ? t('Régénération…') : t('Régénérer')}
        </button>
        <span class="vsep" aria-hidden="true"></span>
        <button class="btn sm icon ghost" onclick={copy} title={t('Copier le compte rendu mis en forme (Teams, Slack, mail)')} aria-label={t('Copier le compte rendu')}><Icon name="copy" size={15} /></button>
        <Menu icon="share" items={exportItems} title={t('Exporter')} />
      {/if}
    </div>{/if}

    {#if !editing && !version}
      <TranslationBar meetingId={m.id} {translation} translations={detail.translations} {readOnly} {reload} />
    {/if}

    {#if awaited}<AwaitedText meetingId={m.id} text={awaited} partial told />{/if}

    {#if report.correlation_stale && !busy}
      <div class="quota row" role="status" data-correlation-stale>
        <Icon name="warn" size={15} />
        <p class="grow small">{t('Cette vérification avec le code et les outils a peut-être lu une note devenue confidentielle. Elle n’est plus partagée ni envoyée aux agents.')}</p>
        <button class="btn sm" onclick={correlate} disabled={!canCorrelate}>{t('Relancer la vérification avec le code')}</button>
      </div>
    {/if}

    {#if quota}
      <div class="quota row" role="status">
        <Icon name="warn" size={15} />
        <p class="grow small">{quota.kind === 'correlate' ? t('Vérification avec le code et les outils en attente.') : t('Nouvelle version en attente.')} {quotaText}</p>
        <button class="btn sm" onclick={retryNow}>{t('Réessayer maintenant')}</button>
        {#each alternatives as a (a.id)}
          <button class="btn sm" onclick={() => useAgent(a)}>{quota.kind === 'correlate' ? t('Utiliser {agent} pour cette vérification', { agent: agentName(a.id, agents) }) : t('Utiliser {agent} pour ce compte rendu', { agent: agentName(a.id, agents) })}</button>
        {/each}
      </div>
    {/if}

    {#if failure && !busy}
      <div class="failed row" role="alert">
        <Icon name="warn" size={15} />
        <div class="grow">
          <p class="small"><strong>{failure.kind === 'correlate' ? t('La dernière vérification avec le code et les outils a échoué.') : t('La dernière régénération du compte rendu a échoué.')}</strong></p>
          {#if failure.error}<p class="small why">{failure.error}</p>{/if}
          {#if missing && failure.kind === 'report'}{@render waysForward(missing)}{/if}
        </div>
      </div>
    {/if}

    <!-- A new version is on its way: said here and announced, while the current one stays fully
         readable (no fading, issue #285). Always in the page so that its text is announced. -->
    <div role="status">
      {#if busy}
        <p class="preparing row small"><span class="spin" aria-hidden="true"></span><span>{busy === 'correlate'
          ? t('Vérification avec le code et les outils en cours : une nouvelle version du compte rendu arrive. Celle-ci reste lisible en attendant.')
          : t('Nouvelle version du compte rendu en préparation. Celle-ci reste lisible en attendant.')}</span></p>
      {/if}
    </div>
    {#if editing}
      <section class="editor" aria-labelledby="rp-edit-h">
        <h3 class="bh" id="rp-edit-h"><Icon name="pencil" size={15} />{t('Modifier le compte rendu')}</h3>
        <label class="lbl-p" for="rp-edit">{t('Texte (Markdown)')}</label>
        <textarea id="rp-edit" class="input" bind:value={draft} rows="24" spellcheck="true"></textarea>
        <p class="faint small hint">{t('Le texte modifié remplace l’ancien dans les exports, la copie pour Teams, Slack ou un mail, les fichiers .khairan et khairan mcp.')} {t('Les actions et les décisions se corrigent avec le crayon à côté de chacune, pas dans ce texte.')}</p>
      </section>
    {:else}
    <article class="report" aria-busy={busy ? 'true' : undefined} lang={translated ?? reportLang(m.project_id)}>
      {#if changes}
        <section class="rcard chg" aria-labelledby="rp-chg">
          <h3 class="rc-h" id="rp-chg"><span class="rc-ic"><Icon name="warn" size={14} stroke={1.8} /></span>{t('Changements importants')}</h3>
          <div class="rc-body"><Markdown source={changes.body} /></div>
        </section>
      {/if}
      {#if brief}
        <section class="brief" aria-labelledby="rp-brief">
          <h3 class="brief-h" id="rp-brief"><Icon name="ask" size={14} stroke={1.8} />{brief.heading}</h3>
          <div class="brief-body"><Markdown source={brief.body} /></div>
        </section>
      {/if}

      {#if decisions}
        <section class="rcard dec" aria-labelledby="rp-dec">
          <h3 class="rc-h" id="rp-dec">
            <span class="rc-ic"><Icon name="flag" size={14} stroke={1.8} /></span>
            {t('Décisions')}
            {#if countItems(decisions.body)}<span class="bc">{countItems(decisions.body)}</span>{/if}
          </h3>
          <div class="rc-body">
            {#if unmatched}
              <button class="btn ghost sm correct" type="button" aria-pressed={correcting} onclick={() => (correcting = !correcting)}>{correcting ? t('Revenir au texte') : t('Corriger les décisions')}</button>
            {/if}
            {#if correcting && unmatched}
              <ul class="dec-items">
                {#each detail.decisions as d (d.id)}
                  <li>
                    {#if corrections.editing === `decision-${d.id}`}
                      <ItemEditor kind="decision" text={d.text} onsave={(change) => corrections.saveDecision(d.id, change)} oncancel={() => corrections.close()} />
                    {:else}
                      <div class="dec-row"><span class="grow">{d.text}</span><EditButton key="decision-{d.id}" text={d.text} onclick={() => corrections.open(`decision-${d.id}`)} /></div>
                    {/if}
                  </li>
                {/each}
              </ul>
            {:else if decisionRows}
              <ul class="dec-items">
                {#each decisionRows as item, i (i)}
                  {@const row = item.row}
                  <li>
                    {#if row && corrections.editing === `decision-${row.id}`}
                      <ItemEditor kind="decision" text={row.text} onsave={(change) => corrections.saveDecision(row.id, change)} oncancel={() => corrections.close()} />
                    {:else}
                      <div class="dec-row">
                        <div class="grow"><Markdown source={item.text} />
                          {#if row && hasSource(row.source)}<SourceLinks meetingId={m.id} source={row.source} label={row.text} mode="here" />{/if}</div>
                        {#if row && canCorrect}<EditButton key="decision-{row.id}" text={row.text} onclick={() => corrections.open(`decision-${row.id}`)} />{/if}
                      </div>
                    {/if}
                  </li>
                {/each}
              </ul>
            {:else}
              <Markdown source={decisions.body} />
            {/if}
          </div>
        </section>
      {/if}

      {#if saidDone.length}
        <section class="rcard act" aria-labelledby="rp-said">
          <h3 class="rc-h" id="rp-said">
            <span class="rc-ic"><Icon name="checkcircle" size={14} stroke={1.8} /></span>
            {t('Actions dites faites pendant la réunion')}
            <span class="bc">{saidDone.length}</span>
          </h3>
          <ul class="actions">
            {#each saidDone as a (a.id)}
              <li>
                <span class="grow">{a.text}</span>
                <span class="who small">{a.owner ? `${ownerName(a)} · ` : ''}<a href={href(`/meetings/${a.meeting_id}`)}>{a.meeting_title ?? t('Réunion sans titre')}</a></span>
                {#if a.said_done}<ActionSuggestion action={a} said={a.said_done} here tick={() => tickEarlier(a)} {reload} />{/if}
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      {#if liveActions}
        <section class="rcard act" aria-labelledby="rp-act">
          <h3 class="rc-h" id="rp-act">
            <span class="rc-ic"><Icon name="checkcircle" size={14} stroke={1.8} /></span>
            {t('Actions')}
            <span class="bc" title={t('{open} à faire sur {total}', { open: openCount, total: liveActions.length })}>{liveActions.length - openCount}/{liveActions.length}</span>
          </h3>
          <ul class="actions">
            {#each liveActions as a (a.id)}
              <li class:done={statusOf(a) === 'done'}>
                {#if corrections.editing === `action-${a.id}`}
                  <ItemEditor kind="action" text={a.text} owner={a.owner ? speakerName(a.owner, detail.speakers) : ''} due={a.due} owners={ownerNames}
                    onsave={(change) => corrections.saveAction(a.id, change)} oncancel={() => corrections.close()} onremove={() => corrections.removeAction(a.id)} />
                {:else}
                {#if readOnly}<span class="grow">{a.text}</span>{:else}<label class="check">
                  <input class="tick" type="checkbox" checked={statusOf(a) === 'done'} onchange={(e) => toggleAction(a.id, e.currentTarget.checked)} />
                  <span class="grow">{a.text}</span>
                </label>{/if}
                <div class="act-meta">
                {#if hasSource(a.source)}<SourceLinks meetingId={m.id} source={a.source} label={a.text} mode="here" />{/if}
                <span class="who small">{#if a.owner}<span class="avatar xs" style="--c: {speakerColor(a.owner)}" aria-hidden="true">{initial(speakerName(a.owner, detail.speakers))}</span>{/if}{a.owner ? speakerName(a.owner, detail.speakers) : '—'}{#if a.due}<span class="due tnum">{shortDate(a.due)}</span>{/if}</span>
                {#if canCorrect}<EditButton key="action-{a.id}" text={a.text} onclick={() => corrections.open(`action-${a.id}`)} />{/if}
                </div>
                {#if a.said_done && !readOnly && statusOf(a) === 'open'}<ActionSuggestion action={a} said={a.said_done} tick={() => toggleAction(a.id, true)} {reload} />{/if}
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {:else if mdActions}
        <section class="rcard act" aria-labelledby="rp-act">
          <h3 class="rc-h" id="rp-act">
            <span class="rc-ic"><Icon name="checkcircle" size={14} stroke={1.8} /></span>
            {t('Actions')}
          </h3>
          <!-- Nothing to tick here (an older version, a translation): plain bullets (#1424). -->
          <div class="rc-body"><Markdown source={mdActions.body} /></div>
        </section>
      {/if}

      {#if parts?.rest}
        <div class="doc"><Markdown source={parts.rest} /></div>
      {/if}
    </article>
    {/if}

    {#if detail.refs.length}
      <section class="block">
        <h3 class="bh">{t('Liens avec le code et les outils')} <span class="bc">{detail.refs.length}</span></h3>
        <ul class="refs card">
          {#each detail.refs as r (r.id)}
            <li>
              <span class="kind">{KIND[r.kind] ? t(KIND[r.kind]) : r.kind}</span>
              <div class="grow">
                {#if r.url}
                  <button class="reflink" onclick={() => openExternal(r.url!)} title={r.url}><code>{r.ref}</code><Icon name="external" size={11} /></button>
                {:else}
                  <code>{r.ref}</code>
                {/if}
                {#if r.title}<span class="muted">{' — '}{r.title}</span>{/if}
                {#if r.note}<p class="faint small note">{r.note}</p>{/if}
              </div>
              {#if r.verified}<span class="badge ok" title={t('Vérifié par l’agent')}><Icon name="check" size={11} stroke={2.2} />{t('Vérifié')}</span>
              {:else}<span class="badge warn" title={t('Non vérifié : à confirmer')}>{t('Supposé')}</span>{/if}
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if detail.drafts.length}
      <section class="block">
        <h3 class="bh">{t('Brouillons')}</h3>
        <p class="faint small">{t('Jamais publiés par Khairan : copiez-les si vous voulez les utiliser.')}</p>
        {#each detail.drafts as d (d.id)}
          <div class="draft card">
            <div class="row">
              <span class="badge outline">{d.kind === 'jira_comment' ? t('Commentaire Jira') : d.kind}</span>
              {#if d.target}<code>{d.target}</code>{/if}
              <span class="grow"></span>
              <button class="btn sm ghost" onclick={async () => (await copyText(d.body)) && toast(t('Brouillon copié.'))}><Icon name="copy" size={13} />{t('Copier')}</button>
            </div>
            <p class="body">{d.body}</p>
          </div>
        {/each}
      </section>
    {/if}
    <!-- About the making of the summary rather than what it says: after it (#1252). What the user
         must act on stays above. -->
    <p class="faint small gen">{#if report.edited}<Icon name="pencil" size={12} />{:else if report.provider}<AgentLogo id={report.provider} name={agentName(report.provider)} size={14} />{:else}<Icon name="ask" size={12} />{/if}<span class="ellipsis">{report.edited ? t('Modifié à la main à') : report.provider ? t('Généré par {agent} à', { agent: agentName(report.provider) }) : t('Généré à')} <span class="tnum">{time(report.generated_at)}</span>{report.model && !report.edited ? ` · ${report.model}` : ''}</span></p>

    {#if !m.confidential && !readOnly}
      <details class="ctxbox">
        <summary><Icon name="paperclip" size={14} />{t('Contexte, documents et format')}{#if ctxSummary}<span class="faint small">{' — '}{ctxSummary}</span>{/if}</summary>
        <div class="ctxbody">
          {#key stopDialog.closed}<ContextEditor meetingId={m.id} onchange={(c) => onContext(c)} />{/key}
          <p class="lbl-p">{t('Participants')}</p>
          <ParticipantsEditor meetingId={m.id} onchange={() => (ctxDirty = !!current)} />
          {#if ctxDirty}
            <div class="row redo" bind:this={redoLine}>
              <p class="small muted grow">{t('Régénérez le compte rendu pour tenir compte de ces changements (l’ancienne version reste consultable).')}</p>
              <button class="btn sm primary" onclick={async () => { if (await regenerateChecked()) ctxDirty = false; }} disabled={!!busy || m.status === 'live'}><Icon name="refresh" size={14} />{t('Régénérer')}</button>
            </div>
          {/if}
        </div>
      </details>
    {/if}
  {:else}
    <div class="empty">
      <Icon name="note" size={24} stroke={1.5} />
      {#if awaited}
        <AwaitedText meetingId={m.id} text={awaited} told />
        {#if busy === 'regenerate'}<p>{t('Le compte rendu sera rédigé ensuite.')}</p>{/if}
      {:else if m.confidential && !capabilities.confidential_summary}
        <h3>{t('Réunion confidentielle')}</h3>
        <p>{t('Aucun compte rendu : aucun appel à une IA qui quitte l’ordinateur. L’IA locale peut le rédiger sur cet ordinateur (Réglages → Agent IA → IA locale, et Réglages → Confidentialité).')}</p>
      {:else if m.confidential && m.status !== 'live' && m.status !== 'processing' && !busy && failure?.kind !== 'report'}
        <h3>{t('Réunion confidentielle')}</h3>
        <p>{t('Le compte rendu est rédigé sur cet ordinateur par l’IA locale, jamais par l’agent IA choisi.')}</p>
        <button class="btn primary" onclick={regenerate}>{t('Générer le compte rendu avec l’IA locale')}</button>
      {:else if m.status === 'live'}
        <h3>{t('Réunion en cours')}</h3>
        <p>{t('Le compte rendu se rédige une fois la réunion terminée.')}</p>
      {:else if quota}
        <h3>{t('Compte rendu en attente de quota')}</h3>
        <p>{quotaText} {t('La transcription est conservée ; vous pouvez aussi choisir un autre agent dans les réglages.')}</p>
        <button class="btn primary" onclick={retryNow}>{t('Réessayer maintenant')}</button>
        {#if alternatives.length}
          <p class="small muted alt">{t('Ou, cette fois seulement, envoyer la transcription à un autre agent installé :')}</p>
          <div class="row alts">
            {#each alternatives as a (a.id)}
              <button class="btn" onclick={() => useAgent(a)}>{t('Utiliser {agent} pour ce compte rendu', { agent: agentName(a.id, agents) })}</button>
            {/each}
          </div>
        {/if}
      {:else if remaining > 0}
        <h3>{t('Rédaction du compte rendu dans')} <span class="tnum">{countdown}</span></h3>
        <p>{t('Vous pouvez encore ajouter du contexte, des documents ou choisir le format ci-dessous. Chaque modification laisse au moins 30 s de plus.')}</p>
        <button class="btn primary" onclick={writeNow}>{t('Rédiger maintenant')}</button>
      {:else if m.status === 'processing' || busy}
        <h3>{t('Compte rendu en préparation…')}</h3>
        <p>{t('Il apparaîtra ici dès qu’il sera prêt.')}</p>
      {:else if failure?.kind === 'report'}
        <h3>{t('Le compte rendu n’a pas pu être rédigé')}</h3>
        {#if failure.error}<p class="why">{failure.error}</p>{/if}
        {#if missing}
          {@render waysForward(missing)}
        {:else}
          <button class="btn primary" onclick={regenerate}>{t('Réessayer')}</button>
        {/if}
      {:else}
        <h3>{t('Pas encore de compte rendu')}</h3>
        <p>{t('Rédigez-le quand vous voulez, après avoir ajouté au besoin du contexte ou des documents ci-dessous.')}</p>
        <button class="btn primary" onclick={regenerate}>{t('Générer le compte rendu')}</button>
      {/if}
    </div>
    {#if !m.confidential}
      <section class="ctxempty">
        <h3 class="bh"><Icon name="paperclip" size={15} />{t('Contexte, documents et format')} <span class="faint small">{t('facultatif')}</span></h3>
        {#if m.status === 'processing' && remaining === 0}<p class="faint small hint">{t('Ajouté avant la fin de la préparation, il est pris en compte ; sinon, régénérez le compte rendu ensuite.')}</p>{/if}
        {#key stopDialog.closed}<ContextEditor meetingId={m.id} onchange={(c) => onContext(c, false)} />{/key}
      </section>
    {/if}
  {/if}
  <div class="cited"><Backlinks kind="meeting" target={m.id} level={3} /></div>
</div>

<style>
  .cited { margin-top: 22px; }
  .wrap { padding: 0 32px 56px; max-width: calc(72ch + 64px); font-size: var(--fs-body); }
  /* No toolbar above the summary: the space it gave. */
  .wrap.bare { padding-top: 12px; }
  .toolbar {
    /* Wraps when the transcript panel leaves the document narrow. */
    flex-wrap: wrap;
    gap: 6px;
    padding: 14px 0 12px;
    margin-bottom: 22px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-ui);
  }
  .ver { width: auto; height: 28px; font-size: var(--fs-meta); max-width: min(280px, 100%); font-weight: 500; }
  .gen { display: flex; align-items: center; gap: 6px; margin: 20px 0 12px; }
  .old { display: inline-flex; height: 20px; align-items: center; padding: 0 8px; margin-left: 4px; border-radius: var(--r-pill); background: var(--warn-soft); color: var(--warn-text); font-weight: 500; font-size: var(--fs-micro); }
  .quota { gap: 8px; align-items: center; padding: 10px 12px; margin: -6px 0 18px; border-radius: var(--radius); background: var(--warn-soft); color: var(--warn-text); }
  .quota { flex-wrap: wrap; }
  .quota p { margin: 0; color: var(--text); }
  .failed { gap: 8px; align-items: flex-start; padding: 10px 12px; margin: -6px 0 18px; border-radius: var(--radius); background: var(--err-soft); color: var(--err-text); }
  .failed p { margin: 0; color: var(--text); }
  .why { white-space: pre-wrap; overflow-wrap: anywhere; }
  .alt { margin: 14px 0 6px; }
  .alts { gap: 6px; flex-wrap: wrap; justify-content: center; }
  .failed .alts { justify-content: flex-start; }
  /* « Utiliser … pour ce compte rendu » is long: its text wraps in a narrow window. */
  .alts .btn { max-width: 100%; height: auto; min-height: 30px; padding-block: 4px; white-space: normal; }
  .vsep { width: 1px; height: 18px; background: var(--line-strong); margin: 0 2px; }
  .preparing { gap: 8px; align-items: center; padding: 10px 12px; margin: -6px 0 18px; border-radius: var(--radius); background: var(--accent-soft); color: var(--text); }
  .report :global(.md > h1:first-child) { display: none; }

  /* « En bref » : mis en avant, un cran au-dessus. */
  .brief {
    position: relative;
    padding: 18px 22px 16px;
    margin-bottom: 18px;
    border-radius: 14px;
    background:
      radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 11%, transparent), transparent 60%),
      color-mix(in srgb, var(--accent) 4%, var(--surface));
    box-shadow: inset 0 0 0 1px var(--accent-line), var(--shadow-sm);
    overflow: hidden;
  }
  .brief-h {
    display: flex;
    align-items: center;
    gap: 7px;
    margin-bottom: 8px;
    font-size: var(--fs-micro);
    font-weight: 650;
    letter-spacing: 0.05em;
    text-transform: uppercase;
    color: var(--accent-text);
  }
  .brief-body :global(.md) { font-size: 15.5px; line-height: 1.62; letter-spacing: -0.006em; }
  .brief-body :global(.md ul) { padding-left: 20px; margin-bottom: 0; }
  .brief-body :global(.md li) { margin: 4px 0; }
  .brief-body :global(.md p:last-child) { margin-bottom: 0; }

  /* Décisions et Actions : cartes */
  .rcard {
    margin-bottom: 14px;
    border-radius: 14px;
    background: var(--surface);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-sm);
    overflow: hidden;
  }
  .rc-h {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 12px 16px 10px;
    font-size: var(--fs-ui);
    font-weight: 600;
    letter-spacing: -0.005em;
    border-bottom: 1px solid var(--line);
  }
  .rc-ic { width: 24px; height: 24px; border-radius: 7px; display: grid; place-items: center; flex: none; }
  .dec .rc-ic { color: var(--accent-text); background: var(--accent-soft); }
  .act .rc-ic { color: var(--ok); background: var(--ok-soft); }
  .rc-body :global(.md) { font-size: var(--fs-body); }
  .rc-body :global(.md > ul), .rc-body :global(.md > ol), .dec-items { list-style: none; margin: 0; padding: 0; }
  .rc-body :global(.md > ul > li), .rc-body :global(.md > ol > li), .dec-items > li {
    position: relative;
    margin: 0;
    padding: 10px 16px 10px 40px;
    border-top: 1px solid var(--line);
    line-height: 1.5;
  }
  .rc-body :global(.md > ul > li:first-child), .rc-body :global(.md > ol > li:first-child), .dec-items > li:first-child { border-top: 0; }
  .dec .rc-body :global(.md > ul > li::before), .dec-items > li::before {
    content: '';
    position: absolute;
    left: 19px;
    top: 17px;
    width: 7px;
    height: 7px;
    border-radius: 2px;
    transform: rotate(45deg);
    background: var(--accent);
    box-shadow: 0 0 0 3px var(--accent-soft-2);
  }
  /* A decision item shown with its source controls (#1099): the text, then the controls below it. */
  .dec-items :global(.md p:last-child) { margin: 0; }
  .rc-body .dec-items :global(.md > p) { padding: 0; }
  .dec-row { display: flex; align-items: flex-start; gap: 8px; }
  .dec-row .grow { flex: 1; min-width: 0; }
  .correct { margin: 6px 0 0 8px; }
  .dec-items > li :global(.src) { margin: 2px 0 0 -10px; max-width: calc(100% + 64px); }
  .act .rc-body :global(.md > ul > li::before) {
    content: '';
    position: absolute;
    left: 21px;
    top: 17px;
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background: var(--text-3);
  }
  .rc-body :global(.md > p) { padding: 12px 16px; margin: 0; }
  .rc-body :global(.md > table) { margin: 0; border: 0; border-radius: 0; }
  .doc { margin-top: 30px; }
  .editor { margin-top: 8px; }
  .editor .bh { margin-bottom: 4px; }
  .editor textarea { width: 100%; min-height: 60vh; padding: 14px; font-family: var(--mono); font-size: 14px; line-height: 1.6; resize: vertical; }
  .editor .hint { margin: 10px 0 0; }
  .chg { border-color: color-mix(in srgb, var(--warn) 40%, var(--line)); }
  .chg .rc-ic { color: var(--warn); background: var(--warn-soft); }
  .ctxbox { margin: 0 0 20px; border: 1px solid var(--line); border-radius: 12px; background: var(--surface); }
  .ctxbox summary { display: flex; align-items: center; gap: 8px; padding: 10px 14px; cursor: pointer; font-weight: 600; font-size: var(--fs-ui); color: var(--text-2); list-style: none; }
  .ctxbox summary::-webkit-details-marker { display: none; }
  .ctxbox[open] summary { border-bottom: 1px solid var(--line); }
  .ctxbody { padding: 14px; }
  /* The box is after the summary and taller than a small window: the line that says the summary no
     longer matches stays at the bottom of the screen while the box is on it (#1252). */
  .redo { position: sticky; bottom: 8px; margin-top: 12px; gap: 10px; align-items: center; padding: 10px 12px; border-radius: 10px; background: linear-gradient(var(--accent-soft), var(--accent-soft)), var(--surface); }
  /* In a narrow panel the button goes under the text, which keeps the whole width. */
  .redo { flex-wrap: wrap; }
  .redo p { flex-basis: 180px; margin: 0; }
  /* A field reached with the keyboard is not scrolled into view under that line. */
  .ctxbody:has(.redo) :global(:is(input, select, textarea, button)) { scroll-margin-bottom: 170px; }
  .ctxempty { margin-top: 28px; }
  .lbl-p { font-weight: 600; font-size: var(--fs-ui); margin: 14px 0 8px; }
  .ctxempty .hint { margin: -4px 0 10px; }
  .block { margin-top: 34px; }
  .bh { display: flex; align-items: center; gap: 8px; font-size: var(--fs-h3); margin-bottom: 10px; }
  /* Headings inside « Compte rendu » (h3 under the section's h2), with the look they had as h2. */
  .bh, .rc-h, .brief-h { line-height: 1.3; }
  .bc { font-size: var(--fs-micro); font-weight: 600; color: var(--text-2); background: var(--surface-2); border-radius: var(--r-pill); padding: 1px 7px; font-variant-numeric: tabular-nums; }
  .actions, .refs { list-style: none; margin: 0; padding: 4px 0; overflow: hidden; }
  .actions { padding: 0; }
  .actions li { display: flex; align-items: center; gap: 12px; padding: 10px 16px; border-top: 1px solid var(--line); transition: background var(--t-fast) var(--ease); }
  .actions li:first-child, .refs li:first-child { border-top: 0; }
  .actions li:hover { background: var(--hover); }
  .actions li .check { flex: 1 1 260px; min-width: 0; gap: 12px; align-items: center; }
  /* In a narrow panel the source, owner and pencil go under the text, together (#1290). */
  .actions li { flex-wrap: wrap; }
  .act-meta { display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 4px 12px; min-width: 0; margin-left: auto; }
  .actions li.done .check span { color: var(--text-3); text-decoration: line-through; text-decoration-color: var(--line-strong); }
  .who { display: inline-flex; align-items: center; gap: 6px; color: var(--text-2); flex: none; }
  .avatar.xs { width: 20px; height: 20px; font-size: var(--fs-micro); }
  .due { color: var(--text-3); margin-left: 4px; padding-left: 8px; border-left: 1px solid var(--line-strong); }
  .refs li { display: flex; align-items: flex-start; gap: 12px; padding: 10px 14px; border-top: 1px solid var(--line); }
  .kind {
    flex: none;
    min-width: 76px;
    height: 20px;
    display: inline-grid;
    place-items: center;
    padding: 0 8px;
    border-radius: var(--r-pill);
    font-size: var(--fs-micro);
    font-weight: 600;
    color: var(--text-2);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
  }
  code { padding: 1px 6px; border-radius: 6px; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); font-size: 12px; }
  .reflink { all: unset; cursor: pointer; display: inline-flex; align-items: center; gap: 4px; max-width: 100%; color: var(--accent-text); }
  /* A long path breaks instead of being cut. */
  .refs code { min-width: 0; overflow-wrap: anywhere; }
  .reflink:hover code { box-shadow: inset 0 0 0 1px var(--accent-line); }
  .reflink:focus-visible { outline: 2px solid var(--focus); border-radius: 4px; }
  .note { margin-top: 3px; }
  .draft { padding: 12px 14px; margin-top: 10px; }
  .draft .row { flex-wrap: wrap; }
  .draft code { min-width: 0; overflow-wrap: anywhere; }
  .draft .body { margin-top: 10px; white-space: pre-wrap; color: var(--text-2); line-height: 1.55; }
  .spin {
    width: 12px;
    height: 12px;
    border: 1.5px solid currentColor;
    border-right-color: transparent;
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin { to { transform: rotate(360deg); } }

  /* Narrow page pane (`container: meeting` in MeetingDetail): the kind and the badge of a link go on
     one line, the link and its title under them, on the whole width. */
  @container meeting (max-width: 440px) {
    .refs li { flex-wrap: wrap; gap: 6px 12px; }
    .refs li > .grow { order: 1; flex-basis: 100%; min-width: 0; }
    .refs .badge { margin-left: auto; }
  }
</style>
