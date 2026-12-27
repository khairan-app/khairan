<script lang="ts">
  // The editor of a note outside meetings (#1081): title and body saved as the user types, tags,
  // project, confidentiality, and the `⋯` menu (export, copy, delete). The saving rules live in
  // `MemoAutosave` (`lib/memos.ts`): one queue for writes and reloads, a new note created at its
  // first character, never written empty, deleted when left emptied, never written over a change
  // made elsewhere (#1152: each save carries the revision it was made on).
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { attachToPlannedMeeting } from '../../lib/attachToMeeting';
  import { pickTemplateText, saveAsTemplate } from '../../lib/noteTemplates.svelte';
  import { api, isHttp, isTauri, MAX_DOCUMENT_BYTES, onEvent } from '../../lib/api';
  import { ApiError } from '../../lib/errors';
  import type {
    AwaitedFile,
    AssistActionItem,
    AssistLinkSuggestion,
    DictationStatus,
    LinkRef,
    Memo,
    AgentInfo,
    MemoAssist,
    MemoAssistAction,
    MemoFile,
    MemoRewrite,
    Settings,
    MemosChanged,
    MemoVersionReason,
  } from '../../lib/types';
  import { appendExtractedActions, applySelectedLinks, replaceAnchored } from '../../lib/assistDiff';
  import { capabilities } from '../../lib/capabilities.svelte';
  import { MEMO_MAX_BODY_BYTES, MEMO_NEAR_FULL_BYTES, MemoAutosave, memoFirstLine, memoLabel, type MemoField, type MemoMeta } from '../../lib/memos';
  import { confirmDialog, copyText, downloadText, slug, toast, toastError } from '../../lib/ui.svelte';
  import { navigate, openedId, setLeaveGuard, type Route } from '../../lib/router.svelte';
  import { noteHost } from '../../lib/editor/noteHost';
  import type { AttachmentHost } from '../../lib/editor/attachments';
  import { withFilesLast } from '../../lib/editor/filePlace';
  import type { ExtractEmbedHost } from '../../lib/editor/extractEmbeds';
  import { extractAudio } from '../../lib/extractAudio.svelte';
  import { extractRoute } from '../../lib/extracts';
  import { registerMemoDrop, type DropPoint } from '../../lib/memoDrop.svelte';
  import { copyNote, printNote } from '../../lib/noteExport';
  import { noteFiles } from '../../lib/noteFiles';
  import { announceMemoDeletion } from '../../lib/memoDeletion';
  import { fileMarkdown, refKey, scanExternalLinks, scanFileReferences, scanReferences, type ExternalLink } from '../../lib/references';
  import { RESOLVE_BATCH, citationNotice, retitle as retitleNote } from '../../lib/editor/references';
  import { shortDate, time } from '../../lib/format';
  import { i18n, t, tn } from '../../lib/i18n.svelte';
  import { pickable, projects } from '../../lib/projects.svelte';
  import { placeOptions } from '../../lib/memoFolders';
  import { memoFolders, useFolders } from '../../lib/memoFolders.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import Backlinks from '../../lib/components/Backlinks.svelte';
  import MemoAttachments from '../../lib/components/MemoAttachments.svelte';
  import Menu from '../../lib/components/Menu.svelte';
  import MemoTags from '../../lib/components/MemoTags.svelte';
  import NoteEditor from '../../lib/components/NoteEditor.svelte';
  import FormatBar from '../../lib/components/FormatBar.svelte';
  import type { AiGroup } from '../../lib/components/AiMenu.svelte';
  import { agentName, resolveTierAgent } from '../../lib/agents';
  import MemoAssistPanel from './MemoAssistPanel.svelte';
  import MemoHistory from './MemoHistory.svelte';
  import NoteFindBar from './NoteFindBar.svelte';
  import NoteOutline from './NoteOutline.svelte';
  import {
    countWordsAndChars,
    extractHeadings,
    findNoteMatches,
    noteFindShortcut,
    replaceAllNoteMatches,
    replaceNoteMatch,
    type MatchRange,
    type NoteHeading,
    type TextStats,
  } from '../../lib/editor/noteTools';
  import { composing } from '../../lib/composition';
  import { isMac } from '../../lib/platform';
  import type { EditorView } from '@codemirror/view';

  /**
   * `id`: the note, or `null` for a new one. Read once: a new note keeps this editor when its route
   * becomes `/notes/<id>` (`oncreated`), and another note gets another editor.
   */
  let {
    id,
    oncreated,
    project = null,
    folder = null,
    focusEnd = false,
    initialFind = '',
  }: {
    id: number | null;
    oncreated?: (id: number) => void;
    project?: number | null;
    /** A new note's folder (`/notes/new?folder=<id>`, #1221): its project comes with it. */
    folder?: number | null;
    focusEnd?: boolean;
    /** Query carried from global Search (`/notes/<id>?find=...`) to jump to the first match (#1174). */
    initialFind?: string;
  } = $props();
  const initialId = untrack(() => id);
  const initialFindQuery = untrack(() => initialFind.trim());

  let title = $state('');
  /**
   * The body the editor starts with (read once by `NoteEditor`). The text being typed lives in the
   * editor only: [`bodyText`] copies it when it is needed, never at every key.
   */
  let initialBody = $state('');
  /** The note as last stored (tags, project, confidentiality); `null` before a new note exists. */
  let memo = $state<MemoMeta | null>(null);
  let missing = $state(false);
  /** Why the note could not be read (not « not found »: the core answered with an error). */
  let loadError = $state<string | null>(null);
  /** The note was deleted elsewhere while open here: its text as shown then, to create it again. */
  let deletedText = $state<{ title: string; body: string } | null>(null);
  /** Why the text shown is not saved, while writes fail (kept, and tried again: #1149). */
  let unsaved = $state<string | null>(null);
  /** The note changed elsewhere: the text shown is not saved until the user chooses (#1152). */
  let conflict = $state(false);
  /** The body's size in bytes when it nears the limit, `null` otherwise. */
  let bodyBytes = $state<number | null>(null);
  // A new note's project and confidentiality, chosen before it exists: sent with its creation.
  // `project` (from `/notes/new?project=<id>`) counts only for an active project we know: a stale
  // or pasted id would make the core refuse the note. It applies once the projects are loaded.
  let chosenProject = $state<number | null | undefined>(undefined);
  // `folder` (from `/notes/new?folder=<id>`) counts only for a folder the tree knows, in an active
  // project or in none: it gives the note its project.
  let chosenFolder = $state<number | null | undefined>(undefined);
  const wantedFolder = $derived.by(() => {
    const f = folder === null ? undefined : memoFolders.tree.folders.find((x) => x.id === folder);
    if (!f) return null;
    return f.project_id === null || projects.list.some((p) => p.id === f.project_id && !p.archived) ? f : null;
  });
  const wantedProject = $derived(
    wantedFolder ? wantedFolder.project_id : project !== null && projects.list.some((p) => p.id === project && !p.archived) ? project : null,
  );
  const draftProject = $derived(chosenProject !== undefined ? chosenProject : wantedProject);
  const draftFolder = $derived(chosenFolder !== undefined ? chosenFolder : chosenProject !== undefined ? null : (wantedFolder?.id ?? null));
  let draftConfidential = $state(false);
  let titleField: HTMLTextAreaElement | undefined = $state();
  let bodyEditor: NoteEditor | undefined = $state();
  let bodyView = $state<EditorView | null>(null);
  let fileInput: HTMLInputElement | undefined = $state();
  let files = $state<MemoFile[]>([]);
  /** Those still on another device; `null` while they are not known. */
  let awaited = $state.raw<AwaitedFile[] | null>(null);
  let externalLinks = $state<ExternalLink[]>([]);
  let draggingOver = $state(false);
  /** Global dictation state observed by this editor, plus the dictation id started from here. */
  let dictation = $state<DictationStatus>({ id: null, state: 'idle', memo_id: null, text: null, confidential: false, error: null, level: null });
  let myDictationId = $state<string | null>(null);
  let dictationNotice = $state<{ kind: 'info' | 'error'; text: string } | null>(null);
  let startingDictation = $state(false);
  /** Waiting AI rewrite proposal and in-flight rewrite flag (#1084). */
  let rewrite = $state<MemoRewrite | null>(null);
  let rewritePending = $state(false);
  let startingRewrite = $state(false);
  /** Waiting remote agent assist proposal and in-flight assist flag (#1101). */
  let assist = $state<MemoAssist | null>(null);
  let assistPending = $state(false);
  let startingAssist = $state(false);
  /** Find & replace, heading outline, and word/character count (#1174). */
  let findBar: NoteFindBar | undefined = $state();
  let findOpen = $state(false);
  let findQuery = $state('');
  let findReplacement = $state('');
  let findMatchCase = $state(false);
  let findShowReplace = $state(false);
  // Raw (not deeply reactive): a large note can hold thousands of matches or headings, which are
  // only ever replaced as a whole.
  let findMatches = $state.raw<MatchRange[]>([]);
  /** The counter stopped at `FIND_LIMIT` matches: more are in the note. */
  let findCapped = $state(false);
  let findActive = $state(-1);
  let outlineOpen = $state(false);
  /** The note's earlier texts (#1168). */
  let historyOpen = $state(false);
  let headings = $state.raw<NoteHeading[]>([]);
  let docStats = $state<TextStats>({ words: 0, chars: 0 });
  let selStats = $state<TextStats | null>(null);
  let hasBody = $state(false);
  let destroyed = false;
  /** The body editor, kept past `bind:this`, which forgets it as the page goes: the note is saved after that. */
  let keptEditor: NoteEditor | undefined;
  const editorNow = () => bodyEditor ?? keptEditor;
  /** The text once files were written in it after the editor was gone ([`storeFiles`]). */
  let leftBody: string | null = null;
  /** The body's text: copied for a save, the label, an export or the confidentiality notice. */
  const bodyText = () => leftBody ?? editorNow()?.getValue() ?? initialBody;

  /**
   * The `writeId`s of this editor's saves: their `steno://memos` is its own write, not read back.
   * Random, so that another window's editor never picks the same; the last few are enough (#1125).
   */
  const ownWrites = new Set<number>();
  function ownWrite(): number {
    const id = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
    ownWrites.add(id);
    if (ownWrites.size > 16) ownWrites.delete(ownWrites.values().next().value as number);
    return id;
  }

  /**
   * What the next body saved is, when the user did not type it: the text it replaces is then always
   * kept in the note's history (#1168). Until a save carries it.
   */
  let replacing: MemoVersionReason | undefined;
  async function update(memoId: number, patch: { title?: string; body?: string }, baseRevision?: number) {
    const why = patch.body === undefined ? undefined : replacing;
    const m = await api.updateMemo(memoId, { ...patch, baseRevision, writeId: ownWrite(), ...(why ? { replacing: why } : {}) });
    if (why) replacing = undefined;
    return m;
  }

  /**
   * Replaces the whole text by `text`, as one undoable edit, then saves it. What was typed must be
   * saved before `text` is made from it ([`MemoAutosave.save`]): the history gets it whole.
   */
  async function replaceText(text: string, why: MemoVersionReason) {
    replacing = why;
    bodyEditor?.applyRewrite(text);
    await saver.save();
    // Written, or nothing to write (the same text): what is typed next is typed.
    if (!saver.failing) replacing = undefined;
  }

  const saver = new MemoAutosave(
    {
      read: () => ({ title, body: bodyText() }),
      size: () => editorNow()?.length() ?? initialBody.length,
      // A folder gives the core the note's project: the project is then not sent apart.
      create: (text) =>
        api.createMemo({
          ...text,
          ...(draftFolder !== null ? { folderId: draftFolder } : { projectId: draftProject }),
          confidential: draftConfidential,
          writeId: ownWrite(),
        }),
      update,
      get: (memoId) => api.getMemo(memoId),
      remove: (memoId) => api.deleteMemo(memoId),
      stored: (m, created, fields) => {
        memo = m;
        if (created && !destroyed) oncreated?.(m.id);
        // A new body may cite, or stop citing, something confidential.
        if (fields.includes('body')) void explainConfidential();
      },
      failed: toastError,
      unsaved: (e) => (unsaved = e === null ? null : e instanceof Error ? e.message : String(e)),
      bytes: (n) => (bodyBytes = n),
      conflict: (on) => (conflict = on),
      show: (body) => setBody(body),
      hasFiles: () => files.length > 0 || !!awaited?.length,
    },
    { creates: initialId === null },
  );
  const fullPercent = $derived(bodyBytes !== null && bodyBytes >= MEMO_NEAR_FULL_BYTES ? Math.min(999, Math.floor((bodyBytes * 100) / MEMO_MAX_BODY_BYTES)) : null);

  /**
   * Leaving while the text is not saved: one more try, then the user chooses between staying and
   * losing what was not saved. Going on to this same note (a new note getting its address) is not
   * leaving it. In a conflict there is nothing to try: the user chooses at once.
   */
  function leaving(next: Route): boolean | Promise<boolean> {
    if (saver.id !== null && next.parts[0] === 'notes' && next.parts[1] === String(saver.id)) return true;
    if (saver.conflicted) {
      return confirmDialog({
        title: t('Quitter sans enregistrer ?'),
        message: t('Cette note a été modifiée ailleurs : ce que vous avez écrit ici n’est pas enregistré et sera perdu.'),
        confirm: t('Quitter sans enregistrer'),
        danger: true,
      });
    }
    if (!saver.failing) return true;
    return saver.save().then(
      () =>
        !saver.failing ||
        confirmDialog({
          title: t('Quitter sans enregistrer ?'),
          message: t('La note n’a pas pu être enregistrée : ce qui a été écrit depuis le dernier enregistrement sera perdu.'),
          confirm: t('Quitter sans enregistrer'),
          danger: true,
        }),
    );
  }

  const isConfidentialProject = (pid: number | null) => pid !== null && !!projects.list.find((p) => p.id === pid)?.confidential;
  const projectId = $derived(memo ? memo.project_id : draftProject);
  /** The note's folder (#1221); `null` at its project's root. */
  const folderId = $derived(memo ? (memo.folder_id ?? null) : draftFolder);
  /** The folders of the note's project, depth first, for the folder picker. */
  const folderChoices = $derived(placeOptions(memoFolders.tree, projects.list, null, projectId).filter((o) => o.projectId === projectId && o.folderId !== null));
  const lockedByProject = $derived(isConfidentialProject(projectId));
  const confidential = $derived(lockedByProject || (memo ? memo.confidential : draftConfidential));
  const loaded = $derived(initialId === null || memo !== null);

  async function load() {
    if (initialId === null) return;
    loadError = null;
    let m: Memo | null;
    // Asked with the text: a note shows with its images in their places.
    const asked = filesOf(initialId);
    try {
      m = await api.getMemo(initialId);
    } catch (e) {
      loadError = String(e);
      return;
    }
    if (!m) {
      missing = true;
      return;
    }
    memo = m;
    title = m.title;
    initialBody = m.body;
    hasBody = m.body.trim().length > 0;
    rewrite = m.rewrite ?? null;
    rewritePending = !!m.rewrite_pending;
    assist = m.assist ?? null;
    assistPending = !!m.assist_pending;
    saver.loaded(m);
    syncDerivedTools(m.body);
    void loadFiles(m.id, asked);
  }

  let rewriteRun = 0;
  async function refreshRewrite(memoId: number) {
    const run = ++rewriteRun;
    try {
      const m = await api.getMemo(memoId);
      if (run !== rewriteRun || destroyed || saver.id !== memoId || !m) return;
      rewrite = m.rewrite ?? null;
      rewritePending = !!m.rewrite_pending;
      assist = m.assist ?? null;
      assistPending = !!m.assist_pending;
    } catch {
      // Kept as it was; next event retries.
    }
  }

  /** `null` when they could not be read: kept as they were, and the next change asks again. */
  const filesOf = (memoId: number) => noteFiles(memoId).catch(() => null);
  let filesRun = 0;
  async function loadFiles(memoId: number, asked = filesOf(memoId)) {
    const run = ++filesRun;
    const read = await asked;
    if (read && run === filesRun && !destroyed && saver.id === memoId) ({ files, awaited } = read);
  }

  let toolsTimer: ReturnType<typeof setTimeout> | undefined;
  let toolsStepTimer: ReturnType<typeof setTimeout> | undefined;
  let toolsRun = 0;

  function syncDerivedTools(text: string) {
    clearTimeout(toolsStepTimer);
    externalLinks = scanExternalLinks(text);
    headings = extractHeadings(text);
    if (headings.length === 0) outlineOpen = false;
    docStats = countWordsAndChars(text);
  }

  /**
   * Waiting time before rescanning the whole note after a key press: longer for a large note, so
   * typing in it (with pauses between keys) does not rescan up to 1 MiB after almost every key.
   */
  function scanDelay(base: number): number {
    const len = editorNow()?.length() ?? initialBody.length;
    return len > 400_000 ? base * 4 : len > 100_000 ? base * 2 : base;
  }

  let linksTimer: ReturnType<typeof setTimeout> | undefined;
  function refreshLinksSoon() {
    clearTimeout(linksTimer);
    clearTimeout(toolsTimer);
    clearTimeout(toolsStepTimer);
    // Keep external-link scanning, heading extraction and word counting in separate short tasks
    // so a 1 MiB note never triggers a >50 ms longtask while typing (#1111, #1174).
    const run = ++toolsRun;
    linksTimer = setTimeout(() => {
      if (destroyed || run !== toolsRun) return;
      const text = bodyText();
      externalLinks = scanExternalLinks(text);
      toolsTimer = setTimeout(() => {
        if (destroyed || run !== toolsRun) return;
        headings = extractHeadings(text);
        if (headings.length === 0) outlineOpen = false;
        toolsStepTimer = setTimeout(() => {
          if (destroyed || run !== toolsRun) return;
          docStats = countWordsAndChars(text);
        }, 0);
      }, 0);
    }, scanDelay(300));
  }

  /** Most matches counted and highlighted: past it the counter shows `+` (Replace all still replaces every one). */
  const FIND_LIMIT = 5_000;
  let findTimer: ReturnType<typeof setTimeout> | undefined;
  /** The refresh waiting since the note or the query changed, if any. */
  let findPending: 'first' | 'keep' | 'none' | null = null;
  function computeFind(jump: 'first' | 'keep' | 'none' = 'none') {
    clearTimeout(findTimer);
    findPending = null;
    if (!findOpen || !findQuery) {
      findMatches = [];
      findCapped = false;
      findActive = -1;
      bodyEditor?.setHighlights([], -1);
      return;
    }
    const matches = findNoteMatches(bodyText(), findQuery, { matchCase: findMatchCase, limit: FIND_LIMIT });
    findMatches = matches;
    findCapped = matches.length >= FIND_LIMIT;
    if (matches.length === 0) {
      findActive = -1;
      bodyEditor?.setHighlights([], -1);
      return;
    }
    if (jump === 'first') {
      findActive = 0;
    } else if (jump === 'keep') {
      findActive = findActive >= 0 && findActive < matches.length ? findActive : 0;
    } else {
      findActive = findActive >= 0 && findActive < matches.length ? findActive : 0;
    }
    bodyEditor?.setHighlights(matches, findActive);
    if (jump === 'first') {
      const m = matches[findActive];
      bodyEditor?.jumpTo(m.from, m.to, false);
    }
  }

  function refreshFindSoon(jump: 'first' | 'keep' | 'none' = 'keep') {
    clearTimeout(findTimer);
    findPending = findPending === 'first' ? 'first' : jump;
    findTimer = setTimeout(() => {
      if (!destroyed) computeFind(findPending ?? jump);
    }, scanDelay(120));
  }

  async function openFind(withReplace = false) {
    if (!findOpen) {
      const sel = bodyEditor?.getSelection() ?? '';
      if (sel && !sel.includes('\n') && sel.length <= 120) findQuery = sel;
    }
    findOpen = true;
    if (withReplace) findShowReplace = true;
    computeFind('keep');
    await tick();
    await findBar?.focusFind(true);
  }

  function closeFind() {
    clearTimeout(findTimer);
    findPending = null;
    findOpen = false;
    findMatches = [];
    findCapped = false;
    findActive = -1;
    bodyEditor?.setHighlights([], -1);
    bodyEditor?.focus();
  }

  function stepFind(delta: 1 | -1) {
    if (findPending === 'first') {
      // Enter right after typing the query: go to its first match.
      computeFind('first');
      return;
    }
    if (findPending || findMatches.length === 0) computeFind('keep');
    if (findMatches.length === 0) return;
    findActive = (findActive + delta + findMatches.length) % findMatches.length;
    bodyEditor?.setHighlights(findMatches, findActive);
    const m = findMatches[findActive];
    bodyEditor?.jumpTo(m.from, m.to, false);
  }

  function replaceOne() {
    if (!bodyView) return;
    // Matches refresh a moment after a key press: search again now so the replaced text is the
    // one highlighted, not where a match was before the last edit.
    computeFind(findPending === 'first' ? 'first' : 'keep');
    if (findMatches.length === 0) return;
    const idx = findActive >= 0 && findActive < findMatches.length ? findActive : 0;
    if (!replaceNoteMatch(bodyView, findMatches[idx], findReplacement)) {
      toast(t('Ce remplacement casserait un lien : il n’a pas été fait.'));
      return;
    }
    computeFind('keep');
    if (findMatches.length > 0 && findActive >= 0) {
      const next = findMatches[findActive];
      bodyEditor?.jumpTo(next.from, next.to, false);
    }
  }

  function replaceAll() {
    clearTimeout(findTimer);
    if (!bodyView || !findOpen || !findQuery) return;
    // Searched again now, without the counter's limit: every current match is replaced.
    const matches = findNoteMatches(bodyText(), findQuery, { matchCase: findMatchCase });
    if (matches.length === 0) {
      computeFind('none');
      return;
    }
    const { skipped } = replaceAllNoteMatches(bodyView, matches, findReplacement);
    computeFind('none');
    if (skipped > 0)
      toast(
        tn(
          skipped,
          '{n} occurrence laissée telle quelle pour ne pas casser un lien.',
          '{n} occurrences laissées telles quelles pour ne pas casser un lien.',
        ),
      );
  }

  let selTimer: ReturnType<typeof setTimeout> | undefined;
  function onEditorSelection(selected: string) {
    clearTimeout(selTimer);
    if (!selected) {
      selStats = null;
      return;
    }
    if (selected.length <= 4_000) {
      selStats = countWordsAndChars(selected);
    } else {
      selTimer = setTimeout(() => {
        if (!destroyed) selStats = countWordsAndChars(selected);
      }, 100);
    }
  }

  function bodyChanged() {
    dictationNotice = null;
    // Avoid copying a 1 MiB CodeMirror rope on every keystroke (#1111): only read the text when
    // the note is short; `refreshLinksSoon` reconciles whitespace-only large notes once typing stops.
    const len = editorNow()?.length() ?? initialBody.length;
    hasBody = len === 0 ? false : len > 256 ? true : bodyText().trim().length > 0;
    saver.typed();
    refreshLinksSoon();
    if (findOpen) refreshFindSoon('keep');
  }

  // Who reads the note for the « IA » menu (#1323). The core enforces it (`rewrite::target`,
  // `assist::target`); this only says it beforehand.
  let settings = $state.raw<Settings | null>(null);
  let agents = $state.raw<AgentInfo[]>([]);
  const readSettings = () => api.getSettings().then((s) => void (settings = s)).catch(() => {});
  // Looking for the agents starts every agent's command: once for this editor, then again only while
  // the note's agent is not known as installed, or when it changed.
  let detectedFor: string | null | undefined;
  let detecting = false;
  async function aiMenuOpened() {
    await readSettings();
    const agent = quickAgent;
    const known = agent === 'local' || !!agents.find((a) => a.id === agent)?.installed;
    if (detecting || (agent === detectedFor && known)) return;
    detecting = true;
    try {
      agents = (await api.detectAgents()) ?? [];
      detectedFor = agent;
    } catch {
      // Looked for again at the next opening.
      detectedFor = undefined;
    } finally {
      detecting = false;
    }
  }
  const projectAgent = $derived(projects.list.find((p) => p.id === projectId)?.agent?.quick.agent.trim() ?? '');
  const quickAgent = $derived(
    projectAgent ||
      (settings?.agent && resolveTierAgent(settings.agent.tiers?.quick, settings.agent.provider)) ||
      null,
  );
  function readBy(agent: string | null): AiGroup {
    if (!agent) return { blocked: false };
    const name = agentName(agent, agents);
    if (agents.find((a) => a.id === agent)?.installed === false) {
      return {
        blocked: true,
        line: projectAgent
          ? t('{agent} n’est pas installé : choisissez un autre agent IA dans les réglages du projet.', { agent: name })
          : t('{agent} n’est pas installé : choisissez un agent IA dans Réglages → Agent IA.', { agent: name }),
      };
    }
    return { blocked: false, line: t('Lu par {agent}, votre agent IA : le texte quitte cet ordinateur.', { agent: name }) };
  }
  const nothingToRead = (): AiGroup => ({ blocked: true, line: t('Écrivez du texte pour utiliser ces actions.') });
  const rewriteGroup = $derived.by<AiGroup>(() => {
    const local = confidential || quickAgent === 'local';
    if (local && !capabilities.local_ready) {
      return {
        blocked: true,
        line: confidential
          ? t('Installez un modèle local dans Réglages → Agent IA pour reformuler une note confidentielle.')
          : t('Installez un modèle local dans Réglages → Agent IA pour reformuler cette note.'),
      };
    }
    if (!hasBody) return nothingToRead();
    return local ? { blocked: false, line: t('Lu par l’IA locale, sur cet ordinateur.') } : readBy(quickAgent);
  });
  const assistGroup = $derived.by<AiGroup>(() => {
    if (confidential) {
      return { blocked: true, line: t('Note confidentielle : ces actions utilisent votre agent IA, qui ne la lit jamais.') };
    }
    if (capabilities.local_only || quickAgent === 'local') {
      return { blocked: true, line: t('Indisponible avec l’IA locale : choisissez un agent IA dans Réglages → Agent IA.') };
    }
    return hasBody ? readBy(quickAgent) : nothingToRead();
  });
  const aiPending = $derived(startingRewrite || rewritePending ? 'rewrite' : startingAssist || assistPending ? 'assist' : null);
  const rewriteDisabled = $derived(aiPending !== null || rewriteGroup.blocked);
  const rewriteStale = $derived(!!rewrite && !!memo && rewrite.base_revision !== memo.revision);

  const assistDisabled = $derived(aiPending !== null || assistGroup.blocked);
  const assistStale = $derived(!!assist && !!memo && assist.base_revision !== memo.revision);

  /**
   * Where the passage sent to the assistant was selected, while this editor is open: a passage that
   * appears several times is changed where it was selected, not at its first occurrence.
   */
  let assistSelection: { memoId: number; text: string; at: number } | null = null;
  function assistAt(a: MemoAssist): number | undefined {
    const s = assistSelection;
    return s && s.memoId === saver.id && s.text === a.original ? s.at : undefined;
  }

  async function requestAssist(action: MemoAssistAction, targetLang?: string) {
    if (assistDisabled || startingAssist) return;
    const rawSelection = bodyEditor?.getSelection() ?? '';
    const selection = rawSelection.trim().length > 0 ? rawSelection : undefined;
    const from = selection ? (bodyEditor?.getSelectionStart() ?? null) : null;
    startingAssist = true;
    historyOpen = false;
    try {
      await saver.save();
      if (destroyed || saver.id === null) return;
      // The core keeps the selection trimmed: so does its position.
      assistSelection =
        selection && from !== null
          ? { memoId: saver.id, text: selection.trim(), at: from + selection.length - selection.trimStart().length }
          : null;
      const m = await api.assistMemo(saver.id, action, { selection, targetLang });
      if (destroyed) return;
      assist = m.assist ?? null;
      assistPending = !!m.assist_pending;
    } catch (e) {
      toastError(e);
    } finally {
      startingAssist = false;
    }
  }

  async function applyAssistEdit(edited: string) {
    if (!assist || saver.id === null || !bodyEditor) return;
    await saver.save();
    if (destroyed || !assist || !bodyEditor) return;
    const isSel = !!assist.selection;
    const current = bodyText();
    const { next, found, ambiguous } = replaceAnchored(current, assist.original, edited, isSel, assistAt(assist));
    if (isSel && !found) {
      toast(
        ambiguous
          ? t('Ce passage apparaît plusieurs fois dans la note : sélectionnez-le de nouveau et relancez l’assistant.')
          : t('Le passage sélectionné a changé depuis cette proposition.'),
      );
      return;
    }
    if (!isSel && (assistStale || !found)) {
      const ok = await confirmDialog({
        title: t('Appliquer ces changements ?'),
        message: t('La note a été modifiée depuis cette proposition. Appliquer quand même ? (Vous pourrez annuler avec Ctrl+Z.)'),
        confirm: t('Appliquer'),
      });
      if (!ok || destroyed || !assist) return;
    }
    assist = null;
    assistPending = false;
    await replaceText(next, 'ai');
    if (destroyed || saver.id === null) return;
    try {
      await api.dismissMemoAssist(saver.id);
    } catch {
      // Already dismissed; harmless.
    }
  }

  async function applyAssistLinks(selected: AssistLinkSuggestion[]) {
    if (!assist || saver.id === null || !bodyEditor || selected.length === 0) return;
    await saver.save();
    if (destroyed || !assist || !bodyEditor) return;
    const at = assistAt(assist);
    const { next, applied, found, ambiguous } = applySelectedLinks(bodyText(), assist.original, !!assist.selection, selected, at);
    if (!found) {
      toast(
        ambiguous
          ? t('Ce passage apparaît plusieurs fois dans la note : sélectionnez-le de nouveau et relancez l’assistant.')
          : t('Le passage sélectionné a changé depuis cette proposition.'),
      );
      return;
    }
    if (applied === 0) {
      toast(t('Ces passages sont déjà liés ou introuvables dans la note.'));
      return;
    }
    assist = null;
    assistPending = false;
    await replaceText(next, 'ai');
    if (destroyed || saver.id === null) return;
    try {
      await api.dismissMemoAssist(saver.id);
    } catch {
      // Already dismissed; harmless.
    }
  }

  async function applyAssistActions(selected: AssistActionItem[]) {
    if (!assist || saver.id === null || !bodyEditor || selected.length === 0) return;
    await saver.save();
    if (destroyed || !assist || !bodyEditor) return;
    const next = appendExtractedActions(bodyText(), selected);
    assist = null;
    assistPending = false;
    await replaceText(next, 'ai');
    if (destroyed || saver.id === null) return;
    try {
      await api.dismissMemoAssist(saver.id);
    } catch {
      // Already dismissed; harmless.
    }
  }

  async function dismissAssist() {
    if (saver.id === null) {
      assist = null;
      assistPending = false;
      return;
    }
    try {
      const m = await api.dismissMemoAssist(saver.id);
      if (destroyed) return;
      assist = m.assist ?? null;
      assistPending = !!m.assist_pending;
    } catch (e) {
      toastError(e);
    }
  }

  async function requestRewrite() {
    if (rewriteDisabled || startingRewrite) return;
    startingRewrite = true;
    historyOpen = false;
    try {
      await saver.save();
      if (destroyed || saver.id === null) return;
      const m = await api.rewriteMemo(saver.id);
      if (destroyed) return;
      rewrite = m.rewrite ?? null;
      rewritePending = !!m.rewrite_pending;
    } catch (e) {
      toastError(e);
    } finally {
      startingRewrite = false;
    }
  }

  async function acceptRewrite() {
    if (!rewrite || saver.id === null || !bodyEditor) return;
    // Edited since the proposal was written, saved or not (the last keys typed may not be saved yet).
    if (rewriteStale || !saver.unchangedSince(rewrite.base_revision)) {
      const ok = await confirmDialog({
        title: t('Remplacer par la reformulation ?'),
        message: t('La note a été modifiée depuis cette reformulation. Remplacer quand même ? (Vous pourrez annuler avec Ctrl+Z.)'),
        confirm: t('Remplacer'),
      });
      if (!ok || destroyed || !rewrite) return;
    }
    const proposal = rewrite.body;
    rewrite = null;
    rewritePending = false;
    // Apply through CodeMirror as one undoable edit (#1084), save, and dismiss the waiting row.
    await saver.save();
    if (destroyed) return;
    await replaceText(proposal, 'ai');
    if (destroyed || saver.id === null) return;
    try {
      await api.dismissMemoRewrite(saver.id);
    } catch {
      // Already dismissed or saved; harmless.
    }
  }

  /** « Restaurer cette version » (#1168): an undoable edit; the text it replaces becomes a version. */
  async function restoreVersion(body: string) {
    await saver.save();
    if (destroyed || !bodyEditor || conflict) return;
    await replaceText(body, 'restore');
    if (!destroyed && !saver.failing && !conflict) toast(t('Version restaurée.'));
  }

  async function dismissRewrite() {
    if (saver.id === null) {
      rewrite = null;
      rewritePending = false;
      return;
    }
    try {
      const m = await api.dismissMemoRewrite(saver.id);
      if (destroyed) return;
      rewrite = m.rewrite ?? null;
      rewritePending = !!m.rewrite_pending;
    } catch (e) {
      toastError(e);
    }
  }

  /** Whether a dictation started from this editor (or targeting this note) is active. */
  const myDictationActive = $derived(
    (dictation.state === 'recording' || dictation.state === 'transcribing') &&
      ((myDictationId !== null && dictation.id === myDictationId) || (saver.id !== null && dictation.memo_id === saver.id)),
  );
  const otherDictationActive = $derived(
    (dictation.state === 'recording' || dictation.state === 'transcribing') && !myDictationActive,
  );
  const dictateControlState = $derived<'idle' | 'recording' | 'transcribing'>(
    myDictationActive ? (dictation.state === 'recording' ? 'recording' : 'transcribing') : 'idle',
  );

  function onDictationEvent(ev: DictationStatus) {
    dictation = ev;
    const isMine =
      (myDictationId !== null && ev.id === myDictationId) || (saver.id !== null && ev.memo_id === saver.id);
    if (!isMine) return;
    if (ev.state === 'done') {
      myDictationId = null;
      dictationNotice = null;
      if (saver.id !== null && ev.memo_id === saver.id && ev.text) {
        // Inserts at the live cursor/selection so any typing done while transcribing is preserved (#1083).
        bodyEditor?.insertDictation(ev.text);
      } else if (saver.id === null && ev.memo_id !== null && !title.trim() && !bodyText().trim()) {
        // Started on a brand-new empty note: open the created dictated note directly.
        navigate(`/notes/${ev.memo_id}?focus=end`, { replace: true });
      }
    } else if (ev.state === 'empty') {
      myDictationId = null;
      dictationNotice = { kind: 'info', text: t('Rien entendu.') };
    } else if (ev.state === 'error') {
      myDictationId = null;
      dictationNotice = { kind: 'error', text: ev.error || t('Impossible de dicter une note') };
    } else if (ev.state === 'idle') {
      myDictationId = null;
    }
  }

  async function toggleDictation() {
    if (startingDictation) return;
    dictationNotice = null;
    if (myDictationActive && dictation.state === 'recording') {
      try {
        await api.stopDictation();
      } catch (e) {
        toastError(e);
      }
      return;
    }
    if (myDictationActive || otherDictationActive) return;
    startingDictation = true;
    try {
      // If the user already typed into a new draft, flush it so the dictation targets that note
      // instead of creating a second one.
      if (saver.id === null && (title.trim() || bodyText().trim())) {
        await saver.save();
        if (destroyed) return;
      }
      const st = await api.startDictation(saver.id, false);
      if (destroyed) return;
      myDictationId = st.id;
      dictation = st;
    } catch (e) {
      dictationNotice = { kind: 'error', text: e instanceof Error ? e.message : String(e) };
    } finally {
      startingDictation = false;
    }
  }

  /** Cancels this editor's dictation, while recording or transcribing (nothing is inserted). */
  async function cancelDictation() {
    if (!myDictationActive) return;
    try {
      await api.cancelDictation();
      myDictationId = null;
      dictationNotice = null;
    } catch (e) {
      toastError(e);
    }
  }

  function editorKeydown(e: KeyboardEvent) {
    if (e.key === 'Escape' && myDictationActive && dictation.state === 'recording' && !composing(e)) {
      e.preventDefault();
      void cancelDictation();
      return;
    }
    const shortcut = noteFindShortcut(e, isMac);
    if (shortcut) {
      e.preventDefault();
      openFind(shortcut === 'replace');
    }
  }

  /** The note's id, created with `fallbackTitle` if it is still new; `created`: by this call. */
  async function ensureNoteId(fallbackTitle: string): Promise<{ id: number; created: boolean } | null> {
    if (saver.id !== null) return { id: saver.id, created: false };
    const createdId = await saver.ensureCreated(fallbackTitle);
    if (createdId === null) return null;
    const named = !title.trim() && !!memo?.title;
    if (named) title = memo!.title;
    return { id: createdId, created: named };
  }

  /**
   * Nothing could be attached to the note just created for it: it goes back to a blank note, so
   * leaving it deletes it instead of keeping a note named after a file it does not hold (#1201).
   */
  function undoFallbackTitle(note: { created: boolean }, fallback: string) {
    if (!note.created || files.length > 0 || title !== fallback || bodyText().trim()) return;
    title = '';
    saver.typed();
  }

  /** `block`: on lines of their own, as soon as one is an image. */
  function filesMarkdown(added: MemoFile[]): { markdown: string; block: boolean } {
    const block = added.some((f) => f.inline);
    return { markdown: added.map((f) => fileMarkdown(f)).join(block ? '\n' : ' '), block };
  }

  /** Cites a file the note already holds. */
  function citeFile(file: MemoFile) {
    const { markdown, block } = filesMarkdown([file]);
    bodyEditor?.insertText(markdown, { block });
  }

  /** Files being stored, one entry for each time some were given. */
  let storing = 0;
  /** The files written in the text once the editor was gone. */
  const leftFiles: string[] = [];

  /**
   * Stores files given at `at` (the caret when omitted) one after the other, then writes them there
   * in the text, whatever was typed meanwhile. The note may be left before the end: they are written
   * in it all the same, so that it never holds a file its text does not show.
   */
  async function storeFiles(name: string, store: ((memoId: number) => Promise<MemoFile | null>)[], at?: number) {
    const editor = bodyEditor;
    const taken = editor?.takePlace(at);
    if (!editor || !taken) return;
    storing++;
    try {
      const fallback = name.replace(/\.[^.]+$/, '') || name;
      const note = await ensureNoteId(fallback);
      if (note === null) return;
      const added: MemoFile[] = [];
      for (const one of store) {
        // Deleted meanwhile: nothing to attach to.
        if (saver.gone) break;
        try {
          const f = await one(note.id);
          if (f) added.push(f);
        } catch (e) {
          toastError(e);
        }
      }
      if (added.length > 0) {
        files = [...files, ...added.filter((a) => !files.some((x) => x.id === a.id))];
        const { markdown, block } = filesMarkdown(added);
        if (destroyed) {
          leftBody = editor.withFile(bodyText(), markdown, taken, block);
          leftFiles.push(markdown);
        } else bodyEditor?.insertFile(markdown, taken, block);
      } else undoFallbackTitle(note, fallback);
    } finally {
      editor.forgetPlace(taken);
      storing--;
      if (destroyed && !storing) void saver.leave().then(keepLeftFiles);
    }
  }

  /** The note was left on a version written elsewhere: the files go at its end. */
  async function keepLeftFiles() {
    const memoId = saver.id;
    if (!leftFiles.length || !saver.conflicted || saver.gone || memoId === null) return;
    try {
      const m = await api.getMemo(memoId);
      if (m) await api.updateMemo(memoId, { body: withFilesLast(m.body, leftFiles.join('\n')), baseRevision: m.revision, writeId: ownWrite() });
    } catch (e) {
      toastError(e);
    }
  }

  function attachBrowserFiles(items: { blob: Blob; name: string }[], at?: number) {
    // Refused before the note is created for them: a new note is not left behind for nothing.
    const tooLarge = items.filter((i) => i.blob.size > MAX_DOCUMENT_BYTES);
    for (const i of tooLarge) {
      toastError(new ApiError(t('« {name} » dépasse {n} Mo', { name: i.name, n: MAX_DOCUMENT_BYTES / 1024 / 1024 })));
    }
    items = items.filter((i) => !tooLarge.includes(i));
    if (!items.length) return;
    void storeFiles(items[0].name, items.map((i) => (memoId) => api.addMemoBrowserFile(memoId, i.blob, i.name)), at);
  }

  function attachDroppedPaths(paths: string[], point?: DropPoint) {
    if (!paths.length) return;
    if (point) bodyEditor?.caretAt(point);
    void storeFiles(paths[0].split(/[\\/]/).pop() ?? paths[0], paths.map((p) => (memoId) => api.addMemoFilePath(memoId, p)));
  }

  function pickAttachFile() {
    fileInput?.click();
  }

  function onFilePicked(e: Event & { currentTarget: HTMLInputElement }) {
    const picked = e.currentTarget.files;
    if (!picked || picked.length === 0) return;
    const items = Array.from(picked).map((f) => ({ blob: f, name: f.name }));
    e.currentTarget.value = '';
    attachBrowserFiles(items);
  }

  async function openFile(file: MemoFile) {
    try {
      await api.openMemoFile(file.id);
      if (!isTauri) {
        if (isHttp) {
          const url = await api.memoFileUrl(file.id);
          window.open(url, '_blank', 'noopener,noreferrer');
        } else {
          toast(t('Ouverture disponible dans l’application de bureau.'));
        }
      }
    } catch (e) {
      toastError(e);
    }
  }

  async function saveFile(file: MemoFile) {
    try {
      if (isTauri) {
        const path = await api.saveMemoFile(file.id);
        if (path) toast(t('Pièce jointe enregistrée.'));
        return;
      }
      await api.saveMemoFile(file.id);
      const url = await api.memoFileUrl(file.id);
      const a = document.createElement('a');
      a.href = url;
      a.download = file.name;
      a.click();
    } catch (e) {
      toastError(e);
    }
  }

  async function deleteFile(file: MemoFile) {
    try {
      await api.deleteMemoFile(file.id);
      files = files.filter((x) => x.id !== file.id);
    } catch (e) {
      toastError(e);
    }
  }

  const awaitedFile = () => toast(t('Ce fichier est encore sur un autre de vos appareils. Il arrivera tout seul.'));

  const attachmentHost: AttachmentHost = {
    fileUrl: (fileId) => api.memoFileUrl(fileId),
    open: (file) => void openFile(file),
    save: (file) => void saveFile(file),
    awaited: awaitedFile,
    attachFiles: attachBrowserFiles,
    onDragState: (on) => (draggingOver = on),
  };

  const extractHost: ExtractEmbedHost = {
    getExtract: (extractId) => api.getExtract(extractId),
    getMeetingAudio: (meetingId) => api.getMeetingAudio(meetingId),
    openExtract: (extract) => navigate(extractRoute(extract)),
    isPlaying: (extractId) => extractAudio.isPlaying(extractId),
    togglePlay: (extract, audio) => void extractAudio.toggle(extract, audio),
    onPlaybackChange: (cb) => extractAudio.subscribe(cb),
  };

  /**
   * The note was deleted elsewhere (another window, `steno`): nothing more is saved, and what it
   * showed is kept so that it can be created again. In the save queue, after this editor's writes.
   */
  function deletedElsewhere() {
    if (destroyed || saver.gone) return;
    deletedText = { title, body: bodyText() };
    saver.lost();
  }
  let recreating = false;
  /** « La recréer »: a new note with the text it showed, in its project if it can still go there. */
  async function recreate() {
    if (!deletedText || recreating) return;
    recreating = true;
    const projectId = memo?.project_id ?? null;
    const usable = projectId !== null && projects.list.some((p) => p.id === projectId && !p.archived);
    try {
      const m = await api.createMemo({ ...deletedText, projectId: usable ? projectId : undefined, confidential: memo?.confidential ?? false });
      navigate(`/notes/${m.id}`);
    } catch (e) {
      toastError(e);
    } finally {
      recreating = false;
    }
  }

  /**
   * The fields whose text must not change now. The title, a plain field, while it has the focus: its
   * caret would move. The body only while a character is composed: its caret stays where it is in the
   * text (`setValue`), and a change kept waiting would make the next word typed a conflict (#1279).
   */
  const heldFields = () => ({ title: document.activeElement === titleField, body: bodyEditor?.composing() ?? false });

  /** Shows what the core gave for the text, at `revision`: a field held or with an unsaved change keeps its own. */
  function show(text: Partial<Pick<Memo, 'title' | 'body'>>, revision: number) {
    apply(saver.merge(text, heldFields(), revision));
  }

  function apply(set: Partial<Pick<Memo, 'title' | 'body'>>) {
    if (set.title !== undefined) title = set.title;
    if (set.body !== undefined) setBody(set.body);
  }

  /** Whether `m` is older than the note this editor last heard of: an event overtaken by another. */
  const stale = (m: MemoMeta) => memo !== null && m.revision < memo.revision;

  let reloadQueued = false;
  let reloadForgets = false;
  /**
   * Reads the note again after a change made elsewhere, or to several notes at once (`bulk`: the
   * confidentiality of what it cites may have changed too).
   */
  function reload(bulk = false) {
    reloadForgets ||= bulk;
    // A burst of events needs one read, made after the writes queued.
    if (reloadQueued) return;
    reloadQueued = true;
    void saver.run(async () => {
      reloadQueued = false;
      const forget = reloadForgets;
      reloadForgets = false;
      if (saver.id === null || destroyed) return;
      let m: Memo | null;
      const asked = filesOf(saver.id);
      try {
        m = await api.getMemo(saver.id);
      } catch (e) {
        toastError(e);
        return;
      }
      if (!m) return deletedElsewhere();
      memo = m;
      rewrite = m.rewrite ?? null;
      rewritePending = !!m.rewrite_pending;
      // With the text that cites it, a file that has just come is not said to be gone for an instant.
      await loadFiles(m.id, asked);
      show(m, m.revision);
      // The body may cite something else now; references already resolved are not asked again
      // unless several notes changed at once.
      if (forget) cited = null;
      void explainConfidential();
    });
  }

  /**
   * `steno://memos`, after the writes already queued (so after this editor's own save the event
   * may come from): another note's change or a deletion changes nothing here; a `meta` change
   * carries what the editor needs when it is the next revision after the one the text is based on
   * (else the note is read again: a body change may lie in between); a body change is read again
   * only when it is not this editor's own write, which carries back one of its `writeId`s.
   * `updated_at` would not tell: it counts seconds, and another window may save within the same
   * one. An event older than what the editor already has is left.
   */
  function changed(ev: MemosChanged) {
    if (ev.id === null) return reload(true);
    if (ev.change === 'deleted') {
      if (saver.id !== null && ev.id === saver.id) void saver.run(async () => deletedElsewhere());
      return;
    }
    if (saver.id !== null && ev.id !== saver.id) return;
    void saver.run(async () => {
      if (ev.id !== saver.id || destroyed) return;
      const m = ev.memo;
      if (!m) return reload();
      if (stale(m)) return;
      if (ev.change === 'meta') {
        memo = m;
        if (saver.follows(m.revision)) {
          show({ title: m.title }, m.revision);
          if (rewritePending || rewrite !== null || assistPending || assist !== null) void refreshRewrite(m.id);
        } else if (!saver.knows(m.revision)) {
          reload();
        } else {
          // Same revision (e.g. a rewrite proposal arrived or was dismissed): read the proposal without reloading the body.
          void refreshRewrite(m.id);
        }
        void loadFiles(m.id);
      } else if (ev.write_id != null && ownWrites.has(ev.write_id)) {
        memo = m;
      } else {
        reload();
      }
    });
  }

  /** Wait after `steno://meetings` before the confidential reason is asked again: a burst asks once. */
  const CITED_REFRESH_MS = 300;
  let citedRefresh: ReturnType<typeof setTimeout> | undefined;
  /**
   * `steno://meetings`: a cited meeting or project may have stopped, or started, being
   * confidential, which no note event says (#1126). Only a note whose reason is shown asks again:
   * a public note, or one locked by its project, shows none.
   */
  function meetingsChanged() {
    if (!memo?.confidential || lockedByProject || citedRefresh !== undefined) return;
    citedRefresh = setTimeout(() => {
      citedRefresh = undefined;
      cited = null;
      void explainConfidential();
    }, CITED_REFRESH_MS);
  }

  /** Shows a stored body: the editor is told, since it only reads its value once. */
  function setBody(v: string) {
    const editor = editorNow();
    if (editor) editor.setValue(v);
    else initialBody = v;
    hasBody = v.trim().length > 0;
    syncDerivedTools(v);
    if (findOpen) computeFind('keep');
  }

  function left(f: MemoField) {
    const v = saver.blurred(f);
    if (v !== undefined) {
      if (f === 'title') title = v;
      else setBody(v);
    }
    void saver.save();
  }

  function onvisibilitychange() {
    // Closing the window only hides it, and a hidden window is destroyed later without its
    // components being: what is typed is saved now. Hiding is not leaving the note (it may still
    // be open when the window comes back): an emptied note is not deleted here.
    if (document.visibilityState === 'hidden') void saver.save();
    else back();
  }

  /**
   * The window came back: a change made elsewhere that waited for a focused field (which keeps the
   * focus while the window is in the background) is shown now, if the field was not changed since;
   * if it was, the next save meets the conflict (#1152). After the writes and reads already queued.
   */
  function back() {
    void saver.run(async () => {
      if (!destroyed) apply(saver.parked());
    });
  }

  /** « Garder ma version »: what is shown here is written over the version saved elsewhere. */
  async function keepMine() {
    replacing = 'conflict';
    const kept = await saver.keepMine();
    replacing = undefined;
    if (kept) void explainConfidential();
  }

  /** « Prendre l'autre version »: once confirmed, the version saved elsewhere replaces what was typed here. */
  async function takeTheirs() {
    const ok = await confirmDialog({
      title: t('Prendre l’autre version ?'),
      message: t('Ce que vous avez écrit ici depuis le dernier enregistrement sera perdu.'),
      confirm: t('Prendre l’autre version'),
      danger: true,
    });
    if (!ok) return;
    const m = await saver.takeTheirs();
    if (!m || destroyed) return;
    memo = m;
    title = m.title;
    setBody(m.body);
    void explainConfidential();
  }

  onMount(() => useFolders());
  onMount(() => {
    void load().then(async () => {
      if (initialId !== null) {
        // Opened from global Search (`/notes/<id>?find=...`): jump to the first match and highlight it (#1174).
        if (initialFindQuery && memo) {
          await tick();
          let q = initialFindQuery;
          let matches = findNoteMatches(bodyText(), q, { matchCase: false, limit: FIND_LIMIT });
          if (matches.length === 0) {
            const firstWord = q.split(/\s+/).find((w) => w.length > 0);
            if (firstWord && firstWord !== q) {
              const fallback = findNoteMatches(bodyText(), firstWord, { matchCase: false, limit: FIND_LIMIT });
              if (fallback.length > 0) {
                q = firstWord;
                matches = fallback;
              }
            }
          }
          findQuery = q;
          findOpen = true;
          findMatches = matches;
          findCapped = matches.length >= FIND_LIMIT;
          findActive = matches.length > 0 ? 0 : -1;
          bodyEditor?.setHighlights(matches, findActive);
          if (matches.length > 0) {
            bodyEditor?.jumpTo(matches[0].from, matches[0].to, false);
          }
          return;
        }
        // Opened from the home screen's capture field: the caret goes after what was typed there.
        if (focusEnd && memo) {
          await tick();
          bodyEditor?.focusEnd();
        }
        return;
      }
      // A new note: the user writes at once (as with the "Nouvelle note" shortcut).
      await tick();
      bodyEditor?.focus();
    });
    const offGuard = setLeaveGuard(leaving);
    const offDrop = registerMemoDrop({
      onDrag: (on) => (draggingOver = on),
      onDrop: attachDroppedPaths,
    });
    const off = onEvent('steno://memos', changed);
    const offMeetings = onEvent('steno://meetings', meetingsChanged);
    const offDictation = onEvent('steno://dictation', onDictationEvent);
    void readSettings();
    const offSettings = onEvent('steno://settings', () => void readSettings());
    api
      .dictationState()
      .then((d) => {
        if (!destroyed && d) {
          dictation = d;
          if (saver.id !== null && d.memo_id === saver.id && (d.state === 'recording' || d.state === 'transcribing')) {
            myDictationId = d.id;
          }
        }
      })
      .catch(() => {});
    document.addEventListener('visibilitychange', onvisibilitychange);
    window.addEventListener('focus', back);
    return () => {
      offGuard();
      offDrop();
      off();
      offMeetings();
      offDictation();
      offSettings();
      clearTimeout(citedRefresh);
      clearTimeout(linksTimer);
      clearTimeout(toolsTimer);
      clearTimeout(toolsStepTimer);
      clearTimeout(findTimer);
      clearTimeout(selTimer);
      document.removeEventListener('visibilitychange', onvisibilitychange);
      window.removeEventListener('focus', back);
    };
  });
  onDestroy(() => {
    destroyed = true;
    // The text has not reached this editor (it inserts it on `done`, which ends `myDictationActive`):
    // the core appends it to the note instead, stopping a recording first, so closing loses nothing.
    if (myDictationActive && dictation.id) {
      void api.handOverDictation(dictation.id).catch(() => {});
    }
    keptEditor = bodyEditor;
    extractAudio.stop();
    // What is typed is saved now; the note is left once the files being stored are in it.
    void (storing ? saver.save() : saver.leave());
  });

  /**
   * The project or the confidentiality was changed here (not the text): the next revision is taken
   * as is; a later one means another change came in between, and the note is read again.
   */
  function metaWritten(m: MemoMeta) {
    if (stale(m)) return;
    memo = m;
    if (saver.follows(m.revision)) saver.merge({}, heldFields(), m.revision);
    else if (!saver.knows(m.revision)) reload();
  }

  function changeProject(e: Event & { currentTarget: HTMLSelectElement }) {
    const select = e.currentTarget;
    const pid = select.value ? Number(select.value) : null;
    const before = projectId;
    void saver.run(async () => {
      if (saver.id === null) {
        chosenProject = pid;
        // A folder belongs to one project: the new note goes to the root of the one chosen.
        chosenFolder = null;
        return;
      }
      try {
        metaWritten(await api.updateMemo(saver.id, { projectId: pid }));
      } catch (err) {
        select.value = before === null ? '' : String(before);
        toastError(err);
      }
    });
  }

  /** Moves the note to a folder of its project, or to its root (#1221): neither its text nor its revision changes. */
  function changeFolder(e: Event & { currentTarget: HTMLSelectElement }) {
    const select = e.currentTarget;
    const fid = select.value ? Number(select.value) : null;
    const before = folderId;
    const pid = projectId;
    void saver.run(async () => {
      if (saver.id === null) {
        chosenFolder = fid;
        return;
      }
      try {
        metaWritten(await api.moveMemo(saver.id, fid !== null ? { folderId: fid } : { projectId: pid }));
      } catch (err) {
        select.value = before === null ? '' : String(before);
        toastError(err);
      }
    });
  }

  function changeConfidential(e: Event & { currentTarget: HTMLInputElement }) {
    const input = e.currentTarget;
    const on = input.checked;
    void saver.run(async () => {
      if (saver.id === null) {
        draftConfidential = on;
        return;
      }
      try {
        metaWritten(await api.updateMemo(saver.id, { confidential: on }));
      } catch (err) {
        input.checked = !on;
        toastError(err);
      }
    });
  }

  // Why the note is confidential, when its references are the reason: the labels of the
  // confidential ones it cites. Read on load, when the note's confidentiality changes and after a
  // body save: not at every keystroke, nor at a save of the title or an event.
  let citedConfidential = $state<string[]>([]);
  let citedRun = 0;
  const citedText = $derived(citationNotice(citedConfidential));
  /** The names of the confidential targets among the references last asked about (by sorted key). */
  let cited: { keys: string; names: Promise<Map<string, string>> } | null = null;

  async function confidentialNames(wanted: LinkRef[]): Promise<Map<string, string>> {
    const names = new Map<string, string>();
    for (let i = 0; i < wanted.length; i += RESOLVE_BATCH) {
      for (const r of (await api.resolveLinks(wanted.slice(i, i + RESOLVE_BATCH))) ?? [])
        if (r.confidential) names.set(refKey(r), r.title ?? '');
    }
    return names;
  }

  async function explainConfidential() {
    // A save that ends after the editor is gone: nothing shows the reason any more, so the body is
    // neither copied nor scanned.
    if (destroyed) return;
    const run = ++citedRun;
    const self = saver.id;
    const refs = memo?.confidential && !lockedByProject ? scanReferences(bodyText()).filter((r) => r.ref.kind !== 'person' && !(r.ref.kind === 'note' && r.ref.target === String(self))) : [];
    const distinct = new Map<string, LinkRef>();
    for (const r of refs) distinct.set(refKey(r.ref), r.ref);
    // The same references as last time: their answer is reused, only the labels are read again.
    const keys = [...distinct.keys()].sort().join('\n');
    if (cited?.keys !== keys) cited = { keys, names: confidentialNames([...distinct.values()]) };
    const asked = cited;
    let names: Map<string, string>;
    try {
      names = await asked.names;
    } catch {
      // Asked again next time.
      if (cited === asked) cited = null;
      return;
    }
    if (run !== citedRun || destroyed) return;
    const labels: string[] = [];
    for (const r of refs) {
      const key = refKey(r.ref);
      if (!names.has(key)) continue;
      const name = r.label.trim() || names.get(key)?.trim() || '…';
      if (!labels.includes(name)) labels.push(name);
    }
    citedConfidential = labels;
  }
  // On load (the note's confidentiality is first known) and when it changes; a body save calls it
  // from `stored`. Replacing `memo` with the same confidentiality (a save, an event) does not.
  $effect(() => {
    if (confidential) {
      assist = null;
      assistPending = false;
    }
  });

  const memoConfidential = $derived(memo?.confidential ?? false);
  $effect(() => {
    void memoConfidential;
    void lockedByProject;
    untrack(() => void explainConfidential());
  });

  const host = noteHost({
    projectId: () => projectId,
    selfId: () => saver.id,
    confidential: () => confidential,
    navigate,
    amend: (body) => saver.amend(body),
  });

  /** The new labels are saved by autosave, as typing is. */
  const retitle = () => retitleNote(async () => (await bodyEditor?.updateTitles()) ?? 0);

  const label = () => memoLabel({ title, first_line: memoFirstLine(bodyText()), created_at: memo?.created_at ?? new Date().toISOString() }, i18n.lang);

  /** The note in Markdown, as the core exports it, once what was typed is saved. */
  async function markdown(): Promise<string | null> {
    await saver.save();
    if (saver.id === null) return null;
    try {
      return await api.exportMemo(saver.id);
    } catch (e) {
      toastError(e);
      return null;
    }
  }

  /** The note as on screen, what was typed a second ago included: copied or printed (#1175). */
  const shownNote = () => ({ title, body: bodyText(), files });

  /** `body` with its references read by the core, once saved: a note it made confidential is one. */
  async function readBody(body: string): Promise<string> {
    await saver.save();
    return api.renderMemoCopy(saver.id!, body);
  }

  async function copyFormatted() {
    const note = shownNote();
    // `false` or a failure: nothing was copied.
    const copied = await copyNote(note, readBody(note.body)).catch(() => false);
    if (copied) toast(t('Note copiée.'));
    else toastError(t('Copie impossible.'));
  }

  async function print() {
    const note = shownNote();
    const at = memo?.updated_at ?? new Date().toISOString();
    try {
      await printNote({ ...note, body: await readBody(note.body) }, t('{date} à {time}', { date: shortDate(at), time: time(at) }));
    } catch (e) {
      toastError(e);
    }
  }

  async function remove() {
    if (!(await confirmDialog({ title: t('Supprimer cette note ?'), message: label().slice(0, 140), confirm: t('Supprimer'), danger: true }))) return;
    const removedId = saver.id;
    try {
      const outcome = await saver.remove();
      // Not once another page is opened. `saver.id`: a first save queued before may have given one.
      if (openedId('notes') === String(saver.id ?? 'new')) navigate('/notes');
      if (removedId !== null) {
        announceMemoDeletion(outcome, () => {
          void api
            .restoreMemo(removedId)
            .then(() => navigate(`/notes/${removedId}`))
            .catch(toastError);
        });
      }
    } catch (e) {
      toastError(e);
    }
  }

  async function exportArchive() {
    await saver.save();
    if (saver.id === null) return;
    try {
      const path = await api.saveMemoArchive(saver.id);
      if (path) toast(t('Archive enregistrée.'));
      else if (!isTauri) toast(t('Export en archive disponible dans l’application de bureau.'));
    } catch (e) {
      toastError(e);
    }
  }

  async function togglePin() {
    if (saver.id === null || !memo) return;
    try {
      const m = await api.setMemoPinned(saver.id, !memo.pinned_at);
      if (destroyed) return;
      memo = m;
    } catch (e) {
      toastError(e);
    }
  }

  async function duplicate() {
    await saver.save();
    if (destroyed || saver.id === null) return;
    try {
      const copy = await api.duplicateMemo(saver.id);
      if (destroyed) return;
      navigate(`/notes/${copy.id}`);
    } catch (e) {
      toastError(e);
    }
  }

  /** « Enregistrer comme modèle… » (#1172): the core reads the note as stored. */
  async function keepAsTemplate() {
    await saver.save();
    if (destroyed || saver.id === null || saver.conflicted || saver.failing) return;
    const body = bodyText();
    // An untitled confidential note's text is never shown in a list: no name is proposed from it.
    const proposed = title.trim() || (confidential ? '' : memoFirstLine(body));
    await saveAsTemplate(saver.id, proposed, scanFileReferences(body).length > 0);
  }

  /** `/` then « Modèle… » (#1172). */
  async function insertTemplate() {
    const text = await pickTemplateText(confidential, title.trim());
    if (text === null || destroyed) return;
    bodyEditor?.insertText(text.replace(/\n+$/, ''), { block: true, alone: true });
  }

  async function attach() {
    await saver.save();
    if (destroyed || saver.id === null || !memo) return;
    await attachToPlannedMeeting({ id: saver.id, confidential: memo.confidential });
  }

  const menuItems = $derived([
    { label: memo?.pinned_at ? t('Désépingler') : t('Épingler'), icon: 'pin', action: togglePin },
    { label: t('Dupliquer'), icon: 'copy', action: duplicate },
    { label: t('Enregistrer comme modèle…'), icon: 'notes', action: keepAsTemplate },
    { label: t('Associer à une réunion prévue…'), icon: 'calendar', action: attach },
    {
      label: t('Exporter en Markdown'),
      icon: 'download',
      separatorBefore: true,
      action: async () => {
        const md = await markdown();
        if (md !== null) downloadText(`${slug(label(), t('note'))}.md`, md, 'text/markdown');
      },
    },
    ...(files.length > 0
      ? [{ label: t('Exporter avec les pièces jointes (.zip)'), icon: 'download', action: exportArchive }]
      : []),
    { label: t('Copier le texte'), icon: 'copy', action: copyFormatted },
    {
      label: t('Copier en Markdown'),
      icon: 'copy',
      action: async () => {
        const md = await markdown();
        if (md !== null && (await copyText(md))) toast(t('Note copiée.'));
      },
    },
    { label: t('Imprimer ou enregistrer en PDF…'), icon: 'printer', action: print },
    { label: t('Mettre à jour les titres'), icon: 'refresh', action: retitle },
    { label: t('Historique'), icon: 'clock', action: () => void (historyOpen = true) },
    { label: t('Supprimer'), icon: 'trash', separatorBefore: true, danger: true, action: remove },
  ]);

  function titleKeydown(e: KeyboardEvent) {
    // Enter in the title goes on to the body (not the one that confirms an input method's text).
    if (e.key === 'Enter' && !composing(e)) {
      e.preventDefault();
      bodyEditor?.focus();
    }
  }
  function titleInput(e: Event) {
    const field = e.currentTarget as HTMLTextAreaElement;
    // A title is one line, as the field was before: a line break pasted into it becomes a space.
    if (/[\r\n]/.test(field.value)) field.value = field.value.replace(/\s*[\r\n]+\s*/g, ' ');
    title = field.value;
    saver.typed();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape cancels an active in-editor dictation) -->
