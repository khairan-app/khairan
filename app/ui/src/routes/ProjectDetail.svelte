<script lang="ts">
  // Page d'un projet, en cinq onglets (#1295) dont le contenu est dans `project/`. L'état et les
  // écritures restent ici : ils survivent au changement d'onglet.
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { onActionUndone } from '../lib/actionUndo';
  import { api, onEvent, onResync } from '../lib/api';
  import { router, setQuery, href, navigate, openedId } from '../lib/router.svelte';
  import type { Request, Action, AgentInfo, AgentTier, AgentTiers, Connector, Decision, MeetingSummary, MemoCursor, MemoSummary, MemosChanged, ProjectDetail, ProjectFile, ProjectJob, ProjectReport, ProjectSettings, Repo, ReportTemplate, Settings, Extract, MeetingAudio } from '../lib/types';
  import { byStart, groupByDay } from '../lib/group';
  import { isListening } from '../lib/listening';
  import { live } from '../lib/live.svelte';
  import { loadProjects, projects } from '../lib/projects.svelte';
  import { confirmDialog, downloadText, promptDialog, slug, toast, toastError } from '../lib/ui.svelte';
  import { Corrections } from '../lib/corrections.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import AttachMeetingsDialog from '../lib/components/AttachMeetingsDialog.svelte';
  import { exportProjectMarkdown, setArchived } from '../lib/projectActions';
  import Menu, { type MenuItem } from '../lib/components/Menu.svelte';
  import ExtractList from '../lib/components/ExtractList.svelte';
  import { i18n, t, tn } from '../lib/i18n.svelte';
  import { languageName } from '../lib/languages';
  import { projectShareItem } from '../lib/stenoFiles.svelte';
  import { applyMemoChange } from '../lib/memos';
  import { MemoReads } from '../lib/memoReads';

  import ProjectNotes from './project/ProjectNotes.svelte';
  import ProjectActions from './project/ProjectActions.svelte';
  import ProjectContext from './project/ProjectContext.svelte';
  import ProjectDecisions from './project/ProjectDecisions.svelte';
  import ProjectMeetings from './project/ProjectMeetings.svelte';
  import ProjectOverview from './project/ProjectOverview.svelte';
  import ProjectSettingsSection from './project/ProjectSettingsSection.svelte';
  import { GUIDE } from './project/guide';
  import { LOWER_SECTIONS, TABS, tabOf } from './project/sections';
  import Backlinks from '../lib/components/Backlinks.svelte';

  let { id }: { id: number } = $props();

  /** The `?tab=` of the address: a tab, or a section of one. */
  const section = $derived(router.route.query.tab ?? '');
  const tab = $derived(tabOf(section));

  let project = $state<ProjectDetail | null>(null);
  let error = $state<string | null>(null);
  let meetings = $state<MeetingSummary[]>([]);
  /** The project's notes loaded (summaries, page after page); `notesTotal` counts them all. */
  let memos = $state.raw<MemoSummary[]>([]);
  let pinnedMemos = $state.raw<MemoSummary[]>([]);
  let notesTotal = $state(0);
  /** Where the project's next page of notes starts; `null` once every note is loaded. */
  let notesNext = $state.raw<MemoCursor | null>(null);
  let loadingNotes = $state(false);
  let reports = $state<ProjectReport[]>([]);
  let actions = $state<Action[]>([]);
  let decisions = $state<Decision[]>([]);
  let extracts = $state.raw<Extract[]>([]);
  /** Kept audio of the extracts' meetings (D-004): an extract's audio can be exported from it. */
  let extractAudio = $state.raw<Record<string, MeetingAudio | null>>({});
  let templates = $state<ReportTemplate[]>([]);
  let defaultTemplate = $state('standard');
  /** Whether some meeting without a project can be added: the picker reads them all when it opens. */
  let someUnassigned = $state(false);
  let picking = $state(false);
  let repos = $state<Repo[]>([]);
  let connectors = $state<Connector[]>([]);
  let globalRetention = $state<number | null>(null);
  // Retention choices, none longer than the settings'. A stored value that is none of them (an
  // imported template, settings lowered since) gets its own option, or the select would be blank
  // and the first change would replace it unseen.
  const retentionChoices = $derived.by(() => {
    const days = [7, 30, 90, 180, 365].filter((d) => !globalRetention || d <= globalRetention);
    const cur = project?.retention_days;
    return cur && !days.includes(cur) ? [...days, cur].sort((a, b) => a - b) : days;
  });
  // Every detected agent: a project may still name one that is no longer installed.
  let detectedAgents = $state<AgentInfo[]>([]);
  const agentsList = $derived(detectedAgents.filter((a) => a.installed));
  let defaultAgent = $state('');
  /** Meetings asked for at a time in the Meetings tab; a button asks for the next, older page. */
  const PAGE = 100;
  /** The last page of the project's meetings was full: older ones may follow. */
  let meetingsMore = $state(false);
  let loadingMore = $state(false);
  /** Whole pages covering `n` meetings: a reload keeps as many as are shown, so a list the user
   * extended does not shrink under them. */
  const pages = (n: number) => Math.max(PAGE, Math.ceil(n / PAGE) * PAGE);
  let actionStatus = $state<'open' | 'done' | 'all'>('open');
  let contextText = $state('');
  // Edited and not saved yet: a reload (event from another save) must not put the old text back.
  let contextDirty = false;
  let uploading = $state(0);

  // A reload that started before a save, or was overtaken by a later reload, must not put back
  // an older project.
  let loadSeq = 0;
  let saveSeq = 0;

  /** The kept audio of each meeting with an extract (few of them), for the extracts' audio export. */
  async function loadExtractAudio(list: Extract[], seq: number) {
    const ids = [...new Set(list.map((e) => e.meeting_id))];
    const found = await Promise.all(ids.map((mid) => api.getMeetingAudio(mid).catch(() => null)));
    if (seq === loadSeq) extractAudio = Object.fromEntries(ids.map((mid, i) => [mid, found[i] ?? null]));
  }

  /** The project and what meetings and reports change: on opening, after a save and on the core's
   * events. What only changes elsewhere (settings, templates, repositories, connectors) is read by
   * `loadConfig`, not here. */
  async function load() {
    // An explicit reload makes a pending event-driven one useless.
    clearTimeout(reloadTimer);
    const mine = ++loadSeq;
    const saves = saveSeq;
    const meetingRows = pages(meetings.length);
    try {
      const [p, ms, rs, acts, decs, free, exs] = await Promise.all([
        api.getProject(id),
        api.listMeetings({ projectId: id, limit: meetingRows }),
        api.listProjectReports(id),
        api.listActions({ projectId: id }),
        api.listDecisions(undefined, id),
        // Two: the one being listened to is not offered.
        api.listMeetings({ noProject: true, limit: 2 }),
        api.listExtracts({ projectId: id }),
      ]);
      // Le texte en cours de saisie n'est pas écrasé par un rechargement.
      if (!project || (!contextDirty && document.activeElement?.id !== `pctx-${id}`)) contextText = p.context;
      if (mine !== loadSeq) return;
      if (saves === saveSeq && !draft) project = p;
      meetings = ms;
      meetingsMore = ms.length === meetingRows;
      reports = rs;
      actions = acts;
      decisions = decs;
      extracts = exs ?? [];
      void loadExtractAudio(extracts, mine);
      someUnassigned = free.some((m) => m.status !== 'live');
      error = null;
    } catch (e) {
      // Only the first load replaces the page with the error: a failed reload keeps the page the
      // user is reading and editing, and says why. A reload overtaken by a later one says nothing.
      if (!project) error = e instanceof Error ? e.message : String(e);
      else if (mine === loadSeq) toastError(e);
    }
  }

  /** Settings, templates, repositories and connectors: changed on the Settings page, not by a
   * meeting or a report. Read on opening and each time the settings are shown. A failure keeps the
   * page and says why. */
  let configSeq = 0;
  let configLoaded = false;
  async function loadConfig() {
    const mine = ++configSeq;
    try {
      const [tl, s, rp, cn] = await Promise.all([
        api.listReportTemplates(),
        api.getSettings() as Promise<Settings>,
        api.listRepos().catch(() => [] as Repo[]),
        api.listConnectors().catch(() => [] as Connector[]),
      ]);
      if (mine !== configSeq) return;
      templates = tl;
      defaultTemplate = s.report?.default_template ?? 'standard';
      globalRetention = s.privacy?.transcript_retention_days ?? null;
      defaultAgent = s.agent?.provider ?? '';
      // Only what is checked in Settings can be kept by a project.
      repos = rp.filter((r) => r.use_live || r.use_correlation);
      connectors = cn.filter((c) => c.write_blockable && c.status !== 'absent' && (c.use_live || c.use_correlation));
      configLoaded = true;
    } catch (e) {
      if (mine === configSeq) toastError(e);
    }
  }
  $effect(() => {
    // Read again when the settings are shown; and on the next tab change if the first read failed.
    if (tab === 'context' || !configLoaded) untrack(() => void loadConfig());
  });

  /** Appends the next page of the project's older meetings. A reload that starts meanwhile wins:
   * its answer covers the pages shown. */
  async function loadOlder() {
    const mine = loadSeq;
    loadingMore = true;
    try {
      const page = await api.listMeetings({ projectId: id, limit: PAGE, offset: meetings.length });
      if (mine !== loadSeq) return;
      // A meeting added meanwhile shifts the pages: never list one twice.
      const ids = new Set(meetings.map((m) => m.id));
      meetings = [...meetings, ...page.filter((m) => !ids.has(m.id))];
      meetingsMore = page.length === PAGE;
    } catch (e) {
      toastError(e);
    } finally {
      loadingMore = false;
    }
  }

  // --- The project's notes: loaded apart, patched from `steno://memos` (never the whole page). ---
  let notesSeq = 0;
  /** The first read of the notes ended: the sections below them no longer move. */
  let notesRead = $state(false);
  /** The notes changed while the project's notes are being read: a late read never undoes them. */
  const notesReads = new MemoReads();
  const inProject = (m: MemoSummary) => m.project_id === id;
  /** The first page of the project's notes. */
  async function loadNotes() {
    clearTimeout(notesTimer);
    const mine = ++notesSeq;
    try {
      const page = await notesReads.read(api.listMemoSummaries({ projectId: id, limit: PAGE, pinsFirst: true }), { keep: inProject });
      if (mine !== notesSeq) return;
      memos = page?.memos ?? [];
      pinnedMemos = page?.pinned ?? [];
      notesNext = page?.next ?? null;
      notesTotal = page?.total ?? 0;
    } catch (e) {
      if (mine === notesSeq) toastError(e);
    } finally {
      notesRead = true;
    }
  }

  /** Appends the next page of older notes. A reload that starts meanwhile wins. */
  async function loadOlderNotes() {
    const last = memos.at(-1);
    if (!notesNext || !last || loadingNotes) return;
    const mine = notesSeq;
    loadingNotes = true;
    try {
      // After the last row shown rather than the core's cursor: a patch may have moved that row up,
      // and a note between the two would then never be shown.
      // A note changed meanwhile was patched into the rows shown: the page only drops or updates its copy.
      const page = await notesReads.read(api.listMemoSummaries({ projectId: id, limit: PAGE, pinsFirst: true, after: { updated_at: last.updated_at, id: last.id } }), { keep: inProject, order: 'fixed' });
      if (mine !== notesSeq) return;
      const shown = new Set(memos.map((m) => m.id));
      memos = [...memos, ...page.memos.filter((m) => !shown.has(m.id))];
      notesNext = page.next;
    } catch (e) {
      if (mine === notesSeq) toastError(e);
    } finally {
      loadingNotes = false;
    }
  }

  /** How one change moves `notesTotal`, or `null` when only the core knows: the note may have been
   * on a page not loaded yet. */
  function notesTotalDelta(before: readonly MemoSummary[], after: readonly MemoSummary[], ev: MemosChanged): number | null {
    const was = before.some((m) => m.id === ev.id);
    const is = after.some((m) => m.id === ev.id);
    if (was) return is ? 0 : -1;
    // Every note of the project was loaded: one that was not shown was not in it.
    if (notesNext === null) return is ? 1 : 0;
    const last = before.at(-1);
    // Created after the last row loaded was changed: it was never on an older page.
    if (is && ev.memo && last && Date.parse(ev.memo.created_at) > Date.parse(last.updated_at)) return 1;
    // A body change never moves a note to or from a project. This relies on the interface
    // (`MemoEditor`) saving a project change apart from a body change: one `update_memo` with both
    // is emitted as `body`, and would leave `notesTotal` off by one.
    return ev.change === 'body' ? 0 : null;
  }

  // Several notes changed at once come in bursts: one reload of the notes.
  let notesTimer: ReturnType<typeof setTimeout> | undefined;
  let countTimer: ReturnType<typeof setTimeout> | undefined;
  /** One note changed: its row is patched, and the count follows, without reading the project. */
  function memosChanged(ev: MemosChanged) {
    notesReads.saw(ev);
    const touchesPin =
      (ev.memo && !!ev.memo.pinned_at) ||
      (ev.id !== null && pinnedMemos.some((m) => m.id === ev.id));
    if (touchesPin) {
      clearTimeout(notesTimer);
      notesTimer = setTimeout(() => void loadNotes(), RELOAD_DELAY_MS);
      return;
    }
    const patched = applyMemoChange(memos, ev, { keep: inProject, complete: notesNext === null });
    // Every row loaded left while older notes remain: an empty list offers no « older notes »
    // button, so the notes are read again.
    if (!patched || (!patched.length && notesNext)) {
      clearTimeout(notesTimer);
      notesTimer = setTimeout(() => void loadNotes(), RELOAD_DELAY_MS);
      return;
    }
    const delta = notesTotalDelta(memos, patched, ev);
    memos = patched;
    if (delta !== null) {
      notesTotal = Math.max(0, notesTotal + delta);
      return;
    }
    // Only the count is asked for again (one row), the list shown stays.
    clearTimeout(countTimer);
    countTimer = setTimeout(async () => {
      const mine = notesSeq;
      try {
        const page = await api.listMemoSummaries({ projectId: id, limit: 1 });
        if (mine === notesSeq) notesTotal = page.total;
      } catch {
        // The next change or reload counts again.
      }
    }, RELOAD_DELAY_MS);
  }

  // Core events come in bursts (a summary written, a job ended, several meetings changed): they
  // are coalesced into one reload.
  const RELOAD_DELAY_MS = 300;
  let reloadTimer: ReturnType<typeof setTimeout> | undefined;
  function scheduleReload() {
    clearTimeout(reloadTimer);
    reloadTimer = setTimeout(() => void load(), RELOAD_DELAY_MS);
  }

  // Question to the AI about this project's meetings only.
  let question = $state('');
  let answer = $state<Request | null>(null);
  // A question being sent: a second Enter or click before the core answers would queue it twice.
  let sending = $state(false);
  async function askProject() {
    const q = question.trim();
    if (!q || sending) return;
    sending = true;
    try {
      answer = await api.askHistory(q, id);
    } catch (e) {
      toastError(e);
    } finally {
      sending = false;
    }
  }

  async function refreshAnswer() {
    const rid = answer?.id;
    if (!rid) return;
    try {
      const r = (await api.recentRequests(200)).find((x) => x.id === rid);
      if (r && answer?.id === rid) answer = r;
    } catch {
      // The next event or reconnection updates it.
    }
  }

  onMount(() => {
    load();
    void loadNotes();
    const uns = [
      onEvent('steno://meetings', scheduleReload),
      onEvent('steno://memos', memosChanged),
      // A report of another project's meeting changes nothing here.
      onEvent('steno://report', (r) => {
        if (meetings.some((m) => m.id === r.meeting_id)) scheduleReload();
      }),
      onEvent('steno://request', (r) => {
        if (answer && r.id === answer.id) answer = r;
      }),
      // The answer may have arrived while the event stream was down.
      onResync(() => void refreshAnswer()),
    ];
    return () => {
      clearTimeout(reloadTimer);
      clearTimeout(notesTimer);
      clearTimeout(countTimer);
      uns.forEach((u) => u());
    };
  });

  const planned = $derived(meetings.filter((m) => m.status === 'planned').sort(byStart));
  const groups = $derived.by(() => {
    void i18n.lang;
    return groupByDay(meetings.filter((m) => m.status !== 'planned'));
  });
  const openActions = $derived(actions.filter((a) => a.status === 'open'));
  const templateName = (tid: string | null) => templates.find((x) => x.id === (tid ?? defaultTemplate))?.name ?? t('Standard');
  const listening = $derived(isListening(live.s) || live.s.state === 'processing');

  // Past meetings of the project: those loaded, or the project list's count while older pages are
  // not loaded yet.
  const pastCount = $derived.by(() => {
    const loaded = meetings.filter((m) => m.status !== 'planned').length;
    return meetingsMore ? Math.max(loaded, projects.list.find((p) => p.id === id)?.meeting_count ?? 0) : loaded;
  });
  // The only count in a tab's label: the combined tabs give theirs in their section headings.
  const counts = $derived({ meetings: pastCount ? String(pastCount) : '' } as Record<string, string>);

  let guideOpen = $state(false);
  let guide = $state<Record<string, string>>({});
  const noContext = $derived(!!project && !project.context.trim() && !contextText.trim());
  async function applyGuide() {
    const lines = GUIDE.filter((g) => guide[g.key]?.trim()).map((g) => `${t(g.label)} : ${guide[g.key].trim()}`);
    if (!lines.length) return;
    const before = contextText.trim();
    // Reset first: the questions may be opened again while the save is on its way.
    guide = {};
    guideOpen = false;
    contextText = (before ? `${before}\n\n` : '') + lines.join('\n');
    contextDirty = true;
    await save({ context: contextText });
  }

  // Saves are sent one at a time, each built on the previous answer: an older one can never
  // land after a newer one and undo it.
  let saveQueue: Promise<void> = Promise.resolve();
  function save(patch: { name?: string; context?: string; template?: string | null; language?: string | null } = {}): Promise<void> {
    clearTimeout(contextTimer);
    const run = saveQueue.then(() => saveNow(patch));
    saveQueue = run;
    return run;
  }

  async function saveNow(patch: { name?: string; context?: string; template?: string | null; language?: string | null }) {
    if (!project) return;
    const name = patch.name ?? project.name;
    const context = patch.context ?? contextText;
    const template = patch.template === undefined ? project.template : patch.template;
    const language = patch.language === undefined ? (project.language ?? null) : patch.language;
    if (name === project.name && context.trim() === project.context && template === project.template && language === (project.language ?? null)) {
      // Nothing to save: the text is the saved one again, reloads may refresh it.
      contextDirty = false;
      return;
    }
    try {
      project = await api.updateProject(id, name, context, template, language);
      // Text typed while the save was on its way stays (it is saved after the next pause).
      if (contextText.trim() === context.trim()) {
        // The field being typed in keeps its text as is (a trailing space, for instance).
        if (document.activeElement?.id !== `pctx-${id}`) contextText = project.context;
        contextDirty = false;
      }
      await loadProjects();
    } catch (e) {
      toastError(e);
    }
  }

  // Base context: saved once the user pauses typing, on leaving the field, and when the page
  // goes away (a shortcut or a route change can remove the field without a blur).
  let contextTimer: ReturnType<typeof setTimeout> | undefined;
  function contextInput() {
    contextDirty = true;
    clearTimeout(contextTimer);
    contextTimer = setTimeout(() => void save(), 1000);
  }
  onDestroy(() => {
    if (contextDirty) void save();
  });

  // Installed agents, read once the settings are shown (detection runs the CLIs). Not keyed
  // on an empty list: with no installed agent the answer stays [] (issue #451). A failure lets
  // the next opening of the tab ask again.
  let agentsAsked = false;
  $effect(() => {
    if (tab !== 'context' || agentsAsked) return;
    agentsAsked = true;
    api
      .detectAgents()
      .then((l) => (detectedAgents = l))
      .catch(() => (agentsAsked = false));
  });
  const emptyTier = (): AgentTier => ({ agent: '', model: '', effort: '' });
  const tiersOf = (a: AgentTiers | null | undefined): AgentTiers => ({
    search: { ...emptyTier(), ...a?.search },
    summary: { ...emptyTier(), ...a?.summary },
    quick: { ...emptyTier(), ...a?.quick },
  });
  const projectTiers = (): AgentTiers => tiersOf(project?.agent);
  function effortsOf(tier: AgentTier): string[] {
    return agentsList.find((a) => a.id === (tier.agent || defaultAgent))?.efforts ?? [];
  }
  function setTier(use: keyof AgentTiers, patch: Partial<AgentTier>) {
    const tiers = tiersOf(latest().agent);
    // Another agent: its model and effort start blank (those of the previous one do not apply).
    tiers[use] = patch.agent !== undefined ? { agent: patch.agent, model: '', effort: '' } : { ...tiers[use], ...patch };
    saveSettings({ agent: tiers });
  }

  function currentSettings(): ProjectSettings {
    return {
      agent: project?.agent ?? null,
      repoIds: project?.repo_ids ?? null,
      connectors: project?.connectors ?? null,
      correlation: project?.correlation ?? null,
      confidential: !!project?.confidential,
      retentionDays: project?.retention_days ?? null,
    };
  }

  // Changes are sent one at a time, in order, each built on the previous one: two saves in
  // flight could otherwise come back in another order and the older would undo the newer.
  let draft: ProjectSettings | null = null;
  let queue: Promise<void> = Promise.resolve();
  /** Settings as the user last set them (what is being saved), else as saved. */
  const latest = (): ProjectSettings => draft ?? currentSettings();

  async function saveSettings(patch: Partial<ProjectSettings>) {
    if (!project) return;
    if (patch.confidential && !latest().confidential) {
      const ok = await confirmDialog({
        title: t('Rendre le projet confidentiel ?'),
        message: t('Ses réunions deviennent confidentielles : aucun appel à une IA qui quitte l’ordinateur (ni vérification avec le code et les outils, ni demande ; un compte rendu par l’IA locale seulement), et elles restent confidentielles si vous changez d’avis.'),
        confirm: t('Rendre confidentiel'),
      });
      if (!ok) return;
    }
    // A plain copy: the saved project is reactive state, which neither IPC nor the fake backend
    // should receive as is.
    const next: ProjectSettings = $state.snapshot({ ...latest(), ...patch });
    draft = next;
    saveSeq++;
    const run = queue.then(async () => {
      try {
        project = await api.setProjectSettings(id, next);
      } catch (e) {
        toastError(e);
      } finally {
        if (draft === next) draft = null;
      }
    });
    queue = run;
    await run;
    if (!draft) await loadProjects();
  }

  /**
   * Saves a change made with a checkbox or radio, then makes it show the settings again. Svelte
   * writes `checked` only when the saved value changes: after a cancelled confirmation or a failed
   * save, the box would keep the state the user clicked. `on` reads the box's state from settings.
   */
  async function saveCheck(e: Event, patch: Partial<ProjectSettings>, on: (s: ProjectSettings) => boolean) {
    const input = e.currentTarget as HTMLInputElement;
    await saveSettings(patch);
    const shown = on(latest());
    if (input.type === 'radio' && !shown) {
      // Each choice here is a pair: the other radio is the one to check again.
      const other = [...document.getElementsByName(input.name)].find((r) => r !== input);
      if (other instanceof HTMLInputElement) other.checked = true;
    } else {
      input.checked = shown;
    }
  }

  async function rename() {
    if (!project) return;
    const name = await promptDialog({ title: t('Renommer le projet'), value: project.name, placeholder: t('Nom du projet') });
    if (name === null || !name.trim()) return;
    await save({ name: name.trim() });
  }

  async function toggleArchived() {
    if (!project || !(await setArchived(project, !project.archived))) return;
    await load();
    await loadProjects();
  }

  async function remove(withMeetings: boolean) {
    if (!project) return;
    const n = pastCount + planned.length;
    // Its notes outside meetings are never deleted with it: they lose their project.
    const notesKept = notesTotal ? ` ${tn(notesTotal, 'Sa note reste dans Khairan, sans projet.', 'Ses {n} notes restent dans Khairan, sans projet.')}` : '';
    const ok = await confirmDialog(
      withMeetings
        ? {
            title: t('Supprimer le projet et ses réunions ?'),
            message: `${t('« {name} », son contexte et ses documents seront supprimés définitivement.', { name: project.name })} ${tn(n, 'Sa réunion ira dans la corbeille pendant 30 jours ; restaurée, elle reviendra sans projet. Ses demandes et son compte rendu en cours sont abandonnés.', 'Ses {n} réunions iront dans la corbeille pendant 30 jours ; restaurées, elles reviendront sans projet. Les demandes et les comptes rendus en cours sont abandonnés.')}${notesKept}`,
            confirm: t('Supprimer le projet'),
            danger: true,
          }
        : {
            title: t('Supprimer ce projet ?'),
            message: (n
              ? tn(n, 'Sa réunion reste dans Khairan, sans projet. Le contexte et les documents du projet sont supprimés.', 'Ses {n} réunions restent dans Khairan, sans projet. Le contexte et les documents du projet sont supprimés.')
              : t('Le contexte et les documents du projet sont supprimés.')) + notesKept,
            confirm: t('Supprimer le projet'),
            danger: true,
          },
    );
    if (!ok) return;
    try {
      await api.deleteProject(id, withMeetings, withMeetings);
      await loadProjects();
      toast(t('Projet supprimé.'));
      if (openedId('projects') === String(id)) navigate('/projects');
    } catch (e) {
      toastError(e);
    }
  }

  async function exportTemplate() {
    if (!project) return;
    try {
      const toml = await api.exportProject(id);
      const file = `${slug(project.name, t('projet'))}.toml`;
      downloadText(file, toml, 'application/toml');
      toast(t('Modèle exporté : contexte, format, langue, vérification avec le code et agent, sans dépôts, connecteurs ni documents.'));
    } catch (e) {
      toastError(e);
    }
  }

  // Merge into another project: chosen in the header, then confirmed.
  let mergeInto = $state<string | null>(null);
  const mergeTargets = $derived(projects.list.filter((p) => p.id !== id && !p.archived));
  async function merge() {
    const target = mergeTargets.find((p) => String(p.id) === mergeInto);
    if (!project || !target) return;
    const ok = await confirmDialog({
      title: t('Fusionner dans « {name} » ?', { name: target.name }),
      message: t('Les réunions de « {from} », leurs actions et décisions, ses documents et son contexte de base passent dans « {into} », qui garde ses réglages. « {from} » est ensuite supprimé.', { from: project.name, into: target.name }),
      confirm: t('Fusionner'),
    });
    if (!ok) return;
    try {
      await api.mergeProjects(id, target.id);
      await loadProjects();
      mergeInto = null;
      toast(t('Projets fusionnés.'));
      if (openedId('projects') === String(id)) navigate(`/projects/${target.id}`);
    } catch (e) {
      toastError(e);
    }
  }

  async function unlinkSeries(s: string) {
    try {
      await api.unlinkCalendarSeries(s);
      await load();
    } catch (e) {
      toastError(e);
    }
  }

  const menuItems: MenuItem[] = $derived([
    { label: t('Renommer'), icon: 'pencil', action: rename },
    { label: project?.archived ? t('Désarchiver') : t('Archiver'), icon: 'download', action: toggleArchived },
    { label: t('Exporter en Markdown'), icon: 'download', action: () => (project ? exportProjectMarkdown(project) : undefined) },
    ...(mergeTargets.length ? [{ label: t('Fusionner dans un autre projet…'), icon: 'swap', action: () => { mergeInto = ''; } }] : []),
    { label: t('Exporter comme modèle'), icon: 'share', action: exportTemplate },
    ...(project ? [projectShareItem(project)] : []),
    { label: t('Supprimer le projet'), icon: 'trash', action: () => remove(false), separatorBefore: true, danger: true },
    { label: t('Supprimer le projet et ses réunions…'), icon: 'trash', action: () => remove(true), danger: true },
  ]);

  async function startHere() {
    try {
      await api.startMeeting(undefined, false, id);
      navigate('/live');
    } catch (e) {
      toastError(e);
    }
  }

  // The questions replace the step that was clicked: the focus goes to the first one.
  async function prepareContext() {
    setQuery({ tab: 'context' });
    await tick();
    document.querySelector<HTMLElement>('.guide textarea, .guide input')?.focus();
  }

  async function attached() {
    await load();
    await loadProjects();
  }

  async function detach(m: MeetingSummary) {
    try {
      await api.setMeetingProject(m.id, null);
      await load();
      await loadProjects();
    } catch (e) {
      toastError(e);
    }
  }

  // A project job is in progress while the core says so (it survives leaving the page), and
  // while the command that queues it has not answered yet. The core tells when it ends
  // (`steno://meetings`), success or failure: no timer.
  const inProgress = (job: ProjectJob | null | undefined) => job?.state === 'pending' || job?.state === 'running';
  async function startJob(queue: () => Promise<unknown>, setStarting: (on: boolean) => void): Promise<boolean> {
    setStarting(true);
    try {
      await queue();
      await load();
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      setStarting(false);
    }
  }

  // Project status written by the agent, rewritten after each new summary once asked for.
  let startingStatus = $state(false);
  const refreshing = $derived(startingStatus || inProgress(project?.status_job));
  async function refreshStatus() {
    await startJob(() => api.refreshProjectStatus(id), (on) => (startingStatus = on));
  }
  async function applyProposal() {
    const shown = project?.status?.context_proposal;
    if (!shown) return;
    try {
      project = await api.applyContextProposal(id, shown);
      contextText = project.context;
      toast(t('Contexte de base mis à jour.'));
    } catch (e) {
      toastError(e);
    }
  }
  async function dismissProposal() {
    try {
      await api.dismissContextProposal(id);
      if (project?.status) project.status.context_proposal = null;
    } catch (e) {
      toastError(e);
    }
  }

  // Check of the open actions by the agent (read-only): a suggestion per action, which the
  // user confirms (« Marquer faite ») or dismisses. Khairan never closes an action by itself.
  let startingCheck = $state(false);
  const checking = $derived(startingCheck || inProgress(project?.check_job));
  async function checkActions() {
    if (await startJob(() => api.checkProjectActions(id), (on) => (startingCheck = on))) {
      toast(t('L’agent vérifie les actions en attente, en lecture seule. Ses propositions s’affichent ici.'));
    }
  }
  const corrections = new Corrections(() => load());
  let actionsView: ReturnType<typeof ProjectActions> | undefined = $state();
  onMount(() =>
    onActionUndone(async (aid) => {
      await load();
      await actionsView?.focusAction(aid);
    }),
  );

  async function addFiles(list: FileList | null) {
    if (!list?.length || !project) return;
    for (const f of Array.from(list)) {
      uploading++;
      try {
        const added: ProjectFile = await api.addProjectFile(id, f);
        project.files.push(added);
        project.doc_chars += added.chars;
      } catch (e) {
        toastError(e);
      } finally {
        uploading--;
      }
    }
  }

  async function removeFile(f: ProjectFile) {
    if (!project) return;
    try {
      await api.deleteProjectFile(f.id);
      project.files = project.files.filter((x) => x.id !== f.id);
      project.doc_chars -= f.chars;
    } catch (e) {
      toastError(e);
    }
  }

  function tabKey(e: KeyboardEvent) {
    const i = TABS.findIndex((x) => x.id === tab);
    let j = -1;
    if (e.key === 'ArrowRight') j = (i + 1) % TABS.length;
    else if (e.key === 'ArrowLeft') j = (i - 1 + TABS.length) % TABS.length;
    if (j < 0) return;
    e.preventDefault();
    setQuery({ tab: TABS[j].id });
    document.getElementById(`ptab-${TABS[j].id}`)?.focus();
  }

  // An address of a second section (an old tab's) scrolls to its heading, once what is above it
  // has been read.
  const target = $derived(LOWER_SECTIONS.includes(section) && project && (section !== 'extracts' || notesRead) ? section : null);
  $effect(() => {
    const s = target;
    if (!s) return;
    void tick().then(() => {
      const heading = document.getElementById(`psec-${s}`);
      heading?.scrollIntoView?.({ block: 'start' });
      heading?.focus({ preventScroll: true });
    });
  });

  // The tabs keep one line and scroll when the panel is too narrow for them (#1248), with an arrow
  // on each side where some are cut off: a mouse without a horizontal wheel needs one.
  let tabList: HTMLElement | undefined = $state();
  let tabsBefore = $state(false);
  let tabsAfter = $state(false);
  function measureTabs() {
    if (!tabList) return;
    const { scrollLeft, scrollWidth, clientWidth } = tabList;
    tabsBefore = scrollLeft > 1;
    tabsAfter = scrollLeft + clientWidth < scrollWidth - 1;
  }
  function scrollTabs(direction: 1 | -1) {
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    tabList?.scrollBy({ left: direction * tabList.clientWidth * 0.7, behavior: still ? 'auto' : 'smooth' });
  }
  $effect(() => {
    if (!tabList || typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(measureTabs);
    observer.observe(tabList);
    return () => observer.disconnect();
  });
  $effect(() => {
    // The counts widen the tabs; the selected one is brought into view (link to `?tab=`).
    void counts;
    const selected = tabList?.querySelector<HTMLElement>(`#ptab-${tab}`);
    selected?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    measureTabs();
  });
</script>

{#if error}
  <div class="empty full">
    <Icon name="warn" size={28} />
    <h2>{error}</h2>
    <a class="btn" href={href('/projects')}>{t('Retour à la liste')}</a>
  </div>
{:else if project}
  <div class="detail">
    <header class="dhead">
      <div class="row titlerow">
        <h1 class="grow">{project.name}</h1>
        <div class="row tools">
          {#if !project.archived}
            <button class="btn sm" onclick={startHere} disabled={listening} title={listening ? t('Une réunion est déjà en cours') : t('Démarrer l’écoute dans ce projet')}>
              <Icon name="play" size={12} stroke={2} />{t('Démarrer l’écoute')}
            </button>
          {/if}
          <Menu icon="dots" items={menuItems} title={t('Actions du projet')} />
        </div>
      </div>
      {#if mergeInto !== null}
        <div class="row mergebar">
          <select class="input" bind:value={mergeInto} aria-label={t('Projet dans lequel fusionner')}>
            <option value="" disabled>{t('Fusionner dans…')}</option>
            {#each mergeTargets as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
          </select>
          <button class="btn sm primary" onclick={merge} disabled={!mergeInto}>{t('Fusionner')}</button>
          <button class="btn sm ghost" onclick={() => (mergeInto = null)}>{t('Annuler')}</button>
        </div>
      {/if}
      <div class="row meta wrap">
        <!-- Decides what may be sent to an AI for all the project holds (#1424). -->
        {#if project.confidential}<span class="badge"><Icon name="lock" size={11} />{t('Confidentiel')}</span>{/if}
        <span class="mi"><Icon name="meetings" size={13} />{tn(counts.meetings ? Number(counts.meetings) : 0, '{n} réunion', '{n} réunions')}</span>
        {#if openActions.length}<span class="mi"><Icon name="actions" size={13} />{tn(openActions.length, '{n} action en attente', '{n} actions en attente')}</span>{/if}
        <span class="mi"><Icon name="note" size={13} />{t('Format : {name}', { name: templateName(project.template) })}</span>
        {#if project.language}<span class="mi"><Icon name="mic" size={13} />{t('Langue : {name}', { name: languageName(project.language) })}</span>{/if}
        {#if project.archived}<span class="badge">{t('Archivé')}</span>{/if}
      </div>
      <div class="tabbar">
      <div class="tabs" role="tablist" aria-label={t('Sections du projet')} tabindex="-1" onkeydown={tabKey} onscroll={measureTabs} bind:this={tabList}>
        {#each TABS as tb (tb.id)}
          <button id="ptab-{tb.id}" role="tab" aria-selected={tab === tb.id} aria-controls="ppanel" tabindex={tab === tb.id ? 0 : -1} onclick={() => setQuery({ tab: tb.id })}>
            {t(tb.label)}{#if counts[tb.id]}<span class="cnt">{counts[tb.id]}</span>{/if}
          </button>
        {/each}
      </div>
      <!-- Out of the Tab order: the arrow keys already reach every tab. -->
      {#if tabsBefore}<button class="more before" tabindex="-1" onclick={() => scrollTabs(-1)} title={t('Sections précédentes')} aria-label={t('Sections précédentes')}><Icon name="chevron" size={14} stroke={2} /></button>{/if}
      {#if tabsAfter}<button class="more after" tabindex="-1" onclick={() => scrollTabs(1)} title={t('Sections suivantes')} aria-label={t('Sections suivantes')}><Icon name="chevron" size={14} stroke={2} /></button>{/if}
      </div>
    </header>

    {#key tab}<div class="panel scroll" id="ppanel" role="tabpanel" aria-labelledby="ptab-{tab}">
      {#if tab === 'overview'}
        <ProjectOverview {id} {project} {meetings} {planned} {actions} {decisions} {notesTotal} {listening} {someUnassigned} {noContext} {refreshing} {refreshStatus} {sending} {proposal}
          hasReports={reports.length > 0} bind:question bind:answer ask={askProject} onstart={startHere} onattach={() => (picking = true)} onprepare={prepareContext} />
      {:else if tab === 'meetings'}
        <ProjectMeetings {project} {meetings} {planned} {groups} {loadingMore} {loadOlder} {detach} {someUnassigned} {reports}
          more={meetingsMore} onattach={() => (picking = true)} showAll={section === 'reports'} onshowall={(on) => setQuery({ tab: on ? 'reports' : 'meetings' })} />
      {:else if tab === 'notes'}
        <section aria-labelledby="psec-notes">
          {@render heading('notes', t('Notes'), notesTotal)}
          <ProjectNotes {id} notes={memos} pinned={pinnedMemos} archived={project.archived} more={notesNext !== null} loading={loadingNotes} onmore={loadOlderNotes} />
        </section>
        <section class="lower" aria-labelledby="psec-extracts">
          {@render heading('extracts', t('Extraits'), extracts.length)}
          {#if extracts.length}
            <ExtractList {extracts} showMeeting audioOf={(mid) => extractAudio[mid] ?? null} onchanged={load} />
          {:else}
            <div class="empty"><Icon name="flag" size={24} stroke={1.5} /><p>{t('Aucun extrait dans ce projet.')}</p>
              <p class="small faint">{t('Dans la transcription d’une réunion, « Choisir un passage » garde des phrases comme extrait ; un moment marqué aussi, depuis les notes.')}</p></div>
          {/if}
        </section>
        <!-- Read on its own: below both, so that it never moves a section. -->
        <div class="cited"><Backlinks kind="project" target={String(id)} /></div>
      {:else if tab === 'actions'}
        <section aria-labelledby="psec-actions">
          {@render heading('actions', t('Actions'), openActions.length)}
          <ProjectActions bind:this={actionsView} {project} {actions} {corrections} {checking} {checkActions} reload={load} bind:actionStatus />
        </section>
        <section class="lower" aria-labelledby="psec-decisions">
          {@render heading('decisions', t('Décisions'), decisions.length)}
          <ProjectDecisions {decisions} {meetings} {corrections} />
        </section>
      {:else}
        <section aria-labelledby="psec-context">
          {@render heading('context', t('Contexte'))}
          {@render proposal()}
          <ProjectContext {id} {project} {guide} {noContext} {templates} {templateName} {uploading} {contextInput} {save} {applyGuide} {addFiles} {removeFile}
            bind:contextText bind:guideOpen onclosequestions={() => { guideOpen = false; guide = {}; }} />
        </section>
        <section class="lower" aria-labelledby="psec-settings">
          {@render heading('settings', t('Réglages'))}
          <ProjectSettingsSection {id} {project} {repos} {connectors} {detectedAgents} {agentsList} {globalRetention} {retentionChoices}
            {projectTiers} {effortsOf} {setTier} {latest} {saveSettings} {saveCheck} {unlinkSeries} />
        </section>
      {/if}
    </div>{/key}
  </div>
{/if}

{#if picking}
  <AttachMeetingsDialog projectId={id} onclose={() => (picking = false)} ondone={attached} />
{/if}

{#snippet heading(name: string, label: string, count?: number)}
  <h2 class="sec" id="psec-{name}" tabindex="-1">{label}{#if count}{' '}<span class="cnt">{count}</span>{/if}</h2>
{/snippet}

{#snippet proposal()}
  {#if project?.status?.context_proposal}
    <section class="proposal" aria-label={t('Mise à jour du contexte de base proposée')}>
      <p class="ptitle"><Icon name="agent" size={13} />{t('L’agent propose de mettre à jour le contexte de base')}</p>
      <p class="ptext">{project.status.context_proposal}</p>
      <div class="row pacts">
        <button class="btn sm primary" onclick={applyProposal}>{t('Remplacer le contexte')}</button>
        <button class="btn sm ghost" onclick={dismissProposal}>{t('Écarter')}</button>
      </div>
    </section>
  {/if}
{/snippet}

<style>
  .detail { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .dhead { padding: 24px 24px 0; border-bottom: 1px solid var(--line); flex: none; }
  /* A narrow panel: the buttons go on their own line under the title, which wraps rather than being
     covered by them (issue #1251). The title takes its own width, not the 0 of `.grow`. */
  .titlerow { align-items: flex-start; gap: 12px; flex-wrap: wrap; }
  .titlerow h1 { flex: 1 1 auto; min-width: 0; overflow-wrap: anywhere; }
  .tools { gap: 4px; color: var(--text-2); flex: none; }
  .meta { gap: 6px 14px; margin-top: 8px; color: var(--text-2); font-size: 12.5px; }
  .mi { display: inline-flex; align-items: center; gap: 6px; }
  .mi :global(.icon) { color: var(--text-3); }
  .tabbar { position: relative; margin: 18px -6px 0; }
  /* The spare room is shared between the tabs: a wider font (Linux) still shows all five. */
  .tabs { display: flex; justify-content: space-between; gap: 4px; overflow-x: auto; scrollbar-width: none; scroll-padding-inline: 36px; }
  .tabs::-webkit-scrollbar { display: none; }
  .more { position: absolute; top: 0; bottom: 2px; width: 40px; padding: 0; border: 0; color: var(--text-2); cursor: pointer; display: flex; align-items: center; }
  .more:hover { color: var(--text); }
  .more.before { left: 0; background: linear-gradient(90deg, var(--surface) 60%, transparent); }
  .more.before :global(.icon) { transform: rotate(180deg); }
  .more.after { right: 0; justify-content: flex-end; background: linear-gradient(270deg, var(--surface) 60%, transparent); }
  .tabs button { position: relative; flex: none; white-space: nowrap; border: 0; background: none; height: 36px; padding: 0 2px 2px; font: inherit; font-size: 12.5px; font-weight: 500; color: var(--text-2); display: inline-flex; align-items: center; gap: 6px; }
  .tabs button:hover { color: var(--text); }
  .tabs button[aria-selected='true'] { color: var(--text); box-shadow: inset 0 -2px 0 var(--accent); }
  .cnt { min-width: 18px; height: 17px; padding: 0 5px; border-radius: var(--r-pill); background: var(--surface-2); font-size: var(--fs-micro); color: var(--text-2); font-weight: 600; display: inline-grid; place-items: center; }
  .tabs button[aria-selected='true'] .cnt { background: var(--accent-soft); color: var(--accent-text); }
  .panel { flex: 1; min-height: 0; padding: 20px 24px 48px; animation: appear var(--t) var(--ease); }
  @keyframes spin { to { transform: rotate(360deg); } }
  .empty.full { height: 100%; }
  .mergebar { gap: 8px; margin-top: 10px; }
  .mergebar .input { width: auto; height: 30px; font-size: 12.5px; }
  /* Narrow window (text zoomed in): the tabs go on two lines instead of out of the window. */
  @media (max-width: 680px) {
    .tabs { flex-wrap: wrap; justify-content: flex-start; }
  }
  .lower { margin-top: 28px; }
  .cited { margin-top: 18px; }
  .proposal { margin-bottom: 14px; padding: 12px 14px; border-radius: var(--radius-lg); background: var(--accent-soft); display: flex; flex-direction: column; gap: 8px; }
  .ptitle { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; color: var(--accent-text); font-size: 13px; }
  .ptext { white-space: pre-wrap; font-size: var(--fs-body); line-height: 1.45; }
  .pacts { gap: 6px; }
  .sec { font-size: var(--fs-h3); margin-bottom: 10px; scroll-margin-top: 12px; }
  .sec .cnt { vertical-align: 2px; }
</style>
