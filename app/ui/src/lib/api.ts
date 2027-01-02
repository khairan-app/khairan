// Couche d'accès au backend : commandes Tauri (docs/contracts.md §5) et événements.
// Trois modes :
//  - Tauri (l'app) : `invoke` / `listen` de Tauri ;
//  - HTTP (`?backend=http` dans l'URL, servi par `steno serve`) : POST /api/invoke/<commande>
//    et un flux SSE /api/events, même origine ; les opérations de fenêtre sont sans effet ;
//  - sinon (navigateur seul) : le faux backend en mémoire `mock.ts`.

import type { CalendarSource,
  CarriedPoint,
  PointState,
  NoteTemplate,
  NoteTemplateText,
  Action, ActionFilter, AgentInfo, AudioDevices, Connector, Decision, DictationStatus, DoctorItem, EventMap, EventName,
  LiveState, Meeting, MeetingAudio, MeetingDetail, MeetingFilter, MeetingSummary, ModelInfo, Note, Repo, Report,
  Permissions, PermissionKind, Request, SearchHit, Segment, Settings, TestAgentResult, VariantCheck, WakeCheck, WakeDetect, WakeText,
  ContextFile, MeetingContext, ReportTemplate, TemplateDraft, SkillStatus, CliLink, OldApp, UpdateStatus, Participant, PrepAnswer, Upcoming,
  ProjectBrief, ProjectDetail, ProjectFile, ProjectReport, ProjectSettings, ProjectSuggestion, ProjectSummary,
  AgentCapabilities, LocalModelStatus, ImportOutcome, OpenedMeetingFile, SharePreview, BulkOutcome,
  ProjectFilePreview, ProjectFileExport, ProjectImportOutcome, MergeOutcome,
  ShareSelection, SelectionShare, SelectionArchive, SavedSelectionArchive, ArchivePreview, ArchiveImportOutcome, Extract,
  RecordingImport, RecordingPreview, TranscriptPreview, TranscriptImported, TranscriptBatchPreview, TranscriptBatchOutcome, MemoImportPreview, MemoImportOutcome, Chapter, ExtractSuggestion, TagCount, Person, PersonSummary, Memo, MemoAssistAction, AwaitedFile, MemoFile, MemoFilesUsage, MemoFilter, MemoFolder, MemoFolderTree, MemoSyncDeletions, MemoSyncLink, MemoSyncPreview, MemoPage, MemoSummary, NoteBoxFilter, NoteBoxesPage, DayNote, DayNotePage, DayNoteAround, MeetingNoteCursor, MeetingNotesPage, MemoDeletion, MemosDeletion, MemosMove, MemoTrashPage, MeetingDeletion, MeetingTrashPage, MeetingsRestoration, MemoVersion, MemoVersionReason, MemoVersionText, MemosChanged, MemoCursor, LinkKind, LinkTarget, LinkRef, ResolvedLink, BacklinkPage, TranscriptTranslationPlan, TranslatedSentence
} from './types';
import type { DeviceSyncCode, DeviceSyncHeldItem, DeviceSyncSpaceChoice, DeviceSyncStatus, DeviceSyncWaiting } from './types';
import type { MeetingVoice, RememberedVoice } from './types';
import { normalizeLiveState, normalizeSettings } from './listening';
import { ApiError, apiError } from './errors';
import { t } from './i18n.svelte';

export type Unlisten = () => void;

export interface Backend {
  invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  listen<K extends EventName>(name: K, cb: (payload: EventMap[K]) => void): Promise<Unlisten>;
  /** Affiche la fenêtre principale (depuis le panneau de barre de menu) et y ouvre `route`. */
  openMain(route?: string): Promise<void>;
  /** Masque la fenêtre courante (panneau de barre de menu). */
  hideCurrent(): Promise<void>;
  /** Ouvre un lien http(s) dans le navigateur du système. */
  openExternal(url: string): Promise<void>;
  /**
   * Address the player reads a meeting's kept audio from (D-004): the app's `stenoaudio:` scheme,
   * `steno serve`'s `/api/audio/<id>` with its token, or a generated sound in the fake backend.
   * Never the audio itself through a command.
   */
  audioUrl(meetingId: string): Promise<string>;
  /**
   * Address the interface reads an attached note file from (#1095): the app's `stenofile:` scheme,
   * `steno serve`'s `/api/files/<id>` with its token, or a data URL in the fake backend.
   */
  memoFileUrl(id: number): Promise<string>;
  /**
   * HTTP backend only: `cb` runs each time the event stream comes back after a drop, when
   * events may have been missed. The Tauri and fake backends never lose their events.
   */
  onReconnect?(cb: () => void): Unlisten;
}

/** What `import_recording` takes besides the path. */
export type RecordingImportOptions = {
  title?: string;
  startedAt?: string;
  projectId?: number | null;
  confidential?: boolean;
  context?: string;
};

export const isTauri: boolean = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Mode backend HTTP (`?backend=http`) : tests e2e réels et développement sans Tauri. */
export const isHttp: boolean =
  !isTauri && typeof location !== 'undefined' && new URLSearchParams(location.search).get('backend') === 'http';

/** Code d'une réponse HTTP en échec (`{"error": "…", "code": "…"}`), s'il y en a un. */
export function httpErrorCode(body: string): string | null {
  try {
    const j = JSON.parse(body) as unknown;
    if (j && typeof j === 'object' && typeof (j as { code?: unknown }).code === 'string') return (j as { code: string }).code;
  } catch {
    // Corps non JSON.
  }
  return null;
}

/** Message d'erreur d'une réponse HTTP en échec : `{"error": "…"}`, sinon le texte brut ou le statut. */
export function httpErrorMessage(status: number, body: string): string {
  try {
    const j = JSON.parse(body) as unknown;
    if (j && typeof j === 'object' && typeof (j as { error?: unknown }).error === 'string') return (j as { error: string }).error;
    if (typeof j === 'string' && j) return j;
  } catch {
    // Corps non JSON.
  }
  return body.trim() || t('Erreur {status} du serveur Khairan.', { status });
}

/**
 * API token of `steno serve`: `?token=` in the address it prints at start. Kept for the tab's
 * session and removed from the address bar, so a reload or a route change keeps working and
 * the token does not linger in the history. Empty when absent (Playwright sends it as a header).
 */
export function httpToken(): string {
  if (typeof location === 'undefined') return '';
  const key = 'steno.serveToken';
  const url = new URL(location.href);
  const fromUrl = url.searchParams.get('token');
  if (fromUrl) {
    try {
      sessionStorage.setItem(key, fromUrl);
    } catch {
      // Storage unavailable: the token still works until the page is reloaded.
    }
    url.searchParams.delete('token');
    try {
      history.replaceState(history.state, '', url.toString());
    } catch {
      // Address bar left as is.
    }
    return fromUrl;
  }
  try {
    return sessionStorage.getItem(key) ?? '';
  } catch {
    return '';
  }
}