<section class="editor" class:dropping={draggingOver} aria-label={t('Détail de la note')} onkeydown={editorKeydown}>
  {#if missing}
    <div class="empty full">
      <Icon name="notes" size={26} stroke={1.5} />
      <h2>{t('Note introuvable')}</h2>
    </div>
  {:else if loadError !== null}
    <div class="empty full" role="alert">
      <Icon name="notes" size={26} stroke={1.5} />
      <h2>{t('La note n’a pas pu être ouverte')}</h2>
      <p>{loadError}</p>
      <button type="button" class="btn sm" onclick={() => void load()}>{t('Réessayer')}</button>
    </div>
  {:else if deletedText}
    <div class="empty full" role="status">
      <Icon name="notes" size={26} stroke={1.5} />
      <h2>{t('Cette note a été supprimée ailleurs')}</h2>
      <p>{t('Le texte qu’elle affichait ici n’est plus enregistré.')}</p>
      <button type="button" class="btn sm" onclick={() => void recreate()}>{t('La recréer avec ce texte')}</button>
    </div>
  {:else if loaded}
    <header class="ehead">
      <div class="row">
        <!-- A textarea, not an input: a long title wraps in a narrow panel instead of being cut (#1254). -->
        <div class="mtitle-wrap grow" data-value={title}>
          <textarea
            class="mtitle"
            data-memo-title
            rows="1"
            bind:this={titleField}
            value={title}
            oninput={titleInput}
            onblur={() => left('title')}
            onkeydown={titleKeydown}
            maxlength={500}
            placeholder={t('Titre')}
            aria-label={t('Titre de la note')}
          ></textarea>
        </div>
        {#if memo}<Menu icon="dots" items={menuItems} title={t('Actions sur la note')} />{/if}
      </div>
      <div class="row meta">
        <label class="mi proj">
          <Icon name="project" size={13} />
          <select class="projsel chevron" data-memo-project value={projectId === null ? '' : String(projectId)} onchange={changeProject} aria-label={t('Projet de la note')}>
            <option value="">{t('Sans projet')}</option>
            {#each pickable(projects.list, projectId) as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
          </select>
        </label>
        {#if folderChoices.length || folderId !== null}
          <label class="mi proj">
            <Icon name="folder" size={13} />
            <select class="projsel chevron" data-memo-folder value={folderId === null ? '' : String(folderId)} onchange={changeFolder} aria-label={t('Dossier de la note')}>
              <option value="">{t('Aucun dossier')}</option>
              {#each folderChoices as o (o.value)}<option value={String(o.folderId)}>{'\u00a0\u00a0'.repeat(o.depth - 1)}{o.label}</option>{/each}
            </select>
          </label>
        {/if}
        <div class="tags grow"><MemoTags memoId={memo?.id ?? null} tags={memo?.tags ?? []} /></div>
        <label class="mi conf" title={lockedByProject ? t('Le projet de cette note est confidentiel.') : t('Une note confidentielle n’est transmise à aucune IA qui quitte l’ordinateur.')}>
          <Icon name="lock" size={13} />
          <span>{t('Confidentielle')}</span>
          <input
            class="switch"
            type="checkbox"
            role="switch"
            data-memo-confidential
            checked={confidential}
            disabled={lockedByProject}
            onchange={changeConfidential}
            aria-describedby={lockedByProject ? 'memo-conf-reason' : citedText ? 'memo-conf-cites' : undefined}
          />
        </label>
        {#if lockedByProject}<span id="memo-conf-reason" class="cites">{t('Le projet de cette note est confidentiel.')}</span>{:else if citedText}<span id="memo-conf-cites" class="cites">{citedText}</span>{/if}
      </div>
    </header>
    {#if conflict}
      <div class="unsaved" role="alert" data-memo-conflict>
        <Icon name="warn" size={14} />
        <span class="grow">{t('Modifiée ailleurs · ce que vous avez écrit n’est pas enregistré')}</span>
        <button type="button" class="btn sm" onclick={() => void keepMine()}>{t('Garder ma version')}</button>
        <button type="button" class="btn sm" onclick={() => void takeTheirs()}>{t('Prendre l’autre version')}</button>
      </div>
    {:else if unsaved !== null}
      <div class="unsaved" role="alert" data-memo-unsaved>
        <Icon name="warn" size={14} />
        <span class="grow">{t('Pas enregistrée')}{' · '}{unsaved}</span>
        <button type="button" class="btn sm" onclick={() => void saver.save()}>{t('Réessayer')}</button>
      </div>
    {:else if fullPercent !== null}
      <div class="unsaved near" role="status" data-memo-full>
        <Icon name="info" size={14} />
        <span class="grow">{t('Note presque pleine : {n} % de la taille maximale (1 Mo).', { n: fullPercent })}</span>
      </div>
    {/if}
    <input
      bind:this={fileInput}
      type="file"
      multiple
      class="sr-only"
      tabindex="-1"
      aria-hidden="true"
      data-memo-file-input
      onchange={onFilePicked}
    />
    <FormatBar
      view={bodyView}
      onattach={pickAttachFile}
      dictate={{
        state: dictateControlState,
        disabled: startingDictation || otherDictationActive,
        toggle: () => void toggleDictation(),
        cancel: () => void cancelDictation(),
      }}
      ai={{
        pending: aiPending,
        rewrite: rewriteGroup,
        assist: assistGroup,
        opened: aiMenuOpened,
        run: (action, targetLang) => void (action === 'rewrite' ? requestRewrite() : requestAssist(action, targetLang)),
      }}
      find={{
        open: findOpen,
        toggle: () => (findOpen ? closeFind() : openFind(false)),
      }}
      outline={{
        count: headings.length,
        open: outlineOpen && !historyOpen,
        toggle: () => {
          outlineOpen = historyOpen || !outlineOpen;
          historyOpen = false;
        },
      }}
    />
    {#if findOpen}
      <NoteFindBar
        bind:this={findBar}
        bind:query={findQuery}
        bind:replacement={findReplacement}
        bind:matchCase={findMatchCase}
        bind:showReplace={findShowReplace}
        total={findMatches.length}
        more={findCapped}
        active={findActive}
        onQueryInput={() => refreshFindSoon('first')}
        onMatchCaseChange={() => computeFind('first')}
        onPrev={() => stepFind(-1)}
        onNext={() => stepFind(1)}
        onReplaceOne={replaceOne}
        onReplaceAll={replaceAll}
        onClose={closeFind}
      />
    {/if}
    {#if rewritePending}
      <div class="dictation-notice" role="status" data-memo-rewrite-pending>
        <Icon name="ask" size={14} />
        <span class="grow">{t('Reformulation en cours…')}</span>
        <button type="button" class="btn ghost sm" onclick={() => void dismissRewrite()}>{t('Annuler')}</button>
      </div>
    {/if}
    {#if assistPending}
      <div class="dictation-notice" role="status" data-memo-assist-pending>
        <Icon name="agent" size={14} />
        <span class="grow">{t('Proposition de l’assistant en cours…')}</span>
        <button type="button" class="btn ghost sm" onclick={() => void dismissAssist()}>{t('Annuler')}</button>
      </div>
    {/if}
    {#if dictationNotice}
      <div class="dictation-notice" class:err={dictationNotice.kind === 'error'} role={dictationNotice.kind === 'error' ? 'alert' : 'status'} data-memo-dictation-notice>
        <Icon name={dictationNotice.kind === 'error' ? 'warn' : 'info'} size={14} />
        <span>{dictationNotice.text}</span>
      </div>
    {/if}
    {#if draggingOver}
      <div class="drop-banner" role="status" aria-live="polite">
        <Icon name="paperclip" size={14} />
        <span>{t('Déposez vos fichiers pour les joindre à cette note')}</span>
      </div>
    {/if}
    <div class="body-split" class:with-rewrite={historyOpen || !!rewrite || !!assist} class:with-outline={!historyOpen && !rewrite && !assist && outlineOpen && headings.length > 0}>
      <NoteEditor
        bind:this={bodyEditor}
        value={initialBody}
        label={t('Texte de la note')}
        placeholder={t('Écrivez votre note…')}
        onchange={bodyChanged}
        onblur={() => left('body')}
        onview={(v) => (bodyView = v)}
        onselection={onEditorSelection}
        references={host}
        attachments={attachmentHost}
        extracts={extractHost}
        {files}
        {awaited}
        onAttachFile={pickAttachFile}
        onInsertTemplate={insertTemplate}
      />
      {#if historyOpen && memo}
        <MemoHistory
          memoId={memo.id}
          revision={memo.revision}
          current={bodyText}
          blocked={conflict}
          onRestore={restoreVersion}
          onClose={() => (historyOpen = false)}
        />
      {:else if assist}
        <MemoAssistPanel
          {assist}
          stale={assistStale}
          onApplyEdit={applyAssistEdit}
          onApplyLinks={applyAssistLinks}
          onApplyActions={applyAssistActions}
          onDismiss={dismissAssist}
        />
      {:else if rewrite}
        <aside class="rewrite-pane" aria-label={t('Proposition de reformulation')} data-memo-rewrite-panel>
          <header class="rewrite-head">
            <div class="row">
              <Icon name="ask" size={14} />
              <strong class="grow">{t('Proposition de reformulation')}</strong>
              {#if rewrite.agent === 'local'}<span class="pill">{t('IA locale')}</span>{/if}
            </div>
            {#if rewriteStale}
              <p class="rewrite-stale" role="status">{t('La note a été modifiée depuis cette reformulation.')}</p>
            {/if}
          </header>
          <div class="rewrite-body scroll" data-memo-rewrite-body>{rewrite.body}</div>
          <footer class="rewrite-actions">
            <button type="button" class="btn primary sm" data-memo-rewrite-accept onclick={() => void acceptRewrite()}>{t('Remplacer')}</button>
            <button type="button" class="btn ghost sm" data-memo-rewrite-dismiss onclick={() => void dismissRewrite()}>{t('Annuler')}</button>
          </footer>
        </aside>
      {:else if outlineOpen && headings.length > 0}
        <NoteOutline
          {headings}
          onJump={(from) => bodyEditor?.jumpTo(from, from, true)}
          onClose={() => (outlineOpen = false)}
        />
      {/if}
    </div>
    <div class="note-stats tnum" data-note-stats>
      {#if selStats}
        <span>{t('Sélection : {words} · {chars}', {
          words: tn(selStats.words, '{n} mot', '{n} mots'),
          chars: tn(selStats.chars, '{n} caractère', '{n} caractères'),
        })}</span>
      {:else}
        <span>{tn(docStats.words, '{n} mot', '{n} mots')} · {tn(docStats.chars, '{n} caractère', '{n} caractères')}</span>
      {/if}
    </div>
    {#if files.length > 0 || awaited?.length || externalLinks.length > 0}
      <footer class="cited">
        <MemoAttachments
          {files}
          awaited={awaited ?? []}
          links={externalLinks}
          onawaited={awaitedFile}
          oninsert={citeFile}
          onopen={(file) => void openFile(file)}
          onsave={(file) => void saveFile(file)}
          ondelete={deleteFile}
          onattach={pickAttachFile}
        />
      </footer>
    {/if}
    {#if memo}<footer class="cited"><Backlinks kind="note" target={String(memo.id)} /></footer>{/if}
  {/if}
</section>

<style>
  /* The panel is a container: its narrow layout (the `@container note` rules below, and the format bar's) follows its width. */
  .editor { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100%; background: var(--surface); container: note / inline-size; }
  .editor.dropping { outline: 2px dashed var(--accent); outline-offset: -4px; }
  .drop-banner {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 28px;
    font-size: var(--fs-meta);
    color: var(--accent-text);
    background: var(--accent-soft-2);
    border-bottom: 1px solid var(--accent-line);
  }
  .ehead { padding: 20px 28px 10px; display: flex; flex-direction: column; gap: 8px; border-bottom: 1px solid var(--line); }
  /* The title grows with its text, over as many lines as it takes. The grid's second copy of the text
     (`::after`, hidden) makes the row as tall as the text: no measuring, on each keystroke or not. */
  .mtitle-wrap {
    display: grid;
    min-width: 0;
    font-size: var(--fs-h2);
    font-weight: 650;
    letter-spacing: -0.01em;
    line-height: 1.25;
  }
  .mtitle-wrap::after {
    content: attr(data-value) ' ';
    grid-area: 1 / 1;
    padding: 2px 0;
    visibility: hidden;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .mtitle {
    grid-area: 1 / 1;
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
    margin: 0;
    padding: 2px 0;
    border: 0;
    outline: 0;
    resize: none;
    overflow: hidden;
    background: transparent;
    color: var(--text);
    font: inherit;
    letter-spacing: inherit;
  }
  .mtitle::placeholder { color: var(--text-3); }
  .meta { gap: 14px; color: var(--text-2); font-size: var(--fs-meta); flex-wrap: wrap; align-items: center; }
  .mi { display: inline-flex; align-items: center; gap: 6px; }
  .projsel { border: 0; background-color: transparent; color: inherit; font: inherit; margin-inline: -2px; border-radius: 5px; cursor: pointer; max-width: 220px; }
  .projsel:hover { background-color: var(--hover); }
  .tags { min-width: 160px; }
  .conf { cursor: pointer; }
  .cites { flex-basis: 100%; color: var(--text-2); }
  .empty.full { height: 100%; }
  /* « Cité dans » under the text, scrolled on its own: the editor keeps the rest of the height. */
  .cited { flex: none; max-height: 35%; overflow: auto; padding: 8px 28px 12px; border-top: 1px solid var(--line); }
  .cited:empty { display: none; }
  .unsaved { display: flex; align-items: center; gap: 8px; padding: 6px 28px; font-size: var(--fs-meta); color: var(--err-text); background: var(--err-soft); border-bottom: 1px solid var(--line); }
  .unsaved.near { color: var(--warn-text); background: var(--warn-soft); }
  .dictation-notice { display: flex; align-items: center; gap: 8px; padding: 6px 28px; font-size: var(--fs-meta); color: var(--text-2); background: var(--surface-2); border-bottom: 1px solid var(--line); }
  .dictation-notice.err { color: var(--err-text); background: var(--err-soft); }
  .body-split { flex: 1; min-height: 0; display: flex; }
  .body-split.with-rewrite { display: grid; grid-template-columns: minmax(0, 1fr) minmax(240px, 42%); }
  .body-split.with-outline { display: grid; grid-template-columns: minmax(0, 1fr) minmax(180px, 240px); }
  .note-stats {
    flex: none;
    display: flex;
    justify-content: flex-end;
    padding: 4px 28px;
    font-size: var(--fs-micro);
    color: var(--text-3);
    border-top: 1px solid var(--line);
    background: var(--surface);
  }
  .rewrite-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--bg);
  }
  .rewrite-head { padding: 12px 16px; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 6px; font-size: var(--fs-meta); }
  .rewrite-head .row { gap: 6px; align-items: center; }
  .rewrite-stale { margin: 0; color: var(--warn-text); font-size: var(--fs-micro); }
  .rewrite-body { flex: 1; min-height: 0; padding: 14px 16px; white-space: pre-wrap; line-height: 1.55; font-size: var(--fs-body); color: var(--text); }
  .rewrite-actions { display: flex; gap: 8px; padding: 10px 16px; border-top: 1px solid var(--line); background: var(--surface); }
  @media (max-width: 820px) {
    .body-split.with-rewrite,
    .body-split.with-outline { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(200px, 1fr) minmax(180px, 45%); }
    .rewrite-pane { border-left: 0; border-top: 1px solid var(--line); }
  }
  /* A narrow panel (the note beside the list of notes, 272 px at the minimum window): the header and
     the toolbar take less of the height, so that the text gets most of it (issue #1254). The body keeps
     the header's side margin (`--note-pad-x`, read by the editor's theme). */
  @container note (max-width: 480px) {
    .ehead { padding: 12px 16px 8px; gap: 6px; }
    .meta { gap: 6px 12px; }
    /* Room for a tag and « Ajouter… »: beside the folder's list they would be cut (#1288). */
    .tags { min-width: 100px; }
    .body-split { --note-pad-x: 16px; }
    .unsaved, .dictation-notice, .drop-banner, .note-stats, .cited { padding-left: 16px; padding-right: 16px; }
  }
</style>