export function httpBackend(base = '', token = httpToken()): Backend {
  const tokenHeader: Record<string, string> = token ? { 'X-Steno-Token': token } : {};
  // Commandes traitées dans la page : pas de boîte de dialogue native hors de Tauri.
  const local: Record<string, () => unknown> = { pick_folder: () => null, pick_recording: () => null, pick_calendar_file: () => null };

  // Une seule connexion SSE, ouverte au premier abonnement ; un écouteur par nom d'événement.
  const subs = new Map<string, Set<(p: unknown) => void>>();
  let es: EventSource | null = null;
  // The stream dropped since it last opened: the next `open` is a reconnection.
  let lost = false;
  const reconnectHooks = new Set<() => void>();
  const dispatch = (name: string, payload: unknown) => {
    subs.get(name)?.forEach((cb) => {
      try {
        cb(payload);
      } catch (e) {
        console.error(e);
      }
    });
  };
  const attach = (name: string) => {
    es?.addEventListener(name, (e) => {
      let payload: unknown = null;
      try {
        payload = JSON.parse((e as MessageEvent<string>).data || 'null');
      } catch {
        return;
      }
      dispatch(name, payload);
    });
  };
  // Events sent while the stream was down are lost: each state event someone listens to is
  // read again and dispatched, `steno://meetings` makes the lists reload, a bulk
  // `steno://memos` (no note named) makes the note lists and the open note read again, and the
  // screens that keep their own copy (a meeting's transcript, an open answer) reload it in
  // `onReconnect`.
  const resync = () => {
    for (const [name, cmd] of RESYNC_STATE) {
      if (subs.get(name)?.size) backend.invoke(cmd).then((s) => dispatch(name, s)).catch(() => {});
    }
    dispatch('steno://meetings', null);
    if (subs.get('steno://memos')?.size) dispatch('steno://memos', { id: null, change: 'meta', memo: null, write_id: null, links_changed: false } satisfies MemosChanged);
    reconnectHooks.forEach((cb) => {
      try {
        cb();
      } catch (e) {
        console.error(e);
      }
    });
  };
  const ensureSource = () => {
    if (es) return;
    // `EventSource` cannot send headers: the token goes in the query string.
    es = new EventSource(`${base}/api/events${token ? `?token=${encodeURIComponent(token)}` : ''}`);
    // The browser retries on its own after a drop (one `error` per failed attempt).
    es.addEventListener('error', () => (lost = true));
    es.addEventListener('open', () => {
      // First connection: every subscriber has just loaded its own state.
      if (!lost) return;
      lost = false;
      resync();
    });
    for (const name of subs.keys()) attach(name);
  };

  const backend: Backend = {
    async invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
      if (cmd in local) return local[cmd]() as T;
      let res: Response;
      try {
        res = await fetch(`${base}/api/invoke/${encodeURIComponent(cmd)}`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', ...tokenHeader },
          body: JSON.stringify(args ?? {}),
        });
      } catch {
        throw new Error(t('Serveur Khairan injoignable.'));
      }
      const text = await res.text();
      if (!res.ok) throw new ApiError(httpErrorMessage(res.status, text), httpErrorCode(text));
      return (text ? JSON.parse(text) : null) as T;
    },
    async listen(name, cb) {
      let set = subs.get(name);
      if (!set) {
        subs.set(name, (set = new Set()));
        if (es) attach(name);
      }
      ensureSource();
      const fn = cb as (p: unknown) => void;
      set.add(fn);
      return () => set!.delete(fn);
    },
    // Une seule page dans le navigateur : « ouvrir la fenêtre principale » revient à y naviguer.
    async openMain(route) {
      if (route) location.hash = '#' + route;
      else if (location.hash.startsWith('#/tray')) location.hash = '#/meetings';
    },
    async hideCurrent() {},
    async openExternal(url) {
      window.open(url, '_blank', 'noopener,noreferrer');
    },
    async audioUrl(meetingId) {
      // An `<audio>` element sends no custom header: the token goes in the query string.
      return `${base}/api/audio/${encodeURIComponent(meetingId)}${token ? `?token=${encodeURIComponent(token)}` : ''}`;
    },
    async memoFileUrl(id) {
      // An `<img>` element sends no custom header: the token goes in the query string.
      return `${base}/api/files/${encodeURIComponent(String(id))}${token ? `?token=${encodeURIComponent(token)}` : ''}`;
    },
    onReconnect(cb) {
      reconnectHooks.add(cb);
      return () => reconnectHooks.delete(cb);
    },
  };
  return backend;
}

/** State events the HTTP backend reads again after the stream reconnects, with their command. */
const RESYNC_STATE: [EventName, string][] = [
  ['steno://live', 'live_state'],
  ['steno://settings', 'get_settings'],
  ['steno://update', 'get_update_status'],
  ['steno://device-sync', 'device_sync_status'],
];

async function tauriBackend(): Promise<Backend> {
  const core = await import('@tauri-apps/api/core');
  const ev = await import('@tauri-apps/api/event');
  const win = await import('@tauri-apps/api/window');
  return {
    invoke: (cmd, args) => core.invoke(cmd, args),
    // Listens as this window. Without a target, Tauri also delivers the events the core addresses to
    // another window: the island would follow the main window's `steno://navigate`.
    listen: (name, cb) => ev.listen(name, (e) => cb(e.payload as never), { target: win.getCurrentWindow().label }),
    async openMain(route) {
      // Rust side: the main window is shown with the Dock icon and the ⌘Tab entry
      // ("Regular" activation policy), which the WebView window API cannot do.
      await core.invoke('open_main', route ? { route } : {});
      // Only the menu bar panel may hide itself (`capabilities/tray.json`): the core hides the
      // island when the main window comes forward.
      const current = win.getCurrentWindow();
      if (current.label === 'tray') await current.hide();
    },
    async hideCurrent() {
      const current = win.getCurrentWindow();
      if (current.label === 'tray') await current.hide();
    },
    async audioUrl(meetingId) {
      return core.convertFileSrc(meetingId, 'stenoaudio');
    },
    async memoFileUrl(id) {
      return core.convertFileSrc(String(id), 'stenofile');
    },
    async openExternal(url) {
      try {
        const opener = await import('@tauri-apps/plugin-opener');
        await opener.openUrl(url);
      } catch {
        // Plugin absent ou refusé : on ne navigue jamais dans la WebView.
      }
    },
  };
}

/** The phone app's page (`mobile.html`). */
export const isPhone: boolean = typeof document !== 'undefined' && document.documentElement.dataset.app === 'phone';

const backendPromise: Promise<Backend> = isTauri
  ? isPhone
    ? import('./phoneBackend').then(async (m) => m.phoneBackend(await m.tauriBridge()))
    : tauriBackend()
  : isHttp
    ? Promise.resolve(httpBackend())
    : import('./mock').then((m) => m.createMockBackend());
/** In a browser without a core: settled once the fake backend is there. */
export const fakeBackend: Promise<unknown> | null = isTauri || isHttp ? null : backendPromise;

/** A page's own backend, asked first while the page is shown; `undefined` leaves the command to the usual one. */
export type PageBackend = (cmd: string, args?: Record<string, unknown>) => Promise<unknown> | undefined;
let pageBackend: PageBackend | undefined;
/** Returns the function that removes it. */
export function servePage(backend: PageBackend): () => void {
  pageBackend = backend;
  return () => {
    if (pageBackend === backend) pageBackend = undefined;
  };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const own = pageBackend?.(cmd, args);
  const b = own ? undefined : await backendPromise;
  try {
    return (await (own ?? b!.invoke<T>(cmd, args))) as T;
  } catch (e) {
    // Les erreurs du backend sont des chaînes dans la langue de l'interface ; certaines ont un code.
    throw apiError(e);
  }
}

/** Abonnement à un événement `steno://…`. Renvoie une fonction de désabonnement synchrone. */
export function onEvent<K extends EventName>(name: K, cb: (payload: EventMap[K]) => void): Unlisten {
  let un: Unlisten | null = null;
  let cancelled = false;
  backendPromise
    .then((b) => b.listen(name, cb))
    .then((u) => {
      if (cancelled) u();
      else un = u;
    })
    .catch(() => {});
  return () => {
    cancelled = true;
    un?.();
  };
}

/**
 * Runs `cb` each time the event stream comes back after a drop (HTTP backend only): a screen
 * that keeps state fed by individual events (`steno://segment`, `steno://request`) reloads it
 * there. Never called on the first connection. Returns a synchronous unsubscribe function.
 */
export function onResync(cb: () => void): Unlisten {
  let un: Unlisten | undefined;
  let cancelled = false;
  backendPromise
    .then((b) => {
      const u = b.onReconnect?.(cb);
      if (cancelled) u?.();
      else un = u;
    })
    .catch(() => {});
  return () => {
    cancelled = true;
    un?.();
  };
}

export async function openMain(route?: string): Promise<void> {
  return (await backendPromise).openMain(route);
}
export async function hideCurrent(): Promise<void> {
  return (await backendPromise).hideCurrent();
}
export async function openExternal(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url)) return;
  return (await backendPromise).openExternal(url);
}

/** `start_meeting` arguments, in camelCase like every Tauri command (`inPerson`, `projectId`). */
export function startMeetingArgs(title?: string, inPerson = false, projectId?: number | null): Record<string, unknown> {
  return { ...(title ? { title } : {}), ...(inPerson ? { inPerson: true } : {}), ...(projectId ? { projectId } : {}) };
}

/**
 * Largest document attached to a meeting or a project: the core's `context::MAX_FILE_BYTES`
 * (crates/khairan-core/src/context/mod.rs, contract §5, 20 MB). The core stays the authority;
 * checking here first spares the WebView from reading and base64-encoding a file it would
 * refuse anyway. `document-size.test.ts` keeps both values equal.
 */
export const MAX_DOCUMENT_BYTES = 20 * 1024 * 1024;

/** Refuses a document over `MAX_DOCUMENT_BYTES` before it is read, with the core's message. */
function checkDocumentSize(file: File): void {
  if (file.size > MAX_DOCUMENT_BYTES) {
    throw new ApiError(t('« {name} » dépasse {n} Mo', { name: file.name, n: MAX_DOCUMENT_BYTES / 1024 / 1024 }));
  }
}

/** Contenu d'un fichier en base64 (sans l'en-tête `data:`). */
export async function fileBase64(file: Blob): Promise<string> {
  const bytes = new Uint8Array(await file.arrayBuffer());
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

/** The address of an attached file for paper: a photo then comes without what it says besides its picture, such as the place
 *  where it was taken (`khairan_core::memo_files::for_paper`). The fake backend's addresses are the files themselves. */
export const forPaper = (url: string): string => (url.startsWith('data:') ? url : `${url}${url.includes('?') ? '&' : '?'}paper`);

export const api = {
  // Direct
  liveState: () => call<LiveState>('live_state').then(normalizeLiveState),
  startMeeting: (title?: string, inPerson = false, projectId?: number | null) =>
    call<Meeting>('start_meeting', startMeetingArgs(title, inPerson, projectId)),
  stopMeeting: () => call<null>('stop_meeting'),
  /** Closes the « L’appel est terminé » message: listening goes on (#1291). */
  dismissCallEndNotice: () => call<null>('dismiss_call_end_notice'),
  /** The meeting whose window after a stop is to be shown, once. */
  takeStopPrompt: () => call<string | null>('take_stop_prompt'),
  /** Listens to a stopped meeting again, while `MeetingContext.resumable_until` allows it. */
  resumeStoppedMeeting: (id: string) => call<Meeting>('resume_stopped_meeting', { id }),
  /** Writes the text of a meeting recorded by this phone again, after it failed. */
  retryTranscription: (id: string) => call<null>('retry_transcription', { id }),
  setAside: (on: boolean) => call<null>('set_aside', { on }),
  setMicMuted: (on: boolean) => call<null>('set_mic_muted', { on }),
  setLiveConfidential: (on: boolean) => call<null>('set_live_confidential', { on }),
  /** The language of the text of the meeting being recorded, else of the next one only. */
  setLiveLanguage: (language: string | null) => call<null>('set_live_language', { language }),
  dictationState: () => call<DictationStatus>('dictation_state'),
  startDictation: (memoId?: number | null, hold = false) =>
    call<DictationStatus>('start_dictation', { ...(memoId != null ? { memoId } : {}), ...(hold ? { hold: true } : {}) }),
  stopDictation: () => call<null>('stop_dictation'),
  cancelDictation: () => call<null>('cancel_dictation'),
  handOverDictation: (id: string) => call<null>('hand_over_dictation', { id }),

  // Demandes
  ask: (query: string, meetingId?: string) =>
    call<Request>('ask', meetingId ? { query, meetingId } : { query }),
  /** Question sur l'historique ; `projectId` : sur les réunions de ce projet seulement. */
  askHistory: (query: string, projectId?: number) => call<Request>('ask_history', projectId ? { query, projectId } : { query }),
  cancelRequest: (id: string) => call<null>('cancel_request', { id }),
  /** `projectId`: its questions and those of its meetings. `before`: the page after that request. */
  recentRequests: (limit: number, projectId?: number, before?: string) =>
    call<Request[]>('recent_requests', { limit, projectId, before }),

  // Réunions
  listMeetings: (filter: MeetingFilter = {}) => call<MeetingSummary[]>('list_meetings', { filter }),
  getMeeting: (id: string) => call<MeetingDetail>('get_meeting', { id }),
  getTranscript: (id: string, includePrivate: boolean) =>
    call<Segment[]>('get_transcript', { id, includePrivate }),
  getReportVersion: (id: string, version: number) => call<Report>('get_report_version', { id, version }),
  editReport: (id: string, markdown: string) => call<Report>('edit_report', { id, markdown }),
  restoreReportVersion: (id: string, version: number) => call<Report>('restore_report_version', { id, version }),
  renameMeeting: (id: string, title: string) => call<null>('rename_meeting', { id, title }),
  /** Gives the meeting exactly these tags; returns them as saved (#1034). */
  setMeetingTags: (id: string, tags: string[]) => call<string[]>('set_meeting_tags', { id, tags }),
  /** Adds and removes tags on several meetings; returns how many changed. */
  tagMeetings: (ids: string[], add: string[], remove: string[]) => call<number>('tag_meetings', { ids, add, remove }),
  /** Every tag used on a meeting or a note, with its number of meetings and of notes. */
  listTags: () => call<TagCount[]>('list_tags'),
  /**
   * The notes outside meetings (#1081), most recently changed first, with their bodies: 50 by default, 200 at most (#1147).
   * @deprecated No screen uses it since #1111: use `listMemoSummaries` and `getMemo`.
   */
  listMemos: (filter?: MemoFilter) => call<Memo[]>('list_memos', { filter }),
  /** A page of notes without their bodies (#1111): 50 by default, 200 at most; `next` is the `after` of the next page. */
  listMemoSummaries: (filter?: MemoFilter) => call<MemoPage>('list_memo_summaries', { filter }),
  getMemo: (id: number) => call<Memo>('get_memo', { id }),
  /**
   * `writeId` comes back as `write_id` in the `steno://memos` of the new note, as for `updateMemo`.
   * With `folderId` (#1221), the note is created in that folder and its project.
   */
  createMemo: (input: {
    title?: string;
    body?: string;
    projectId?: number | null;
    folderId?: number | null;
    confidential?: boolean;
    writeId?: number;
  }) => call<Memo>('create_memo', input),
  /**
   * A field left out stays as it is; `projectId: null` takes the note out of its project. Answers with the note's summary (no body).
   * `writeId` comes back as `write_id` in the `steno://memos` of this change: the editor's own save, told from others'.
   * With `baseRevision`, a note changed since that revision is left as it is and the call fails with the code
   * `memo_conflict` (`MEMO_CONFLICT`).
   * `replacing`: the new `body` is not what the user typed (a text of the AI, a restored version…): the text it
   * replaces is always kept in the note's history (#1168).
   */
  updateMemo: (
    id: number,
    patch: { title?: string; body?: string; projectId?: number | null; confidential?: boolean; baseRevision?: number; writeId?: number; replacing?: MemoVersionReason },
  ) =>
    // The app reads an absent and a null `projectId` alike, so `clearProject` says it apart there.
    call<MemoSummary>('update_memo', patch.projectId === null ? { id, ...patch, clearProject: true } : { id, ...patch }),
  /** Moves a note to the trash, or deletes it outright when it is blank (`trashed: false`, #1169). */
  deleteMemo: (id: number) => call<MemoDeletion>('delete_memo', { id }),
  /** Several notes to the trash in one transaction (#1242), at most 1,000 ids a call (`MAX_BULK_IDS`). */
  deleteMemos: (ids: number[]) => call<MemosDeletion>('delete_memos', { ids }),
  /** Lists trashed notes, most recently deleted first (#1169). */
  listTrashedMemos: (opts?: { limit?: number; offset?: number }) => call<MemoTrashPage>('list_trashed_memos', opts ?? {}),
  /** Restores a note from the 30-day trash (#1169). */
  restoreMemo: (id: number) => call<Memo>('restore_memo', { id }),
  /** Permanently deletes a trashed note and releases its unreferenced attachments (#1169). */
  permanentlyDeleteMemo: (id: number) => call<null>('permanently_delete_memo', { id }),
  /** Permanently deletes every note in the trash (#1169). */
  emptyMemoTrash: () => call<number>('empty_memo_trash'),
  /** Gives the note exactly these tags; returns them as saved. */
  setMemoTags: (id: number, tags: string[]) => call<string[]>('set_memo_tags', { id, tags }),
  /** Pins or unpins a note (#1171). Local presentation only. */
  setMemoPinned: (id: number, pinned: boolean) => call<Memo>('set_memo_pinned', { id, pinned }),
  /** Duplicates a note (#1171): body, tags, project, folder and confidentiality, unpinned. */
  duplicateMemo: (id: number) => call<Memo>('duplicate_memo', { id }),
  /** What the home screen shows of today's note (#1178), `null` when it does not exist. */
  getDayNote: () => call<DayNote | null>('get_day_note'),
  /** Adds a line, with the current time, to today's note, created with its first line (#1178). */
  addDayNoteLine: (text: string, writeId?: number) => call<DayNote>('add_day_note_line', { text, writeId }),
  /** The notes of the day a filter keeps, latest day first, those before the day `before` (#1178). */
  listDayNotes: (filter?: MemoFilter, before?: string, limit?: number) => call<DayNotePage>('list_day_notes', { filter, before, limit }),
  /** The notes taken in meetings for the « Notes » list (#1297): one row per meeting with notes. */
  listMeetingNotes: (filter?: MemoFilter, after?: MeetingNoteCursor, limit?: number) => call<MeetingNotesPage>('list_meeting_notes', { filter, after, limit }),
  /** A note of the day and its neighbours, `null` for any other note (#1178). */
  getDayNoteAround: (id: number) => call<DayNoteAround | null>('get_day_note_around', { id }),
  // Note templates (#1172).
  listNoteTemplates: () => call<NoteTemplate[]>('list_note_templates'),
  getNoteTemplate: (id: number) => call<NoteTemplateText>('get_note_template', { id }),
  saveNoteTemplate: (memoId: number, name: string, replace = false) => call<NoteTemplate>('save_note_template', { memoId, name, replace }),
  renameNoteTemplate: (id: number, name: string) => call<NoteTemplate>('rename_note_template', { id, name }),
  deleteNoteTemplate: (id: number) => call<void>('delete_note_template', { id }),
  /** Cites the note at the top of a planned meeting's notes (#1173). */
  attachMemoToMeeting: (id: number, meetingId: string) => call<Note>('attach_memo_to_meeting', { id, meetingId }),
  /**
   * Moves a note into a folder and its project, or, without `folderId`, to the root of `projectId`
   * (absent: « No project ») (#1221). A confidential project makes the note confidential; leaving
   * one never makes it public.
   */
  moveMemo: (id: number, to: { folderId?: number | null; projectId?: number | null }) =>
    call<MemoSummary>('move_memo', { id, ...to }),
  /** `moveMemo` for several notes to the same place, all or nothing in one transaction (#1242), at most 1,000 ids a call. */
  moveMemos: (ids: number[], to: { folderId?: number | null; projectId?: number | null }) =>
    call<MemosMove>('move_memos', { ids, ...to }),
  /** Every note folder with its counts, and the counts of each project's root (#1221). */
  listMemoFolders: () => call<MemoFolderTree>('list_memo_folders'),
  /** Creates a folder under `parentId`, or at the root of `projectId` (absent: « No project ») (#1221). */
  createMemoFolder: (name: string, at: { parentId?: number | null; projectId?: number | null } = {}) =>
    call<MemoFolder>('create_memo_folder', { name, ...at }),
  /** Renames a folder (#1221). */
  renameMemoFolder: (id: number, name: string) => call<MemoFolder>('rename_memo_folder', { id, name }),
  /**
   * Moves a folder, with its sub-folders and notes, under `parentId` or to the root of `projectId`,
   * at `position` among its new siblings (absent: last) (#1221).
   */
  moveMemoFolder: (id: number, to: { parentId?: number | null; projectId?: number | null; position?: number }) =>
    call<MemoFolder>('move_memo_folder', { id, ...to }),
  /** Deletes a folder and its sub-folders, moving their notes to the 30-day trash; returns how many (#1221). */
  deleteMemoFolder: (id: number) => call<number>('delete_memo_folder', { id }),
  /** What a folder on disk holds before it is linked: names and sizes only (#1245). */
  inspectMemoSyncFolder: (dir: string) => call<MemoSyncPreview>('inspect_memo_sync_folder', { dir }),
  /**
   * Links a folder on disk to the root of `projectId` or to the note folder `folderId` (exactly one) (#1245): the
   * first pass runs in the background and comes as `steno://memo-sync`.
   */
  linkMemoFolder: (dir: string, to: { projectId?: number; folderId?: number }) =>
    call<MemoSyncLink>('link_memo_folder', { dir, ...to }),
  /** Drops a link with a folder on disk; its notes and files stay (#1245). */
  unlinkMemoFolder: (id: number) => call<null>('unlink_memo_folder', { id }),
  /** Every link with a folder on disk, oldest first (#1245). */
  listMemoSyncLinks: () => call<MemoSyncLink[]>('list_memo_sync_links'),
  /**
   * Resumes a paused link; after many files disappeared, `deletions` says what to do with their notes (#1245). A folder left
   * to another computer is kept by this one instead, or by both when these are two folders (`apart`).
   */
  resumeMemoSync: (id: number, deletions?: MemoSyncDeletions, apart?: boolean) =>
    call<MemoSyncLink>('resume_memo_sync', { id, deletions, apart }),
  updateRenamedWikilinks: (id: number, update: boolean) => call<MemoSyncLink>('update_renamed_wikilinks', { id, update }),
  /** The sync between the user's own devices, whole; then followed by `steno://device-sync`. */
  deviceSyncStatus: () => call<DeviceSyncStatus>('device_sync_status'),
  /** Turns the direct way (Wi-Fi, Tailscale) on or off. */
  deviceSyncSetDirect: (on: boolean) => call<DeviceSyncStatus>('device_sync_set_direct', { on }),
  /** A code to link another device, carrying the addresses of the ways ticked; the former one stops working. */
  deviceSyncNewCode: (ways: { wifi: boolean; tailscale: boolean }) => call<DeviceSyncCode>('device_sync_new_code', ways),
  /** The code shown stops working: hidden, or its page left. */
  deviceSyncCancelCode: () => call<null>('device_sync_cancel_code'),
  /**
   * Links this computer to the one that gave `code`: answers once the other accepted, the first exchange goes on in the
   * background (`progress`). It leaves the devices it was linked to before. `dir`: the folder of the other one's online
   * space, to join it there when no address answers.
   */
  deviceSyncJoin: (code: string, dir?: string) => call<DeviceSyncStatus>('device_sync_join', { code, dir }),
  /** Takes a device out: it keeps what it already has, and gets nothing more. */
  deviceSyncRemoveDevice: (id: string) => call<DeviceSyncStatus>('device_sync_remove_device', { id }),
  /** The online spaces found on this computer. */
  deviceSyncSpaces: () => call<DeviceSyncSpaceChoice[]>('device_sync_spaces'),
  /** The folder the encrypted files go through (code `SPACE_OF_OTHERS`: join them instead); `null` stops using one. */
  deviceSyncSetSpace: (dir: string | null) => call<DeviceSyncStatus>('device_sync_set_space', { dir }),
  /** Exchanges now with every device that can be reached, without waiting for the next time. */
  deviceSyncNow: () => call<null>('device_sync_now'),
  /** What was written here and that no other device was told of yet. */
  deviceSyncWaiting: () => call<DeviceSyncWaiting>('device_sync_waiting'),
  /** What `held` counts, one by one, the last first. */
  deviceSyncHeldItems: () => call<DeviceSyncHeldItem[]>('device_sync_held_items'),
  /** Answers `held`: does the same deletions here, or keeps everything, which brings it back on the other devices. */
  deviceSyncAnswerDeletions: (remove: boolean) => call<DeviceSyncStatus>('device_sync_answer_deletions', { delete: remove }),
  /** Stops the sync on this computer; the data stays here and on the others. */
  deviceSyncLeave: () => call<DeviceSyncStatus>('device_sync_leave'),
  /** Queues an AI rewrite of a note on request (#1084). */
  rewriteMemo: (id: number) => call<Memo>('rewrite_memo', { id }),
  /** Applies the waiting AI rewrite proposal of a note (#1084), checking `baseRevision` (#1152). */
  acceptMemoRewrite: (id: number, opts?: { baseRevision?: number; writeId?: number }) =>
    call<Memo>('accept_memo_rewrite', { id, ...opts }),
  /** Dismisses the waiting AI rewrite proposal and cancels any pending rewrite job (#1084). */
  /** The earlier texts of a note (#1168), newest first, without their text. */
  listMemoVersions: (id: number) => call<MemoVersion[]>('list_memo_versions', { id }),
  /** A version of a note, with its text (#1168). */
  getMemoVersion: (id: number, versionId: number) => call<MemoVersionText>('get_memo_version', { id, versionId }),
  /** Deletes a note's history, not its text (#1168). Returns how many versions it had. */
  deleteMemoVersions: (id: number) => call<number>('delete_memo_versions', { id }),
  dismissMemoRewrite: (id: number) => call<Memo>('dismiss_memo_rewrite', { id }),
  /** Queues a remote agent edit, link suggestion or action extraction on a public note (#1101). */
  assistMemo: (id: number, action: MemoAssistAction, opts?: { selection?: string; targetLang?: string }) =>
    call<Memo>('assist_memo', { id, action, ...opts }),
  /** Dismisses the waiting agent assist proposal and cancels any pending assist job (#1101). */
  dismissMemoAssist: (id: number) => call<Memo>('dismiss_memo_assist', { id }),
  /** What a note can cite whose title matches `query` (#1092); every kind when `kinds` is absent, none for an empty list. */
  findLinkTargets: (q: { query: string; kinds?: LinkKind[]; projectId?: number; limit?: number; memoId?: number }) => call<LinkTarget[]>('find_link_targets', q),
  /** What each chip shows of these references (500 at most), in the same order. */
  resolveLinks: (links: LinkRef[]) => call<ResolvedLink[]>('resolve_links', { links }),
  /**
   * The note each `[[Name]]` of the note `memoId` means in its linked folder (500 at most), in the same order;
   * `null` for one that stays text (#1276).
   */
  resolveWikilinks: (memoId: number, names: string[]) => call<(ResolvedLink | null)[]>('resolve_wikilinks', { memoId, names }),
  /** The note as Markdown. */
  exportMemo: (id: number) => call<string>('export_memo', { id }),
  /** The text on screen with its references read as the export reads them, for a copy or a print (#1175). */
  renderMemoCopy: (id: number, body: string) => call<string>('render_memo_copy', { id, body }),
  /**
   * The notes that cite a note, a meeting (its actions, decisions and extracts too), a person (merged spellings too),
   * a project or an extract (« Cité dans », #1094): 20 by default, 100 at most; `next` is the `cursor` of the next page.
   */
  listBacklinks: (q: { kind: LinkKind; target: string; limit?: number; cursor?: MemoCursor }) => call<BacklinkPage>('list_backlinks', q),
  /** The files attached to a note (#1095), in the order they were added. */
  listMemoFiles: (memoId: number) => call<MemoFile[]>('list_memo_files', { memoId }),
  /** The files attached to a note on another of the user's devices, not here yet. */
  listAwaitedFiles: (memoId: number) => call<AwaitedFile[]>('list_awaited_files', { memoId }),
  /** Attaches a file (content in base64, 20 MB at most) to a note that already has an id. */
  addMemoFile: (memoId: number, name: string, dataBase64: string) => call<MemoFile>('add_memo_file', { memoId, name, dataBase64 }),
  /** Attaches a browser `File` or clipboard `Blob` to a note (checks size before encoding). */
  addMemoBrowserFile: async (memoId: number, file: Blob, name?: string) => {
    const filename = (name ?? (file instanceof File ? file.name : '')).trim() || 'fichier';
    if (file.size > MAX_DOCUMENT_BYTES) {
      throw new ApiError(t('« {name} » dépasse {n} Mo', { name: filename, n: MAX_DOCUMENT_BYTES / 1024 / 1024 }));
    }
    return call<MemoFile>('add_memo_file', { memoId, name: filename, dataBase64: await fileBase64(file) });
  },
  /** Address an `<img>` reads an attached note file from (#1095); `paper`: to be printed, or put in a PDF. */
  memoFileUrl: async (id: number, use?: 'paper') => {
    const url = await (await backendPromise).memoFileUrl(id);
    return use ? forPaper(url) : url;
  },
  /** Attaches a file dropped on the note, by its path (app only: null under `steno serve`). */
  addMemoFilePath: (memoId: number, path: string) => call<MemoFile | null>('add_memo_file_path', { memoId, path }),
  /** Deletes an attachment; its file goes at once when no other attachment has the same content. */
  deleteMemoFile: (id: number) => call<null>('delete_memo_file', { id }),
  /** "Save as…" window, then a copy of the attachment: where it was written, null if cancelled (or outside the app). */
  saveMemoFile: (id: number) => call<string | null>('save_memo_file', { id }),
  /** Opens a document or a media file in the system's default app (app only); other files are refused: save them. */
  openMemoFile: (id: number) => call<null>('open_memo_file', { id }),
  /** "Save as…" window, then the note and its attachments as a `.zip`: where it was written, null if cancelled (or outside the app). */
  saveMemoArchive: (id: number) => call<string | null>('save_memo_archive', { id }),
  /** Space the attached files take on disk. */
  memoFilesUsage: () => call<MemoFilesUsage>('memo_files_usage'),
  /** A person's page (#1035): their meetings, open actions and decisions; null when no meeting holds that name. */
  getPerson: (key: string) => call<Person | null>('get_person', { key }),
  /** The people whose name contains `query`, most recently met first (at most 20). */
  findPeople: (query: string) => call<PersonSummary[]>('find_people', { query }),
  /** The same person under two spellings: `other` now belongs to the person `key`. */
  mergePeople: (key: string, other: string) => call<Person>('merge_people', { key, other }),
  /** A spelling merged by hand is its own person again; false when it was not merged. */
  separatePerson: (key: string) => call<boolean>('separate_person', { key }),
  setConfidential: (id: string, on: boolean) => call<null>('set_confidential', { id, on }),
  /** Whether the meeting keeps its audio (D-004): its state, size, length and cuts, never the audio. */
  getMeetingAudio: (id: string) => call<MeetingAudio>('get_meeting_audio', { id }),
  /** Keeps the meeting's audio, or deletes it at once (« Supprimer l'audio »). */
  setKeepAudio: (id: string, on: boolean) => call<MeetingAudio>('set_keep_audio', { id, on }),
  /** Address of the meeting's kept audio for the player. */
  meetingAudioUrl: async (id: string) => (await backendPromise).audioUrl(id),
  deleteMeeting: (id: string) => call<null>('delete_meeting', { id }),
  /** To the meetings' trash for 30 days (#1258). */
  trashMeeting: (id: string) => call<MeetingDeletion>('trash_meeting', { id }),
  trashMeetings: (ids: string[]) => call<BulkOutcome<string>>('trash_meetings', { ids }),
  listTrashedMeetings: (opts?: { limit?: number; offset?: number }) => call<MeetingTrashPage>('list_trashed_meetings', opts ?? {}),
  restoreMeeting: (id: string) => call<Meeting>('restore_meeting', { id }),
  restoreMeetings: (ids: string[]) => call<MeetingsRestoration>('restore_meetings', { ids }),
  permanentlyDeleteMeeting: (id: string) => call<null>('permanently_delete_meeting', { id }),
  emptyMeetingTrash: () => call<number>('empty_meeting_trash'),
  /** What deleting these meetings would delete and leave out (live, planned…); nothing is deleted. */
  previewDeleteMeetings: (ids: string[]) => call<BulkOutcome<string>>('preview_delete_meetings', { ids }),
  /** Deletes these meetings; those that cannot be are left out, with the reason. */
  deleteMeetings: (ids: string[]) => call<BulkOutcome<string>>('delete_meetings', { ids }),
  /** `rememberVoice`: the box « Se souvenir de sa voix sur cet ordinateur ». */
  renameSpeaker: (meetingId: string, label: string, displayName: string, rememberVoice = false) =>
    call<null>('rename_speaker', { meetingId, label, displayName, rememberVoice }),
  /** What is known of the voices of a meeting's speakers (D-027). */
  meetingVoices: (meetingId: string) => call<MeetingVoice[]>('meeting_voices', { meetingId }),
  refuseVoice: (meetingId: string, label: string) => call<null>('refuse_voice', { meetingId, label }),
  listRememberedVoices: () => call<RememberedVoice[]>('list_remembered_voices'),
  forgetVoice: (id: string) => call<null>('forget_voice', { id }),
  forgetAllVoices: () => call<null>('forget_all_voices'),
  /** `before`: a line of a planned meeting's notepad, the new one goes right above it. */
  addNote: (meetingId: string, text: string, before?: number) =>
    call<Note>('add_note', before === undefined ? { meetingId, text } : { meetingId, text, before }),
  updateNote: (id: number, text: string) => call<null>('update_note', { id, text }),
  deleteNote: (id: number) => call<null>('delete_note', { id }),
  /** Puts back a notepad line removed then brought back by Undo, with its time, kind and source. */
  restoreNote: (meetingId: string, n: Pick<Note, 'text' | 'ts' | 'at_s' | 'kind' | 'private' | 'source'>) =>
    call<Note>('restore_note', { meetingId, text: n.text, ts: n.ts, atS: n.at_s, kind: n.kind, private: n.private, source: n.source }),
  /** A planned point's state set by hand (#1098); a summary written again keeps it. */
  setPointState: (noteId: number, state: PointState) => call<null>('set_point_state', { noteId, state }),
  /** Carries the points not covered over to the end of the planned meeting `targetId`'s notes. */
  carryPoints: (meetingId: string, targetId: string) => call<CarriedPoint[]>('carry_points', { meetingId, targetId }),
  undoCarryPoints: (carried: CarriedPoint[]) => call<null>('undo_carry_points', { carried }),
  /** "Mark this moment" in the meeting being listened to (`meetingId`: the live meeting by default). */
  markMoment: (meetingId?: string) => call<Note>('mark_moment', { meetingId: meetingId ?? null }),
  // Extracts (issue #947): saved passages of a transcript.
  /** A meeting's extracts, or a project's, or all of them. */
  listExtracts: (filter: { meetingId?: string; projectId?: number } = {}) =>
    call<Extract[]>('list_extracts', { ...(filter.meetingId ? { meetingId: filter.meetingId } : {}), ...(filter.projectId ? { projectId: filter.projectId } : {}) }),
  /** One extract with its sentences, or `null` when unknown / deleted (#1093). */
  getExtract: (id: number) => call<Extract | null>('get_extract', { id }),
  /** Saves sentences (never an aside), or the passage around a marked moment (`noteId`), as an extract. */
  createExtract: (meetingId: string, from: { segmentIds: number[] } | { noteId: number }, title?: string) =>
    call<Extract>('create_extract', { meetingId, ...from, ...(title?.trim() ? { title } : {}) }),
  /** Changes an extract's title or comment (empty: none). */
  renameExtract: (id: number, title: string) => call<Extract>('rename_extract', { id, title }),
  deleteExtract: (id: number) => call<null>('delete_extract', { id }),
  /** The extract as text with its context line, or as Markdown. */
  exportExtract: (id: number, format: 'txt' | 'markdown') => call<string>('export_extract', { id, format }),
  /** App: "Save as…" window, then the text or Markdown file written by the core; the path, or null if cancelled. */
  saveExtract: (id: number, format: 'txt' | 'markdown') => call<string | null>('save_extract', { id, format }),
  /** The extract as a `.steno` file (base64), protected by `password` when one is given. */
  exportExtractFile: (id: number, password?: string) => call<string>('export_extract_file', { id, ...(password ? { password } : {}) }),
  /** App: "Save as…" window, then the extract's `.steno` file written by the core; the path, or null if cancelled. */
  saveExtractFile: (id: number, password?: string) => call<string | null>('save_extract_file', { id, ...(password ? { password } : {}) }),
  /** App: "Save as…" window, then the extract's audio cut from its meeting's kept audio by the core; the path, or null if cancelled (and outside the app). */
  saveExtractAudio: (id: number) => call<string | null>('save_extract_audio', { id }),
  // Chapters and suggested extracts (issue #1030), written by the summary job.
  /** The chapters of a meeting's transcript, in its order. */
  listChapters: (meetingId: string) => call<Chapter[]>('list_chapters', { meetingId }),
  /** The extracts the summary suggests: none is saved until the user keeps it. */
  listExtractSuggestions: (meetingId: string) => call<ExtractSuggestion[]>('list_extract_suggestions', { meetingId }),
  /** Keeps a suggestion as an extract (title: the suggestion's unless one is given). */
  keepExtractSuggestion: (id: number, title?: string) => call<Extract>('keep_extract_suggestion', { id, ...(title?.trim() ? { title } : {}) }),
  dismissExtractSuggestion: (id: number) => call<null>('dismiss_extract_suggestion', { id }),
  regenerateReport: (id: string) => call<null>('regenerate_report', { id }),

  // Contexte, documents et format du compte rendu
  getMeetingContext: (id: string) => call<MeetingContext>('get_meeting_context', { id }),
  setMeetingContext: (id: string, text: string, template: string | null) =>
    call<MeetingContext>('set_meeting_context', { id, text, template }),
  /** Joint un fichier choisi dans la page : son contenu part en base64, le texte est extrait par le cœur. */
  addContextFile: async (id: string, file: File) => {
    checkDocumentSize(file);
    return call<ContextFile>('add_context_file', { id, name: file.name, data: await fileBase64(file) });
  },
  deleteContextFile: (fileId: number) => call<null>('delete_context_file', { fileId }),
  listReportTemplates: () => call<ReportTemplate[]>('list_report_templates'),
  stenoSkillStatus: () => call<SkillStatus>('steno_skill_status'),
  /** Copie le skill « Khairan » dans les agents présents et déclare le serveur MCP `steno`. */
  installStenoSkill: () => call<SkillStatus>('install_steno_skill'),
  /** macOS: makes the CLI bundled in Khairan.app available in the terminal (`~/.local/bin/khairan`). */
  linkCli: () => call<CliLink>('link_cli'),
  /** Format proposé par l'agent à partir d'un compte rendu collé (à relire, non enregistré). */
  templateFromExample: (example: string) => call<TemplateDraft>('template_from_example', { example }),
  /** La rédaction du compte rendu part sans attendre la fin du délai de contexte. */
  reportNow: (id: string) => call<null>('report_now', { id }),
  /** Le compte rendu (ou la corrélation) qui attend le quota part tout de suite avec cet agent, cette fois seulement. */
  retryWithAgent: (id: string, agent: string) => call<null>('retry_with_agent', { id, agent }),
  correlate: (id: string) => call<null>('correlate', { id }),
  /** The export's text; a Word file (`docx`) in base64. `language`: with that translation of the summary. */
  exportMeeting: (id: string, format: 'markdown' | 'txt' | 'srt' | 'vtt' | 'docx' = 'markdown', language?: string) =>
    call<string>('export_meeting', { id, ...(format === 'markdown' ? {} : { format }), ...(language ? { language } : {}) }),
  saveExport: (id: string, format: 'markdown' | 'txt' | 'srt' | 'vtt' | 'docx', language?: string) =>
    call<string | null>('save_export', { id, format, ...(language ? { language } : {}) }),
  transcriptTranslationPlan: (meetingId: string, language: string) =>
    call<TranscriptTranslationPlan>('transcript_translation_plan', { meetingId, language }),
  translateTranscript: (meetingId: string, language: string) => call<null>('translate_transcript', { meetingId, language }),
  transcriptTranslation: (meetingId: string, language: string) =>
    call<TranslatedSentence[]>('transcript_translation', { meetingId, language }),
  cancelTranscriptTranslation: (meetingId: string) => call<null>('cancel_transcript_translation', { meetingId }),
  deleteTranscriptTranslation: (meetingId: string, language: string) => call<null>('delete_transcript_translation', { meetingId, language }),
  translateReport: (meetingId: string, language: string) => call<null>('translate_report', { meetingId, language }),
  reportTranslation: (meetingId: string, language: string) => call<string>('report_translation', { meetingId, language }),
  cancelReportTranslation: (meetingId: string) => call<null>('cancel_report_translation', { meetingId }),
  deleteReportTranslation: (meetingId: string, language: string) => call<null>('delete_report_translation', { meetingId, language }),
  /**
   * The meeting as a `.steno` file (base64), with its transcript (never the asides) when asked,
   * protected by `password` when one is given.
   */
  exportMeetingFile: (id: string, transcript = false, password?: string) =>
    call<string>('export_meeting_file', { id, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /** App: "Save as…" window, then the `.steno` file written by the core; the path, or null if cancelled. */
  saveMeetingFile: (id: string, transcript = false, password?: string) =>
    call<string | null>('save_meeting_file', { id, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /**
   * What a `.steno` file (base64) holds and the local meeting it already is; nothing is written. A
   * protected file without its password fails with the code `password_required`.
   */
  inspectMeetingFile: (data: string, password?: string) =>
    call<SharePreview>('inspect_meeting_file', password ? { data, password } : { data }),
  /** The `.steno` file at `path`, read by the core (bounded): its content and what it holds; nothing is written. */
  openMeetingFile: (path: string, password?: string) =>
    call<OpenedMeetingFile>('open_meeting_file', password ? { path, password } : { path }),
  /** App: the `.steno` files the OS asked Khairan to open since the last call (taken once). */
  takeOpenedFiles: () => call<string[]>('take_opened_files'),
  /** App: the audio or video file picked in the system's dialog; `null` when cancelled, and outside the app. */
  pickRecording: () => call<string | null>('pick_recording'),
  /** What the import window shows of a recording; only its name, size and dates are read. */
  inspectRecording: (path: string) => call<RecordingPreview>('inspect_recording', { path }),
  /** Starts importing a recording; progress comes as `steno://recording-import`. */
  importRecording: (path: string, o: RecordingImportOptions = {}) =>
    call<RecordingImport>('import_recording', {
      path,
      ...(o.title ? { title: o.title } : {}),
      ...(o.startedAt ? { startedAt: o.startedAt } : {}),
      ...(o.projectId != null ? { projectId: o.projectId } : {}),
      confidential: !!o.confidential,
      ...(o.context ? { context: o.context } : {}),
    }),
  cancelRecordingImport: (id: string) => call<null>('cancel_recording_import', { id }),
  /** The import in progress, or the last one since the app started. */
  recordingImport: () => call<RecordingImport | null>('recording_import'),
  /** App: the transcript file picked in the system's dialog; `null` when cancelled, and outside the app. */
  pickTranscript: () => call<string | null>('pick_transcript'),
  /** What the import window shows of a transcript: read and parsed, nothing written. */
  inspectTranscript: (path: string) => call<TranscriptPreview>('inspect_transcript', { path }),
  /** Imports a transcript as a done meeting (or finds the one already imported from it). */
  importTranscript: (path: string, o: RecordingImportOptions = {}) =>
    call<TranscriptImported>('import_transcript', {
      path,
      ...(o.title ? { title: o.title } : {}),
      ...(o.startedAt ? { startedAt: o.startedAt } : {}),
      ...(o.projectId != null ? { projectId: o.projectId } : {}),
      confidential: !!o.confidential,
      ...(o.context ? { context: o.context } : {}),
    }),
  /** App: the folder of transcripts (`folder`) or the Granola export (`.csv`) picked in the system's dialog; `null` when cancelled, and outside the app. */
  pickTranscriptBatch: (folder: boolean) => call<string | null>('pick_transcript_batch', { folder }),
  /** What the batch window shows of a folder of transcripts or a Granola export: read, nothing written. */
  inspectTranscriptBatch: (path: string) => call<TranscriptBatchPreview>('inspect_transcript_batch', { path }),
  /** Imports the chosen files or rows (all when `keys` is empty), one meeting each. */
  importTranscriptBatch: (path: string, keys: string[], o: { projectId?: number | null; confidential?: boolean } = {}) =>
    call<TranscriptBatchOutcome>('import_transcript_batch', {
      path,
      keys,
      ...(o.projectId != null ? { projectId: o.projectId } : {}),
      confidential: !!o.confidential,
    }),
  /** App: folder (`folder: true`) or note file/archive picked in the system's dialog; `null` when cancelled or outside the app (#1096). */
  pickMemoImport: (folder: boolean) => call<string | null>('pick_memo_import', { folder }),
  /** Opens the system's folder picker (app only) for a folder to keep in sync with notes (#1245); `null` when cancelled. */
  pickMemoSyncFolder: () => call<string | null>('pick_memo_sync_folder'),
  /** Previews notes from a file, folder or `.zip` archive without writing anything (#1096). */
  inspectMemoImport: (path: string) => call<MemoImportPreview>('inspect_memo_import', { path }),
  /**
   * Imports the chosen notes from a file, folder or `.zip` archive (#1096), into the folder
   * `folderId` and its project (#1243), or at the root of `projectId` without one.
   */
  importMemos: (path: string, keys: string[], o: { projectId?: number | null; folderId?: number | null; confidential?: boolean } = {}) =>
    call<MemoImportOutcome>('import_memos', {
      path,
      keys,
      ...(o.projectId != null ? { projectId: o.projectId } : {}),
      ...(o.folderId != null ? { folderId: o.folderId } : {}),
      confidential: !!o.confidential,
    }),
  /**
   * Imports a `.steno` file (base64), with its password when it is protected; `update`: a newer
   * export of a meeting imported before replaces its content.
   */
  importMeetingFile: (
    data: string,
    options: { projectId?: number | null; confidential?: boolean; update?: boolean; password?: string } = {},
  ) =>
    call<ImportOutcome>('import_meeting_file', {
      data,
      ...(options.password ? { password: options.password } : {}),
      ...(options.projectId ? { projectId: options.projectId } : {}),
      ...(options.confidential ? { confidential: true } : {}),
      ...(options.update ? { update: true } : {}),
    }),
  /**
   * Merges a `.steno` meeting file (base64), with its password when it is protected, into the
   * meeting `meetingId`: what it does not have yet is added, then a new summary is queued.
   */
  mergeMeetingFile: (data: string, meetingId: string, password?: string) =>
    call<MergeOutcome>('merge_meeting_file', password ? { data, meetingId, password } : { data, meetingId }),
  /** What sharing these meetings (or projects) at once would do: how many `.steno` files, what is left out and why. */
  previewShareSelection: (selection: ShareSelection) => call<SelectionShare>('preview_share_selection', { ...selection }),
  /**
   * These meetings (or projects) as a `.zip` of `.steno` files (base64), with the transcripts when
   * asked, each file protected by `password` when one is given.
   */
  exportSelectionArchive: (selection: ShareSelection, transcript = false, password?: string) =>
    call<SelectionArchive>('export_selection_archive', { ...selection, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /** App: "Save as…" window, then the archive written by the core; where and what it holds, or null if cancelled. */
  saveSelectionArchive: (selection: ShareSelection, transcript = false, password?: string) =>
    call<SavedSelectionArchive | null>('save_selection_archive', { ...selection, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /**
   * What a `.zip` of `.steno` files (base64) holds, file by file; nothing is written. An archive
   * holding a protected file, without its password, fails with the code `password_required`.
   */
  inspectArchive: (data: string, password?: string) => call<ArchivePreview>('inspect_archive', password ? { data, password } : { data }),
  /**
   * Imports the files of a `.zip` of `.steno` files (base64): the meetings into `projectId` (none:
   * no project), each project into a new one or the one already imported from it.
   */
  importArchive: (data: string, options: { projectId?: number | null; confidential?: boolean; update?: boolean; password?: string } = {}) =>
    call<ArchiveImportOutcome>('import_archive', {
      data,
      ...(options.password ? { password: options.password } : {}),
      ...(options.projectId ? { projectId: options.projectId } : {}),
      ...(options.confidential ? { confidential: true } : {}),
      ...(options.update ? { update: true } : {}),
    }),
  printWindow: () => call<null>('print_window'),
  /** App: the window is not destroyed while hidden with changes the user has not saved. */
  setUnsavedChanges: (on: boolean) => call<null>('set_unsaved_changes', { on }),
  /** Answer to `steno://quitting`: the open notes are saved, the app may quit. */
  notesSaved: () => call<null>('notes_saved'),
  pauseMeeting: () => call<null>('pause_meeting'),
  resumeMeeting: () => call<null>('resume_meeting'),

  // Recherche, décisions, actions
  /** Recherche plein texte ; `projectId` : dans les réunions de ce projet seulement ; `tag` : dans celles qui ont cette étiquette. */
  search: (query: string, projectId?: number, tag?: string) =>
    call<SearchHit[]>('search', { query, ...(projectId ? { projectId } : {}), ...(tag ? { tag } : {}) }),
  listActions: (filter: ActionFilter = {}) => call<Action[]>('list_actions', { filter }),
  setActionStatus: (id: number, status: 'open' | 'done') => call<null>('set_action_status', { id, status }),
  /** The checkboxes written in notes, by note, the latest changed first (#1324). */
  listNoteBoxes: (filter: NoteBoxFilter = {}) => call<NoteBoxesPage>('list_note_boxes', { filter }),
  /**
   * Ticks or unticks the box of line `line` of the note, read at `revision` with the words `text`;
   * rejects with `memo_conflict` when it is no longer there. `writeId` as for `updateMemo`.
   */
  tickNoteBox: (id: number, box: { revision: number; line: number; text: string; done: boolean; writeId?: number }) =>
    call<MemoSummary>('tick_note_box', { id, ...box }),
  /** Corrects what is given of an action; an empty owner or due date clears it. */
  updateAction: (id: number, change: { text?: string; owner?: string; due?: string }) => call<null>('update_action', { id, ...change }),
  updateDecision: (id: number, text: string) => call<null>('update_decision', { id, text }),
  removeAction: (id: number) => call<null>('remove_action', { id }),
  restoreAction: (id: number) => call<null>('restore_action', { id }),
  listDecisions: (since?: string, projectId?: number) =>
    call<Decision[]>('list_decisions', { ...(since ? { since } : {}), ...(projectId ? { projectId } : {}) }),

  // Projets
  listProjects: (includeArchived = false) => call<ProjectSummary[]>('list_projects', includeArchived ? { includeArchived } : {}),
  getProject: (id: number) => call<ProjectDetail>('get_project', { id }),
  createProject: (name: string) => call<ProjectDetail>('create_project', { name }),
  /** `context: null` keeps the saved base context. */
  updateProject: (id: number, name: string, context: string | null, template: string | null, language: string | null = null) =>
    call<ProjectDetail>('update_project', { id, name, context, template, language }),
  /** Dépôts, connecteurs, corrélation, confidentialité et conservation du projet. */
  setProjectSettings: (id: number, settings: ProjectSettings) => call<ProjectDetail>('set_project_settings', { id, settings }),
  /** Modèle de projet en TOML (sans dépôts, connecteurs, documents ni réunions). */
  exportProject: (id: number) => call<string>('export_project', { id }),
  /** Tout le projet en un document Markdown : contexte, état, actions, décisions, comptes rendus. */
  exportProjectMarkdown: (id: number) => call<string>('export_project_markdown', { id }),
  /** Fusionne `from` dans `into` : réunions, actions, décisions et documents suivent ; `from` est supprimé. */
  mergeProjects: (from: number, into: number) => call<ProjectDetail>('merge_projects', { from, into }),
  /** Crée un projet à partir d'un modèle TOML. */
  importProject: (toml: string) => call<ProjectDetail>('import_project', { toml }),
  /** What the project's `.steno` file would hold now: how many meetings, and those left out. Nothing is written. */
  previewProjectFile: (id: number) => call<ProjectFilePreview>('preview_project_file', { id }),
  /**
   * The project as a `.steno` file (base64) and the meetings left out of it, with the transcripts
   * (never the asides) when asked, protected by `password` when one is given.
   */
  exportProjectFile: (id: number, transcript = false, password?: string) =>
    call<ProjectFileExport>('export_project_file', { id, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /** App: "Save as…" window, then the project's `.steno` file written by the core; the path, or null if cancelled. */
  saveProjectFile: (id: number, transcript = false, password?: string) =>
    call<string | null>('save_project_file', { id, ...(transcript ? { transcript } : {}), ...(password ? { password } : {}) }),
  /**
   * Imports a `.steno` project file (base64), with its password when it is protected: into
   * `projectId` (an existing project), or without it into a new project made of its template.
   * `update`: newer exports of meetings imported before replace their content.
   */
  importProjectFile: (
    data: string,
    options: { projectId?: number | null; confidential?: boolean; update?: boolean; password?: string } = {},
  ) =>
    call<ProjectImportOutcome>('import_project_file', {
      data,
      ...(options.password ? { password: options.password } : {}),
      ...(options.projectId ? { projectId: options.projectId } : {}),
      ...(options.confidential ? { confidential: true } : {}),
      ...(options.update ? { update: true } : {}),
    }),
  /** Fait vérifier les actions en attente du projet par l'agent (lecture seule, en tâche de fond). */
  checkProjectActions: (id: number) => call<null>('check_project_actions', { id }),
  /** Écarte la vérification proposée pour une action (l'action ne change pas). */
  dismissActionCheck: (id: number) => call<null>('dismiss_action_check', { id }),
  /** Leaves open an action a meeting says is done: it is not suggested again for what was said so far. */
  leaveActionOpen: (id: number) => call<null>('leave_action_open', { id }),
  /** The action still stands: not asked about again for a month. */
  keepAction: (id: number) => call<null>('keep_action', { id }),
  /** Fait réécrire l'état du projet par l'agent (en tâche de fond). */
  refreshProjectStatus: (id: number) => call<null>('refresh_project_status', { id }),
  /** Replaces the base context with the agent's proposal, refused if it is no longer `proposal` (the one shown). */
  applyContextProposal: (id: number, proposal: string) => call<ProjectDetail>('apply_context_proposal', { id, proposal }),
  dismissContextProposal: (id: number) => call<null>('dismiss_context_proposal', { id }),
  /** Une décision marquée comme remplacée redevient valable. */
  restoreDecision: (id: number) => call<null>('restore_decision', { id }),
  /** Brief avant une réunion du projet (`meetingId` : la réunion prévue en préparation). Sans IA. */
  /** Rattache (`link`) la série du calendrier d'une réunion à son projet, ou l'en détache. Renvoie le nombre de réunions qui l'ont rejoint. */
  listCalendarSources: () => call<CalendarSource[]>('list_calendar_sources'),
  addCalendarSource: (source: string) => call<CalendarSource[]>('add_calendar_source', { source }),
  removeCalendarSource: (id: string) => call<CalendarSource[]>('remove_calendar_source', { id }),
  pickCalendarFile: () => call<string | null>('pick_calendar_file'),
  linkCalendarSeries: (meetingId: string, link: boolean) => call<number>('link_calendar_series', { meetingId, link }),
  unlinkCalendarSeries: (series: string) => call<null>('unlink_calendar_series', { series }),
  /** What to recall before a planned meeting, or before a calendar event not yet prepared. */
  meetingBrief: (of: { meetingId: string } | { eventId: string }) => call<ProjectBrief>('meeting_brief', of),
  projectBrief: (id: number, meetingId?: string) => call<ProjectBrief>('project_brief', meetingId ? { id, meetingId } : { id }),
  setProjectArchived: (id: number, on: boolean) => call<null>('set_project_archived', { id, on }),
  deleteProject: (id: number, deleteMeetings = false, trashMeetings = false) =>
    call<null>('delete_project', deleteMeetings ? { id, deleteMeetings, ...(trashMeetings ? { trashMeetings } : {}) } : { id }),
  /** What deleting these projects would delete and leave out, with their meetings' count; nothing is deleted. */
  previewDeleteProjects: (ids: number[], deleteMeetings: boolean) =>
    call<BulkOutcome<number>>('preview_delete_projects', { ids, deleteMeetings }),
  /** Deletes these projects; their meetings are detached, or deleted with `deleteMeetings`. */
  deleteProjects: (ids: number[], deleteMeetings: boolean, trashMeetings = false) =>
    call<BulkOutcome<number>>('delete_projects', { ids, deleteMeetings, ...(trashMeetings ? { trashMeetings } : {}) }),
  addProjectFile: async (id: number, file: File) => {
    checkDocumentSize(file);
    return call<ProjectFile>('add_project_file', { id, name: file.name, data: await fileBase64(file) });
  },
  deleteProjectFile: (fileId: number) => call<null>('delete_project_file', { fileId }),
  listProjectReports: (id: number) => call<ProjectReport[]>('list_project_reports', { id }),
  /** Rattache une réunion à un projet (`null` : la détache). */
  setMeetingProject: (meetingId: string, projectId: number | null) => call<null>('set_meeting_project', { meetingId, projectId }),
  /** Projets proposés à partir de l'historique (rien n'est rattaché). */
  suggestProjects: () => call<ProjectSuggestion[]>('suggest_projects'),
  /** Rattache plusieurs réunions à un projet ; renvoie le nombre de réunions changées. */
  setMeetingsProject: (meetingIds: string[], projectId: number | null) => call<number>('set_meetings_project', { meetingIds, projectId }),
  /** Projet probable d'une réunion qui va démarrer (`title`) ou qui vient de démarrer (`meetingId`). */
  suggestProject: (title?: string | null, meetingId?: string | null) =>
    call<number | null>('suggest_project', { ...(title ? { title } : {}), ...(meetingId ? { meetingId } : {}) }),
  dismissProjectSuggestion: (key: string) => call<null>('dismiss_project_suggestion', { key }),

  /**
   * The quick capture window (#1179): `open` it (menu bar panel), say its field is `ready` to
   * receive keys, or `close` it (the focus goes back to the app in front before). Nothing outside
   * the app.
   */
  captureWindow: (action: 'open' | 'ready' | 'close') => call<null>('capture_window', { action }),

  // Réglages
  getSettings: () => call<Settings>('get_settings').then(normalizeSettings),
  saveSettings: (settings: Settings) => call<Settings>('save_settings', { settings }).then(normalizeSettings),
  exportSettings: () => call<string>('export_settings'),
  importSettings: (toml: string) => call<Settings>('import_settings', { toml }).then(normalizeSettings),

  // Agents, connecteurs, dépôts
  detectAgents: () => call<AgentInfo[]>('detect_agents'),
  listModels: (provider: string) => call<ModelInfo[]>('list_models', { provider }),
  /** Teste l'agent ; `model` et `effort` vides = défauts du CLI (non transmis). */
  testAgent: (provider: string, model?: string, effort?: string) =>
    call<TestAgentResult>('test_agent', {
      provider,
      ...(model?.trim() ? { model: model.trim() } : {}),
      ...(effort?.trim() ? { effort: effort.trim() } : {}),
    }),
  listConnectors: () => call<Connector[]>('list_connectors'),
  refreshConnectors: () => call<Connector[]>('refresh_connectors'),
  updateConnector: (id: number, useLive: boolean, useCorrelation: boolean) =>
    call<Connector>('update_connector', { id, useLive, useCorrelation }),
  listRepos: () => call<Repo[]>('list_repos'),
  addRepo: (path: string, label?: string) => call<Repo>('add_repo', label ? { path, label } : { path }),
  updateRepo: (repo: Repo) => call<Repo>('update_repo', { repo }),
  removeRepo: (id: number) => call<null>('remove_repo', { id }),
  pickFolder: () => call<string | null>('pick_folder'),

  // Périphériques audio (dernière liste reçue du sidecar ; vide sans sidecar)
  listAudioDevices: () =>
    call<AudioDevices>('list_audio_devices').then((d) => ({ inputs: d?.inputs ?? [], outputs: d?.outputs ?? [] })),

  // Voix
  checkWakeWord: (word: string, strict: boolean) => call<WakeCheck>('check_wake_word', { word, strict }),
  generateVariants: (word: string) => call<VariantCheck>('generate_variants', { word }),
  checkVariants: (word: string, variants: string[]) => call<VariantCheck>('check_variants', { word, variants }),
  wakeDetect: (text: string) => call<WakeDetect>('wake_detect', { text }),
  wakeTestRecord: (seconds: number) => call<WakeText>('wake_test_record', { seconds }),

  // Divers
  doctor: () => call<DoctorItem[]>('doctor'),
  deleteAllData: () => call<null>('delete_all_data'),

  // Permissions macOS et premier lancement
  getPermissions: () => call<Permissions>('get_permissions'),
  requestPermission: (kind: PermissionKind) => call<null>('request_permission', { kind }),
  openPermissionSettings: (kind: PermissionKind) => call<null>('open_permission_settings', { kind }),
  completeOnboarding: () => call<null>('complete_onboarding'),
  deleteSegment: (id: number) => call<null>('delete_segment', { id }),
  /** Corrects a sentence by hand; `null` restores the text it was transcribed with. */
  editSegment: (id: number, text: string | null) => call<Segment>('edit_segment', { id, text }),

  // Préparation des réunions (phase 3)
  upcoming: (days = 7) => call<Upcoming>('upcoming', { days }),
  planMeeting: (title: string, scheduledAt: string, eventId?: string | null) =>
    call<Meeting>('plan_meeting', eventId ? { title, scheduledAt, eventId } : { title, scheduledAt }),
  startPlanned: (id: string, inPerson = false) => call<Meeting>('start_planned', inPerson ? { id, inPerson } : { id }),
  getParticipants: (id: string) => call<Participant[]>('get_participants', { id }),
  setParticipants: (id: string, participants: Participant[]) => call<Participant[]>('set_participants', { id, participants }),
  prepareQuestions: (id: string) => call<string[]>('prepare_questions', { id }),
  prepareApply: (id: string, answers: PrepAnswer[]) => call<MeetingContext>('prepare_apply', { id, answers }),

  // IA locale (comptes rendus seulement)
  /** Ce que permettent les agents des réglages : l'IA locale seule ne répond à aucune question. */
  agentCapabilities: () => call<AgentCapabilities>('agent_capabilities'),
  /** Catalogue des modèles locaux, celui choisi, ce que cette machine peut faire tourner. */
  localModelStatus: () => call<LocalModelStatus>('local_model_status'),
  /** Télécharge un modèle du catalogue (avancement : `steno://local-model`). */
  downloadLocalModel: (id: string) => call<LocalModelStatus>('download_local_model', { id }),
  /** Supprime le fichier d'un modèle local, ou arrête son téléchargement. */
  deleteLocalModel: (id: string) => call<LocalModelStatus>('delete_local_model', { id }),

  // Mises à jour
  getUpdateStatus: () => call<UpdateStatus>('get_update_status'),
  checkUpdate: () => call<UpdateStatus>('check_update'),
  /** `prebuilt`: replace a build from source with the verified prebuilt release (after the user confirmed). */
  installUpdate: (prebuilt = false) => call<null>('install_update', { prebuilt }),
  restartApp: () => call<null>('restart_app'),

  // Sténo 1.x's app left next to Khairan (macOS; always null elsewhere)
  oldAppStatus: () => call<OldApp | null>('old_app_status'),
  /** « Plus tard » (until Khairan restarts), or « Ne plus demander » (`forever`). */
  dismissOldApp: (forever = false) => call<null>('dismiss_old_app', forever ? { forever } : {}),
  /** Moves it to the Trash unless it is running; what is left to offer (null: none). */
  trashOldApp: () => call<OldApp | null>('trash_old_app'),
};
