// Faux backend en mémoire : utilisé automatiquement hors de Tauri (développement, captures).
// Il imite les commandes et les événements de docs/contracts.md §5.

import { mockNoteTemplates } from './mock-note-templates';
import { createMockVoices } from './mock-voices';
import { daysAgo, mockDayNotes } from './mock-day-note';
import { mockNoteBoxes } from './mock-note-boxes';
import { createMockTranscriptTranslations, createMockTranslations } from './mock-translations';
import { checkShortcut, SHORTCUT_IDS, SHORTCUT_REFUSAL } from './shortcuts';
import { canCarry, plannedPoints } from './points';
import type { Backend, Unlisten } from './api';
import type { CalendarSource,
  MeetingNotesPage,
  CarriedPoint,
  NotePoint,
  PointState,
  Action, ActionFilter, DictationStatus, DoctorItem, EventMap, EventName, LiveState, Meeting, MeetingAudio, MeetingDetail,
  MeetingFilter, MeetingSummary, Memo, MemoAssist, MemoAssistAction, AssistLinkSuggestion, AwaitedFile, MemoFile, MemoFilesUsage, MemoDeletion, MemoFilter, MemoFolder, MemoFolderTree, MemoSyncLink, MemoPage, NoteBoxFilter, MemoSummary, MemoTrashPage, MeetingDeletion, MeetingTrashPage, MeetingsRestoration, MemoVersion, MemoVersionReason, MemoVersionText, MemosChanged, MemosDeletion, MemosMove, DeviceSyncElsewhere, DeviceSyncStatus, DeviceSyncHeldItem, DeviceSyncWaiting, Note, Repo, Request, SearchHit, Segment, Settings,
  PermissionKind, PermissionValue, VariantCheck, WakeCheck, WakeDetect,
  ContextFile, MeetingContext, ReportTemplate, SkillStatus, CliLink, OldApp, UpdateStatus, Participant, UpcomingEvent,
  ProjectDetail, ProjectFile, ProjectReport, ProjectSuggestion, ProjectSummary, RecordedHere, LocalDownload, LocalModelStatus,
  ImportOutcome, MeetingImport, Report, ReportRef, SharePreview, BulkOutcome,
  LeftOutMeeting, ProjectFileExport, ProjectFilePreview, ProjectImportOutcome, MergeCandidate, MergeOutcome,
  ArchiveFileOutcome, ArchiveFilePreview, ArchiveImportOutcome, ArchivePreview, SelectionArchive, SelectionShare, Extract,
  RecordingImport, RecordingPreview, TranscriptPreview, TranscriptImported, TranscriptBatchPreview, TranscriptBatchItem, TranscriptBatchOutcome, MemoImportPreview, MemoImportItem, MemoImportOutcome, MeetingOrigin, Chapter, ExtractSuggestion, Person, PersonRef, PersonSummary, TagCount,
  LinkKind, LinkRef, LinkTarget, ResolvedLink, Backlink, BacklinkPage, MemoCursor,
} from './types';
import type { ScannedReference } from './references';
import { backlinkSnippet } from './backlinks';
import type { PersonRole } from './people';
import {
  LIVE_SCRIPT, TEAMS_TITLE, defaultSettings, iso, nextIds, seedAgents, seedAudioDevices, seedConnectors,
  seedHistoryRequests, seedLocalModels, seedOlderRequests, seedMeetings, seedMemos, seedModels, seedRepos, type MeetingStore, type MockWorld, MOCK_BUILTIN_TEMPLATES,
} from './mock-data';
import { detectWake, fold } from './wake';
import { MAX_TAG_CHARS, cleanTag, sortTags, tagKey } from './tags';
import { effortLabel, normalizeAgentSettings } from './agents';
import { isLinux, isWindows } from './platform';
import { inWords } from './format';
import { t } from './i18n.svelte';
import { plainLine } from './plainLine';
import { linkKey, linkScore } from './editor/linkMatch';
import { LINK_KINDS, referenceText, scanFileReferences, scanReferences, withActionStatuses } from './references';
import { meetingNotesPage } from './mock-meeting-notes';
import { byStart } from './noteOrder';
import { mockDeviceSync } from './mock-device-sync';
import { indexNote, rfc3339Seconds, searchNotes, searchPhrases, type IndexedNote } from './mock-memo-search';

/** The programs the core looks for, when they are not the agent's id. */
const BINARIES: Record<string, string> = { 'claude-code': 'claude', antigravity: 'agy' };

// Skill « Khairan » simulé : pas encore installé.
// `?mcpStale`: Claude Code runs a former `steno` (moved or deleted), and OpenCode is present.
const mcpStale = typeof location !== 'undefined' && new URLSearchParams(location.search).has('mcpStale');
// `?bundledCli`: installed from the .dmg, the only `khairan` is the one inside Khairan.app (macOS).
const bundledCli = typeof location !== 'undefined' && new URLSearchParams(location.search).has('bundledCli');
const skillStatus: SkillStatus = {
  targets: [
    { agents: 'Claude Code', path: '~/.claude/skills/steno', state: 'missing' },
    { agents: 'Codex, Gemini CLI, OpenCode…', path: '~/.agents/skills/steno', state: 'missing' },
  ],
  mcp: [mcpStale ? { agent: 'Claude Code', registered: false, stale: '/opt/old/steno mcp' } : { agent: 'Claude Code', registered: false }],
  manual: mcpStale ? ['OpenCode'] : [],
  cli: bundledCli ? '/Applications/Khairan.app/Contents/MacOS/khairan' : '~/.local/bin/khairan',
  offer_cli_link: bundledCli,
};

// `?oldApp`: Sténo 1.x's app is still in /Applications (macOS); `?oldApp=running`: it is open,
// and quit by the time it is checked again. « Ne plus demander » is kept in the tab (reloads).
// Functions, not constants: a backend can be created while this module is still being evaluated.
function seedOldApp(): OldApp | null {
  const param = typeof location !== 'undefined' ? new URLSearchParams(location.search).get('oldApp') : null;
  return param === null ? null : { path: '/Applications/Steno.app', running: param === 'running' };
}
function oldAppDismissed(): boolean {
  try {
    return sessionStorage.getItem('steno-mock-old-app-dismissed') === '1';
  } catch {
    return false;
  }
}

// Réglages simulés conservés dans l'onglet (rechargement de la page) ; jamais requis.
const SETTINGS_KEY = 'steno-mock-settings';
function loadSettings(): Settings {
  try {
    const raw = sessionStorage.getItem(SETTINGS_KEY);
    if (raw) return normalizeAgentSettings({ ...defaultSettings(), ...(JSON.parse(raw) as Settings) });
  } catch {
    // Stockage indisponible ou illisible : réglages par défaut.
  }
  return defaultSettings();
}
function storeSettings(s: Settings) {
  try {
    sessionStorage.setItem(SETTINGS_KEY, JSON.stringify(s));
  } catch {
    // Stockage indisponible : les réglages restent en mémoire.
  }
}

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const clone = <T>(v: T): T => structuredClone(v);

/** A silent 8 kHz WAV of `seconds`, for the player of the fake backend (no real audio here). */
function silentWavUrl(seconds: number): string {
  const n = Math.max(1, Math.round(seconds * 8_000));
  const buf = new ArrayBuffer(44 + n);
  const v = new DataView(buf);
  const text = (at: number, str: string) => [...str].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)));
  text(0, 'RIFF');
  v.setUint32(4, 36 + n, true);
  text(8, 'WAVEfmt ');
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true);
  v.setUint16(22, 1, true);
  v.setUint32(24, 8_000, true);
  v.setUint32(28, 8_000, true);
  v.setUint16(32, 1, true);
  v.setUint16(34, 8, true);
  text(36, 'data');
  v.setUint32(40, n, true);
  new Uint8Array(buf, 44).fill(128);
  return URL.createObjectURL(new Blob([buf], { type: 'audio/wav' }));
}

// Excerpt of the core list (`crates/khairan-core/src/wake/forbidden_fr.txt`): neighbours of
// « Khairan », then of « Scribe » (the former default, still a possible wake word).
const BANNED_VARIANTS: Record<string, string> = {
  stenographie: 'Mot courant en français (liste intégrée).',
  creneau: 'Mot courant en réunion de dev (liste intégrée).',
  scenario: 'Mot courant en réunion de dev (liste intégrée).',
  stylo: 'Mot courant en français (liste intégrée).',
  tenor: 'Mot courant en français (liste intégrée).',
  stereo: 'Mot courant en français (liste intégrée).',
  script:'Mot courant en réunion de dev (liste intégrée).',
  scripts: 'Mot courant en réunion de dev (liste intégrée).',
  description: 'Mot courant en réunion de dev (liste intégrée).',
  inscrit: 'Mot courant en français (liste intégrée).',
  inscrite: 'Mot courant en français (liste intégrée).',
  prescrire: 'Mot courant en français (liste intégrée).',
  transcrire: 'Mot courant en français (liste intégrée).',
  décrit: 'Mot courant en français (liste intégrée).',
};

/** `steno://memos` when several notes changed at once (a project change): the lists read again. */
const MANY_MEMOS: MemosChanged = { id: null, change: 'meta', memo: null, write_id: null, links_changed: false };

/** `world`: its data instead of the tests', with no call going on, no folder synced and no kept sound. */
export function createMockBackend(world?: MockWorld): Backend {
  const listeners = new Map<string, Set<(p: unknown) => void>>();
  /** A bulk note command (#1242) runs the single-note handlers, then tells the lists once. */
  let quietMemos = false;
  const emit = <K extends EventName>(name: K, payload: EventMap[K]) => {
    if (quietMemos && name === 'steno://memos') return;
    listeners.get(name)?.forEach((cb) => {
      try {
        cb(clone(payload));
      } catch (e) {
        console.error(e);
      }
    });
  };

  let meetings: MeetingStore[] = world?.meetings ?? seedMeetings();
  // The meetings' trash (#1258): out of `meetings`, so nothing else of the mock sees them.
  let trashedMeetings: { store: MeetingStore; deleted_at: string }[] = [];
  // --- Projets (fictifs) : CYGNE regroupe le daily, Brindille la revue d'architecture ---
  const PROJECT_DOC_LIMIT = 100_000;
  let nextProjectId = world ? Math.max(0, ...world.projects.map((p) => p.id)) + 1 : 3;
  let nextProjectFileId = 1;
  const seedDay = (days: number) => iso(new Date(Date.now() - days * 86_400_000));
  let projects: ProjectDetail[] = world?.projects ?? [
    {
      id: 1, name: 'CYGNE', template: 'daily', archived: false, created_at: seedDay(40), updated_at: seedDay(3),
      context: 'Plateforme de réservation CYGNE (service ms-booking). Mise en production prévue fin janvier ; surveiller le verrou de créneau et les erreurs 409.',
      files: [{ id: nextProjectFileId++, project_id: 1, name: 'cadrage-cygne.md', kind: 'texte', size: 4200, chars: 4100, truncated: false, added_at: seedDay(40) }],
      doc_chars: 4100, doc_limit: PROJECT_DOC_LIMIT,
    },
    {
      id: 2, name: 'Brindille', template: 'client', archived: false, created_at: seedDay(20), updated_at: null,
      context: 'Client Brindille : export comptable mensuel. Livrables validés par la direction financière.',
      files: [], doc_chars: 0, doc_limit: PROJECT_DOC_LIMIT,
    },
  ];
  if (!world) for (const m of meetings) {
    if (m.meeting.id === 'daily-cygne') {
      m.meeting.project_id = 1;
      // An earlier decision of the project that this daily replaced (shown struck through).
      m.decisions.unshift({
        id: 900, meeting_id: m.meeting.id, text: 'Le batch de stations passe en pagination par 1 000.', created_at: seedDay(7),
        replaced_in: m.meeting.id, replaced_by: 'Le batch de stations (APP-1251) passe en pagination par 500, avec reprise sur erreur.',
      });
    }
    if (m.meeting.id === 'revue-archi-brindille') m.meeting.project_id = 2;
  }
  // Calendar series: the CYGNE daily is a recurring event; series linked to projects.
  const meetingSeries = new Map<string, { series: string; title: string }>(world ? [] : [['daily-cygne', { series: 'daily-cygne-series', title: 'Daily CYGNE' }]]);
  const seriesLinks = new Map<string, { project: number; title: string }>();
  const findProject = (id: unknown) => {
    const p = projects.find((x) => x.id === Number(id));
    if (!p) throw 'Projet introuvable.';
    return p;
  };
  /** Like the core (R3): a changed invalid shortcut, or a value used twice when one of them changed, is refused. */
  const refuseShortcuts = (before: Settings, next: Settings) => {
    const seen: { label: string; canonical: string; changed: boolean }[] = [];
    for (const { id, label } of SHORTCUT_IDS) {
      const text = next.audio.shortcuts[id] ?? '';
      const changed = before.audio.shortcuts[id] !== text;
      const c = checkShortcut(text);
      if ('error' in c) {
        if (changed) throw SHORTCUT_REFUSAL;
        continue;
      }
      if (c.kind !== 'off') seen.push({ label, canonical: c.canonical, changed });
    }
    // Names the shortcut that was not edited; when both were, the earlier one (as the core).
    seen.forEach((a, i) => {
      const b = seen.slice(i + 1).find((x) => x.canonical === a.canonical && (a.changed || x.changed));
      if (b) throw `Ce raccourci est déjà utilisé par « ${a.changed && !b.changed ? b.label : a.label} »`;
    });
  };
  /** Like the core: every field of the contract, and no other one. */
  const strictSettings = (s: unknown) => {
    const exact = (v: unknown, keys: string[], optional: string[] = []) => {
      if (!v || typeof v !== 'object') throw 'argument « settings » invalide';
      const got = Object.keys(v);
      if (keys.some((k) => !got.includes(k)) || got.some((k) => !keys.includes(k) && !optional.includes(k))) throw 'argument « settings » invalide';
    };
    exact(s, ['repoIds', 'connectors', 'correlation', 'confidential', 'retentionDays'], ['agent']);
    if (typeof (s as { confidential: unknown }).confidential !== 'boolean') throw 'argument « settings » invalide';
    const agent = (s as { agent?: Record<string, Record<string, string>> | null }).agent;
    if (agent) {
      exact(agent, ['search', 'summary', 'quick']);
      for (const c of Object.values(agent)) {
        exact(c, ['agent', 'model', 'effort']);
        if (c.model.trim() && !/^[A-Za-z0-9][A-Za-z0-9._:/@[\]+-]{0,127}$/.test(c.model.trim())) throw `Modèle invalide : ${c.model}`;
      }
    }
  };
  /** Like the core: what was derived from a project's meetings goes when one of them does. */
  const forgetStatus = (id: number | null | undefined) => {
    const p = projects.find((x) => x.id === id);
    if (p) p.status = null;
  };
  /** A meeting that was readable and may have contributed is withdrawn from its project. */
  const withdrawn = (s: ReturnType<typeof find>) => {
    const empty = ![s.segments, s.reports, s.actions, s.decisions, s.notes, s.requests.filter((r) => r.status === 'done')].some((l) => l.length);
    if (!s.meeting.confidential && !empty) forgetStatus(s.meeting.project_id);
  };
  // Extracts (issue #947): pointers to sentences, read from the transcript as it is now. A deleted
  // or confidential meeting has none (the core deletes them; here they are dropped when read).
  type MockExtract = { id: number; meeting_id: string; segment_ids: number[]; t0: number | null; t1: number | null; title: string | null; created_at: string; updated_at: string };
  let extracts: MockExtract[] = [];
  let nextExtractId = 1;
  const extractTitle = (v: unknown) => {
    const t = String(v ?? '').split(/\s+/).filter(Boolean).join(' ');
    if ([...t].length > 500) throw 'Titre de l’extrait trop long (plus de 500 caractères).';
    return t || null;
  };
  const extractView = (x: MockExtract, evenConfidential = false): Extract | null => {
    const s = meetings.find((m) => m.meeting.id === x.meeting_id);
    if (!s || (s.meeting.confidential && !evenConfidential)) return null;
    const sentences = s.segments
      .filter((seg) => x.segment_ids.includes(seg.id) && !seg.private && !seg.is_echo)
      .sort((p, q) => (p.t0 ?? 0) - (q.t0 ?? 0) || p.seq - q.seq)
      .map((seg) => ({
        segment_id: seg.id, ts: seg.ts, t0: seg.t0, t1: seg.t1, speaker: seg.speaker,
        display_name: s.speakers.find((p) => p.label === seg.speaker)?.display_name ?? null, text: seg.text,
      }));
    return {
      id: x.id, meeting_id: s.meeting.id, meeting_title: s.meeting.title, meeting_started_at: s.meeting.started_at,
      project_id: s.meeting.project_id ?? null, t0: x.t0, t1: x.t1, title: x.title, created_at: x.created_at, updated_at: x.updated_at, sentences,
    };
  };
  const findExtract = (id: unknown) => {
    const x = extracts.find((e) => e.id === Number(id));
    const view = x && extractView(x);
    if (!x || !view) throw 'Extrait introuvable.';
    return { x, view };
  };
  /** « Comité, 12 mars 2026, 10:42–10:44 », as the core (`extract_context`). */
  const extractContext = (view: Extract, en: boolean) => {
    const hm = (t: number | null) => {
      if (t == null) return '';
      const d = new Date(new Date(view.meeting_started_at).getTime() + t * 1000);
      return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
    };
    const day = inWords(new Date(view.meeting_started_at), { day: 'numeric', month: 'long', year: 'numeric' }, en ? 'en-GB' : 'fr-FR');
    return [view.meeting_title ?? (en ? 'Meeting' : 'Réunion'), day, view.t0 != null ? `${hm(view.t0)}–${hm(view.t1)}` : ''].filter(Boolean).join(', ');
  };
  /** A speaker nobody named, as the core writes it in an export (`export_label`). */
  const exportLabel = (label: string, en: boolean) => {
    if (label === 'Moi') return en ? 'Me' : 'Moi';
    if (label === 'Eux') return en ? 'Them' : 'Eux';
    if (label === 'Salle') return en ? 'Room' : 'Salle';
    return label.replace(/^Eux-(\d+)$/, en ? 'Speaker $1' : 'Intervenant $1');
  };
  /** An embedded extract as the core writes it in an export (`extract_quote_block`). */
  const extractQuote = (view: Extract, en: boolean, written: (s: string) => string) => {
    const lines = view.sentences.map((x) => {
      const who = x.display_name ?? exportLabel(x.speaker, en);
      return `> ${written(who)}${en ? ': ' : ' : '}${written(x.text.replace(/\s+/g, ' ').trim())}`;
    });
    if (!lines.length) lines.push(`> *${en ? '(this passage is no longer in the transcript)' : '(ce passage n\'est plus dans la transcription)'}*`);
    return [...lines, '>', `> — *${written(extractContext(view, en))}*`].join('\n');
  };
  const dropExtracts = (meetingId: string) => {
    extracts = extracts.filter((e) => e.meeting_id !== meetingId);
  };
  // Chapters and suggested extracts (issue #1030), written by the summary: read from the transcript
  // as it is now, never at an aside or an echo; a confidential meeting has no suggestion.
  const readable = (s: ReturnType<typeof find>, id: number) => s.segments.find((x) => x.id === id && !x.private && !x.is_echo);
  const chaptersOf = (s: ReturnType<typeof find>): Chapter[] =>
    (s.chapters ?? [])
      .map((c) => ({ c, seg: readable(s, c.segment_id) }))
      .filter((x) => !!x.seg)
      .sort((p, q) => (p.seg!.t0 ?? 0) - (q.seg!.t0 ?? 0) || p.seg!.seq - q.seg!.seq)
      .map(({ c, seg }) => ({ id: c.id, meeting_id: s.meeting.id, segment_id: c.segment_id, ts: seg!.ts, t0: seg!.t0, title: c.title }));
  const suggestionView = (s: ReturnType<typeof find>, x: { id: number; title: string; segment_ids: number[] }): ExtractSuggestion | null => {
    const segs = x.segment_ids.map((id) => readable(s, id)).filter((seg) => !!seg).sort((p, q) => (p!.t0 ?? 0) - (q!.t0 ?? 0) || p!.seq - q!.seq);
    if (!segs.length || s.meeting.confidential) return null;
    const starts = segs.map((seg) => seg!.t0).filter((t): t is number => t != null);
    const ends = segs.map((seg) => seg!.t1 ?? seg!.t0).filter((t): t is number => t != null);
    return {
      id: x.id, meeting_id: s.meeting.id, title: x.title, t0: starts.length ? Math.min(...starts) : null, t1: ends.length ? Math.max(...ends) : null,
      sentences: segs.map((seg) => ({
        segment_id: seg!.id, ts: seg!.ts, t0: seg!.t0, t1: seg!.t1, speaker: seg!.speaker,
        display_name: s.speakers.find((p) => p.label === seg!.speaker)?.display_name ?? null, text: seg!.text,
      })),
    };
  };
  const findSuggestion = (id: unknown) => {
    for (const s of meetings) {
      const x = (s.suggestions ?? []).find((y) => y.id === Number(id));
      if (x) return { s, x };
    }
    throw 'Extrait suggéré introuvable.';
  };
  const projectName = (name: unknown) => {
    const n = String(name ?? '').split(/\s+/).filter(Boolean).join(' ').slice(0, 120);
    if (!n) throw 'Le nom du projet est vide.';
    return n;
  };
  const projectSummary = (p: ProjectDetail): ProjectSummary => {
    const ms = meetings.filter((m) => m.meeting.project_id === p.id);
    const past = ms.filter((m) => m.meeting.status !== 'planned').map((m) => m.meeting.started_at).sort();
    const next = ms.filter((m) => m.meeting.status === 'planned').map((m) => m.meeting.started_at).sort();
    const { files: _f, doc_chars: _c, doc_limit: _l, status: _s, ...base } = p;
    return {
      ...clone(base), meeting_count: past.length, open_actions: ms.flatMap((m) => m.actions).filter((a) => a.status === 'open').length,
      last_meeting_at: past.at(-1) ?? null, next_meeting_at: next[0] ?? null,
    };
  };
  // Historique sans projet : deux points hebdo de la même série, suggérés comme projet.
  if (!world) for (const [days, label] of [[13, '06/11'], [20, '30/10']] as const) {
    const start = new Date(Date.now() - days * 86_400_000);
    start.setHours(14, 0, 0, 0);
    meetings.push({
      meeting: {
        id: `point-hebdo-flotte-${days}`, title: `Point hebdo Flotte ${label} | Microsoft Teams`, title_source: 'calendar',
        started_at: iso(start), ended_at: iso(new Date(start.getTime() + 30 * 60_000)), status: 'done', confidential: false,
        agent_provider: 'claude-code', correlation: 'on_demand', call_app: 'teams', project_id: null,
      },
      segments: [], speakers: [{ label: 'Moi', display_name: null }], notes: [], requests: [], reports: [], refs: [], decisions: [], actions: [], drafts: [],
    });
  }
  const dismissedSuggestions = new Set<string>();
  const titleKey = (title: string) =>
    title.split('|')[0].normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ')
      .split(' ').filter((w) => w && !/\d/.test(w)).join(' ');
  const seriesName = (title: string) =>
    title.split('|')[0].split(/\s+/).filter((w) => w && !/\d/.test(w)).join(' ').replace(/[\s:,–—-]+$/, '').trim();
  const projectOfMeeting = (meetingId: string) => meetings.find((m) => m.meeting.id === meetingId)?.meeting.project_id ?? null;
  // `?pastRequests=<n>` (#1298): n older questions, the odd ones asked from project 1.
  const extraRequests = typeof location !== 'undefined' ? Number(new URLSearchParams(location.search).get('pastRequests') ?? 0) : 0;
  let historyRequests: Request[] = world?.history ?? [...seedHistoryRequests(), ...seedOlderRequests(extraRequests)];
  let settings: Settings = world?.settings ?? loadSettings();
  let connectors = seedConnectors();
  let repos = seedRepos();
  // As in the core, a removed repository's id is never given again.
  let nextRepoId = Math.max(0, ...repos.map((r) => r.id)) + 1;
  // `?noAgent` (#1309): a computer with no agent installed.
  const agents = typeof location !== 'undefined' && new URLSearchParams(location.search).has('noAgent')
    ? seedAgents().map((a) => ({ ...a, installed: false, version: null, error: null }))
    : seedAgents();
  const audioDevices = seedAudioDevices();
  const unplugged = new Set<string>();
  let reqSeq = 100;
  let wakeTestCount = 0;
  // `?calendars=by-hand`: what a user of Linux wrote in `calendars.txt` before Settings had calendars. `?calendars=both`: a
  // calendar that is there and was added in Settings too.
  const givenCalendars = typeof location !== 'undefined' && isLinux ? new URLSearchParams(location.search).get('calendars') : null;
  const IN_BOTH = 'cal-both';
  /** What stays of a calendar that Settings forgets: the line that the user wrote, if any. */
  const leftByHand = (s: CalendarSource): CalendarSource[] => (s.by_hand || s.id === IN_BOTH ? [{ ...s, by_hand: true }] : []);
  let calendarSources: CalendarSource[] = givenCalendars === 'both'
    ? [{ id: IN_BOTH, kind: 'address', label: 'calendar.example.org', name: 'Chorale', state: 'ok', by_hand: false }]
    : givenCalendars === 'by-hand'
    ? [
        { id: 'cal-hand-1', kind: 'address', label: 'calendar.example.org', name: 'Chorale', state: 'ok', by_hand: true },
        { id: 'cal-hand-2', kind: 'refused', label: 'agenda.example.org', name: null, state: 'refused', by_hand: true },
      ]
    : [];
  /** By id, what makes two entries one calendar, as the core: `webcal://` is `https://`. */
  const calendarEntries = new Map<string, string>();
  let lastCalendar = 0;
  // Windows has no calendar permission: it is there once a file or an address was added. On Linux, GNOME's own calendars count
  // too (`permissions.calendar`). A given world brings its own events.
  const calendarPermission = () =>
    (isWindows || isLinux) && !world ? (calendarSources.length || (isLinux && permissions.calendar === 'granted') ? 'granted' : 'unknown') : permissions.calendar;
  const permissions: Record<PermissionKind, PermissionValue> = { microphone: 'granted', system_audio: 'unknown', accessibility: 'denied', calendar: 'granted' };

  const liveStore = () => meetings.find((m) => m.meeting.status === 'live');
  const find = (id: string) => {
    const m = meetings.find((x) => x.meeting.id === id);
    if (!m) throw 'Réunion introuvable.';
    return m;
  };

  // Actions and decisions corrected by hand (#1290). The summary read elsewhere then has its two
  // lists written from the rows, as in the core.
  const correctedMeetings = new Set<string>();
  const removedActions = new Map<number, { meeting: MeetingStore; action: Action; index: number }>();
  const findItem = <K extends 'actions' | 'decisions'>(kind: K, id: number): [MeetingStore, MeetingStore[K][number]] => {
    for (const s of meetings) {
      const x = (s[kind] as MeetingStore[K][number][]).find((y) => y.id === id);
      if (x) return [s, x];
    }
    throw kind === 'actions' ? 'Action introuvable.' : 'Décision introuvable.';
  };
  function corrected(s: MeetingStore) {
    correctedMeetings.add(s.meeting.id);
    emit('steno://meetings', null);
  }
  function correctedReport(s: MeetingStore): string | undefined {
    const markdown = s.reports.at(-1)?.markdown;
    if (!markdown || !correctedMeetings.has(s.meeting.id)) return undefined;
    const section = (md: string, heading: string, lines: string[]) =>
      md.replace(new RegExp(`(^## ${heading}[^\\n]*\\n)[\\s\\S]*?(?=^## |(?![\\s\\S]))`, 'm'), (_, h: string) => `${h}${lines.join('\n') || '—'}\n\n`);
    const decisions = section(markdown, 'Décisions', s.decisions.map((d) => `- ${d.text}`));
    return section(decisions, 'Actions', s.actions.map((a) => `- [${a.status === 'done' ? 'x' : ' '}] ${a.owner ? `**${a.owner}** — ` : ''}${a.text}`));
  }

  // Bulk deletion, like the core: at most 1,000 ids, each one valid, repeats kept once; what
  // cannot be deleted is left out with the reason; one `steno://meetings` at the end.
  const bulkIds = <Id>(ids: unknown, valid: (id: unknown) => boolean): Id[] => {
    if (!Array.isArray(ids)) throw 'Argument « ids » invalide.';
    if (ids.length > 1000) throw 'Argument « ids » invalide : trop d’éléments dans ids (plus de 1000).';
    const bad = ids.find((id) => !valid(id));
    if (bad !== undefined) throw `Argument « ids » invalide : identifiant invalide dans ids : « ${String(bad)} ».`;
    return [...new Set(ids as Id[])];
  };
  const bulkMeetings = (ids: unknown, remove: boolean): BulkOutcome<string> => {
    const out: BulkOutcome<string> = { deleted: [], skipped: [] };
    for (const id of bulkIds<string>(ids, (x) => typeof x === 'string' && /^[A-Za-z0-9_-]{1,128}$/.test(x))) {
      const m = meetings.find((x) => x.meeting.id === id)?.meeting;
      if (!m) out.skipped.push({ id, title: null, reason: 'not_found' });
      else if (m.status === 'live' || m.status === 'planned') out.skipped.push({ id, title: m.title, reason: m.status });
      else out.deleted.push(id);
    }
    if (remove && out.deleted.length) {
      for (const id of out.deleted) {
        withdrawn(find(id));
        dropExtracts(id);
      }
      meetings = meetings.filter((m) => !out.deleted.includes(m.meeting.id));
      emit('steno://meetings', null);
      emitLive();
    }
    return out;
  };
  const trashMeeting = (id: string): boolean => {
    const s = find(id);
    if (s.meeting.status === 'live') throw 'arrêtez l’écoute avant de supprimer cette réunion';
    const blank = s.meeting.status === 'planned' && !s.notes.length && !(s.tags ?? []).length;
    withdrawn(s);
    meetings = meetings.filter((m) => m !== s);
    if (blank) dropExtracts(id);
    else trashedMeetings.unshift({ store: s, deleted_at: new Date().toISOString() });
    return !blank;
  };
  const restoreMeetings = (ids: string[]): MeetingsRestoration => {
    const restored = ids.filter((id) => trashedMeetings.some((t) => t.store.meeting.id === id));
    meetings.push(...trashedMeetings.filter((t) => restored.includes(t.store.meeting.id)).map((t) => t.store));
    trashedMeetings = trashedMeetings.filter((t) => !restored.includes(t.store.meeting.id));
    if (restored.length) emit('steno://meetings', null);
    return { restored, not_found: ids.filter((id) => !restored.includes(id)) };
  };
  const purgeMeetings = (ids: string[]) => {
    for (const id of ids) dropExtracts(id);
    trashedMeetings = trashedMeetings.filter((t) => !ids.includes(t.store.meeting.id));
    if (ids.length) emit('steno://meetings', null);
    return ids.length;
  };
  // Tags (#1034), as the core keeps them: cleaned, once per meeting whatever their case, one spelling everywhere.
  const typedTags = (list: unknown): string[] => {
    const out: string[] = [];
    for (const raw of Array.isArray(list) ? list : []) {
      const tag = cleanTag(String(raw));
      if (!tag) continue;
      if (tag.length > MAX_TAG_CHARS) throw `Étiquette trop longue (plus de ${MAX_TAG_CHARS} caractères).`;
      if (!out.some((t) => tagKey(t) === tagKey(tag))) out.push(tag);
    }
    return out;
  };
  const spelled = (tag: string) => meetings.flatMap((m) => m.tags ?? []).find((t) => tagKey(t) === tagKey(tag)) ?? tag;
  const addTags = (s: MeetingStore, tags: string[]) => {
    const own = s.tags ?? [];
    const added = tags.filter((t) => !own.some((o) => tagKey(o) === tagKey(t))).map(spelled);
    if (own.length + added.length > 30) throw 'Trop d’étiquettes sur une réunion (plus de 30).';
    s.tags = [...own, ...added];
    return added.length > 0;
  };
  const bulkProjects = (ids: unknown, deleteMeetings: boolean, remove: boolean, trash = false): BulkOutcome<number> => {
    const out: BulkOutcome<number> = { deleted: [], skipped: [], meetings: 0 };
    let count = 0;
    for (const id of bulkIds<number>(ids, (x) => Number.isInteger(x) && Number(x) > 0)) {
      const p = projects.find((x) => x.id === id);
      const ms = meetings.filter((m) => m.meeting.project_id === id);
      if (!p) out.skipped.push({ id, title: null, reason: 'not_found' });
      else if (deleteMeetings && ms.some((m) => m.meeting.status === 'live')) out.skipped.push({ id, title: p.name, reason: 'live' });
      else {
        out.deleted.push(id);
        count += ms.length;
      }
    }
    out.meetings = count;
    if (remove && out.deleted.length) {
      const gone = (m: { meeting: Meeting }) => out.deleted.includes(m.meeting.project_id ?? 0);
      if (deleteMeetings && trash) for (const m of meetings.filter(gone)) trashMeeting(m.meeting.id);
      if (deleteMeetings) meetings = meetings.filter((m) => !gone(m));
      else for (const m of meetings.filter(gone)) m.meeting.project_id = null;
      for (const t of trashedMeetings) if (out.deleted.includes(t.store.meeting.project_id ?? 0)) t.store.meeting.project_id = null;
      // Their notes stay, without a project.
      // Their notes stay, without a project; their folders too, with their notes (#1221).
      for (const m of [...memos, ...trashedMemos.map((e) => e.memo)]) {
        if (out.deleted.includes(m.project_id ?? 0)) Object.assign(m, { project_id: null, revision: m.revision + 1 });
      }
      for (const f of memoFolders) if (out.deleted.includes(f.project_id ?? 0)) f.project_id = null;
      projects = projects.filter((p) => !out.deleted.includes(p.id));
      emit('steno://meetings', null);
      emit('steno://memos', MANY_MEMOS);
      emitLive();
    }
    return out;
  };

  // L'écoute ne démarre jamais seule : un appel (Teams au départ) est simplement signalé.
  const live: LiveState = {
    state: 'idle',
    meeting: null,
    levels: { me: -90, them: -90 },
    aside: false,
    mic_muted: false,
    sidecar: 'running',
    last_error: null,
    pending_requests: 0,
    call: world ? { active: false, app: null, app_name: null, title: null } : { active: true, app: 'teams', app_name: 'Microsoft Teams', title: TEAMS_TITLE },
    call_ended: false,
    keep_audio: false,
  };
  // `?liveMeeting=confidential` (tests of the quick capture window, #1179): a confidential meeting
  // of the first project is being listened to.
  if (typeof location !== 'undefined' && new URLSearchParams(location.search).get('liveMeeting') === 'confidential') {
    live.state = 'listening';
    live.meeting = { ...meetings[0].meeting, id: 'live-confidential', status: 'live', confidential: true, project_id: 1 };
  }
  let dictation: DictationStatus = {
    id: null,
    state: 'idle',
    memo_id: null,
    text: null,
    confidential: false,
    error: null,
    level: null,
  };
  let dictationSeq = 0;
  let dictationStartedAt = 0;
  let dictationHold = false;
  /** Text last delivered to a note editor, appended by `hand_over_dictation` if it never inserted it. */
  let dictationUndelivered: { id: string; memoId: number; text: string } | null = null;
  const emitDictation = () => emit('steno://dictation', clone(dictation));
  /** As the core: the dictated text as a new paragraph at the end of the note, on its latest revision. */
  const appendDictation = (id: string, memoId: number, text: string) => {
    const m = memos.find((x) => x.id === memoId);
    if (!m) return;
    const sep = !m.body || m.body.endsWith('\n\n') ? '' : m.body.endsWith('\n') ? '\n' : '\n\n';
    m.body = `${m.body}${sep}${text}`;
    m.revision += 1;
    m.updated_at = iso(new Date());
    emit('steno://memos', { id: m.id, change: 'body', memo: summaryOf(m), write_id: null, links_changed: false });
    dictation = { id, state: 'done', memo_id: memoId, text: null, confidential: m.confidential, error: null, level: null };
    emitDictation();
  };
  const appName = (id: string) => settings.audio.call_apps.find((a) => a.id === id)?.name ?? id;
  // Kept meeting audio (D-004), as the core keeps it: never for a confidential meeting.
  const keptAudio = new Map<string, MeetingAudio>();
  const offAudio = (id: string): MeetingAudio => ({ meeting_id: id, state: 'off', bytes: 0, duration_s: 0, mime: null, cuts: [], error: null, no_audio: [] });
  // Sentences a merge added from a received file: never recorded here, so never played.
  const mergedSegments = new Set<number>();
  const asideCuts = (store: MeetingStore): [number, number][] => {
    const spans = store.segments.filter((x) => x.private && x.t0 != null).map((x) => [Math.max(0, x.t0! - 0.3), (x.t1 ?? x.t0!) + 0.3] as [number, number]);
    spans.sort((a, b) => a[0] - b[0]);
    const out: [number, number][] = [];
    for (const sp of spans) {
      const last = out.at(-1);
      if (last && sp[0] <= last[1]) last[1] = Math.max(last[1], sp[1]);
      else out.push(sp);
    }
    return out;
  };
  /** The audio kept of an ended meeting: about 25 kbit/s, asides cut. */
  const keepAudioOf = (store: MeetingStore) => {
    const cuts = asideCuts(store);
    const end = Math.max(60, ...store.segments.map((x) => x.t1 ?? x.t0 ?? 0)) + 2;
    const duration = end - cuts.reduce((n, c) => n + (c[1] - c[0]), 0);
    keptAudio.set(store.meeting.id, { meeting_id: store.meeting.id, state: 'kept', bytes: Math.round(duration * 3_200), duration_s: duration, mime: 'audio/wav', cuts, error: null, no_audio: [] });
  };
  const audioOf = (id: string): MeetingAudio => {
    const m = meetings.find((x) => x.meeting.id === id);
    if (!m || m.meeting.confidential) keptAudio.delete(id);
    const a = clone(keptAudio.get(id) ?? offAudio(id));
    if (a.state !== 'off') a.no_audio = (m?.segments ?? []).filter((x) => mergedSegments.has(x.id)).map((x) => x.id);
    return a;
  };
  if (!world) {
    // One meeting of the demo keeps its audio.
    const demo = meetings.find((m) => m.meeting.status === 'done' && !m.meeting.confidential && m.segments.length > 3);
    if (demo) keepAudioOf(demo);
  }
  const emitLive = () => {
    live.pending_requests = allRequests().filter((r) => r.status === 'queued' || r.status === 'running').length;
    const m = liveStore();
    live.meeting = m ? clone(m.meeting) : live.state === 'processing' ? live.meeting : null;
    live.keep_audio = !!m && audioOf(m.meeting.id).state === 'on';
    emit('steno://live', live);
  };

  /** Comme le cœur : un appel d'une app désactivée n'est plus signalé. */
  const forgetDisabledCall = () => {
    if (live.call.active && !settings.audio.call_apps?.some((x) => x.id === live.call.app && x.enabled)) {
      live.call = { active: false, app: null, app_name: null, title: null };
      emitLive();
    }
  };

  function allRequests(): Request[] {
    return [...meetings.flatMap((m) => m.requests), ...historyRequests, ...askedElsewhere];
  }

  // --- Simulation de la réunion en direct ---
  /** The phone app's page: the recorder is inside the app, and a stopped meeting has its text written there. */
  const onPhone = typeof location !== 'undefined' && location.pathname.endsWith('/mobile.html');
  const recordedHere = new Map<string, RecordedHere>();
  if (onPhone) {
    live.call = { active: false, app: null, app_name: null, title: null };
    // What was asked on a computer stays on it.
    for (const s of meetings) s.requests = [];
  }
  /** The recorder starts from here: a new meeting, or the same one going on. */
  const recordsFrom = (seconds: number) => {
    if (onPhone) Object.assign(live, { recorded_s: seconds, interrupted: null, space_left_s: null, writing: null });
  };
  /** As the core: said before the start, for the next meeting. */
  let nextConfidential = false;
  let nextLanguage: string | null = null;
  const textLanguages = new Map<string, string>();
  let writingHere: ReturnType<typeof setTimeout> | undefined;
  /** Phone: the summaries asked for from there, as they stand. */
  const askedOf = new Map<string, 'waiting' | 'writing' | 'failed'>();
  const asksUnderWay = new Map<string, ReturnType<typeof setTimeout>[]>();
  function tellAsked(id: string, state: 'waiting' | 'writing' | 'failed') {
    askedOf.set(id, state);
    emit('steno://meetings', null);
  }
  /** Phone: the questions put from there, with what happens to each next. */
  const answering = new Map<string, ReturnType<typeof setTimeout>>();
  /** Those about a meeting that a computer has: they wait here for it. */
  let askedElsewhere: Request[] = [];
  type Answers = [about: RegExp, answer: string][];
  /** Made up, for a question about the talk of `LIVE_SCRIPT`. */
  const ANSWERS: Answers = [
    [/^(résume|sum up)/i, 'La validation des numéros de cadre (APP-1260) est estimée à trois points. Les doublons de comptes (APP-1262) demandent d’abord une analyse.'],
    [/trancher|to decide/i, 'L’estimation d’APP-1262 : le groupe attend l’analyse des doublons de comptes.'],
    [/concerne|concerns/i, 'L’analyse des doublons de comptes (APP-1262) : vous avez proposé de la faire cette semaine, et elle vous a été confiée.'],
    [/./, 'Trois points, à condition de réutiliser la table de référence des modèles de vélos.'],
  ];
  /** The same for the call of the scene `listening`. */
  const ANSWERS_THERE: Answers = [
    [/^(résume|sum up)/i, 'Le client commence par trois sites et veut une date ferme pour les badges. Karim lui envoie la grille des prix vendredi.'],
    [/trancher|to decide/i, 'La date de départ : début février si les badges sont prêts, sinon début mars.'],
    [/concerne|concerns/i, 'Le contrat type : vous avez dit que vous l’enverriez à Karim avant vendredi.'],
    [/./, '1 200 € par site et par an, avec les trois premiers mois offerts.'],
  ];
  /**
   * As the core on a phone: the question leaves once a computer that answers is in touch, or the one that has the meeting (`by`), and
   * its AI ends with where that was said (`sources`).
   */
  function askComputer(question: string, of: Pick<Request, 'meeting_id' | 'asked_about'>, kept: Request[], answer: { from: Answers; sources: () => string[]; by?: string }): Request {
    const req: Request = {
      id: `req-${++reqSeq}`, ...of, created_at: iso(new Date()), origin: 'text', intent: 'search', query: question,
      context_seconds: null, tier: 'search', status: 'queued', started_at: null, finished_at: null, error: null, summary: null, answer_md: null, tools_used: [],
    };
    kept.push(req);
    const say = (patch: Partial<Request>) => emit('steno://request', Object.assign(req, patch));
    const answers = () => {
      if (req.status !== 'running') return;
      const summary = answer.from.find(([about]) => about.test(question))![1];
      const from = answer.sources();
      say({ status: 'done', finished_at: iso(new Date()), summary, answer_md: `TL;DR: ${summary}${from.length ? `\n\nSources : ${from.join(' ; ')}` : ''}` });
    };
    const leaves = () => {
      if (req.status !== 'queued') return;
      if (!deviceSync().status().devices.some((d) => (!answer.by || d.id === answer.by) && d.answers && !d.silent && ['up_to_date', 'syncing'].includes(d.state))) return void answering.set(req.id, setTimeout(leaves, 500));
      say({ status: 'running', started_at: iso(new Date()) });
      answering.set(req.id, setTimeout(answers, 2500));
    };
    answering.set(req.id, setTimeout(leaves, 300));
    say({});
    return clone(req);
  }
  /** Where the last sentences of a meeting of this phone were said, as an answer ends with it. */
  function lastSaid(store: MeetingStore): string[] {
    const clock = (s: number) => [...(s >= 3600 ? [Math.floor(s / 3600)] : []), Math.floor(s / 60) % 60, Math.floor(s) % 60].map((n) => String(n).padStart(2, '0')).join(':');
    // Everyone has the same name until the voices are told apart.
    const name = (label: string) => (store.meeting.status === 'live' ? 'Salle' : (store.speakers.find((x) => x.label === label)?.display_name ?? label));
    return saidOf(store).slice(-2).map((s) => `[${clock(s.t0 ?? 0)}] ${name(s.speaker)}`);
  }
  /** As the core: how many questions wait for the meeting. */
  const countElsewhere = (meeting: string) => deviceSync().elsewhere(meeting, { asked: askedElsewhere.filter((r) => r.asked_about === meeting && r.status !== 'cancelled').length });
  const asksOf = (text: string) => {
    const question = text.trim();
    if (!question) throw 'La demande est vide.';
    if (question.length > 2000) throw 'Question trop longue (2000 caractères au plus).';
    return question;
  };
  /** As the core on a phone: the rest of the text, then who speaks, then the meeting is done, without a summary. */
  const writeHere = (store: MeetingStore) => {
    const id = store.meeting.id;
    const total_s = Math.max(60, live.recorded_s ?? 0);
    let step = 0;
    const next = () => {
      step += 1;
      const over = step > 5 || !meetings.includes(store);
      recordedHere.set(id, { ...recordedHere.get(id)!, text: over ? 'written' : 'writing', error: null });
      if (onPhone) live.writing = over ? null : { meeting_id: id, speakers: step === 5, done_s: (total_s * Math.min(step, 4)) / 4, total_s };
      // A computer writes what it had not written live, all at once.
      else if (over) for (const [speaker, said] of LIVE_SCRIPT.slice(0, 4)) emit('steno://segment', pushSegment(store, speaker, said));
      if (over) store.meeting.status = 'done';
      else writingHere = setTimeout(next, 1000);
      emitLive();
      if (over) emit('steno://meetings', null);
    };
    recordedHere.set(id, { cut_at_s: null, no_space: false, no_voices: false, ...recordedHere.get(id), text: 'waiting', error: null });
    writingHere = setTimeout(next, 1000);
  };
  let scriptPos = 0;
  let speaking = { me: false, them: false };
  const levelTimer = () => {
    if (live.state !== 'listening') {
      live.levels = { me: -90, them: -90 };
      return;
    }
    const target = (on: boolean) => (on ? -18 - Math.random() * 14 : -52 - Math.random() * 8);
    live.levels = {
      me: Math.round((live.levels.me * 0.35 + target(speaking.me || live.aside) * 0.65) * 10) / 10,
      them: Math.round((live.levels.them * 0.35 + target(speaking.them) * 0.65) * 10) / 10,
    };
    if (onPhone) live.recorded_s = (live.recorded_s ?? 0) + 0.25;
    emit('steno://live', live);
  };
  setInterval(levelTimer, 250);

  /** Like the core (`add_live_note`): placed on the transcript and private during an aside when the meeting is being listened to. */
  /** As the core's `insert_note_before`: right above `next`, the lines above moving back a second when needed. */
  function noteBefore(store: MeetingStore, text: string, next: number): Note | null {
    const at = store.notes.findIndex((x) => x.id === next);
    if (store.meeting.status !== 'planned' || at < 0) return null;
    const n: Note = { id: nextIds.note(), meeting_id: store.meeting.id, ts: '', text, source: 'user', at_s: null, kind: 'text', private: false };
    const ms = (x: Note) => Date.parse(x.ts);
    const above = store.notes[at - 1];
    n.ts = above && ms(above) < ms(store.notes[at]) ? above.ts : iso(new Date(ms(store.notes[at]) - 1000));
    let below = n;
    for (let i = at - 1; i >= 0; i--) {
      const x = store.notes[i];
      if (ms(x) < ms(below) || (ms(x) === ms(below) && x.id < below.id)) break;
      x.ts = x.id < below.id ? below.ts : iso(new Date(ms(below) - 1000));
      below = x;
    }
    store.notes.splice(at, 0, n);
    emit('steno://notes', { meeting_id: store.meeting.id });
    return n;
  }
  function liveNote(store: MeetingStore, text: string, kind: Note['kind']): Note {
    const listening = store.meeting.status === 'live';
    const at = listening ? Math.round((Date.now() - new Date(store.meeting.started_at).getTime()) / 100) / 10 : null;
    const n: Note = { id: nextIds.note(), meeting_id: store.meeting.id, ts: iso(new Date()), text, source: 'user', at_s: at, kind, private: listening && live.aside };
    store.notes.push(n);
    emit('steno://notes', { meeting_id: store.meeting.id });
    return n;
  }

  function pushSegment(store: MeetingStore, speaker: string, text: string, priv = false): Segment {
    const start = new Date(store.meeting.started_at).getTime();
    const t0 = Math.round((Date.now() - start) / 100) / 10;
    const seg: Segment = {
      id: nextIds.seg(), meeting_id: store.meeting.id, seq: store.segments.length + 1, ts: iso(new Date()),
      t0, t1: t0 + Math.max(2, Math.round(text.length / 14)), channel: speaker === 'Moi' ? 'me' : 'them',
      speaker, text, private: priv, is_echo: false, request_id: null, original_text: null,
    };
    store.segments.push(seg);
    return seg;
  }

  const wakeDetect = (text: string): WakeDetect => detectWake(text, settings.voice);

  // --- IA locale (comme le cœur : `AgentSettings::local_only`, `local_model.rs`) ---
  const LOCAL_ONLY =
    "indisponible avec l'IA locale : elle ne rédige que les comptes rendus. Choisissez un agent IA dans Réglages → Agent pour poser des questions, vérifier un compte rendu avec le code ou vérifier les actions";
  const tierAgent = (tier: 'quick' | 'search' | 'summary') => settings.agent.tiers[tier].agent.trim() || settings.agent.provider;
  const localOnly = () => tierAgent('quick') === 'local' || tierAgent('search') === 'local';
  const requireAgentFeatures = () => {
    if (localOnly()) throw LOCAL_ONLY;
  };
  const localModels = seedLocalModels();
  const installedModels = new Set<string>();
  let localDownload: LocalDownload | null = null;
  // Recording import: the one running or the last one, and its simulated progress.
  let recording: RecordingImport | null = null;
  let recordingTimer: ReturnType<typeof setInterval> | null = null;
  // Listening started: a running import is cancelled, as the core does (#954).
  function cancelImportForListening(): void {
    if (recording?.state !== 'running') return;
    if (recordingTimer) clearInterval(recordingTimer);
    recording.state = 'cancelled';
    recording.cancelled_by = 'listening';
    emit('steno://recording-import', clone(recording));
  }
  const RECORDING_EXTENSIONS = ['wav', 'wave', 'mp3', 'm4a', 'm4b', 'aac', 'mp4', 'm4v', 'mov', 'ogg', 'oga', 'opus', 'flac', 'aif', 'aiff', 'caf', 'webm', 'mkv'];
  /** A recording path checked as the core does (`inbound::recording`): absolute, a known extension. */
  const checkedRecording = (path: unknown): { path: string; name: string } => {
    const p = String(path ?? '').trim();
    if (!p.startsWith('/')) throw 'Chemin de l’enregistrement invalide.';
    const name = p.split('/').pop() ?? '';
    const ext = name.includes('.') ? name.split('.').pop()!.toLowerCase() : '';
    if (!RECORDING_EXTENSIONS.includes(ext)) throw 'Format de fichier non pris en charge.';
    return { path: p, name };
  };
  const recordingTitle = (name: string) => name.replace(/\.[^.]*$/, '').replace(/_/g, ' ').replace(/\s+/g, ' ').trim() || 'Enregistrement importé';
  /** The made-up sentences of an imported recording, two voices. */
  const RECORDING_SENTENCES: [number, number, string, string][] = [
    [1.2, 4.6, 'Eux-1', 'On commence par le planning du lot deux.'],
    [5.0, 9.4, 'Eux-2', 'La recette glisse d’une semaine, le banc de test arrive lundi.'],
    [10.1, 13.8, 'Eux-1', 'Alors on décale la démonstration au vendredi suivant.'],
    [14.5, 18.0, 'Eux-2', 'Je préviens l’équipe Hublot cet après-midi.'],
  ];
  const TRANSCRIPT_EXTENSIONS = ['vtt', 'srt', 'txt', 'md', 'markdown'];
  /** A transcript path checked as the core does (`inbound::transcript`): absolute, a known extension. */
  const checkedTranscript = (path: unknown): { path: string; name: string; format: TranscriptPreview['format'] } => {
    const p = String(path ?? '').trim();
    if (!p.startsWith('/')) throw 'Chemin de la transcription invalide.';
    const name = p.split('/').pop() ?? '';
    const ext = name.includes('.') ? name.split('.').pop()!.toLowerCase() : '';
    if (!TRANSCRIPT_EXTENSIONS.includes(ext)) throw 'Format de transcription non pris en charge (vtt, srt, txt ou md).';
    return { path: p, name, format: ext === 'markdown' ? 'md' : (ext as TranscriptPreview['format']) };
  };
  /** The made-up transcript every file gives in the fake backend (a Markdown file adds notes). */
  const TRANSCRIPT_SENTENCES: [number, number, string, string][] = [
    [2.0, 6.5, 'Inès Moreau', 'Bonjour à tous, on fait le point sur le lot deux du projet Hublot.'],
    [7.0, 12.0, 'Sacha Lefèvre', 'La maquette est prête, il manque encore la recette.'],
    [12.5, 16.0, 'Inès Moreau', 'Alors on décale la mise en ligne au vingt novembre.'],
    [16.5, 21.0, 'Lou Martin', 'Je relance le fournisseur des icônes avant vendredi.'],
  ];
  let downloadTimer: ReturnType<typeof setInterval> | null = null;
  // As the core: with none chosen, the default (the 8B) when downloaded, else the recommended one
  // (the only tested model, the 3B).
  const localActive = () =>
    localModels.some((m) => m.id === settings.agent.local_model) ? settings.agent.local_model
    : installedModels.has(localModels[1].id) ? localModels[1].id : localModels[0].id;
  const localStatus = (): LocalModelStatus => ({
    active: localActive(),
    recommended: localModels[0].id,
    models: localModels.map((m) => ({ ...m, installed: installedModels.has(m.id) })),
    helper: true,
    machine: { ram_gb: 16, cores: 8, apple_silicon: true, cpu_supported: true },
    download: localDownload ? clone(localDownload) : null,
    catalog_overridden: false,
  });
  const localReady = () => installedModels.has(localStatus().active);
  /** D-001: a confidential meeting gets a summary by the local AI only, when it is on and a model is ready. */
  const confidentialSummary = () => settings.privacy.confidential_local_summary && localReady();
  const syncLocalAgent = () => {
    const local = agents.find((a) => a.id === 'local');
    if (!local) return;
    const any = localModels.find((m) => installedModels.has(m.id));
    local.installed = !!any;
    local.version = any?.name ?? null;
    local.error = any ? null : 'modèle local non téléchargé : Réglages → Agent IA → Modèle local';
  };

  function createRequest(query: string, meetingId: string | null, origin: Request['origin'], intent?: Request['intent']): Request {
    const q = query.trim();
    let it: Request['intent'] = intent ?? 'search';
    if (!intent) {
      const f = fold(q);
      if (/^(note|retiens|ajoute)/.test(f)) it = 'note';
      else if (/^(verifie|confirme)/.test(f)) it = 'check';
      else if (/^(resume|recap)/.test(f)) it = 'recap';
    }
    const req: Request = {
      id: `req-${++reqSeq}`, meeting_id: meetingId, created_at: iso(new Date()), origin, intent: it, query: q,
      context_seconds: meetingId ? settings.agent.live_context_seconds : null,
      tier: it === 'note' || it === 'recap' ? 'quick' : 'search', status: 'queued', started_at: null,
      finished_at: null, error: null, summary: null, answer_md: null, tools_used: [],
    };
    const store = meetingId ? meetings.find((m) => m.meeting.id === meetingId) : undefined;
    if (store) store.requests.push(req);
    else historyRequests.push(req);

    // Politique lecture seule : toute demande de publication est refusée.
    if (/\b(poste|publie|envoie|partage)\b/i.test(q) && it !== 'note') {
      req.status = 'refused';
      req.error = 'Demande refusée : Khairan ne publie rien à l’extérieur (lecture seule).';
      req.finished_at = iso(new Date());
      setTimeout(() => { emit('steno://request', req); emitLive(); }, 50);
      return clone(req);
    }

    if (store?.meeting.confidential && it !== 'note') {
      req.status = 'refused';
      req.error = 'Réunion confidentielle : aucun appel à l’IA.';
      req.finished_at = iso(new Date());
      setTimeout(() => { emit('steno://request', req); emitLive(); }, 50);
      return clone(req);
    }

    setTimeout(() => { emit('steno://request', req); emitLive(); }, 50);
    setTimeout(() => {
      if (req.status !== 'queued') return;
      req.status = 'running';
      req.started_at = iso(new Date());
      emit('steno://request', req);
    }, 700);
    setTimeout(() => {
      if (req.status !== 'running') return;
      req.status = 'done';
      req.finished_at = iso(new Date());
      if (it === 'note') {
        req.answer_md = `Note ajoutée : **${q.replace(/^note\s*:?\s*/i, '')}**.`;
        req.summary = 'Note ajoutée.';
        if (store) liveNote(store, q.replace(/^note\s*:?\s*/i, ''), 'text').source = 'voice';
      } else if (it === 'history') {
        req.answer_md = `D'après vos réunions des 30 derniers jours :\n\n- **Daily CYGNE** (aujourd'hui) : pagination par 500 pour le batch de stations (APP-1251).\n- **Revue d'architecture** (hier) : export Brindille par fichier SFTP quotidien.\n\n_Recherche effectuée via le serveur MCP Khairan._`;
        req.summary = 'Deux réunions pertinentes trouvées.';
        req.tools_used = ['steno.search_meetings', 'steno.get_report'];
      } else if (/numéro de cadre/i.test(q)) {
        req.answer_md = `La validation est faite dans \`FrameNumberValidator.java:23\` par l'expression \`^[A-Z]{2}\\d{6}$\` : **aucune règle** pour les cadres importés ni les anciens modèles.\n\n- Les vélos cargo ont un préfixe à trois lettres et sont refusés.\n- Aucune table de référence des modèles dans le dépôt.\n\n**Sources**\n- [FrameNumberValidator.java:23](https://gitlab.example.com/cygne/ms-fleet/-/blob/main/src/main/java/fr/cygne/fleet/validation/FrameNumberValidator.java#L23)\n- [APP-1260 — Validation des numéros de cadre](https://jira.example.com/browse/APP-1260)`;
        req.summary = 'Regex ^[A-Z]{2}\\d{6}$ dans FrameNumberValidator.java:23, sans cadres importés ni vélos cargo.';
        req.tools_used = ['code.grep', 'code.read', 'jira.get_issue'];
      } else {
        req.answer_md = `Voici ce que j'ai trouvé pour « ${q} » :\n\n- Aucun résultat probant dans les dépôts cochés.\n- Deux tickets Jira proches : [APP-1251](https://jira.example.com/browse/APP-1251), [APP-1234](https://jira.example.com/browse/APP-1234).\n\n**Sources**\n- [Recherche Jira](https://jira.example.com/issues/?jql=text~%22${encodeURIComponent(q)}%22)`;
        req.summary = 'Deux tickets proches, rien dans le code.';
        req.tools_used = ['code.grep', 'jira.search'];
      }
      emit('steno://request', req);
      emitLive();
    }, it === 'note' ? 1400 : 6500);
    return clone(req);
  }

  /** Une phrase entendue pendant l'écoute : transcrite, puis éventuellement commande vocale. */
  function hear(store: MeetingStore, speaker: string, text: string) {
    speaking = { me: speaker === 'Moi', them: speaker !== 'Moi' };
    setTimeout(() => (speaking = { me: false, them: false }), 1600);
    const priv = live.aside && speaker === 'Moi';
    const seg = pushSegment(store, speaker, text, priv);
    // A phone obeys no spoken command.
    const det = speaker === 'Moi' && !priv && !onPhone ? wakeDetect(text) : null;
    if (det?.detected && det.intent === 'stop') {
      // « Khairan, arrête l'écoute » : seule façon, avec le bouton et le raccourci, de terminer.
      const now = iso(new Date());
      const req: Request = {
        id: `req-${++reqSeq}`, meeting_id: store.meeting.id, created_at: now, origin: 'voice', intent: 'stop',
        query: text.replace(/^[^,]*,\s*/, '').replace(/[.!]+$/, ''), context_seconds: null, tier: 'quick',
        status: 'done', started_at: now, finished_at: now, error: null, summary: 'Écoute arrêtée.',
        answer_md: 'Écoute arrêtée à la voix. Le compte rendu est en préparation.', tools_used: [],
      };
      store.requests.push(req);
      seg.request_id = req.id;
      emit('steno://segment', seg);
      emit('steno://request', req);
      setTimeout(() => liveStore() === store && finishMeeting(store), 300);
      return;
    }
    if (det?.detected && det.query) {
      const req = createRequest(det.query, store.meeting.id, 'voice', det.intent as Request['intent']);
      seg.request_id = req.id;
    }
    emit('steno://segment', seg);
  }

  const segTimer = () => {
    const store = liveStore();
    if (!store || live.state !== 'listening') return;
    const [speaker, text] = LIVE_SCRIPT[scriptPos % LIVE_SCRIPT.length];
    scriptPos++;
    hear(store, speaker, text);
  };
  setInterval(segTimer, 2800);

  /** Rédactions en attente (délai laissé pour ajouter du contexte), comme la file du cœur. */
  const pendingReports = new Map<string, { at: number; timer: ReturnType<typeof setTimeout> }>();

  /** Points to raise (#1098): what is kept about each, by the id of its line. */
  const pointStates = new Map<number, { state: PointState | null; by: 'summary' | 'user' | null; at_s: number | null; carried_to: string | null }>();
  const pointOf = (noteId: number) => {
    let p = pointStates.get(noteId);
    if (!p) pointStates.set(noteId, (p = { state: null, by: null, at_s: null, carried_to: null }));
    return p;
  };
  /** As a summary would answer: the first point covered, the second not, nothing about the others. */
  function summaryPoints(s: MeetingStore) {
    plannedPoints(s.notes, s.meeting).forEach((point, i) => {
      const kept = pointOf(point.noteId);
      if (kept.by === 'user') return;
      kept.state = i === 0 ? 'covered' : i === 1 ? 'not_covered' : null;
      kept.by = kept.state ? 'summary' : null;
      kept.at_s = i === 0 ? (s.segments.find((x) => !x.private && !x.is_echo)?.t0 ?? null) : null;
    });
  }
  function notePoints(s: MeetingStore): NotePoint[] {
    return s.notes.flatMap((n) => {
      const p = pointStates.get(n.id);
      if (!p || (!p.by && !p.carried_to)) return [];
      const to = meetings.find((x) => x.meeting.id === p.carried_to)?.meeting;
      const at = p.at_s;
      return [{
        note_id: n.id, state: p.state, by: p.by, at_s: at,
        segment_id: at == null ? null : (s.segments.find((x) => !x.private && !x.is_echo && x.t0 != null && x.t0 >= at)?.id ?? null),
        carried: p.carried_to ? { meeting_id: p.carried_to, title: to?.title ?? null, started_at: to?.started_at ?? null } : null,
      }];
    });
  }

  function writeReport(store: MeetingStore) {
    pendingReports.delete(store.meeting.id);
    store.meeting.status = 'done';
    store.reports.push({
      meeting_id: store.meeting.id, version: store.reports.length + 1, correlated: false, edited: false,
      generated_at: iso(new Date()), provider: store.meeting.confidential ? 'local' : settings.agent.provider, model: null,
      markdown: `# ${store.meeting.title ?? 'Réunion'}\n\n## En bref\n- ${store.segments.length} interventions transcrites.\n- Estimation des tickets APP-1255 et APP-1260.\n\n## Décisions\n- APP-1260 estimé à 3 points, avec la table de référence des modèles de vélos.\n\n## Actions — qui / quoi / échéance\n| Qui | Quoi | Échéance |\n|---|---|---|\n| Moi | Analyser APP-1262 (doublons de comptes) | cette semaine |`,
    });
    store.decisions.push({ id: nextIds.decision(), meeting_id: store.meeting.id, text: 'APP-1260 estimé à 3 points, avec la table de référence des modèles de vélos.', created_at: iso(new Date()) });
    store.actions.push({ id: nextIds.action(), meeting_id: store.meeting.id, owner: 'Moi', text: 'Analyser APP-1262 (doublons de comptes)', due: null, status: 'open' });
    summaryPoints(store);
    emit('steno://report', { meeting_id: store.meeting.id, version: store.reports.length });
    emit('steno://meetings', null);
  }

  function scheduleReport(store: MeetingStore, at: number) {
    const prev = pendingReports.get(store.meeting.id);
    if (prev) clearTimeout(prev.timer);
    const timer = setTimeout(() => writeReport(store), Math.max(0, at - Date.now()));
    pendingReports.set(store.meeting.id, { at, timer });
  }

  /** Summaries and correlations being written (`MeetingContext.in_progress`). */
  const runningJobs = new Map<string, Set<'report' | 'correlate'>>();
  function jobRuns(id: string, kind: 'report' | 'correlate', runs: boolean) {
    const set = runningJobs.get(id) ?? new Set();
    if (runs) set.add(kind);
    else set.delete(kind);
    runningJobs.set(id, set);
  }

  /** Meetings whose summary failed because the summary's agent is not installed (#1310). */
  const lacksAgent = new Set<string>();

  /** Comptes rendus en attente du quota de l'agent : nouvel essai automatique à `until`. */
  const quotaWaits = new Map<string, { agent: string; until: number; timer: ReturnType<typeof setTimeout> }>();

  function waitForQuota(store: MeetingStore, agent: string, minutes: number) {
    const id = store.meeting.id;
    const prev = pendingReports.get(id);
    if (prev) clearTimeout(prev.timer);
    pendingReports.delete(id);
    clearTimeout(quotaWaits.get(id)?.timer);
    const until = Date.now() + minutes * 60_000;
    const timer = setTimeout(() => retryAfterQuota(store, until), minutes * 60_000);
    quotaWaits.set(id, { agent, until, timer });
    store.meeting.status = 'processing';
    emit('steno://meetings', null);
  }

  /** Le quota est revenu (ou « Réessayer maintenant ») : la rédaction repart. */
  function retryAfterQuota(store: MeetingStore, at: number) {
    clearTimeout(quotaWaits.get(store.meeting.id)?.timer);
    quotaWaits.delete(store.meeting.id);
    scheduleReport(store, at);
  }

  /** Une modification du contexte repousse une rédaction en attente d'au moins 30 s. */
  function contextTouched(id: string) {
    const p = pendingReports.get(id);
    const store = meetings.find((x) => x.meeting.id === id);
    if (p && store && p.at < Date.now() + 30_000) scheduleReport(store, Date.now() + 30_000);
  }

  /** Meeting whose window after a stop waits to be shown (`take_stop_prompt`). */
  let stopPrompt: string | null = null;
  /** The call-end message held back by a pause (#1291): back on resume, unless it was closed. */
  let callEndHeldByPause = false;
  /** The only meeting that may be resumed: the last one stopped, until another starts. */
  let lastStopped: string | null = null;
  let draining: ReturnType<typeof setTimeout> | undefined;

  function resumableUntil(id: string): string | null {
    const s = meetings.find((x) => x.meeting.id === id);
    if (id !== lastStopped || !s?.meeting.ended_at || liveStore() || s.meeting.status === 'live') return null;
    const until = new Date(s.meeting.ended_at).getTime() + 15 * 60_000;
    return until > Date.now() ? new Date(until).toISOString() : null;
  }

  function finishMeeting(store: MeetingStore) {
    if (audioOf(store.meeting.id).state === 'on') keepAudioOf(store);
    store.meeting.status = 'processing';
    store.meeting.ended_at = iso(new Date());
    lastStopped = store.meeting.id;
    live.state = 'processing';
    live.call_ended = false;
    callEndHeldByPause = false;
    live.meeting = clone(store.meeting);
    emitLive();
    emit('steno://meetings', null);
    const prompt = !onPhone && !!settings.report?.ask_context_on_stop && !store.meeting.confidential;
    const delay = settings.report?.context_delay_s ?? 0;
    if (onPhone) writeHere(store);
    else if (store.meeting.confidential && !confidentialSummary()) store.meeting.status = 'ended';
    else if (!settings.report?.auto_summary) store.meeting.status = 'done';
    else if (store.meeting.confidential) scheduleReport(store, Date.now() + 3000);
    // An immediate summary waits for the window after the stop, ten minutes at most.
    else scheduleReport(store, Date.now() + (delay === 0 && prompt ? 600 : Math.max(3, delay)) * 1000);
    if (prompt) {
      stopPrompt = store.meeting.id;
      emit('steno://stop-prompt', null);
    }
    draining = setTimeout(() => {
      live.state = 'idle';
      live.call_ended = false;
      callEndHeldByPause = false;
      live.meeting = null;
      live.aside = false;
      live.mic_muted = false;
      emitLive();
      emit('steno://meetings', null);
    }, 3000);
  }

  // --- Utilitaires de lecture ---
  function summary(s: MeetingStore, query?: string): MeetingSummary {
    const report = s.reports.at(-1);
    let snippet: string | null = null;
    if (query) {
      const fq = fold(query);
      const seg = s.segments.find((x) => !x.private && fold(x.text).includes(fq));
      if (seg) snippet = seg.text;
      else if (report) {
        const line = report.markdown.split('\n').find((l) => fold(l).includes(fq));
        snippet = line ? line.replace(/^[#\-|*\s]+/, '') : null;
      }
    } else if (report) {
      const m = report.markdown.split('## En bref')[1]?.split('\n').find((l) => l.startsWith('- '));
      snippet = m ? m.slice(2).replace(/[`*]/g, '') : null;
    } else if (s.segments.length) {
      snippet = s.segments.filter((x) => !x.private).at(-1)?.text ?? null;
    }
    return {
      ...clone(s.meeting),
      correlated: !!report?.correlated,
      open_actions: s.actions.filter((a) => a.status === 'open').length,
      segment_count: s.segments.length,
      snippet,
      ...(s.meeting.status === 'done' && !report ? { summary_missing: true } : {}),
      ...(s.tags?.length ? { tags: sortTags(s.tags) } : {}),
    };
  }

  function matches(s: MeetingStore, q: string): boolean {
    const fq = fold(q);
    return (
      fold(s.meeting.title ?? '').includes(fq) ||
      s.segments.some((x) => !x.private && fold(x.text).includes(fq)) ||
      fold(s.reports.at(-1)?.markdown ?? '').includes(fq)
    );
  }

  /** Actions kept, left open or dated: not asked about again. */
  const keptActions = new Set<number>();
  /** As the core: open, no due date, and its meeting was over a month ago. */
  const askAgain = (x: Action) =>
    x.status === 'open' && !x.due && !x.said_done && !keptActions.has(x.id) && Date.parse(x.meeting_started_at ?? '') < Date.now() - 30 * 86_400_000;

  function actionWithMeeting(a: Action): Action {
    const s = meetings.find((m) => m.meeting.id === a.meeting_id);
    const named = s?.speakers.find((p) => p.label === a.owner)?.display_name;
    return { ...clone(a), meeting_title: s?.meeting.title ?? null, meeting_started_at: s?.meeting.started_at, ...(named ? { owner_display_name: named } : {}) };
  }

  function syllables(word: string): number {
    const groups = fold(word).replace(/e$/, '').match(/[aeiouy]+/g);
    return Math.max(1, groups?.length ?? 1);
  }

  function checkVariants(word: string, variants: string[]): VariantCheck {
    const res: VariantCheck = { accepted: [], rejected: [] };
    const vocab = settings.audio.vocabulary.map(fold);
    for (const raw of variants) {
      const v = raw.trim().toLowerCase();
      if (!v) continue;
      const f = fold(v);
      const banned = BANNED_VARIANTS[v] ?? BANNED_VARIANTS[f];
      if (banned) res.rejected.push({ variant: v, reason: banned });
      else if (vocab.includes(f)) res.rejected.push({ variant: v, reason: 'Fait partie du vocabulaire de l’équipe.' });
      else if (f.length < 3) res.rejected.push({ variant: v, reason: 'Trop court : déclencherait à tort.' });
      else if (!res.accepted.includes(v)) res.accepted.push(v);
    }
    void word;
    return res;
  }

  // --- Mini TOML (import/export des réglages) ---
  function toToml(s: Settings): string {
    const out: string[] = ['# Réglages Khairan — sans chemins ni données personnelles', ''];
    const val = (v: unknown): string =>
      Array.isArray(v) ? `[${v.map(val).join(', ')}]` : typeof v === 'string' ? JSON.stringify(v) : String(v);
    const isTableArray = (v: unknown) => Array.isArray(v) && v.length > 0 && v.every((x) => x !== null && typeof x === 'object');
    const walk = (obj: Record<string, unknown>, path: string, header = path ? `[${path}]` : '') => {
      const scalars = Object.entries(obj).filter(([, v]) => v === null || typeof v !== 'object' || (Array.isArray(v) && !isTableArray(v)));
      const tables = Object.entries(obj).filter(([, v]) => v !== null && typeof v === 'object' && !Array.isArray(v));
      const arrays = Object.entries(obj).filter(([, v]) => isTableArray(v));
      if (header) out.push(header);
      for (const [k, v] of scalars) if (v !== null) out.push(`${k} = ${val(v)}`);
      if (header) out.push('');
      for (const [k, v] of tables) walk(v as Record<string, unknown>, path ? `${path}.${k}` : k);
      for (const [k, v] of arrays) {
        const p = path ? `${path}.${k}` : k;
        for (const item of v as Record<string, unknown>[]) walk(item, p, `[[${p}]]`);
      }
    };
    const copy = clone(s) as unknown as Record<string, Record<string, unknown>>;
    delete copy.profile.name;
    delete copy.privacy.auto_export_dir;
    delete copy.privacy.auto_export_vault;
    delete copy.privacy.auto_export_wikilinks;
    walk(copy, '');
    return out.join('\n');
  }

  function fromToml(text: string): Settings {
    const next = clone(settings) as unknown as Record<string, unknown>;
    let table: Record<string, unknown> = next;
    const seenArrays = new Set<string>();
    for (const rawLine of text.split('\n')) {
      const line = rawLine.trim();
      if (!line || line.startsWith('#')) continue;
      const arr = line.match(/^\[\[([\w.]+)\]\]$/);
      if (arr) {
        const parts = arr[1].split('.');
        const last = parts.pop()!;
        table = next;
        for (const part of parts) {
          if (typeof table[part] !== 'object' || table[part] === null) table[part] = {};
          table = table[part] as Record<string, unknown>;
        }
        if (!seenArrays.has(arr[1])) {
          seenArrays.add(arr[1]);
          table[last] = [];
        }
        const item: Record<string, unknown> = {};
        (table[last] as Record<string, unknown>[]).push(item);
        table = item;
        continue;
      }
      const sec = line.match(/^\[([\w.]+)\]$/);
      if (sec) {
        table = next;
        for (const part of sec[1].split('.')) {
          if (typeof table[part] !== 'object' || table[part] === null) table[part] = {};
          table = table[part] as Record<string, unknown>;
        }
        continue;
      }
      const kv = line.match(/^([\w-]+)\s*=\s*(.+)$/);
      if (!kv) throw `Ligne invalide : ${line}`;
      try {
        table[kv[1]] = JSON.parse(kv[2]);
      } catch {
        throw `Valeur invalide pour « ${kv[1]} ».`;
      }
    }
    const out = next as unknown as Settings;
    // Like the core: the team's vocabulary is added to the user's, none is removed.
    const vocabulary = [...settings.audio.vocabulary];
    for (const w of out.audio.vocabulary ?? []) {
      const word = String(w).trim();
      if (word && !vocabulary.some((v) => v.trim().toLowerCase() === word.toLowerCase())) vocabulary.push(word);
    }
    out.audio.vocabulary = vocabulary;
    return out;
  }

  // --- Contexte des réunions ---
  const contexts = new Map<string, MeetingContext>();
  let nextFileId = 1;
  const ctxOf = (id: string): MeetingContext => {
    find(id);
    if (!contexts.has(id)) contexts.set(id, { meeting_id: id, text: '', template: null, files: [] });
    return contexts.get(id)!;
  };
  const templatesList = (): ReportTemplate[] => [
    ...(world?.templates ?? MOCK_BUILTIN_TEMPLATES).map((t) => ({ ...t, instructions: '', builtin: true })),
    ...(settings.report?.templates ?? []).map((t) => ({ id: t.id, name: t.name, description: t.instructions.slice(0, 90), instructions: t.instructions, builtin: false })),
  ];
  const KINDS: Record<string, string> = { pdf: 'pdf', xlsx: 'tableur', xls: 'tableur', ods: 'tableur', csv: 'csv', docx: 'document', doc: 'document', rtf: 'document', md: 'texte', txt: 'texte', json: 'texte' };

  // --- Préparation des réunions : calendrier, réunions prévues, participants ---
  const participants = new Map<string, Participant[]>();
  const eventLinks = new Map<string, string>();

  // --- People (#1035): a person's page, from the guests, the named speakers and the action owners ---
  // Seeded guests: « Sophie Bernard » of the calendar is the « Sophie » who speaks, two spellings
  // to merge by hand.
  const guests: MockWorld['participants'] = world?.participants ?? [
    ['revue-archi-brindille', [
      { name: 'Sophie Bernard', email: 'sophie@brindille.example', source: 'calendar' },
      { name: 'Marie', email: null, source: 'calendar' },
    ]],
    ['daily-cygne', [{ name: 'Marie', email: null, source: 'calendar' }]],
  ];
  for (const [id, list] of guests) participants.set(id, list);
  const personMerges = new Map<string, string>();
  /** As the core's `text::normalize`: lowercase, no accents, punctuation as spaces. */
  const personKey = (s: string) =>
    s.normalize('NFD').replace(/\p{M}/gu, '').replace(/œ/gi, 'oe').replace(/æ/gi, 'ae').toLowerCase()
      .replace(/[^\p{L}\p{N}_-]+/gu, ' ').split(' ').map((w) => w.replace(/^[-_]+|[-_]+$/g, '')).filter(Boolean).join(' ');
  const isSpeakerLabel = (n: string) => ['Moi', 'Eux', 'Salle'].includes(n) || /^Eux-\d+$/.test(n);
  const personRoot = (key: string) => personMerges.get(key) ?? key;
  type Seen = { m: MeetingStore; name: string; key: string; role: PersonRole; action?: Action };
  /** The names of the meetings that took place, most recent meeting first. */
  function namesSeen(): Seen[] {
    const out: Seen[] = [];
    const done = meetings.filter((x) => x.meeting.status !== 'planned').sort((a, b) => Date.parse(b.meeting.started_at) - Date.parse(a.meeting.started_at));
    for (const m of done) {
      const add = (raw: string, role: PersonRole, action?: Action) => {
        const name = raw.trim();
        const key = personKey(name);
        if (key && !isSpeakerLabel(name)) out.push({ m, name, key, role, action });
      };
      for (const p of participants.get(m.meeting.id) ?? []) add(p.name, 'guest');
      for (const s of m.speakers) if (s.display_name) add(s.display_name, 'speaker');
      for (const a of m.actions) {
        if (!a.owner) continue;
        const named = m.speakers.find((s) => s.label === a.owner)?.display_name;
        if (named) add(named, 'owner', a);
        else if (!m.speakers.some((s) => s.label === a.owner) && !m.segments.some((g) => g.speaker === a.owner)) add(a.owner, 'owner', a);
      }
    }
    return out;
  }
  /** What is known of the person `root`: spellings (key → form → meetings), meetings and roles, actions. */
  function personFound(root: string, seen: Seen[]) {
    const forms = new Map<string, Map<string, Set<string>>>();
    const met = new Map<string, Set<PersonRole>>();
    const actions: Action[] = [];
    for (const x of seen.filter((s) => personRoot(s.key) === root)) {
      const f = forms.get(x.key) ?? new Map<string, Set<string>>();
      forms.set(x.key, f.set(x.name, (f.get(x.name) ?? new Set()).add(x.m.meeting.id)));
      met.set(x.m.meeting.id, (met.get(x.m.meeting.id) ?? new Set()).add(x.role));
      if (x.action && !actions.includes(x.action)) actions.push(x.action);
    }
    const form = (key: string) => {
      let best: [string, number] | null = null;
      for (const [name, ms] of forms.get(key) ?? []) if (!best || ms.size > best[1]) best = [name, ms.size];
      return best?.[0];
    };
    const keyMeetings = (key: string) => new Set([...(forms.get(key)?.values() ?? [])].flatMap((s) => [...s])).size;
    const name = form(root) ?? form([...forms.keys()].sort((a, b) => keyMeetings(b) - keyMeetings(a) || a.localeCompare(b))[0] ?? root) ?? root;
    return { forms, met, actions, form, name };
  }
  function personPage(given: string): Person | null {
    const root = personRoot(personKey(given));
    if (!root) return null;
    const seen = namesSeen();
    const f = personFound(root, seen);
    if (!f.met.size) return null;
    const order: PersonRole[] = ['guest', 'speaker', 'owner'];
    const today = iso(new Date()).slice(0, 10);
    const late = (a: Action) => !!a.due && /^\d{4}-\d{2}-\d{2}/.test(a.due) && a.due.slice(0, 10) < today;
    const ms = meetings.filter((x) => f.met.has(x.meeting.id)).sort((a, b) => Date.parse(b.meeting.started_at) - Date.parse(a.meeting.started_at));
    const open = f.actions.filter((a) => a.status === 'open').map(actionWithMeeting)
      .sort((a, b) => Date.parse(b.meeting_started_at ?? '') - Date.parse(a.meeting_started_at ?? ''));
    return clone({
      key: root,
      name: f.name,
      spellings: [...f.forms.keys()]
        .sort((a, b) => Number(a !== root) - Number(b !== root) || personKey(f.form(a) ?? a).localeCompare(personKey(f.form(b) ?? b)))
        .map((k) => ({ name: f.form(k) ?? k, key: k, merged: k !== root })),
      meetings: ms.map((x) => ({ ...x.meeting, roles: order.filter((r) => f.met.get(x.meeting.id)!.has(r)) })),
      open_actions: [...open.filter(late).sort((a, b) => (a.due ?? '').localeCompare(b.due ?? '')), ...open.filter((a) => !late(a))],
      decisions: ms.flatMap((x) => x.decisions.filter((d) => d.text).map((d) => ({ ...d, meeting_title: x.meeting.title }))),
    });
  }
  function meetingPeople(id: string): PersonRef[] {
    const seen = namesSeen();
    const roots = [...new Set(seen.filter((s) => s.m.meeting.id === id).map((s) => personRoot(s.key)))];
    return roots.map((r) => ({ key: r, name: personFound(r, seen).name })).sort((a, b) => personKey(a.name).localeCompare(personKey(b.name)));
  }
  const personGiven = (v: unknown) => {
    const s = String(v ?? '');
    if ([...s].length > 200) throw 'Nom trop long (plus de 200 caractères).';
    return s;
  };
  const at = (days: number, h: number, m = 0) => {
    const d = new Date();
    d.setDate(d.getDate() + days);
    d.setHours(h, m, 0, 0);
    return d;
  };
  const calendarEvents = (): Omit<UpcomingEvent, 'meeting_id'>[] => world?.events ?? [
    {
      id: 'evt-point-equipe', title: 'Point d’équipe', start: iso(at(0, 16, 30)), end: iso(at(0, 17)), all_day: false,
      location: 'Salle Phare', url: null, notes: null, calendar: 'Travail',
      attendees: [
        { name: 'Inès Martin', email: 'ines.martin@exemple.fr', status: 'accepted', organizer: true, me: false },
        { name: 'Camille', email: 'camille@exemple.fr', status: 'accepted', organizer: false, me: true },
      ],
    },
    {
      id: 'evt-revue-nova', title: 'Revue Nova — v2', start: iso(at(1, 10)), end: iso(at(1, 11)), all_day: false,
      location: 'Teams', url: null, notes: 'Ordre du jour : périmètre de la v2, date de sortie, risques.', calendar: 'Travail',
      attendees: [
        { name: 'Inès Martin', email: 'ines.martin@exemple.fr', status: 'accepted', organizer: true, me: false },
        { name: null, email: 'paul.durand@exemple.fr', status: 'pending', organizer: false, me: false },
        { name: 'Camille', email: 'camille@exemple.fr', status: 'accepted', organizer: false, me: true },
      ],
    },
    {
      id: 'evt-point-client', title: 'Point client Brindille', start: iso(at(2, 14, 30)), end: iso(at(2, 15)), all_day: false,
      location: null, url: null, notes: null, calendar: 'Travail',
      attendees: [{ name: 'Sophie Bernard', email: 'sophie@brindille.example', status: 'accepted', organizer: false, me: false }],
    },
  ];
  const guestsOf = (ev: Omit<UpcomingEvent, 'meeting_id'>, declinedToo = false): Participant[] =>
    ev.attendees
      .filter((x) => !x.me && (declinedToo || x.status !== 'declined'))
      // As the core (`planning.rs`): the name, else one read from the address; nobody without either.
      .map((x): Participant => ({
        name: x.name?.trim() && !x.name.includes('@')
          ? x.name
          : (x.email ?? '').split('@')[0].split(/[._-]/).filter(Boolean).map((p) => p[0].toUpperCase() + p.slice(1)).join(' '),
        email: x.email, source: 'calendar',
      }))
      .filter((p, i, all) => p.name && all.findIndex((q) => q.name === p.name) === i);
  /** What the meeting a brief comes from decided and left open. */
  function briefLast(last?: MeetingStore) {
    const md = last?.reports.at(-1)?.markdown ?? '';
    return {
      last_meeting: last ? { id: last.meeting.id, title: last.meeting.title, started_at: last.meeting.started_at } : null,
      decisions: last ? last.decisions.filter((d) => !d.replaced_in) : [],
      // A section that only says there are none is empty, as in the core (`report.rs`), in French and English here.
      questions: (/## (?:Questions ouvertes|Open questions)\n([\s\S]*?)(?:\n## |$)/.exec(md)?.[1]?.trim() ?? '')
        .replace(/^(?:(?:[-*•]|\d+[.)]) )?(?:\[[ x]\] )?(?:aucune?|none|ras|no open questions?|(?:aucune|pas de) questions? ouvertes?)(?: à ce jour)?\.?$/i, ''),
    };
  }
  /** Like the core: the planned meetings from 24 hours ago onward (older ones stay in `list_meetings`). */
  function planned(): Meeting[] {
    const since = Date.now() - 24 * 3_600_000;
    return meetings.filter((x) => x.meeting.status === 'planned' && Date.parse(x.meeting.started_at) >= since).map((x) => clone(x.meeting))
      .sort((a, b) => a.started_at.localeCompare(b.started_at));
  }
  function planMeeting(title: string, scheduledAt: string, eventId?: string): Meeting {
    if (eventId && eventLinks.has(eventId)) return clone(find(eventLinks.get(eventId)!).meeting);
    const ev = calendarEvents().find((e) => e.id === eventId);
    const start = new Date(scheduledAt);
    if (Number.isNaN(start.getTime())) throw 'Date prévue invalide.';
    const meeting: Meeting = {
      id: `prevue-${start.getTime()}`, title: title || ev?.title || 'Réunion prévue', title_source: ev ? 'calendar' : 'user',
      started_at: iso(start), ended_at: null, status: 'planned', confidential: false,
      agent_provider: settings.agent.provider, correlation: settings.correlation.mode, call_app: null,
    };
    meetings.unshift({ meeting, segments: [], speakers: [{ label: 'Moi', display_name: null }], notes: [], requests: [], reports: [], refs: [], decisions: [], actions: [], drafts: [] });
    if (ev) {
      eventLinks.set(ev.id, meeting.id);
      participants.set(meeting.id, guestsOf(ev));
      if (ev.series) meetingSeries.set(meeting.id, { series: ev.series, title: ev.title });
      // As the core: an occurrence of a series linked to a project joins it.
      const joined = projects.find((p) => p.id === seriesLinks.get(ev.series ?? '')?.project && !p.archived);
      if (joined) Object.assign(meeting, { project_id: joined.id, confidential: !!joined.confidential });
      if (ev.notes) ctxOf(meeting.id).text = `Invitation du calendrier :\n${ev.notes}`;
    }
    emit('steno://meetings', null);
    return clone(meeting);
  }

  // --- Mises à jour (version 0.2.0 publiée) ---
  const updateStatus: UpdateStatus = {
    current: '0.1.0', latest: '0.2.0', available: true, url: 'https://github.com/GetSteno/Steno/releases/tag/v0.2.0',
    notes: '## Nouveautés\n- Contexte et documents dans le compte rendu\n- Formats de sortie personnalisés', published_at: iso(new Date()),
    checked_at: iso(new Date()), state: 'idle', message: null, source_dir: '/Users/camille/dev/steno', can_install: true, prebuilt_fallback: false, log_path: null,
  };
  const emitUpdate = () => emit('steno://update', clone(updateStatus));
  let oldApp = seedOldApp();
  let oldAppLater = false;

  // --- `.steno` files (JSON in base64 here; the core writes a zip) ---
  type MockStenoFile = {
    format: 'steno-mock'; kind?: 'meeting'; share_id: string; sender: string | null; exported_at: string; transcript: boolean;
    meeting: Meeting; report: Report | null; decisions: string[];
    actions: Pick<Action, 'owner' | 'text' | 'due' | 'status' | 'check'>[]; segments: Segment[];
    /** The summary's https links (absent from files written before they were shared). */
    refs?: ReportRef[];
  };
  /** A project file: its template and its meetings, each one as a meeting file holds it. */
  type MockProjectFile = {
    format: 'steno-mock'; kind: 'project'; share_id: string; sender: string | null; exported_at: string; transcript: boolean;
    project: { name: string; context: string; template: string | null; language: string | null };
    meetings: MockStenoFile[];
  };
  const isHttps = (url: string | null | undefined) => !!url && /^https:\/\/[^\s@/?#]+/i.test(url.trim());
  const shareIds = new Map<string, string>(); // meeting id → share id
  const projectShareIds = new Map<number, string>(); // project id → share id
  const importedAt = new Map<string, string>(); // imported meeting id → exported_at of its file
  const imports = new Map<string, MeetingImport>();
  /** Meetings imported from a transcript file (`import_transcript`). */
  const origins = new Map<string, MeetingOrigin>();
  /** Files merged into a meeting: share id → that meeting, the newest file's date and sender. */
  const merges = new Map<string, { meeting_id: string; exported_at: string; from: string | null }>();
  /** What a file holds of a meeting that can be shared (as the core writes it). */
  function mockMeetingFile(s: MeetingStore, transcript: boolean, exportedAt: string): MockStenoFile {
    if (!shareIds.has(s.meeting.id)) shareIds.set(s.meeting.id, `share-${s.meeting.id}`);
    return {
      format: 'steno-mock', share_id: shareIds.get(s.meeting.id)!, sender: settings.profile.name.trim() || null,
      exported_at: exportedAt, transcript, meeting: clone(s.meeting),
      report: clone(s.reports.at(-1) ?? null), decisions: s.decisions.filter((d) => !d.replaced_in).map((d) => d.text),
      actions: s.actions.map((x) => ({
        owner: x.owner, text: x.text, due: x.due, status: x.status,
        check: x.check && { ...x.check, url: isHttps(x.check.url) ? x.check.url : null },
      })),
      refs: clone(s.refs.filter((r) => isHttps(r.url))),
      segments: transcript ? s.segments.filter((x) => !x.private && !x.is_echo).map((x) => ({ ...x, speaker: s.speakers.find((p) => p.label === x.speaker)?.display_name ?? x.speaker })) : [],
    };
  }
  /** The meetings of a project that go in its file, and those left out (as the core chooses them). */
  function projectFileMeetings(p: ProjectDetail): { kept: MeetingStore[]; leftOut: LeftOutMeeting[] } {
    if (p.confidential) throw 'Projet confidentiel : partage impossible.';
    const ms = meetings.filter((m) => m.meeting.project_id === p.id && m.meeting.status !== 'planned')
      .sort((x, y) => x.meeting.started_at.localeCompare(y.meeting.started_at));
    const leftOut = ms.filter((m) => m.meeting.confidential || m.meeting.status === 'live').map((m): LeftOutMeeting => ({
      meeting_id: m.meeting.id, title: m.meeting.title, started_at: m.meeting.started_at,
      reason: m.meeting.confidential ? 'confidential' : 'live',
    }));
    return { kept: ms.filter((m) => !m.meeting.confidential && m.meeting.status !== 'live'), leftOut };
  }
  /** Imports one meeting of a file (as the core does): an existing one is kept, or updated when asked and newer. */
  function importMockMeeting(file: MockStenoFile, projectId: number | null, confidential: boolean, update: boolean): ImportOutcome {
    const merged = mergedMeeting(file.share_id);
    if (merged) {
      if (!update || !(merged.exported_at < file.exported_at)) return { meeting_id: merged.meeting_id, status: 'existing' };
      mergeMockMeeting(file, find(merged.meeting_id));
      return { meeting_id: merged.meeting_id, status: 'updated' };
    }
    const local = localMeeting(file.share_id);
    if (local) {
      const newer = (importedAt.get(local) ?? file.exported_at) < file.exported_at;
      if (!update || !newer) return { meeting_id: local, status: 'existing' };
      const s = find(local);
      if (file.report) s.reports.push({ ...file.report, meeting_id: local, version: s.reports.length + 1, generated_at: iso(new Date()), correlated: false });
      s.refs = clone(file.refs ?? []);
      importedAt.set(local, file.exported_at);
      const previous = imports.get(local);
      if (previous) imports.set(local, { ...previous, from: file.sender, exported_at: file.exported_at });
      return { meeting_id: local, status: 'updated' };
    }
    const project = projectId ? findProject(projectId) : null;
    if (project?.archived) throw 'Ce projet est archivé.';
    const id = `import-${Date.now()}-${meetings.length}`;
    const meeting: Meeting = {
      ...file.meeting, id, title_source: 'user', status: 'done', project_id: project?.id ?? null,
      confidential: confidential || !!project?.confidential, agent_provider: null,
    };
    meetings.unshift({
      meeting, speakers: [], notes: [], requests: [], refs: clone(file.refs ?? []), drafts: [],
      segments: file.segments.map((x, i) => ({ ...x, id: nextIds.seg(), meeting_id: id, seq: i + 1, channel: 'them' as const, private: false, is_echo: false, request_id: null, original_text: null })),
      reports: file.report ? [{ ...file.report, meeting_id: id, version: 1, correlated: false }] : [],
      decisions: file.decisions.map((text) => ({ id: nextIds.decision(), meeting_id: id, text, created_at: iso(new Date()) })),
      actions: file.actions.map((x) => ({ ...x, id: nextIds.action(), meeting_id: id, status: x.status === 'done' ? ('done' as const) : ('open' as const) })),
    });
    shareIds.set(id, file.share_id);
    importedAt.set(id, file.exported_at);
    imports.set(id, { from: file.sender, imported_at: iso(new Date()), exported_at: file.exported_at });
    return { meeting_id: id, status: 'created' };
  }
  const utf8Base64 = (text: string) => {
    const bytes = new TextEncoder().encode(text);
    let bin = '';
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(bin);
  };
  const utf8Text = (data: string) => new TextDecoder().decode(Uint8Array.from(atob(data.trim()), (c) => c.charCodeAt(0)));
  function readStenoFile(data: string): MockStenoFile | MockProjectFile {
    try {
      const file = JSON.parse(utf8Text(data)) as MockStenoFile | MockProjectFile;
      if (file.format === 'steno-mock') return file;
    } catch {
      // Not base64 or not JSON: not a file of this fake backend.
    }
    throw 'Ce fichier n’est pas un fichier Khairan.';
  }
  // A file protected by a password: the fake backend keeps the inner file as is (base64) with the
  // SHA-256 of the password, and answers like the core (the code `password_required` without a
  // password, one message for a wrong password or a damaged file).
  type MockLockedFile = { format: 'steno-mock-locked'; check: string; file: string };
  const sha256 = async (text: string) =>
    [...new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)))].map((b) => b.toString(16).padStart(2, '0')).join('');
  const checkPassword = (password: string) => {
    if ([...password].length < 8) throw 'Mot de passe trop court (au moins 8 caractères).';
    if ([...password].length > 1024) throw 'Mot de passe trop long (plus de 1024 caractères).';
  };
  async function lockStenoFile(data: string, password: string): Promise<string> {
    checkPassword(password);
    const locked: MockLockedFile = { format: 'steno-mock-locked', check: await sha256(password), file: data };
    return utf8Base64(JSON.stringify(locked));
  }
  /** The plain file `data` holds: `data` itself, or the protected file opened with `password`. */
  async function unlockStenoFile(data: string, password: unknown): Promise<string> {
    let locked: MockLockedFile | null = null;
    try {
      const json = JSON.parse(utf8Text(data)) as Partial<MockLockedFile>;
      if (json.format === 'steno-mock-locked') locked = json as MockLockedFile;
    } catch {
      // Not a protected file of this fake backend: read as a plain one.
    }
    if (!locked) return data;
    if (typeof password !== 'string') throw { message: 'Ce fichier Khairan est protégé par un mot de passe.', code: 'password_required' };
    checkPassword(password);
    if ((await sha256(password)) !== locked.check) throw 'Mot de passe incorrect ou fichier endommagé.';
    return locked.file;
  }
  /** Meeting (still there) that has this share id. */
  const localMeeting = (share: string) =>
    [...shareIds].find(([id, s]) => s === share && meetings.some((x) => x.meeting.id === id))?.[0];
  /** Meeting (still there) the file with this share id was merged into. */
  const mergedMeeting = (share: string) => {
    const m = merges.get(share);
    return m && meetings.some((x) => x.meeting.id === m.meeting_id) ? m : undefined;
  };
  /** Comparison key of a text (the core compares more finely: 4-grams, near sentences in time). */
  const textKey = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, ' ').trim();
  /** Adds to the meeting `s` what the file has that it does not (as the core does, more simply). */
  function mergeMockMeeting(file: MockStenoFile, s: MeetingStore): MergeOutcome {
    const said = new Set(s.segments.map((x) => textKey(x.text)));
    let added = 0;
    for (const x of file.segments) {
      if (said.has(textKey(x.text))) continue;
      said.add(textKey(x.text));
      const id = nextIds.seg();
      mergedSegments.add(id);
      s.segments.push({ ...x, id, meeting_id: s.meeting.id, seq: s.segments.length + 1, channel: 'them', private: false, is_echo: false, request_id: null, original_text: null });
      added++;
    }
    s.segments.sort((x, y) => x.ts.localeCompare(y.ts));
    const decided = new Set(s.decisions.map((d) => textKey(d.text)));
    const decisions = file.decisions.filter((text) => !decided.has(textKey(text)));
    for (const text of decisions) s.decisions.push({ id: nextIds.decision(), meeting_id: s.meeting.id, text, created_at: iso(new Date()) });
    const todo = new Set(s.actions.map((x) => textKey(x.text)));
    const actions = file.actions.filter((x) => !todo.has(textKey(x.text)));
    for (const x of actions) s.actions.push({ ...x, id: nextIds.action(), meeting_id: s.meeting.id, status: x.status === 'done' ? 'done' : 'open' });
    const urls = new Set(s.refs.map((r) => r.url));
    const refs = (file.refs ?? []).filter((r) => !urls.has(r.url));
    s.refs.push(...clone(refs));
    const previous = merges.get(file.share_id);
    if (!previous || previous.exported_at < file.exported_at) merges.set(file.share_id, { meeting_id: s.meeting.id, exported_at: file.exported_at, from: file.sender });
    return {
      meeting_id: s.meeting.id, sentences_added: added, sentences_skipped_as_duplicates: file.segments.length - added,
      actions_added: actions.length, decisions_added: decisions.length, refs_added: refs.length,
      summary_queued: settings.report.auto_summary && added + actions.length + decisions.length > 0,
    };
  }
  /** A project's file, its meetings each as a meeting file holds them (as the core writes it). */
  function mockProjectFile(p: ProjectDetail, kept: MeetingStore[], transcript: boolean, exportedAt: string): MockProjectFile {
    if (!projectShareIds.has(p.id)) projectShareIds.set(p.id, `share-project-${p.id}`);
    return {
      format: 'steno-mock', kind: 'project', share_id: projectShareIds.get(p.id)!, sender: settings.profile.name.trim() || null,
      exported_at: exportedAt, transcript,
      project: { name: p.name, context: p.context, template: p.template, language: p.language ?? null },
      meetings: kept.map((s) => mockMeetingFile(s, transcript, exportedAt)),
    };
  }
  // --- Archives of `.steno` files (JSON in base64 here, its files as this fake backend writes them;
  // the core writes a zip of `.steno` files) ---
  type MockArchive = { format: 'steno-mock-archive'; files: { name: string; data: string }[] };
  /** What sharing these meetings or projects at once keeps and leaves out (as the core decides). */
  function mockSelection(a: Args): { share: SelectionShare; kept: MeetingStore[]; keptProjects: ProjectDetail[] } {
    const meetingIds = a.meetingIds as unknown[] | undefined;
    const projectIds = a.projectIds as unknown[] | undefined;
    if (!meetingIds === !projectIds) throw 'Précisez meetingIds ou projectIds, l’un des deux.';
    for (const [key, list] of [['meetingIds', meetingIds], ['projectIds', projectIds]] as const) {
      if (list && list.length > 500) throw `Argument « ${key} » invalide : trop d’éléments dans ${key} (plus de 500).`;
    }
    const share: SelectionShare = { files: 0, left_out: [], meetings_left_out: [] };
    const kept: MeetingStore[] = [];
    const keptProjects: ProjectDetail[] = [];
    for (const id of meetingIds ? [...new Set(meetingIds as string[])] : []) {
      const s = meetings.find((x) => x.meeting.id === id);
      const m = s?.meeting;
      const reason = !m ? 'not_found' : m.confidential ? 'confidential' : m.status === 'planned' ? 'planned' : m.status === 'live' ? 'live' : null;
      if (reason) share.left_out.push({ id, title: m?.title ?? null, reason });
      else kept.push(s!);
    }
    for (const id of projectIds ? [...new Set(projectIds as number[])] : []) {
      const p = projects.find((x) => x.id === Number(id));
      if (!p) share.left_out.push({ id, title: null, reason: 'not_found' });
      else if (p.confidential) share.left_out.push({ id, title: p.name, reason: 'confidential' });
      else {
        share.meetings_left_out.push(...projectFileMeetings(p).leftOut);
        keptProjects.push(p);
      }
    }
    share.files = kept.length + keptProjects.length;
    return { share, kept, keptProjects };
  }
  /** Name of a project's file, as the core names it: lowercase ASCII words joined by `-`. */
  const mockProjectFileName = (p: ProjectDetail) => {
    const slug = p.name.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '');
    return `${slug || `projet-${p.id}`}.khairan`;
  };
  /** `name`, or `<stem>-2.<ext>`… when a file of the archive already has it (compared without case). */
  function uniqueName(name: string, taken: Set<string>): string {
    const dot = name.lastIndexOf('.');
    const [stem, ext] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ''];
    let candidate = name;
    for (let n = 2; taken.has(candidate.toLowerCase()); n++) candidate = `${stem}-${n}${ext}`;
    taken.add(candidate.toLowerCase());
    return candidate;
  }
  function readMockArchive(data: string): MockArchive {
    let json: { format?: string } | null = null;
    try {
      json = JSON.parse(utf8Text(data)) as { format?: string };
    } catch {
      // Not base64 or not JSON: not an archive of this fake backend.
    }
    if (json?.format === 'steno-mock-archive') return json as MockArchive;
    if (json?.format === 'steno-mock' || json?.format === 'steno-mock-locked') {
      throw 'Ce fichier est un fichier Khairan, pas une archive : renommez-le en .khairan pour l’ouvrir.';
    }
    throw 'Ce fichier n’est pas une archive de fichiers Khairan.';
  }
  const isLocked = (data: string) => {
    try {
      return (JSON.parse(utf8Text(data)) as { format?: string }).format === 'steno-mock-locked';
    } catch {
      return false;
    }
  };
  const errorText = (e: unknown) => (typeof e === 'string' ? e : e instanceof Error ? e.message : String((e as { message?: unknown }).message ?? e));
  /** The meetings that took place while the file's meeting did, the longest overlap first (as the core chooses them). */
  function mockMergeCandidates(file: MockStenoFile): MergeCandidate[] {
    const span = (m: Meeting) => [Date.parse(m.started_at), Date.parse(m.ended_at ?? m.started_at)];
    const [from, to] = span(file.meeting);
    return meetings
      .filter((x) => x.meeting.status !== 'live' && x.meeting.status !== 'planned')
      .map((x) => {
        const [start, end] = span(x.meeting);
        return { x, overlap: Math.floor((Math.min(to, end) - Math.max(from, start)) / 1000) };
      })
      .filter((c) => c.overlap > 0)
      .sort((p, q) => q.overlap - p.overlap)
      .slice(0, 5)
      .map(({ x, overlap }) => ({
        meeting_id: x.meeting.id, title: x.meeting.title, started_at: x.meeting.started_at, ended_at: x.meeting.ended_at,
        overlap_seconds: overlap, confidential: x.meeting.confidential,
      }));
  }

  // --- Commandes ---
  type Args = Record<string, unknown>;
  /** Meetings imported from a folder or a Granola export, by `path#key` (`import_transcript_batch`). */
  const batchImports = new Map<string, string>();
  let importedTranscripts = 0;
  /** A meeting made of the made-up transcript, as `import_transcript` makes one; its id. */
  const mockTranscriptMeeting = (a: Args, name: string, format: TranscriptPreview['format'], kind: MeetingOrigin['kind'], tell = true): string => {
    const project = a.projectId ? findProject(Number(a.projectId)) : null;
    if (a.projectId && !project) throw 'Projet introuvable.';
    if (project?.archived) throw 'Ce projet est archivé.';
    const title = String(a.title ?? '').trim() || recordingTitle(name);
    const startedAt = String(a.startedAt ?? '').trim() || iso(new Date(Date.now() - 2 * 86_400_000));
    const confidential = !!a.confidential || !!project?.confidential;
    const id = `${startedAt.slice(0, 10)}-txt-${Date.now()}-${++importedTranscripts}`;
    const timed = format !== 'md' && format !== 'txt';
    const at = (t: number) => iso(new Date(new Date(startedAt).getTime() + (timed ? t * 1000 : 0)));
    const names = [...new Set(TRANSCRIPT_SENTENCES.map((s) => s[2]))];
    const label = (n: string) => `Eux-${names.indexOf(n) + 1}`;
    meetings.unshift({
      meeting: {
        id, title, title_source: 'user', started_at: startedAt, ended_at: iso(new Date(new Date(startedAt).getTime() + 60_000)),
        status: 'done', confidential, agent_provider: null, correlation: 'auto', call_app: null, project_id: project?.id ?? null,
      },
      speakers: names.map((n) => ({ label: label(n), display_name: n })),
      notes: format === 'md' ? [{ id: nextIds.note(), meeting_id: id, ts: iso(new Date()), text: '## Actions\n- Lou relance le fournisseur des icônes.', source: 'import', at_s: null, kind: 'text', private: false }] : [],
      requests: [], refs: [], drafts: [],
      segments: TRANSCRIPT_SENTENCES.map(([t0, t1, speaker, text], i) => ({
        id: nextIds.seg(), meeting_id: id, seq: i + 1, ts: at(t0), t0: timed ? t0 : null, t1: timed ? t1 : null, channel: 'them' as const,
        speaker: label(speaker), text, private: false, is_echo: false, request_id: null, original_text: null,
      })),
      reports: [], decisions: [], actions: [],
    });
    origins.set(id, { kind, name, imported_at: iso(new Date()) });
    const context = String(a.context ?? '').trim();
    if (context) ctxOf(id).text = context;
    if (tell) emit('steno://meetings', null);
    return id;
  };
  /** A folder or a Granola export as the core reads it (`inspect_transcript_batch`): made-up items. */
  const mockBatch = (path: unknown): TranscriptBatchPreview => {
    const p = String(path ?? '').trim();
    if (!p.startsWith('/')) throw 'Chemin de l’import invalide.';
    const name = p.split('/').pop() ?? '';
    const csv = name.toLowerCase().endsWith('.csv');
    if (!csv && name.includes('.')) throw 'Ni un dossier ni un export Granola (.csv).';
    const day = (n: number, h: number) => iso(new Date(Date.now() - n * 86_400_000 - h * 3_600_000));
    const item = (key: string, title: string, at: string | null, sentences: number, notes: boolean, participants: number, granola: boolean, error: string | null = null): TranscriptBatchItem => ({
      key, title, started_at: error ? null : at, sentences: error ? 0 : sentences, notes: !error && notes, participants: error ? 0 : participants,
      granola: !error && granola, existing: batchImports.get(`${p}#${key}`) ?? null, error,
    });
    const items = csv
      ? [
          item('row-2', 'Point Cygne', day(3, 2), 12, true, 2, true),
          item('row-3', 'Revue budget Hublot', day(4, 5), 0, true, 1, true),
          item('row-4', 'Note Granola 3', null, 0, false, 0, true, 'Ni transcription ni notes dans cette note.'),
        ]
      : [
          item('2026-10/atelier-recette.md', 'Atelier recette', day(5, 1), 8, false, 0, false),
          item('point-equipe-hublot.md', 'Point d’équipe Hublot', day(6, 3), 14, true, 2, true),
          item('vide.txt', 'vide', null, 0, false, 0, false, 'Ce fichier est vide.'),
        ];
    return { path: p, name, source: csv ? 'granola_csv' : 'folder', items, truncated: false };
  };
  /** Notes imported from a file, folder or archive, by `path#key` (`import_memos`, #1096). */
  const memoImports = new Map<string, number>();
  /** Made-up preview of notes for the fake backend (`inspect_memo_import`, #1096). */
  const mockMemoImport = (path: unknown): MemoImportPreview => {
    const p = String(path ?? '').trim();
    if (!p.startsWith('/')) throw 'Chemin de l’import invalide.';
    const name = p.split('/').pop() ?? '';
    const lower = name.toLowerCase();
    const isZip = lower.endsWith('.zip');
    const isNote = lower.endsWith('.md') || lower.endsWith('.markdown') || lower.endsWith('.txt');
    if (!isZip && !isNote && name.includes('.')) {
      throw 'Fichier non pris en charge (Markdown, texte, archive .zip ou dossier attendu).';
    }
    const day = (n: number) => iso(new Date(Date.now() - n * 86_400_000));
    const item = (
      key: string,
      title: string,
      at: string | null,
      tags: string[],
      links: number,
      unresolved_links: number,
      attachments: number,
      error: string | null = null,
    ): MemoImportItem => ({
      key,
      title,
      created_at: error ? null : at,
      updated_at: error ? null : at,
      tags: error ? [] : tags,
      links: error ? 0 : links,
      unresolved_links: error ? 0 : unresolved_links,
      attachments: error ? 0 : attachments,
      existing: memoImports.get(`${p}#${key}`) ?? null,
      error,
    });
    const items: MemoImportItem[] = isNote
      ? [item(name, name.replace(/\.(md|markdown|txt)$/i, ''), day(2), ['roadmap'], 0, 0, 0)]
      : [
          item('Plan.md', 'Plan Q3', day(5), ['roadmap', 'produit'], 2, 1, 1),
          item('Tech/Architecture.md', 'Architecture cible', day(4), ['tech'], 1, 0, 1),
          item('vide.txt', 'vide', null, [], 0, 0, 0, 'La note est vide.'),
        ];
    const fresh = items.filter((i) => !i.error && !i.existing);
    return {
      path: p,
      name,
      source: isZip ? 'zip' : isNote ? 'file' : 'folder',
      items,
      truncated: false,
      new_count: fresh.length,
      existing_count: items.filter((i) => i.existing !== null).length,
      error_count: items.filter((i) => i.error !== null).length,
      links_converted: fresh.reduce((s, i) => s + i.links, 0),
      unresolved_links: fresh.reduce((s, i) => s + i.unresolved_links, 0),
      attachments: fresh.reduce((s, i) => s + i.attachments, 0),
    };
  };
  // --- Notes outside meetings (#1081), with the core's checks and messages ---
  let memos: Memo[] = world?.memos ?? seedMemos();
  /** Trashed notes kept 30 days (#1169): stored separately so active lists, search and `[[` ignore them. */
  let trashedMemos: { memo: Memo; deleted_at: string }[] = [];
  let nextMemoId = Math.max(0, ...memos.map((m) => m.id)) + 1;
  const MEMO_MAX_TITLE = 500;
  const MEMO_MAX_BODY_BYTES = 1_048_576;
  /** Rust's `char::is_whitespace` (Unicode White_Space), what `split_whitespace` splits on. */
  const RUST_SPACES = /[\t\n\v\f\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+/;
  /** As the core (`checked_line`): refused over 500 characters as given, then control characters
   * and line separators as spaces, runs of white space as one, both ends trimmed. */
  const memoTitle = (v: unknown) => {
    const raw = String(v ?? '');
    if ([...raw].length > MEMO_MAX_TITLE) throw `Titre de la note trop long (plus de ${MEMO_MAX_TITLE} caractères).`;
    return raw.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, ' ').split(RUST_SPACES).filter(Boolean).join(' ');
  };
  /** As the core (`checked_block`): refused over 1 MiB as given, then line breaks written `\n` and
   * no control character but `\n` and `\t`. */
  const memoBody = (v: unknown) => {
    const raw = String(v ?? '');
    if (new TextEncoder().encode(raw).length > MEMO_MAX_BODY_BYTES) throw `Texte de la note trop long (plus de ${MEMO_MAX_BODY_BYTES} octets).`;
    return raw.replace(/\r\n?/g, '\n').replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, '');
  };
  const findMemo = (id: unknown) => {
    const m = memos.find((x) => x.id === Number(id));
    if (!m) throw 'Note introuvable.';
    return m;
  };
  // --- The history of notes (#1168), with the core's rules (`db::memo_versions`) ---
  const memoVersions = new Map<number, MemoVersionText[]>();
  let nextVersionId = 1;
  /** Newest first. */
  const versionsOf = (id: number) => memoVersions.get(id) ?? [];
  /** Keeps the body of `m`, about to be replaced by `next`, when the rules say so. */
  function keepMemoVersion(m: Memo, next: string, reason: MemoVersionReason) {
    const old = m.body;
    const list = versionsOf(m.id);
    if (!old.trim() || list[0]?.body === old) return;
    if (reason === 'edit' || reason === 'sync') {
      let start = 0;
      while (start < old.length && old[start] === next[start]) start++;
      let end = 0;
      while (end < old.length - start && end < next.length - start && old[old.length - 1 - end] === next[next.length - 1 - end]) end++;
      const dropped = old.length - start - end;
      const block = dropped >= 500 || (dropped >= 100 && dropped * 2 >= old.length);
      const age = (at: string) => (Date.now() - Date.parse(at)) / 1000;
      const due = list.length
        ? age(list[0].saved_at) >= (block ? 60 : 600) || (reason === 'sync' && list[0].reason !== 'sync')
        : block || reason === 'sync' || age(m.created_at) >= 600;
      if (!due) return;
    }
    const version = { id: nextVersionId++, saved_at: iso(new Date()), written_at: m.updated_at, reason, chars: [...old].length, body: old };
    memoVersions.set(m.id, [version, ...list].slice(0, 50));
  }

  // --- Note folders (#1221), with the core's checks and messages (`db::memo_folders`) ---
  type MockFolder = Omit<MemoFolder, 'notes' | 'total'>;
  let memoFolders: MockFolder[] = world?.folders ?? [];
  // --- Links with a folder on disk (#1245): one made-up vault linked to the project « CYGNE » ---
  let memoSyncLinks: MemoSyncLink[] = world ? [] : [
    {
      id: 1, project_id: 1, folder_id: null, dir: '/home/demo/Coffre', state: 'active', last_sync_at: seedDay(0),
      last_error: null, files: 4, conflicts: 0, withheld: 0, pending_deletions: 0, kept_by: null, waiting: false, file_errors: [], git: true, pending_wikilinks: null,
    },
  ];
  let nextSyncLinkId = 2;
  const findSyncLink = (id: unknown) => {
    const l = memoSyncLinks.find((x) => x.id === Number(id));
    if (!l) throw 'Dossier synchronisé introuvable.';
    return l;
  };
  const syncDirFree = (dir: unknown) => {
    const d = String(dir ?? '').trim().replace(/\/+$/, '');
    if (!d.startsWith('/')) throw 'Le chemin du dossier doit être absolu.';
    for (const l of memoSyncLinks) {
      if (l.dir === d) throw 'Ce dossier est déjà synchronisé.';
      if (d.startsWith(`${l.dir}/`) || l.dir.startsWith(`${d}/`)) throw 'Ce dossier est dans un dossier déjà synchronisé, ou en contient un.';
    }
    return d;
  };
  // Made at its first use: this function can run while the imports of this file are still loading (a test that starts by it).
  let syncState: ReturnType<typeof mockDeviceSync> | undefined;
  const deviceSync = () => (syncState ??= mockDeviceSync((status) => emit('steno://device-sync', status)));
  let nextFolderId = Math.max(0, ...memoFolders.map((f) => f.id)) + 1;
  const MAX_FOLDER_DEPTH = 24;
  const MAX_FOLDER_NAME = 200;
  const findFolder = (id: unknown) => {
    const f = memoFolders.find((x) => x.id === Number(id));
    if (!f) throw 'Dossier introuvable.';
    return f;
  };
  /** As the core (`checked_folder_name`): a title's cleaning, then refused empty or with a `/`. */
  const folderName = (v: unknown) => {
    const raw = String(v ?? '');
    if ([...raw].length > MAX_FOLDER_NAME) throw `Nom du dossier trop long (plus de ${MAX_FOLDER_NAME} caractères).`;
    const name = raw.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, ' ').split(RUST_SPACES).filter(Boolean).join(' ');
    if (!name) throw 'Le nom du dossier est vide.';
    if (name.includes('/')) throw 'Le nom d’un dossier ne contient pas de « / ».';
    return name;
  };
  /** As the core (`imported_folder_name`): a path segment of an import as a folder name, `null` when empty. */
  const importedFolderName = (segment: string) => {
    const name = [...segment.replace(/[\u0000-\u001f\u007f-\u009f\u2028\u2029]/g, ' ').split(RUST_SPACES).filter(Boolean).join(' ')]
      .slice(0, MAX_FOLDER_NAME).join('').trim();
    return name || null;
  };
  /** The folder `id` and all its sub-folders, `id` first. */
  const folderSubtree = (id: number): number[] => {
    const out = [id];
    for (let i = 0; i < out.length; i++) for (const f of memoFolders) if (f.parent_id === out[i]) out.push(f.id);
    return out;
  };
  /** The folders above `id`, its parent first. */
  const folderAncestors = (id: number): number[] => {
    const out: number[] = [];
    for (let f = findFolder(id); f.parent_id !== null && out.length < MAX_FOLDER_DEPTH; f = findFolder(f.parent_id)) out.push(f.parent_id);
    return out;
  };
  /** How deep a folder is: 1 at a root. */
  const folderDepth = (id: number) => {
    let n = 1;
    for (let f = findFolder(id); f.parent_id !== null && n <= MAX_FOLDER_DEPTH; f = findFolder(f.parent_id)) n++;
    return n;
  };
  /** How many levels a folder and its sub-folders take: 1 without sub-folders. */
  const folderHeight = (id: number): number =>
    1 + Math.max(0, ...memoFolders.filter((f) => f.parent_id === id).map((f) => folderHeight(f.id)));
  /** The folders under `parent` (or at the root of `project`) but `except`, in their order. */
  const folderSiblings = (parent: number | null, project: number | null, except: number | null = null) =>
    memoFolders
      .filter((f) => f.parent_id === parent && (parent !== null || f.project_id === project) && f.id !== except)
      .sort((x, y) => x.position - y.position || x.id - y.id);
  const sameFolderName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();
  const checkFolderNameFree = (parent: number | null, project: number | null, name: string, except: number | null = null) => {
    if (folderSiblings(parent, project, except).some((f) => sameFolderName(f.name, name))) throw 'Un dossier porte déjà ce nom ici.';
  };
  const checkFolderProjectOpen = (project: number | null) => {
    if (project === null) return;
    const p = projects.find((x) => x.id === project);
    if (!p) throw 'Projet introuvable.';
    if (p.archived) throw 'Ce projet est archivé.';
  };
  /** `parentId` absent or null, `projectId` absent or null: as the core reads them (`opt`). */
  const optId = (v: unknown) => (v == null ? null : Number(v));
  /** The project a new place gives: the parent's, or `project` at a root. */
  const folderTargetProject = (parent: number | null, project: number | null) => {
    if (parent === null) return project;
    const fp = findFolder(parent).project_id;
    if (project !== null && project !== fp) throw 'Ce dossier n’est pas dans ce projet.';
    return fp;
  };
  const insertFolder = (parent: number | null, project: number | null, name: string): MockFolder => {
    const position = Math.max(-1, ...folderSiblings(parent, project).map((f) => f.position)) + 1;
    const f: MockFolder = { id: nextFolderId++, parent_id: parent, project_id: project, name, position, created_at: iso(new Date()) };
    memoFolders.push(f);
    return f;
  };
  /** A folder with its counts: active notes in it, and in it and its sub-folders. */
  const folderView = (f: MockFolder): MemoFolder => {
    const sub = new Set(folderSubtree(f.id));
    return {
      ...clone(f),
      notes: memos.filter((m) => m.folder_id === f.id).length,
      total: memos.filter((m) => m.folder_id != null && sub.has(m.folder_id)).length,
    };
  };
  /**
   * As the core (`memo_folder_for_path`): the folder at `path` below `base` (#1243), or from the
   * root of `project` without one, created with the missing ones; never deeper than 24 levels.
   */
  const folderForPath = (project: number | null, path: string[], base: number | null = null): number | null => {
    if (!path.length) return base;
    checkFolderProjectOpen(project);
    let parent: number | null = base;
    for (const name of path.slice(0, MAX_FOLDER_DEPTH - (base === null ? 0 : folderDepth(base)))) {
      const found: MockFolder | undefined = folderSiblings(parent, project).find((f) => sameFolderName(f.name, name));
      parent = (found ?? insertFolder(parent, project, name)).id;
    }
    return parent;
  };
  // --- Files attached to notes (#1095), as the core keeps them: content by SHA-256 (here: the base64 itself) ---
  type MockMemoFile = MemoFile & { data: string; text: string };
  let memoFiles: MockMemoFile[] = [];
  let nextMemoFileId = 1;
  /** Those that are still on another of the user's devices, by note (`docs/contracts.md` §10). */
  const awaitedFiles = new Map<number, AwaitedFile[]>();
  const MEMO_FILE_MAX_BYTES = 20 * 1024 * 1024;
  /** As `inbound::file_name::checked`: the last part of a path, control and invisible characters out, spaces and dots trimmed. */
  const memoFileName = (v: unknown) => {
    const last = String(v ?? '').split(/[/\\]/).pop() ?? '';
    const name = last.replace(/[\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/g, '').replace(/[\u0000-\u001f\u007f\s]+/g, ' ').replace(/^[ .]+|[ .]+$/g, '');
    if (!name) throw 'Nom de fichier manquant.';
    if ([...name].length > 255) throw 'Nom de fichier trop long (255 caractères au plus).';
    return name;
  };
  /** The bytes base64 holds, without decoding it all. */
  const base64Size = (b64: string) => Math.floor((b64.length * 3) / 4) - (b64.endsWith('==') ? 2 : b64.endsWith('=') ? 1 : 0);
  /** As the core: an inline image type only when the first bytes are one (never the name). */
  const imageType = (b64: string): string | null => {
    let head = '';
    try { head = atob(b64.slice(0, 16)); } catch { return null; }
    const at = (i: number) => head.charCodeAt(i);
    if (head.startsWith('\x89PNG')) return 'image/png';
    if (at(0) === 0xff && at(1) === 0xd8 && at(2) === 0xff) return 'image/jpeg';
    if (head.startsWith('GIF87a') || head.startsWith('GIF89a')) return 'image/gif';
    if (head.startsWith('RIFF') && head.slice(8, 12) === 'WEBP') return 'image/webp';
    return null;
  };
  const fileView = ({ data: _data, text: _text, ...f }: MockMemoFile): MemoFile => clone(f);
  const memoFileTouched = (m: Memo) => emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
  /** The first two lines of a body with text, read as plain text and cut to 200 characters (as the core): not read past them. */
  const memoTextLines = (body: string) => {
    const lines: string[] = [];
    for (let from = 0; from <= body.length && lines.length < 2; ) {
      const end = body.indexOf('\n', from);
      const text = [...plainLine(body.slice(from, end < 0 ? body.length : end))].slice(0, 200).join('');
      if (text) lines.push(text);
      if (end < 0) break;
      from = end + 1;
    }
    return lines;
  };
  /** A note without its body, as `list_memo_summaries` gives it. */
  const summaryOf = (m: Memo): MemoSummary => {
    const [first_line = '', excerpt = ''] = memoTextLines(m.body);
    const { body: _, ...rest } = m;
    const day = dayNotes.dayOf(m.id);
    return { ...clone(rest), first_line, excerpt, ...(day ? { day } : {}) };
  };
  /** Test helper behind `mockApi.seedDayNote`: written straight into the store, last changed that day. */
  const addDayNote = (day: string, title: string, body: string): number => {
    const id = nextMemoId++;
    const at = iso(new Date(`${day}T09:00:00`));
    memos.push({ id, title, body, project_id: null, folder_id: null, confidential: false, source: 'typed', tags: [], created_at: at, updated_at: at, revision: 1 });
    dayNotes.set(id, day);
    emit('steno://memos', MANY_MEMOS);
    return id;
  };
  /**
   * Test helper behind `mockApi.seedMemos`: `n` made-up notes of about 4 KB with three references
   * each (one in five untitled, three in ten filed in a project), changed an hour apart, and with
   * `bigBytes` one note of exactly that many bytes, changed last. Written straight into the store.
   * `dayNotes`: that many of them, the latest, are the notes of as many days, today's first.
   */
  const seedManyMemos = (n: number, opts: { bigBytes?: number; bigSingleLine?: boolean; dayNotes?: number } = {}): { bigId: number | null } => {
    const SENTENCES = [
      'Le jardin partagé ouvre ses bacs le samedi matin, après le passage du camion de compost.',
      'Relire le planning des arrosages et prévenir les voisins du troisième étage.',
      'La brouette grince toujours : acheter de la graisse et une roue de rechange.',
      'Proposer un atelier de semis pour les enfants du quartier pendant les vacances.',
      'Les tomates cerises ont besoin de tuteurs plus hauts que l’an dernier.',
      'Comparer deux devis pour la cabane à outils et garder le moins bruyant à monter.',
      'Noter les graines échangées à la bourse aux plantes et qui les a apportées.',
      'Le récupérateur d’eau de pluie fuit au robinet : changer le joint avant l’été.',
    ];
    // Anchored on now, as a note saved now would be: the fixtures are never later than the second
    // before (`seedMemos`), so the big note sorts first and a save stamped now keeps it there.
    const latest = Math.max(Date.now(), ...memos.map((m) => Date.parse(m.updated_at)));
    const start = nextMemoId;
    for (let i = 0; i < n; i++) {
      const id = nextMemoId++;
      const at = iso(new Date(latest - (n - i) * 3_600_000));
      const refs = [
        '[Daily CYGNE](steno:meeting/daily-cygne)',
        '[Projet CYGNE](steno:project/1)',
        `[Note voisine](steno:note/${id > start ? id - 1 : 2})`,
      ];
      const paragraphs: string[] = [];
      let size = 0;
      for (let k = 0; size < 3_800; k++) {
        const ref = k < refs.length ? ` Voir ${refs[k]}.` : '';
        const p = `${SENTENCES[(i + k) % SENTENCES.length]} ${SENTENCES[(i + 3 * k + 1) % SENTENCES.length]}${ref}`;
        paragraphs.push(k % 4 === 0 ? `- ${p}` : p);
        size += p.length + 2;
      }
      memos.push({
        id, title: i % 5 === 0 ? '' : `Carnet du jardin n° ${i + 1}`, body: `${paragraphs.join('\n\n')}\n`,
        project_id: i % 10 < 3 ? (i % 2) + 1 : null, folder_id: null, confidential: false, source: 'typed', tags: [],
        created_at: at, updated_at: at, revision: 1,
      });
      const ago = n - 1 - i;
      if (ago < (opts.dayNotes ?? 0)) dayNotes.set(id, daysAgo(ago));
    }
    let bigId: number | null = null;
    if (opts.bigBytes) {
      // ASCII only, so characters are bytes; a reference every 40 sentences.
      const sep = opts.bigSingleLine ? ' ' : '\n';
      const parts: string[] = [];
      let size = 0;
      for (let k = 0; size < opts.bigBytes; k++) {
        const ref = k % 40 === 39 ? ' Voir [Atelier du jeudi](steno:note/2).' : '';
        const p = `Releve ${String(k).padStart(5, '0')} du grand carnet : arrosage, semis et outils du jardin partage.${ref}`;
        parts.push(p);
        size += p.length + 1;
      }
      bigId = nextMemoId++;
      const at = iso(new Date(latest));
      memos.push({
        id: bigId, title: 'Grand carnet du jardin', body: parts.join(sep).slice(0, opts.bigBytes),
        project_id: null, folder_id: null, confidential: false, source: 'typed', tags: [], created_at: at, updated_at: at, revision: 1,
      });
    }
    emit('steno://memos', MANY_MEMOS);
    return { bigId };
  };
  /** Each note as the search index reads it (`memos_fts`: its title and its `search_body`), kept
   * while its title and body stay the same: a search reads every note, not every body again. */
  const searchIndex = new Map<number, { title: string; body: string; doc: IndexedNote }>();
  const indexedOf = (m: Memo) => {
    const e = searchIndex.get(m.id);
    if (e && e.title === m.title && e.body === m.body) return e.doc;
    const doc = indexNote(m.title, referenceText(m.body));
    searchIndex.set(m.id, { title: m.title, body: m.body, doc });
    return doc;
  };
  /** The notes `query` matches as the core's full-text index does (`mock-memo-search.ts`), each with
   * its `bm25` score (higher is better); `null` for a query with no word, which matches nothing. */
  const memoMatches = (query: string): Map<Memo, number> | null => {
    const phrases = searchPhrases(query);
    if (!phrases) return null;
    return new Map(searchNotes(memos.map(indexedOf), phrases).map((h) => [memos[h.index], h.score]));
  };
  /** The notes a filter keeps, most recently changed first (paging aside), with their search scores
   * when it has a query; `null` for a query with no word. */
  const filteredMemos = (f: MemoFilter): { list: Memo[]; scores: Map<Memo, number> | null } | null => {
    const scores = f.query == null ? null : memoMatches(f.query);
    if (f.query != null && !scores) return null;
    // As the core: an instant (whole seconds) of an RFC 3339 date; anything else keeps no note.
    const from = f.createdFrom == null ? null : rfc3339Seconds(f.createdFrom);
    if (f.createdFrom != null && from === null) return { list: [], scores };
    // As the core (`filter_key`): cleaned as a tag, and no filter once empty.
    const tagFilter = f.tag ? cleanTag(f.tag) : null;
    // The folder and its sub-folders (an unknown folder keeps no note, as the core).
    const inFolders = f.folderId == null ? null : new Set(memoFolders.some((x) => x.id === f.folderId) ? folderSubtree(f.folderId) : []);
    const list = (scores ? [...scores.keys()] : memos)
      .filter((m) => f.projectId == null || m.project_id === f.projectId)
      .filter((m) => !f.noProject || m.project_id === null)
      .filter((m) => inFolders === null || (m.folder_id != null && inFolders.has(m.folder_id)))
      .filter((m) => !tagFilter || m.tags.some((t) => tagKey(t) === tagKey(tagFilter)))
      .filter((m) => from === null || Math.floor(Date.parse(m.created_at) / 1000) >= from)
      // By instant, as the core (#1151): dates carry their offset, their text does not sort.
      .sort((x, y) => Date.parse(y.updated_at) - Date.parse(x.updated_at) || y.id - x.id);
    return { list, scores };
  };
  const memoTitleKey = (m: Memo): string => {
    const t = m.title.trim();
    const display = t || memoTextLines(m.body)[0] || `note du ${m.created_at}`;
    return linkKey(display.slice(0, 500));
  };
  const sortMemos = (list: Memo[], sort: MemoFilter['sort']) => {
    if (sort === 'created') {
      return [...list].sort((x, y) => Date.parse(y.created_at) - Date.parse(x.created_at) || y.id - x.id);
    }
    if (sort === 'title') {
      return [...list].sort((x, y) => {
        const a = memoTitleKey(x);
        const b = memoTitleKey(y);
        return a < b ? -1 : a > b ? 1 : x.id - y.id;
      });
    }
    return [...list].sort((x, y) => Date.parse(y.updated_at) - Date.parse(x.updated_at) || y.id - x.id);
  };
  /** Keyset paging: the notes after `after` in the list's order. */
  const afterCursor = (list: Memo[], after: MemoFilter['after'], sort: MemoFilter['sort'] = 'updated') => {
    if (!after) return list;
    if (sort === 'created') {
      const at = Date.parse(after.key ?? after.updated_at);
      return list.filter((m) => Date.parse(m.created_at) < at || (Date.parse(m.created_at) === at && m.id < after.id));
    }
    if (sort === 'title') {
      const key = after.key ?? '';
      return list.filter((m) => {
        const k = memoTitleKey(m);
        return k > key || (k === key && m.id > after.id);
      });
    }
    const at = Date.parse(after.updated_at);
    return list.filter((m) => Date.parse(m.updated_at) < at || (Date.parse(m.updated_at) === at && m.id < after.id));
  };
  /** The tags of notes join the tags of meetings: one spelling everywhere. */
  const memoSpelled = (tag: string) =>
    [...meetings.flatMap((m) => m.tags ?? []), ...memos.flatMap((m) => m.tags)].find((t) => tagKey(t) === tagKey(tag)) ?? tag;
  /** The project a note is written in, as the core (`attach_memo`): `projectId` absent keeps
   * `current`, `null` or `clearProject` takes it out; an archived project is refused unless the
   * note is already in it. */
  const memoProject = (a: Args, current?: number | null) => {
    if (a.projectId === undefined && !a.clearProject) return current ?? null;
    if (a.clearProject || a.projectId === null) return null;
    const p = projects.find((x) => x.id === Number(a.projectId));
    if (!p) throw 'Projet introuvable.';
    if (p.archived && p.id !== current) throw 'Ce projet est archivé.';
    return p.id;
  };

  // --- References in notes (#1092): `steno:` addresses, what the autocomplete offers, what a chip shows ---
  const LINK_TITLE_MAX = 120;
  const MAX_RESOLVED_LINKS = 500;
  const cutTitle = (t: string) => ([...t].length > LINK_TITLE_MAX ? `${[...t].slice(0, LINK_TITLE_MAX - 1).join('')}…` : t);
  const projectConfidential = (id: number | null | undefined) => !!projects.find((p) => p.id === id)?.confidential;
  const meetingConfidential = (s: MeetingStore) => s.meeting.confidential || projectConfidential(s.meeting.project_id);
  // Translations of a summary (#1028): the original is never touched.
  const translations = createMockTranslations(() => emit('steno://meetings', null));
  const transcriptTranslations = createMockTranscriptTranslations(() => emit('steno://meetings', null));
  const saidOf = (s: MeetingStore) => s.segments.filter((x) => !x.private && !x.is_echo && x.text.trim());
  const summaryText = (s: MeetingStore) => correctedReport(s) ?? s.reports.at(-1)?.markdown ?? '';
  const cannotTranslate = (s: MeetingStore) => {
    if (!meetingConfidential(s) || confidentialSummary()) return null;
    return settings.privacy.confidential_local_summary
      ? 'Réunion confidentielle : installez un modèle local dans Réglages → Agent IA pour la traduire.'
      : 'Réunion confidentielle : « Compte rendu local pour les réunions confidentielles » est désactivé, aucune traduction.';
  };
  /** « Note du <date of creation> » (`export::dated_note_title`): the date as written, at its own offset. */
  const datedNoteTitle = (createdAt: string, en: boolean) => {
    const [, y, mo, d, h, mi] = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(createdAt) ?? [];
    const date = y ? (en ? `${y}-${mo}-${d} ${h}:${mi}` : `${d}/${mo}/${y} ${h}:${mi}`) : createdAt;
    return `${en ? 'Note of' : 'Note du'} ${date}`;
  };
  /** A note's own title (`export::memo_stored_title`): its title, else its first line read as plain text; `null` with neither. */
  const storedNoteTitle = (m: Memo) => m.title.trim() || memoTextLines(m.body)[0]?.trim() || null;
  /** A note's title as a chip or the menu shows it: its own, else its date of creation. */
  const noteTitle = (m: Memo) => storedNoteTitle(m) ?? datedNoteTitle(m.created_at, settings.profile.language === 'en');
  const extractFirstSentence = (x: MockExtract, s: MeetingStore) =>
    s.segments.filter((g) => x.segment_ids.includes(g.id)).sort((p, q) => (p.t0 ?? 0) - (q.t0 ?? 0) || p.seq - q.seq)[0];
  const extractLinkTitle = (x: MockExtract, s: MeetingStore) =>
    x.title ?? (cutTitle(extractFirstSentence(x, s)?.text ?? '') || 'Extrait');
  const lastMet = (root: string, seen: ReturnType<typeof namesSeen>) => seen.find((x) => personRoot(x.key) === root)?.m.meeting.started_at ?? null;
  /** Everything a note can cite, with its current title; the confidential ones included, flagged. */
  const linkCandidates = (): LinkTarget[] => {
    const out: LinkTarget[] = [];
    const named = (id: number | null | undefined) => (id == null ? { project_id: null, project: null } : { project_id: id, project: projects.find((p) => p.id === id)?.name ?? null });
    for (const m of memos) {
      out.push({ kind: 'note', target: String(m.id), title: cutTitle(noteTitle(m)), date: m.updated_at, meeting: null, ...named(m.project_id),
        confidential: m.confidential || projectConfidential(m.project_id) });
    }
    for (const s of meetings) {
      const meeting = s.meeting.title || 'Réunion';
      const where = { ...named(s.meeting.project_id), confidential: meetingConfidential(s) };
      out.push({ kind: 'meeting', target: s.meeting.id, title: meeting, date: s.meeting.started_at, meeting: null, ...where });
      for (const x of extracts.filter((e) => e.meeting_id === s.meeting.id)) {
        out.push({ kind: 'extract', target: String(x.id), title: extractLinkTitle(x, s), date: s.meeting.started_at, meeting, ...where });
      }
      for (const a of s.actions.filter((a) => a.text)) out.push({ kind: 'action', target: `${s.meeting.id}/${a.id}`, title: a.text, date: s.meeting.started_at, meeting, ...where });
      for (const d of s.decisions.filter((d) => d.text)) out.push({ kind: 'decision', target: `${s.meeting.id}/${d.id}`, title: d.text, date: s.meeting.started_at, meeting, ...where });
    }
    for (const p of projects) {
      out.push({ kind: 'project', target: String(p.id), title: p.name, date: null, meeting: null, project_id: p.id, project: p.name, confidential: !!p.confidential });
    }
    const seen = namesSeen();
    for (const root of new Set(seen.map((x) => personRoot(x.key)))) {
      out.push({ kind: 'person', target: root, title: personFound(root, seen).name, date: lastMet(root, seen), meeting: null, project_id: null, project: null, confidential: false });
    }
    return out;
  };
  /** Rust's `str` order (code points; the same as UTF-16 units outside the astral planes). */
  const cmp = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
  /** `t` as the note `from` cites it: by its file's name between notes of one linked folder (`wikilink_names`). */
  const citedFrom = (from: Memo | undefined, t: LinkTarget): LinkTarget => {
    const name = t.kind === 'note' ? memos.find((m) => m.id === Number(t.target))?.title.trim() : undefined;
    const held = !!from && !from.confidential && !projectConfidential(from.project_id) && !!name && !t.confidential && !/[[\]|#\\/]/.test(name) && wikilinkMeans(from, name) === Number(t.target);
    return { ...t, wikilink: held ? name : null };
  };
  const findLinkTargets = (a: Args): LinkTarget[] => {
    const from = memos.find((m) => m.id === Number(a.memoId));
    const query = String(a.query ?? '');
    if ([...query].length > 200) throw 'query trop long (plus de 200 caractères)';
    const kinds = a.kinds === undefined || a.kinds === null ? LINK_KINDS : (a.kinds as LinkKind[]);
    for (const k of kinds) if (!LINK_KINDS.includes(k)) throw 'argument « kinds » invalide';
    const limit = Math.min(50, Math.max(1, a.limit === undefined || a.limit === null ? 20 : Number(a.limit)));
    const asked = a.projectId === undefined || a.projectId === null ? null : Number(a.projectId);
    const outside = (t: LinkTarget) => asked === null || !(t.project_id === asked || (t.kind === 'project' && t.target === String(asked)));
    // As the core (`Hit::cmp`): the project asked for first, exact matches before one typo, most
    // recent first (no date last), then by normalized title, kind and target.
    return linkCandidates()
      .filter((t) => kinds.includes(t.kind))
      .flatMap((t) => {
        const key = linkKey(t.title);
        const typos = linkScore(query, key);
        return typos === null ? [] : [{ t, key, typos }];
      })
      .sort((x, y) =>
        Number(outside(x.t)) - Number(outside(y.t)) ||
        x.typos - y.typos ||
        (y.t.date ? Date.parse(y.t.date) : -Infinity) - (x.t.date ? Date.parse(x.t.date) : -Infinity) ||
        cmp(x.key, y.key) || cmp(x.t.kind, y.t.kind) || cmp(x.t.target, y.t.target))
      .map((x) => x.t)
      .slice(0, limit)
      .map((t) => citedFrom(from, t));
  };
  const validLink = (r: LinkRef) => {
    if (!LINK_KINDS.includes(r.kind) || typeof r.target !== 'string') return false;
    const id = /^[1-9]\d{0,18}$/;
    const meetingId = /^[A-Za-z0-9][\w.-]*$/;
    switch (r.kind) {
      case 'note': case 'extract': case 'project': return id.test(r.target);
      case 'meeting': return meetingId.test(r.target) && !r.target.includes('..');
      case 'person': return r.target.trim() !== '' && [...r.target].length <= 200;
      default: {
        const [m, n, ...rest] = r.target.split('/');
        return !rest.length && meetingId.test(m ?? '') && id.test(n ?? '');
      }
    }
  };
  const resolveLink = (r: LinkRef): ResolvedLink => {
    const gone: ResolvedLink = { kind: r.kind, target: r.target, status: 'deleted', title: null, date: null, meeting_id: null, segment_id: null, person_key: null, confidential: false };
    if (!validLink(r)) return gone;
    // A target gone keeps the flag the notes' references last held for it (`lookup`).
    if (r.kind !== 'person') gone.confidential = lastSeen(linkRowKey(r.kind, r.target));
    const found = (over: Partial<ResolvedLink>): ResolvedLink => ({ ...gone, status: 'found', ...over });
    switch (r.kind) {
      case 'note': {
        const m = memos.find((x) => x.id === Number(r.target));
        return m ? found({ title: cutTitle(noteTitle(m)), date: m.updated_at, confidential: m.confidential || projectConfidential(m.project_id) }) : gone;
      }
      case 'meeting': {
        const s = meetings.find((x) => x.meeting.id === r.target);
        return s ? found({ title: s.meeting.title || 'Réunion', date: s.meeting.started_at, meeting_id: s.meeting.id, confidential: meetingConfidential(s) }) : gone;
      }
      case 'extract': {
        const x = extracts.find((e) => e.id === Number(r.target));
        const s = x && meetings.find((m) => m.meeting.id === x.meeting_id);
        if (!x || !s) return gone;
        return found({ title: extractLinkTitle(x, s), date: s.meeting.started_at, meeting_id: s.meeting.id, segment_id: extractFirstSentence(x, s)?.id ?? null, confidential: meetingConfidential(s) });
      }
      case 'project': {
        const p = projects.find((x) => x.id === Number(r.target));
        return p ? found({ title: p.name, confidential: !!p.confidential }) : gone;
      }
      case 'person': {
        const root = personRoot(personKey(r.target));
        const seen = namesSeen();
        const f = personFound(root, seen);
        return root && f.met.size ? found({ title: f.name, person_key: root, date: lastMet(root, seen) }) : gone;
      }
      default: {
        const [meetingId, n] = r.target.split('/');
        const s = meetings.find((x) => x.meeting.id === meetingId);
        if (!s) return gone;
        const item = (r.kind === 'action' ? s.actions : s.decisions).find((x) => x.id === Number(n));
        const here = { date: s.meeting.started_at, meeting_id: s.meeting.id, confidential: meetingConfidential(s) || (!item && gone.confidential) };
        if (!item) return { ...gone, ...here, status: 'not_in_report' };
        return found({ ...here, title: item.text, ...('status' in item ? { done: item.status === 'done' } : {}) });
      }
    }
  };
  // What each note cites (`memo_links`): its references, each flagged confidential as the core
  // flags it, read with every body written (and the first time for a seeded note). A flag only
  // goes up while the reference stays: a target made confidential then deleted keeps its notes
  // confidential, and resolves `deleted` with the flag last seen.
  type MemoLinkRow = { kind: LinkKind; target: string; confidential: boolean };
  const linkRowKey = (kind: string, target: string) => `${kind}\u0000${target}`;
  type LinkRows = Map<string, MemoLinkRow>;
  /** `rows` `null`: not read yet, and known to hold nothing confidential (`cheapIndex`). */
  const memoLinks = new Map<number, { body: string; rows: LinkRows | null }>();
  /** The notes by id, rebuilt when the list changes. */
  let memoIds: { list: Memo[]; size: number; byId: Map<string, Memo> } | null = null;
  const memoById = (id: string) => {
    if (!memoIds || memoIds.list !== memos || memoIds.size !== memos.length)
      memoIds = { list: memos, size: memos.length, byId: new Map(memos.map((m) => [String(m.id), m])) };
    return memoIds.byId.get(id);
  };
  /** `links::target_confidential`: the flag of an existing target, `null` when it does not exist. */
  const targetConfidential = (kind: LinkKind, target: string): boolean | null => {
    switch (kind) {
      case 'note': {
        const m = memoById(target);
        return m ? m.confidential || projectConfidential(m.project_id) : null;
      }
      case 'project': {
        const p = projects.find((x) => String(x.id) === target);
        return p ? !!p.confidential : null;
      }
      case 'meeting':
        return meetings.find((x) => x.meeting.id === target)?.meeting.confidential ?? null;
      case 'extract': {
        const x = extracts.find((e) => String(e.id) === target);
        return (x && meetings.find((m) => m.meeting.id === x.meeting_id)?.meeting.confidential) ?? null;
      }
      case 'person':
        return false;
      default: {
        const [meetingId, n] = target.split('/');
        const s = meetings.find((x) => x.meeting.id === meetingId);
        const row = s && (kind === 'action' ? s.actions : s.decisions).some((x) => x.id === Number(n));
        return s && row ? s.meeting.confidential : null;
      }
    }
  };
  /** The last flag the notes' references hold for a target (`MAX(confidential)` of `memo_links`). */
  const lastSeen = (key: string) => {
    for (const e of memoLinks.values()) if (e.rows?.get(key)?.confidential) return true;
    return false;
  };
  /** `links::reindex_links`: the references of `body` for the note `id`, flagged from their
   * targets, else (a target gone) from the note's previous row `have`, else from the last flag
   * seen; and whether a row was added, removed or changed. */
  /** Test helper behind `mockApi.referenceChars`: characters given to the full reference scanner. */
  let referenceChars = 0;
  const indexLinks = (id: number, body: string, have: Map<string, MemoLinkRow> | undefined) => {
    const rows = new Map<string, MemoLinkRow>();
    referenceChars += body.length;
    for (const { ref } of scanReferences(body)) {
      const key = linkRowKey(ref.kind, ref.target);
      if (rows.has(key)) continue;
      let confidential = false;
      if (ref.kind !== 'person' && !(ref.kind === 'note' && ref.target === String(id))) {
        const now = targetConfidential(ref.kind, ref.target);
        confidential = now ?? have?.get(key)?.confidential ?? lastSeen(key);
        // The spread's rule: an action or a decision of a confidential meeting, even when its row is gone.
        if (now === null && (ref.kind === 'action' || ref.kind === 'decision'))
          confidential ||= !!meetings.find((x) => x.meeting.id === ref.target.split('/')[0])?.meeting.confidential;
      }
      rows.set(key, { kind: ref.kind, target: ref.target, confidential });
    }
    let changed = !have || have.size !== rows.size;
    for (const [key, row] of rows) if (have?.get(key)?.confidential !== row.confidential) changed = true;
    return { rows, changed };
  };
  /** The references of a note as indexed, read now if they were not yet. */
  const linksOf = (m: Memo): LinkRows => {
    const e = memoLinks.get(m.id);
    if (e && e.body === m.body && e.rows) return e.rows;
    const { rows } = indexLinks(m.id, m.body, e?.rows ?? undefined);
    memoLinks.set(m.id, { body: m.body, rows });
    return rows;
  };
  const citesSecret = (rows: LinkRows | null) => {
    if (rows) for (const r of rows.values()) if (r.confidential) return true;
    return false;
  };
  /**
   * Whether an address `body` holds could be flagged confidential by `indexLinks`: its target is,
   * or it is gone and the note's previous row `have` or another note held it so. Read with the
   * engine's regex, not the scanner: a candidate it finds in code is still a candidate, so this
   * may say yes for nothing, never no for something.
   */
  const mayCiteSecret = (id: number, body: string, have: LinkRows | null) => {
    if (!body.includes('steno:')) return false;
    const seen = new Set<string>();
    for (const [, kind, target] of body.matchAll(/\]\(steno:([a-z]+)\/([^)\s]{1,512})\)/g)) {
      const key = linkRowKey(kind, target);
      if (seen.has(key)) continue;
      seen.add(key);
      if (!LINK_KINDS.includes(kind as LinkKind) || kind === 'person' || (kind === 'note' && target === String(id))) continue;
      const now = targetConfidential(kind as LinkKind, target);
      if (now) return true;
      if (now === null && (have?.get(key)?.confidential || lastSeen(key))) return true;
      if (now === null && (kind === 'action' || kind === 'decision') && meetings.find((x) => x.meeting.id === target.split('/')[0])?.meeting.confidential)
        return true;
    }
    return false;
  };
  /**
   * `indexLinks` for a save: a body that cites nothing confidential is not scanned (a 1 MiB note is
   * saved while typing), its rows are read when the spread needs them. Nothing else can change: a
   * reference to a public target flags nothing.
   */
  const cheapIndex = (id: number, body: string, have: LinkRows | null): { rows: LinkRows | null; changed: boolean } =>
    mayCiteSecret(id, body, have) ? indexLinks(id, body, have ?? undefined) : { rows: null, changed: false };
  /**
   * `links::spread`, the one rule of confidentiality by reference: flags the references whose
   * target is confidential (a meeting, a project, a note or its project, an extract of a
   * confidential meeting, an action or a decision of one), then the notes holding such a
   * reference, and again until no note changes. Never makes anything public; a note citing itself
   * is never its own reason. Returns the notes it flagged. Every write that can make a target
   * confidential runs it, as in the core.
   */
  const spread = (): number[] => {
    const flagged: number[] = [];
    for (;;) {
      const secretMeetings = new Set(meetings.filter((s) => s.meeting.confidential).map((s) => s.meeting.id));
      const secretProjects = new Set(projects.filter((p) => p.confidential).map((p) => String(p.id)));
      const secretNotes = new Set(memos.filter((m) => m.confidential || secretProjects.has(String(m.project_id))).map((m) => String(m.id)));
      const secretExtracts = new Set(extracts.filter((e) => secretMeetings.has(e.meeting_id)).map((e) => String(e.id)));
      const secret = (r: MemoLinkRow) => {
        switch (r.kind) {
          case 'meeting': return secretMeetings.has(r.target);
          case 'project': return secretProjects.has(r.target);
          case 'note': return secretNotes.has(r.target);
          case 'extract': return secretExtracts.has(r.target);
          case 'action': case 'decision': return secretMeetings.has(r.target.split('/')[0]);
          default: return false;
        }
      };
      const now: Memo[] = [];
      for (const m of memos) {
        const rows = linksOf(m);
        for (const r of rows.values()) if (!r.confidential && !(r.kind === 'note' && r.target === String(m.id)) && secret(r)) r.confidential = true;
        if (!m.confidential && citesSecret(rows)) now.push(m);
      }
      if (!now.length) return flagged;
      // Each note flagged gets one revision more (as the core).
      for (const m of now) Object.assign(m, { confidential: true, revision: m.revision + 1 });
      flagged.push(...now.map((m) => m.id));
    }
  };
  /** Runs `spread` after a write that made something confidential, and tells the lists when notes changed. */
  const spreadAndTell = () => {
    if (spread().length) emit('steno://memos', MANY_MEMOS);
  };
  /** `links::mark_extracts_of`: before a meeting turns confidential and loses its extracts, the
   * references to them are flagged (once they are gone, nothing could tell). */
  const markExtractsOf = (meetingId: string) => {
    const ids = new Set(extracts.filter((e) => e.meeting_id === meetingId).map((e) => String(e.id)));
    if (!ids.size) return;
    for (const m of memos) for (const r of linksOf(m).values()) if (r.kind === 'extract' && ids.has(r.target)) r.confidential = true;
  };
  /** What `db::links::lookup` reads of a target that is not a person: whether it is there, its own
   * title (no fallback: `null` when it has none) and its flag. */
  const lookupLink = (ref: LinkRef): Pick<ResolvedLink, 'status' | 'title' | 'confidential' | 'done'> => {
    const own = targetConfidential(ref.kind, ref.target);
    const last = () => lastSeen(linkRowKey(ref.kind, ref.target));
    if (own === null) {
      if (ref.kind === 'action' || ref.kind === 'decision') {
        const s = meetings.find((x) => x.meeting.id === ref.target.split('/')[0]);
        if (s) return { status: 'not_in_report', title: null, confidential: s.meeting.confidential || last() };
      }
      return { status: 'deleted', title: null, confidential: last() };
    }
    const title = (() => {
      switch (ref.kind) {
        case 'note': return storedNoteTitle(memoById(ref.target)!);
        case 'project': return projects.find((x) => String(x.id) === ref.target)?.name ?? null;
        case 'person': return null;
        case 'meeting': return meetings.find((x) => x.meeting.id === ref.target)?.meeting.title || null;
        case 'extract': {
          const t = extracts.find((e) => String(e.id) === ref.target)?.title;
          return t?.trim() ? t : null;
        }
        default: {
          const [meetingId, n] = ref.target.split('/');
          const s = meetings.find((x) => x.meeting.id === meetingId);
          const text = (ref.kind === 'action' ? s?.actions : s?.decisions)?.find((x) => x.id === Number(n))?.text;
          return text?.trim() ? text : null;
        }
      }
    })();
    const [meetingId, n] = ref.target.split('/');
    const action = ref.kind === 'action' ? meetings.find((x) => x.meeting.id === meetingId)?.actions.find((x) => x.id === Number(n)) : undefined;
    return { status: 'found', title, confidential: own, ...(action ? { done: action.status === 'done' } : {}) };
  };
  /** `links::confidential_labels`: what names each confidential reference of `body` (its rows
   * `rows`), in text order: its label, else its target's own title, else `null` (never its address). */
  const confidentialLabels = (body: string, rows: LinkRows): (string | null)[] => {
    if (!citesSecret(rows)) return [];
    const names: (string | null)[] = [];
    for (const r of scanReferences(body)) {
      if (!rows.get(linkRowKey(r.ref.kind, r.ref.target))?.confidential) continue;
      const title = r.label.trim() ? null : lookupLink(r.ref).title;
      names.push(r.label.trim() ? r.label : title?.trim() ? title : null);
    }
    return names;
  };
  /** `export::render_memo_body` for a file: each reference read as text, no address left. A person
   * is its label; a target gone its label and « (supprimé) »; a confidential target of a public
   * note its label, never its title; any other target its own title, else its label. */
  const exportBody = (m: Memo, en: boolean, body = m.body, copy = false) => {
    // As the core's `Copy` rendering: what is written is escaped, Markdown reading it again.
    const written = (s: string) => (copy ? s.replace(/[!-/:-@[-`{-~]/g, '\\$&') : s);
    const refs = scanReferences(body);
    if (!refs.length) return body;
    body = withActionStatuses(body, refs, (ref) => {
      const found = lookupLink(ref);
      return found.confidential && !m.confidential ? undefined : found.done;
    });
    const looked = new Map<string, ReturnType<typeof lookupLink>>();
    let out = '';
    let last = 0;
    for (const r of refs) {
      out += body.slice(last, r.from);
      last = r.to;
      if (r.ref.kind === 'person') {
        out += written(r.label);
        continue;
      }
      const key = linkRowKey(r.ref.kind, r.ref.target);
      const found = looked.get(key) ?? lookupLink(r.ref);
      looked.set(key, found);
      const shown = found.status === 'found' && !(found.confidential && !m.confidential);
      const alone =
        !body.slice(body.lastIndexOf('\n', r.from - 1) + 1, r.from).trim() && !body.slice(r.to).split('\n', 1)[0].trim();
      const kept = shown && r.embed && r.ref.kind === 'extract' && alone ? extracts.find((x) => x.id === Number(r.ref.target)) : undefined;
      const extract = kept ? extractView(kept, true) : null;
      if (found.status === 'deleted') out += written(`${r.label} (${en ? 'deleted' : 'supprimé'})`);
      else if (extract) out += extractQuote(extract, en, written);
      else out += written(shown ? (found.title ?? r.label) : r.label);
    }
    return out + body.slice(last);
  };
  /** As the core: without repeats, each cut to 80 characters, at most 5, then `…` (also for a target with no name). */
  const refuseConfidentialCitations = (names: (string | null)[]) => {
    const labels = [...new Set(names.filter((n): n is string => n !== null))];
    const cut = (s: string) => {
      const t = s.trim();
      return [...t].length <= 80 ? t : `${[...t].slice(0, 79).join('').trimEnd()}…`;
    };
    const shown = labels.slice(0, 5).map((l) => `« ${cut(l)} »`);
    if (labels.length > 5 || names.includes(null)) shown.push('…');
    return `cette note cite du contenu confidentiel : ${shown.join(', ')}`;
  };

  /** The linked folder that holds a note, as the core (`sync_link_of_memo`). */
  const linkOfMemo = (m: Memo) => {
    const above = new Set<number>();
    for (let f = memoFolders.find((x) => x.id === m.folder_id); f; f = memoFolders.find((x) => x.id === f!.parent_id)) above.add(f.id);
    return memoSyncLinks.find((l) => (l.project_id !== null && l.project_id === m.project_id) || (l.folder_id !== null && above.has(l.folder_id))) ?? null;
  };
  /** The note a wikilink of the note `from` means, as the core (`memo_sync::wikilinks`): files are named after titles here. */
  const wikilinkMeans = (from: Memo, name: string): number | null => {
    const link = linkOfMemo(from);
    const key = (s: string) => s.normalize('NFC').toLowerCase();
    const target = key(name);
    if (!link || !target) return null;
    const files = memos
      .filter((m) => m.title.trim() && !m.confidential && !projectConfidential(m.project_id) && linkOfMemo(m) === link)
      .map((m) => {
        let path = m.title.trim();
        for (let f = memoFolders.find((x) => x.id === m.folder_id); f && f.id !== link.folder_id; f = memoFolders.find((x) => x.id === f!.parent_id)) path = `${f.name}/${path}`;
        return { id: m.id, path: key(path) };
      });
    const exact = files.filter((f) => f.path === target);
    const found = exact.length ? exact : files.filter((f) => f.path.endsWith(`/${target}`));
    return found.length === 1 ? found[0].id : null;
  };

  /** The `kind/target` of every reference a body holds (`memo_links`): a small scan of `[label](steno:…)`, as `mayCiteSecret`. */
  const citedKeys = (body: string) => new Set([...body.matchAll(/\[(?:\\.|[^\]\\])*\]\(steno:([a-z]+)\/([^)\s]+)\)/g)].map((m) => `${m[1]}/${m[2]}`));
  /**
   * What « Cité dans » gathers for `target`, as the core (`list_backlinks`): a note's citers but itself; a meeting's,
   * its actions', decisions' and current extracts'; a person's under any spelling merged into them; anything else's.
   */
  const backlinkScope = (target: LinkRef): ((r: LinkRef, m: Memo) => boolean) => {
    switch (target.kind) {
      case 'note':
        return (r, m) => r.kind === 'note' && r.target === target.target && m.id !== Number(target.target);
      case 'meeting': {
        const held = new Set(extracts.filter((x) => x.meeting_id === target.target).map((x) => String(x.id)));
        return (r) =>
          (r.kind === 'meeting' && r.target === target.target) ||
          ((r.kind === 'action' || r.kind === 'decision') && r.target.startsWith(`${target.target}/`)) ||
          (r.kind === 'extract' && held.has(r.target));
      }
      case 'person': {
        const person = personRoot(personKey(target.target));
        return (r) => r.kind === 'person' && person !== '' && personRoot(personKey(r.target)) === person;
      }
      default:
        return (r) => r.kind === target.kind && r.target === target.target;
    }
  };

  const noteTemplates = mockNoteTemplates({
    memo: findMemo,
    project: (id) => projects.find((p) => p.id === id),
    english: () => settings.profile.language === 'en',
    files: (body) => scanFileReferences(body),
    tagKey: (tag) => tagKey(tag),
  });
  const dayNotes = mockDayNotes({
    memos: () => memos,
    project: (id) => projects.find((p) => p.id === id),
    english: () => settings.profile.language === 'en',
    create: (a) => handlers.create_memo(a) as Memo,
    update: (a) => handlers.update_memo(a),
  });
  for (const [id, day] of world?.dayNotes ?? []) dayNotes.set(id, day);
  const noteBoxes = mockNoteBoxes({
    memos: () => memos,
    confidential: (m) => m.confidential || projectConfidential(m.project_id),
    citesAction: (words) => {
      const [first] = scanReferences(words);
      return first?.from === 0 && first.ref.kind === 'action' && !first.embed
        && meetings.some((s) => s.actions.some((x) => first.ref.target === `${x.meeting_id}/${x.id}`));
    },
    plain: plainLine,
    update: (a) => handlers.update_memo(a),
  });
  const voices = createMockVoices(
    () => settings,
    (id) => find(id).speakers,
    (id) => find(id).meeting.confidential,
  );
  if (voices.demo) settings.privacy.remember_voices = true;
  const handlers: Record<string, (a: Args) => unknown> = {
    list_note_boxes: (a) => noteBoxes.list((a.filter ?? {}) as NoteBoxFilter),
    tick_note_box: (a) => noteBoxes.tick(a),
    get_day_note: () => dayNotes.get(),
    add_day_note_line: (a) => dayNotes.add(a),
    list_day_notes: (a) => {
      const f = (a.filter ?? {}) as MemoFilter;
      return dayNotes.page(filteredMemos(f)?.list ?? [], { ...a, pinsFirst: f.pinsFirst }, summaryOf);
    },
    list_meeting_notes: (a): MeetingNotesPage => meetingNotesPage(meetings, projects, a),
    get_day_note_around: (a) => dayNotes.around(Number(a.id), summaryOf),
    list_note_templates: () => noteTemplates.list(),
    get_note_template: (a) => noteTemplates.get(a),
    save_note_template: (a) => noteTemplates.save(a),
    rename_note_template: (a) => noteTemplates.rename(a),
    delete_note_template: (a) => noteTemplates.remove(a),
    list_memos: (a) => {
      const f = (a.filter ?? {}) as MemoFilter;
      const found = filteredMemos(f);
      if (!found) return [];
      const out = afterCursor(found.list, f.after);
      return clone(out.slice(f.offset ?? 0, f.limit == null ? undefined : (f.offset ?? 0) + f.limit));
    },
    list_memo_summaries: (a): MemoPage => {
      const f = (a.filter ?? {}) as MemoFilter;
      // As the core: a `createdFrom` that is not an RFC 3339 date (a bare date included) is refused.
      if (f.createdFrom != null && rfc3339Seconds(f.createdFrom) === null) {
        throw 'Argument « createdFrom » invalide : date RFC 3339 attendue.';
      }
      const found = filteredMemos(f);
      if (!found) return { memos: [], next: null, total: 0 };
      const total = found.list.length;
      if (f.ranked && found.scores) {
        // Best match first (`bm25`), then the most recent, as the core.
        const score = found.scores;
        const ranked = [...found.list].sort((x, y) => score.get(y)! - score.get(x)!);
        return { memos: ranked.slice(0, 200).map(summaryOf), next: null, total };
      }
      const sort = f.sort ?? 'updated';
      const splitPins = !!f.pinsFirst && !f.query;
      // As the core: the 200 pinned first (whole seconds, then id) are given apart; any pinned
      // after them stay in the list itself, so none is ever missing.
      const pinSecond = (m: Memo) => Math.floor(Date.parse(m.pinned_at!) / 1000);
      const apart = splitPins
        ? found.list
            .filter((m) => !!m.pinned_at)
            .sort((x, y) => pinSecond(x) - pinSecond(y) || x.id - y.id)
            .slice(0, 200)
        : [];
      const pinned = !f.after && (f.offset ?? 0) === 0 ? apart.map(summaryOf) : [];
      const apartIds = new Set(apart.map((m) => m.id));
      // As the core: grouped, the notes of the day leave the list, but a pinned one not set apart.
      const grouped = !!f.groupDayNotes && !f.query;
      const base = found.list.filter((m) => !apartIds.has(m.id) && (!grouped || !dayNotes.dayOf(m.id) || (splitPins && !!m.pinned_at)));
      const ordered = sortMemos(base, sort);
      const limit = Math.min(Math.max(f.limit ?? 50, 1), 200);
      const rest = afterCursor(ordered, f.after, sort).slice(f.offset ?? 0);
      const page = rest.slice(0, limit);
      const last = page[page.length - 1];
      const next =
        rest.length > limit && last
          ? {
              updated_at: last.updated_at,
              id: last.id,
              ...(sort === 'created' ? { key: last.created_at } : sort === 'title' ? { key: memoTitleKey(last) } : {}),
            }
          : null;
      return pinned.length ? { memos: page.map(summaryOf), pinned, next, total } : { memos: page.map(summaryOf), next, total };
    },
    get_memo: (a) => clone(findMemo(a.id)),
    create_memo: (a) => {
      // A folder gives the note its project (#1221); a `projectId` given must be the folder's.
      const folder = a.folderId == null ? null : findFolder(a.folderId);
      const wanted = a.clearProject || a.projectId === null ? null : a.projectId === undefined ? undefined : Number(a.projectId);
      if (folder && wanted !== undefined && wanted !== folder.project_id) throw 'Ce dossier n’est pas dans ce projet.';
      const title = memoTitle(a.title);
      const body = memoBody(a.body);
      if (!title && !body.trim()) throw 'La note est vide.';
      if (folder) checkFolderProjectOpen(folder.project_id);
      const project_id = folder ? folder.project_id : memoProject(a);
      const now = iso(new Date());
      const id = nextMemoId++;
      const { rows } = cheapIndex(id, body, null);
      const m: Memo = {
        id, title, body, project_id, folder_id: folder?.id ?? null,
        // In a confidential project, or citing confidential content: confidential from its first save.
        confidential: Boolean(a.confidential) || projectConfidential(project_id) || citesSecret(rows),
        source: 'typed', tags: [],
        created_at: now, updated_at: now, revision: 1,
      };
      memos.push(m);
      memoLinks.set(id, { body, rows });
      // As the core: a confidential note flags the notes that already cited its id (typed ahead).
      const flagged = m.confidential ? spread() : [];
      emit('steno://memos', { id: m.id, change: 'body', memo: summaryOf(m), write_id: typeof a.writeId === 'number' ? a.writeId : null, links_changed: citedKeys(body).size > 0 });
      if (flagged.some((f) => f !== id)) emit('steno://memos', MANY_MEMOS);
      return clone(m);
    },
    update_memo: (a) => {
      // As the core (`Db::update_memo`), all or nothing: what would be refused changes nothing.
      // `title` or `body` absent or `null` is kept.
      const m = findMemo(a.id);
      // As the core: a change made on an older revision than the note's writes nothing (#1152).
      if (typeof a.baseRevision === 'number' && a.baseRevision !== m.revision) {
        throw { message: 'Cette note a été modifiée ailleurs.', code: 'memo_conflict' };
      }
      const title = a.title != null ? memoTitle(a.title) : m.title;
      const body = a.body != null ? memoBody(a.body) : m.body;
      const project_id = memoProject(a, m.project_id);
      const before = { title: m.title, project_id: m.project_id, confidential: m.confidential, revision: m.revision, secret: m.confidential || projectConfidential(m.project_id) };
      const bodyChanged = body !== m.body;
      // The rows of the body as saved (a note never read has none confidential).
      const entry = memoLinks.get(m.id);
      let rows = entry && entry.body === m.body ? entry.rows : null;
      let linksChanged = false;
      if (bodyChanged) ({ rows, changed: linksChanged } = cheapIndex(m.id, body, rows));
      // A confidential project makes the note confidential (`attach_memo`).
      let confidential = m.confidential || projectConfidential(project_id);
      if (a.confidential != null) {
        if (!a.confidential) {
          if (project_id !== null && projectConfidential(project_id)) throw 'Le projet de cette note est confidentiel.';
          // Its references read again: one may have gone public since (`set_memo_confidential`).
          if (!bodyChanged) {
            const again = cheapIndex(m.id, body, rows);
            rows = again.rows;
            linksChanged ||= again.changed;
          }
          const cited = rows ? confidentialLabels(body, rows) : [];
          if (cited.length) throw refuseConfidentialCitations(cited);
        }
        confidential = Boolean(a.confidential);
      }
      // As the core: what the note cites changed (a reference added or removed).
      const [was, now] = bodyChanged ? [citedKeys(m.body), citedKeys(body)] : [new Set<string>(), new Set<string>()];
      const citesChanged = was.size !== now.size || [...now].some((k) => !was.has(k));
      if (bodyChanged) keepMemoVersion(m, body, (a.replacing as MemoVersionReason | undefined) ?? 'edit');
      // A note whose project changes leaves its folder (#1221, `attach_memo`).
      Object.assign(m, { title, body, project_id, confidential, folder_id: project_id === before.project_id ? m.folder_id : null });
      memoLinks.set(m.id, { body, rows });
      const becameSecret = (!before.confidential && confidential) || (!before.secret && (confidential || projectConfidential(project_id)));
      const flagged = linksChanged || becameSecret ? spread() : [];
      const changed = bodyChanged || title !== before.title || project_id !== before.project_id || m.confidential !== before.confidential;
      if (changed) {
        // One revision more than the one the change was made on, whatever the spread raised (as the core).
        Object.assign(m, { updated_at: iso(new Date()), revision: before.revision + 1 });
        emit('steno://memos', {
          id: m.id, change: bodyChanged ? 'body' : 'meta', memo: summaryOf(m), write_id: typeof a.writeId === 'number' ? a.writeId : null,
          links_changed: citesChanged,
        });
      }
      if (flagged.some((f) => f !== m.id)) emit('steno://memos', MANY_MEMOS);
      return summaryOf(m);
    },
    delete_memo: (a): MemoDeletion => {
      const m = findMemo(a.id);
      memos = memos.filter((x) => x !== m);
      const hasText = m.title.trim().length > 0 || m.body.trim().length > 0;
      // As the core: an emptied note whose earlier texts can be read again is not blank (#1168).
      const hasFiles = memoFiles.some((f) => f.memo_id === m.id) || versionsOf(m.id).length > 0;
      if (hasText || hasFiles) {
        trashedMemos = [{ memo: { ...m, revision: m.revision + 1 }, deleted_at: iso(new Date()) }, ...trashedMemos];
      } else {
        memoLinks.delete(m.id);
        searchIndex.delete(m.id);
        memoFiles = memoFiles.filter((f) => f.memo_id !== m.id);
      }
      emit('steno://memos', { id: m.id, change: 'deleted', memo: null, write_id: null, links_changed: false });
      return { trashed: hasText || hasFiles };
    },
    // Several notes at once (#1242): each as alone, one `steno://memos` at the end.
    delete_memos: (a): MemosDeletion => {
      const out: MemosDeletion = { trashed: [], removed: [], not_found: [] };
      quietMemos = true;
      try {
        for (const id of bulkIds<number>(a.ids, (x) => Number.isInteger(x) && Number(x) > 0)) {
          if (!memos.some((m) => m.id === id)) out.not_found.push(id);
          else if ((handlers.delete_memo({ id }) as MemoDeletion).trashed) out.trashed.push(id);
          else out.removed.push(id);
        }
      } finally {
        quietMemos = false;
      }
      if (out.trashed.length || out.removed.length) emit('steno://memos', MANY_MEMOS);
      return out;
    },
    list_trashed_memos: (a): MemoTrashPage => {
      const limit = Math.max(1, Math.min(200, typeof a.limit === 'number' ? a.limit : 50));
      const offset = Math.max(0, typeof a.offset === 'number' ? a.offset : 0);
      const ordered = [...trashedMemos].sort(
        (x, y) => Date.parse(y.deleted_at) - Date.parse(x.deleted_at) || y.memo.id - x.memo.id,
      );
      return {
        memos: ordered.slice(offset, offset + limit).map((e) => ({ ...summaryOf(e.memo), deleted_at: e.deleted_at })),
        total: ordered.length,
      };
    },
    restore_memo: (a) => {
      const id = Number(a.id);
      const idx = trashedMemos.findIndex((e) => e.memo.id === id);
      if (idx < 0) throw 'Note introuvable.';
      const restored = { ...trashedMemos[idx].memo, revision: trashedMemos[idx].memo.revision + 1 };
      // Its folder gone, or in another project: at its project's root (#1221).
      const folder = memoFolders.find((f) => f.id === restored.folder_id);
      if (!folder || folder.project_id !== restored.project_id) restored.folder_id = null;
      trashedMemos = trashedMemos.filter((_, i) => i !== idx);
      memos = [restored, ...memos];
      emit('steno://memos', MANY_MEMOS);
      return clone(restored);
    },
    permanently_delete_memo: (a) => {
      const id = Number(a.id);
      const idx = trashedMemos.findIndex((e) => e.memo.id === id);
      if (idx < 0) throw 'Note introuvable.';
      trashedMemos = trashedMemos.filter((_, i) => i !== idx);
      memoVersions.delete(id);
      memoLinks.delete(id);
      searchIndex.delete(id);
      memoFiles = memoFiles.filter((f) => f.memo_id !== id);
      emit('steno://memos', { id, change: 'deleted', memo: null, write_id: null, links_changed: false });
      return null;
    },
    empty_memo_trash: () => {
      const count = trashedMemos.length;
      if (count > 0) {
        const ids = new Set(trashedMemos.map((e) => e.memo.id));
        for (const id of ids) {
          memoVersions.delete(id);
          memoLinks.delete(id);
          searchIndex.delete(id);
        }
        memoFiles = memoFiles.filter((f) => !ids.has(f.memo_id));
        trashedMemos = [];
        emit('steno://memos', MANY_MEMOS);
      }
      return count;
    },
    set_memo_tags: (a) => {
      const m = findMemo(a.id);
      const tags = typedTags(a.tags);
      if (tags.length > 30) throw 'Trop d’étiquettes sur une note (plus de 30).';
      // Kept in reading order, as the core gives them.
      m.tags = sortTags(tags.map(memoSpelled));
      m.updated_at = iso(new Date());
      m.revision++;
      emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      return clone(m.tags);
    },
    set_memo_pinned: (a) => {
      const m = findMemo(a.id);
      const on = Boolean(a.pinned);
      const had = Boolean(m.pinned_at);
      if (on !== had) {
        m.pinned_at = on ? iso(new Date()) : null;
        emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      }
      return clone(m);
    },
    attach_memo_to_meeting: (a) => {
      const memo = findMemo(a.id);
      const s = find(String(a.meetingId));
      if (s.meeting.status !== 'planned') throw 'Cette réunion n’est pas une réunion prévue.';
      const address = `(steno:note/${memo.id})`;
      const cited = s.notes.find((x) => x.text.includes(address));
      if (cited) return clone(cited);
      const title = memo.title.trim() || memoTextLines(memo.body)[0] || 'Note sans titre';
      const text = `[${title.slice(0, 200).replace(/[\\[\]]/g, '\\$&')}]${address}`;
      return clone((s.notes.length ? noteBefore(s, text, s.notes[0].id) : null) ?? liveNote(s, text, 'text'));
    },
    duplicate_memo: (a) => {
      const src = findMemo(a.id);
      // As the core: a note of an archived project is not copied into it.
      if (src.project_id !== null && projects.find((p) => p.id === src.project_id)?.archived) throw 'Ce projet est archivé.';
      const suffix = settings.profile.language === 'en' ? ' (copy)' : ' (copie)';
      const base = src.title.trim() || memoTextLines(src.body)[0] || '';
      const title = base ? `${base.slice(0, Math.max(0, 500 - suffix.length))}${suffix}` : '';
      const now = iso(new Date());
      const id = nextMemoId++;
      // As the core: the attachments are copied (same content, new ids) and the body cites the copies.
      const fileIds = new Map<number, number>();
      for (const f of memoFiles.filter((x) => x.memo_id === src.id)) {
        const copied: MockMemoFile = { ...f, id: nextMemoFileId++, memo_id: id, added_at: now };
        memoFiles.push(copied);
        fileIds.set(f.id, copied.id);
      }
      let body = src.body;
      for (const r of [...scanFileReferences(src.body)].reverse()) {
        const to = fileIds.get(r.fileId);
        if (to === undefined) continue;
        body = `${body.slice(0, r.from)}${r.embed ? '!' : ''}[${src.body.slice(r.labelFrom, r.labelTo)}](steno:file/${to})${body.slice(r.to)}`;
      }
      const { rows } = cheapIndex(id, body, null);
      const copy: Memo = {
        id,
        title,
        body,
        project_id: src.project_id,
        folder_id: src.folder_id,
        confidential: src.confidential || projectConfidential(src.project_id) || citesSecret(rows),
        source: 'typed',
        tags: [...src.tags],
        created_at: now,
        updated_at: now,
        revision: 1,
      };
      memos.push(copy);
      memoLinks.set(id, { body, rows });
      emit('steno://memos', { id: copy.id, change: 'body', memo: summaryOf(copy), write_id: null, links_changed: citedKeys(body).size > 0 });
      return clone(copy);
    },
    move_memo: (a) => {
      const m = findMemo(a.id);
      const before = { project_id: m.project_id, folder_id: m.folder_id, confidential: m.confidential, revision: m.revision };
      const folder = a.folderId == null ? null : findFolder(a.folderId);
      const project_id = folder ? folder.project_id : optId(a.projectId);
      if (project_id !== m.project_id) {
        // As `attach_memo`: an unknown or archived project refused, a confidential one makes the note so.
        if (project_id !== null) {
          const p = projects.find((x) => x.id === project_id);
          if (!p) throw 'Projet introuvable.';
          if (p.archived) throw 'Ce projet est archivé.';
        }
        m.project_id = project_id;
      }
      m.folder_id = folder?.id ?? null;
      if (projectConfidential(project_id)) m.confidential = true;
      const flagged = !before.confidential && m.confidential ? spread() : [];
      const changed = m.project_id !== before.project_id || m.confidential !== before.confidential;
      // A move within its project is not a change of the note (#1221): same `updated_at` and revision.
      if (changed) Object.assign(m, { updated_at: iso(new Date()), revision: before.revision + 1 });
      if (changed || (m.folder_id ?? null) !== (before.folder_id ?? null)) {
        emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      }
      if (flagged.some((f) => f !== m.id)) emit('steno://memos', MANY_MEMOS);
      return summaryOf(m);
    },
    move_memos: (a): MemosMove => {
      const ids = bulkIds<number>(a.ids, (x) => Number.isInteger(x) && Number(x) > 0);
      // All or nothing, as the core: the destination is checked before any note moves.
      const folder = a.folderId == null ? null : findFolder(a.folderId);
      const project_id = folder ? folder.project_id : optId(a.projectId);
      const p = project_id === null ? null : projects.find((x) => x.id === project_id);
      if (project_id !== null && !p) throw 'Projet introuvable.';
      if (p?.archived) throw 'Ce projet est archivé.';
      const out: MemosMove = { moved: [], not_found: [] };
      const before = new Map(memos.map((m) => [m.id, `${m.project_id}/${m.folder_id}/${m.confidential}`]));
      quietMemos = true;
      try {
        for (const id of ids) {
          if (!memos.some((m) => m.id === id)) {
            out.not_found.push(id);
            continue;
          }
          handlers.move_memo({ id, folderId: a.folderId, projectId: a.projectId });
          out.moved.push(id);
        }
      } finally {
        quietMemos = false;
      }
      if (memos.some((m) => before.has(m.id) && before.get(m.id) !== `${m.project_id}/${m.folder_id}/${m.confidential}`)) {
        emit('steno://memos', MANY_MEMOS);
      }
      return out;
    },
    list_memo_folders: (): MemoFolderTree => {
      const folders = [...memoFolders].sort((x, y) => x.position - y.position || x.id - y.id).map(folderView);
      // « No project » always first, then each project with active notes, as the core.
      const roots: MemoFolderTree['roots'] = [{ project_id: null, notes: 0, total: 0 }];
      for (const m of memos) {
        let root = roots.find((r) => r.project_id === m.project_id);
        if (!root) roots.push((root = { project_id: m.project_id, notes: 0, total: 0 }));
        root.total += 1;
        if (m.folder_id == null) root.notes += 1;
      }
      return { folders, roots };
    },
    create_memo_folder: (a) => {
      const name = folderName(a.name);
      const parent = optId(a.parentId);
      const project = folderTargetProject(parent, optId(a.projectId));
      checkFolderProjectOpen(project);
      if (parent !== null && folderDepth(parent) >= MAX_FOLDER_DEPTH) throw `Dossiers trop imbriqués (${MAX_FOLDER_DEPTH} niveaux au plus).`;
      checkFolderNameFree(parent, project, name);
      const f = insertFolder(parent, project, name);
      emit('steno://memos', MANY_MEMOS);
      return folderView(f);
    },
    rename_memo_folder: (a) => {
      const name = folderName(a.name);
      const f = findFolder(a.id);
      checkFolderNameFree(f.parent_id, f.project_id, name, f.id);
      if (f.name !== name) {
        f.name = name;
        emit('steno://memos', MANY_MEMOS);
      }
      return folderView(f);
    },
    move_memo_folder: (a) => {
      const f = findFolder(a.id);
      const parent = optId(a.parentId);
      const sub = folderSubtree(f.id);
      if (parent !== null && sub.includes(parent)) throw 'Un dossier ne peut pas aller dans l’un de ses sous-dossiers.';
      const project = folderTargetProject(parent, optId(a.projectId));
      const projectChanges = project !== f.project_id;
      if (projectChanges) checkFolderProjectOpen(project);
      if ((parent === null ? 0 : folderDepth(parent)) + folderHeight(f.id) > MAX_FOLDER_DEPTH) {
        throw `Dossiers trop imbriqués (${MAX_FOLDER_DEPTH} niveaux au plus).`;
      }
      if (parent !== f.parent_id || projectChanges) checkFolderNameFree(parent, project, f.name, f.id);
      // Its new siblings, renumbered with it at its place.
      const order = folderSiblings(parent, project, f.id);
      const at = typeof a.position === 'number' ? Math.min(Math.max(0, Math.trunc(a.position)), order.length) : order.length;
      order.splice(at, 0, f);
      order.forEach((x, i) => (x.position = i));
      f.parent_id = parent;
      if (projectChanges) {
        // Its sub-folders and notes, trashed ones included, go with it, with the project rules.
        const inSub = new Set(sub);
        for (const x of memoFolders) if (inSub.has(x.id)) x.project_id = project;
        const secret = projectConfidential(project);
        for (const m of [...memos, ...trashedMemos.map((e) => e.memo)]) {
          if (m.folder_id == null || !inSub.has(m.folder_id)) continue;
          Object.assign(m, { project_id: project, confidential: m.confidential || secret, revision: m.revision + 1 });
        }
        if (secret) spread();
      }
      emit('steno://memos', MANY_MEMOS);
      return folderView(f);
    },
    inspect_memo_sync_folder: (a) => {
      const dir = syncDirFree(a.dir);
      // Made-up folders: those under `/home/demo/Depots` are git repositories.
      return { dir, name: dir.split('/').pop() || dir, git: dir.startsWith('/home/demo/Depots/'), notes: 12, truncated: false };
    },
    link_memo_folder: (a) => {
      const project = optId(a.projectId);
      const folder = optId(a.folderId);
      if ((project === null) === (folder === null)) throw 'Choisissez un projet ou un dossier de notes à synchroniser.';
      const owner = folder !== null ? findFolder(folder).project_id : project;
      if (owner !== null) {
        const p = projects.find((x) => x.id === owner);
        if (!p) throw 'Projet introuvable.';
        if (p.confidential) throw 'Un projet confidentiel ne peut pas être synchronisé.';
        if (p.archived) throw 'Ce projet est archivé.';
      }
      const scope = folder !== null ? new Set([...folderSubtree(folder), ...folderAncestors(folder)]) : null;
      const taken = memoSyncLinks.some((l) =>
        scope
          ? (l.folder_id !== null && scope.has(l.folder_id)) || (l.project_id !== null && l.project_id === owner)
          : l.project_id === project || (l.folder_id !== null && memoFolders.find((f) => f.id === l.folder_id)?.project_id === project),
      );
      if (taken) throw 'Ce dossier de notes est dans un projet ou un dossier déjà synchronisé, ou en contient un.';
      const dir = syncDirFree(a.dir);
      const link: MemoSyncLink = {
        id: nextSyncLinkId++, project_id: project, folder_id: folder, dir, state: 'syncing', last_sync_at: null,
        last_error: null, files: 0, conflicts: 0, withheld: 0, pending_deletions: 0, kept_by: null, waiting: false, file_errors: [],
        git: dir.startsWith('/home/demo/Depots/'), pending_wikilinks: null,
      };
      memoSyncLinks.push(link);
      emit('steno://memo-sync', clone(link));
      // The first pass, in the background.
      setTimeout(() => {
        Object.assign(link, { state: 'active', last_sync_at: iso(new Date()), files: 12 });
        emit('steno://memo-sync', clone(link));
      }, 300);
      return clone(link);
    },
    unlink_memo_folder: (a) => {
      const l = findSyncLink(a.id);
      memoSyncLinks = memoSyncLinks.filter((x) => x !== l);
      return null;
    },
    list_memo_sync_links: () => clone(memoSyncLinks),
    resume_memo_sync: (a) => {
      const l = findSyncLink(a.id);
      if (l.waiting) throw 'Vos appareils se synchronisent pour la première fois : réessayez ensuite.';
      if (l.state === 'paused_deletions' && a.deletions !== 'trash' && a.deletions !== 'restore') {
        throw 'Choisissez quoi faire des fichiers disparus.';
      }
      if (l.state === 'paused_confidential' && l.project_id !== null && projectConfidential(l.project_id)) {
        throw 'Le projet est confidentiel : rien n’est écrit dans ce dossier.';
      }
      Object.assign(l, { state: 'active', kept_by: null, pending_deletions: 0, last_sync_at: iso(new Date()) });
      emit('steno://memo-sync', clone(l));
      return clone(l);
    },
    // The mock renames no file: a test sets what waits (`setMemoSync`).
    update_renamed_wikilinks: (a) => {
      const l = findSyncLink(a.id);
      l.pending_wikilinks = null;
      emit('steno://memo-sync', clone(l));
      return clone(l);
    },
    device_sync_status: () => deviceSync().status(),
    device_sync_set_direct: (a) => deviceSync().setDirect(a.on === true),
    device_sync_new_code: (a) => deviceSync().newCode({ wifi: a.wifi === true, tailscale: a.tailscale === true }),
    device_sync_cancel_code: () => {
      deviceSync().cancelCode();
      return null;
    },
    device_sync_join: (a) => deviceSync().join(String(a.code ?? ''), a.dir == null ? null : syncDirFree(a.dir)),
    device_sync_remove_device: (a) => deviceSync().removeDevice(String(a.id ?? '')),
    device_sync_spaces: () => deviceSync().spaces(),
    // As the core: never in a folder of linked notes, nor around one.
    device_sync_set_space: (a) => deviceSync().setSpace(a.dir == null ? null : syncDirFree(a.dir)),
    device_sync_now: () => {
      deviceSync().now();
      return null;
    },
    device_sync_waiting: () => deviceSync().waiting(),
    // As many of each as the state counts, among those there are.
    device_sync_held_items: (): DeviceSyncHeldItem[] => {
      const held = deviceSync().status().held ?? { notes: 0, meetings: 0, projects: 0, folders: 0 };
      const last = (a: DeviceSyncHeldItem, b: DeviceSyncHeldItem) => Date.parse(b.at!) - Date.parse(a.at!);
      return [
        ...[
          ...memos.map((m) => ({ kind: 'note' as const, id: String(m.id), title: m.title || (m.confidential ? '' : summaryOf(m).first_line), at: m.updated_at, confidential: !!m.confidential })).sort(last).slice(0, held.notes),
          ...meetings.map((s) => s.meeting).filter((m) => m.status === 'done').map((m) => ({ kind: 'meeting' as const, id: m.id, title: m.title ?? '', at: m.started_at, confidential: !!m.confidential })).sort(last).slice(0, held.meetings),
        ].sort(last),
        ...memoFolders.slice(0, held.folders).map((f) => ({ kind: 'folder' as const, id: String(f.id), title: f.name, at: null, confidential: false })),
        ...projects.slice(0, held.projects).map((p) => ({ kind: 'project' as const, id: String(p.id), title: p.name, at: null, confidential: !!p.confidential })),
      ];
    },
    device_sync_answer_deletions: (a) => deviceSync().answerDeletions(a.delete),
    device_sync_leave: () => deviceSync().leave(),
    delete_memo_folder: (a) => {
      const f = findFolder(a.id);
      const sub = new Set(folderSubtree(f.id));
      const now = iso(new Date());
      const gone = memos.filter((m) => m.folder_id != null && sub.has(m.folder_id));
      memos = memos.filter((m) => !gone.includes(m));
      // Blank notes too, unlike `delete_memo`: they go to the trash without a folder, their proposals dropped.
      const trashed = gone.map((m) => ({
        memo: { ...m, folder_id: null, revision: m.revision + 1, rewrite: null, rewrite_pending: false, assist: null, assist_pending: false },
        deleted_at: now,
      }));
      for (const e of trashedMemos) if (e.memo.folder_id != null && sub.has(e.memo.folder_id)) e.memo.folder_id = null;
      trashedMemos = [...trashed, ...trashedMemos];
      memoFolders = memoFolders.filter((x) => !sub.has(x.id));
      emit('steno://memos', MANY_MEMOS);
      return trashed.length;
    },
    rewrite_memo: (a) => {
      const m = findMemo(a.id);
      if (!m.body.trim()) throw 'la note est vide';
      const proj = m.project_id != null ? projects.find((p) => p.id === m.project_id) : null;
      const secret = m.confidential || !!proj?.confidential;
      const quick = tierAgent('quick');
      if (secret && !localReady()) {
        throw 'note confidentielle : installez un modèle local dans Réglages → Agent IA pour la reformuler';
      }
      if (!secret && quick === 'local' && !localReady()) {
        throw 'modèle local non téléchargé : Réglages → Agent IA → Modèle local';
      }
      const agent = secret || quick === 'local' ? 'local' : quick;
      const trimmed = m.body.trim();
      const body = (trimmed ? trimmed[0].toUpperCase() + trimmed.slice(1) : '') + (trimmed && !/[.!?]$/.test(trimmed) ? '.' : '');
      m.rewrite_pending = false;
      m.rewrite = { body, base_revision: m.revision, agent, created_at: iso(new Date()) };
      emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      return clone(m);
    },
    accept_memo_rewrite: (a) => {
      const m = findMemo(a.id);
      if (!m.rewrite) throw 'aucune reformulation en attente';
      if (a.baseRevision != null && Number(a.baseRevision) !== m.revision) {
        throw { message: 'Cette note a été modifiée ailleurs.', code: 'memo_conflict' };
      }
      keepMemoVersion(m, m.rewrite.body, 'ai');
      m.body = m.rewrite.body;
      m.rewrite = null;
      m.rewrite_pending = false;
      m.updated_at = iso(new Date());
      m.revision++;
      emit('steno://memos', { id: m.id, change: 'body', memo: summaryOf(m), write_id: a.writeId == null ? null : Number(a.writeId), links_changed: false });
      return clone(m);
    },
    list_memo_versions: (a): MemoVersion[] => versionsOf(findMemo(a.id).id).map(({ body: _, ...v }) => v),
    get_memo_version: (a): MemoVersionText => {
      const v = versionsOf(findMemo(a.id).id).find((x) => x.id === Number(a.versionId));
      if (!v) throw 'Version introuvable.';
      return clone(v);
    },
    delete_memo_versions: (a): number => {
      const { id } = findMemo(a.id);
      const n = versionsOf(id).length;
      memoVersions.set(id, []);
      return n;
    },
    dismiss_memo_rewrite: (a) => {
      const m = findMemo(a.id);
      m.rewrite = null;
      m.rewrite_pending = false;
      emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      return clone(m);
    },
    assist_memo: (a) => {
      const m = findMemo(a.id);
      const proj = m.project_id != null ? projects.find((p) => p.id === m.project_id) : null;
      if (m.confidential || !!proj?.confidential) {
        throw 'note confidentielle : l’assistant IA utilise un agent distant et est désactivé sur les notes confidentielles';
      }
      const quick = tierAgent('quick');
      if (quick === 'local') {
        throw 'indisponible avec l’IA locale : choisissez un agent IA dans Réglages → Agent IA pour utiliser l’assistant sur les notes';
      }
      const selection = typeof a.selection === 'string' && a.selection.trim() ? a.selection : null;
      const original = selection ?? m.body;
      if (!original.trim()) throw 'la note est vide';
      const action = String(a.action ?? 'clarify') as MemoAssistAction;
      const created_at = iso(new Date());
      let assist: MemoAssist;
      if (action === 'link') {
        const lower = original.toLowerCase();
        const links: AssistLinkSuggestion[] = [];
        for (const p of projects) {
          if (p.confidential || p.archived) continue;
          const idx = lower.indexOf(p.name.toLowerCase());
          if (idx >= 0) {
            links.push({ quote: original.slice(idx, idx + p.name.length), kind: 'project', target: String(p.id), title: p.name });
          }
        }
        for (const mt of meetings) {
          if (mt.meeting.confidential || !mt.meeting.title) continue;
          const idx = lower.indexOf(mt.meeting.title.toLowerCase());
          if (idx >= 0) {
            links.push({ quote: original.slice(idx, idx + mt.meeting.title.length), kind: 'meeting', target: mt.meeting.id, title: mt.meeting.title });
          }
        }
        assist = { action, selection, original, links, base_revision: m.revision, agent: quick, created_at };
      } else if (action === 'extract_actions') {
        const lines = original
          .split('\n')
          .map((l) => l.replace(/^[-*•\s[\]xX]+/, '').trim())
          .filter((l) => l.length > 0);
        const actions = (lines.length ? lines.slice(0, 3) : [original.trim()]).map((text) => ({ text }));
        assist = { action, selection, original, actions, base_revision: m.revision, agent: quick, created_at };
      } else {
        const trimmed = original.trim();
        let text = trimmed;
        if (action === 'fix') {
          text = trimmed[0].toUpperCase() + trimmed.slice(1) + (/[.!?]$/.test(trimmed) ? '' : '.');
        } else if (action === 'shorten') {
          const first = trimmed.split('\n')[0] ?? trimmed;
          text = first;
        } else if (action === 'expand') {
          text = `${trimmed}\n\nPoint complémentaire à préciser avec l’équipe.`;
        } else if (action === 'structure') {
          const parts = trimmed.split('\n').filter((l) => l.trim());
          text = `## Synthèse\n\n${parts.map((l) => `- ${l.replace(/^[-*]\s*/, '')}`).join('\n')}`;
        } else if (action === 'translate') {
          const lang = String(a.targetLang ?? 'en');
          text = lang === 'fr' ? `[FR] ${trimmed}` : `[EN] ${trimmed}`;
        } else {
          text = trimmed[0].toUpperCase() + trimmed.slice(1) + (/[.!?]$/.test(trimmed) ? '' : '.');
        }
        assist = { action, selection, original, text, base_revision: m.revision, agent: quick, created_at };
      }
      m.assist_pending = false;
      m.assist = assist;
      emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      return clone(m);
    },
    dismiss_memo_assist: (a) => {
      const m = findMemo(a.id);
      m.assist = null;
      m.assist_pending = false;
      emit('steno://memos', { id: m.id, change: 'meta', memo: summaryOf(m), write_id: null, links_changed: false });
      return clone(m);
    },
    list_memo_files: (a) => {
      const m = findMemo(a.memoId);
      return memoFiles.filter((f) => f.memo_id === m.id).map(fileView);
    },
    list_awaited_files: (a) => clone(awaitedFiles.get(findMemo(a.memoId).id) ?? []),
    add_memo_file: (a) => {
      const name = memoFileName(a.name);
      const m = findMemo(a.memoId);
      const data = String(a.dataBase64 ?? '').trim();
      if (!/^[A-Za-z0-9+/]*={0,2}$/.test(data)) throw 'Contenu du fichier illisible (base64 attendu).';
      const size = base64Size(data);
      if (size > MEMO_FILE_MAX_BYTES) throw `« ${name} » dépasse 20 Mo.`;
      const image = imageType(data);
      const ext = name.includes('.') ? name.split('.').pop()!.toLowerCase() : '';
      let text = '';
      if (['txt', 'md', 'markdown', 'csv', 'json', 'log'].includes(ext)) {
        try { text = new TextDecoder().decode(Uint8Array.from(atob(data), (c) => c.charCodeAt(0))); } catch { /* no text */ }
      }
      const f: MockMemoFile = {
        id: nextMemoFileId++, memo_id: m.id, name, mime: image ?? (ext === 'pdf' ? 'application/pdf' : 'application/octet-stream'),
        size, added_at: iso(new Date()), inline: image !== null, embeds: [], data, text,
      };
      memoFiles.push(f);
      memoFileTouched(m);
      return fileView(f);
    },
    // A dropped file's path, the "Save as…" window and the default app are the app's (as `steno serve`).
    add_memo_file_path: () => null,
    save_memo_file: (a) => {
      if (!memoFiles.some((x) => x.id === Number(a.id))) throw 'Pièce jointe introuvable.';
      return null;
    },
    open_memo_file: (a) => {
      if (!memoFiles.some((x) => x.id === Number(a.id))) throw 'Pièce jointe introuvable.';
      return null;
    },
    save_memo_archive: (a) => {
      if (!memos.some((x) => x.id === Number(a.id))) throw 'Note introuvable.';
      return null;
    },
    delete_memo_file: (a) => {
      const f = memoFiles.find((x) => x.id === Number(a.id));
      if (!f) throw 'Pièce jointe introuvable.';
      memoFiles = memoFiles.filter((x) => x !== f);
      const m = memos.find((x) => x.id === f.memo_id);
      if (m) memoFileTouched(m);
      return null;
    },
    memo_files_usage: (): MemoFilesUsage => {
      const stored = new Map(memoFiles.map((f) => [f.data, f.size]));
      return { files: stored.size, bytes: [...stored.values()].reduce((n, b) => n + b, 0) };
    },
    find_link_targets: (a) => clone(findLinkTargets(a)),
    resolve_links: (a) => {
      const links = a.links;
      if (!Array.isArray(links)) throw 'argument « links » invalide';
      // As the core: the list is read (one more than the limit) before it is refused, and a
      // reference of an unknown kind, or without a text target, fails the call.
      for (const r of links.slice(0, MAX_RESOLVED_LINKS + 1) as { kind?: unknown; target?: unknown }[]) {
        if (!r || typeof r !== 'object') throw 'argument « links » invalide : référence attendue';
        if (!LINK_KINDS.includes(r.kind as LinkKind)) throw `argument « links » invalide : unknown variant \`${String(r.kind)}\``;
        if (typeof r.target !== 'string') throw 'argument « links » invalide : target attendu';
      }
      if (links.length > MAX_RESOLVED_LINKS) throw `trop de références à la fois (${MAX_RESOLVED_LINKS} au plus)`;
      return clone(links.map((r) => resolveLink(r as LinkRef)));
    },
    resolve_wikilinks: (a): (ResolvedLink | null)[] => {
      const names = a.names;
      if (!Array.isArray(names) || names.some((n) => typeof n !== 'string')) throw 'argument « names » invalide';
      if (names.length > MAX_RESOLVED_LINKS) throw `trop de liens à la fois (${MAX_RESOLVED_LINKS} au plus)`;
      const from = memos.find((m) => m.id === Number(a.memoId));
      return clone(names.map((n) => {
        const id = from ? wikilinkMeans(from, n as string) : null;
        return id === null ? null : resolveLink({ kind: 'note', target: String(id) });
      }));
    },
    list_backlinks: async (a): Promise<BacklinkPage> => {
      // Read here, not at the top: `./references` imports `./extracts`, which imports `./api`, which imports this module.
      const { formatAddress, parseAddress, scanReferences, scanWikilinks, wikilinksAsText } = await import('./references');
      const ref = { kind: a.kind as LinkKind, target: typeof a.target === 'string' ? a.target : '' };
      const parsed = parseAddress(formatAddress(ref));
      if (!parsed || parsed.kind !== ref.kind || parsed.target !== ref.target) throw 'Référence invalide.';
      const limit = Math.min(Math.max(typeof a.limit === 'number' ? a.limit : 20, 1), 100);
      const cites = backlinkScope(ref);
      // Each citing note with the reference of the scope the core would pick (the least `kind/target`).
      const found: { m: Memo; r: ScannedReference; wiki?: boolean }[] = [];
      for (const m of memos) {
        let best: ScannedReference | null = null;
        for (const r of scanReferences(m.body)) {
          if (!cites(r.ref, m)) continue;
          if (!best || `${r.ref.kind}\u001f${r.ref.target}` < `${best.ref.kind}\u001f${best.ref.target}`) best = r;
        }
        if (!best && ref.kind === 'note' && m.id !== Number(ref.target)) {
          const w = scanWikilinks(m.body).find((x) => wikilinkMeans(m, x.name) === Number(ref.target));
          if (w) found.push({ m, r: { from: w.from, to: w.to, labelFrom: w.from + 2, labelTo: w.to - 2, label: w.text, ref, embed: false }, wiki: true });
        }
        if (best) found.push({ m, r: best });
      }
      found.sort((x, y) => Date.parse(y.m.updated_at) - Date.parse(x.m.updated_at) || y.m.id - x.m.id);
      const after = a.cursor as MemoCursor | undefined;
      const kept = new Set(afterCursor(found.map((f) => f.m), after));
      const rest = found.filter((f) => kept.has(f.m));
      const page = rest.slice(0, limit);
      const last = page[page.length - 1];
      const en = settings.profile.language === 'en';
      const backlinks: Backlink[] = page.map(({ m, r, wiki }) => {
        const first = summaryOf(m).first_line.trim();
        const title = m.confidential && !m.title.trim() ? (en ? 'Confidential note' : 'Note confidentielle') : m.title.trim() || first || datedNoteTitle(m.created_at, en);
        return { memo_id: m.id, title, confidential: m.confidential, updated_at: m.updated_at, snippet: m.confidential ? '' : backlinkSnippet(m.body, r, wiki ? wikilinksAsText : undefined) };
      });
      return { backlinks, next: rest.length > limit && last ? { updated_at: last.m.updated_at, id: last.m.id } : null, total: found.length };
    },
    render_memo_copy: (a) => {
      // As the core (`export::memo_copy_body`): the references of the text on screen, read as the
      // export reads them; a file of the note keeps its reference, another one reads as gone.
      const m = findMemo(a.id);
      const en = settings.profile.language === 'en';
      let body = String(a.body);
      for (const r of [...scanFileReferences(body)].reverse()) {
        if (memoFiles.some((f) => f.id === r.fileId && f.memo_id === m.id)) continue;
        const gone = `${r.label} (${en ? 'deleted' : 'supprimé'})`.replace(/[!-/:-@[-`{-~]/g, '\\$&');
        body = body.slice(0, r.from) + gone + body.slice(r.to);
      }
      return exportBody(m, en, body, true);
    },
    export_memo: (a) => {
      const m = findMemo(a.id);
      // As the core (`export::memo_markdown`), in the interface's language.
      const en = settings.profile.language === 'en';
      // The whole first line with text (`memo_text_title`), not the 200 characters a list shows.
      let firstLine = '';
      for (let from = 0; !firstLine && from <= m.body.length; ) {
        const end = m.body.indexOf('\n', from);
        firstLine = plainLine(m.body.slice(from, end < 0 ? m.body.length : end));
        if (end < 0) break;
        from = end + 1;
      }
      const title = m.title.trim() || firstLine || datedNoteTitle(m.created_at, en);
      const info: string[] = [];
      const project = projects.find((p) => p.id === m.project_id);
      if (project) info.push(`${en ? 'Project: ' : 'Projet : '}${project.name}`);
      if (m.tags.length) info.push(sortTags(m.tags).map((t) => `#${t}`).join(' '));
      let out = `# ${title}\n\n${info.length ? `${info.join(' · ')}\n\n` : ''}${exportBody(m, en)}`;
      if (!out.endsWith('\n')) out += '\n';
      return out;
    },
    live_state: () => clone(live),
    start_meeting: (a) => {
      if (liveStore()) throw 'Une réunion est déjà en cours.';
      const start = new Date();
      // Réunion prévue dans la fenêtre ±30 min : reprise (comme le cœur).
      // A phone records the meeting its screen names.
      const due = onPhone ? meetings.find((x) => x.meeting.id === a.planned) : meetings.find((x) => x.meeting.status === 'planned' && Math.abs(new Date(x.meeting.started_at).getTime() - start.getTime()) <= 30 * 60_000);
      if (due) {
        due.meeting.status = 'live';
        due.meeting.started_at = iso(start);
        due.meeting.call_app = a.inPerson ? 'room' : live.call.active ? live.call.app : null;
        if (a.projectId) due.meeting.project_id = findProject(a.projectId).id;
        due.meeting.confidential ||= nextConfidential;
        nextConfidential = false;
        if (nextLanguage) textLanguages.set(due.meeting.id, nextLanguage);
        nextLanguage = null;
        scriptPos = 0;
        stopPrompt = null;
        lastStopped = null;
        clearTimeout(draining);
        live.state = 'listening';
        recordsFrom(0);
        cancelImportForListening();
        emitLive();
        emit('steno://meetings', null);
        return clone(due.meeting);
      }
      const id = `reunion-${start.getTime()}`;
      const meeting: Meeting = {
        id, title: (a.title as string) || (!a.inPerson && live.call.active && live.call.title) || (a.inPerson ? 'Réunion en présentiel' : 'Réunion'),
        title_source: a.title ? 'user' : !a.inPerson && live.call.active && live.call.title ? 'call_window' : null,
        started_at: iso(start), ended_at: null, status: 'live', confidential: nextConfidential,
        agent_provider: settings.agent.provider, correlation: settings.correlation.mode,
        call_app: a.inPerson ? 'room' : live.call.active ? live.call.app : null,
        project_id: a.projectId ? findProject(a.projectId).id : null,
      };
      meetings.unshift({ meeting, segments: [], speakers: [{ label: 'Moi', display_name: null }], notes: [], requests: [], reports: [], refs: [], decisions: [], actions: [], drafts: [] });
      nextConfidential = false;
      if (nextLanguage) textLanguages.set(id, nextLanguage);
      nextLanguage = null;
      if (settings.privacy.keep_meeting_audio && !meeting.confidential) keptAudio.set(id, { ...offAudio(id), state: 'on' });
      scriptPos = 0;
      stopPrompt = null;
      lastStopped = null;
      clearTimeout(draining);
      live.state = 'listening';
      recordsFrom(0);
      cancelImportForListening();
      emitLive();
      emit('steno://meetings', null);
      return clone(meeting);
    },
    resume_stopped_meeting: (a) => {
      const id = String(a.id);
      const s = meetings.find((x) => x.meeting.id === id);
      if (!s || !resumableUntil(id)) throw 'Cette réunion ne peut plus être reprise.';
      const pending = pendingReports.get(id);
      if (pending) clearTimeout(pending.timer);
      pendingReports.delete(id);
      clearTimeout(draining);
      stopPrompt = null;
      lastStopped = null;
      clearTimeout(writingHere);
      recordedHere.delete(id);
      s.meeting.status = 'live';
      s.meeting.ended_at = null;
      live.state = 'listening';
      recordsFrom(live.recorded_s ?? 0);
      cancelImportForListening();
      live.meeting = clone(s.meeting);
      emitLive();
      emit('steno://meetings', null);
      return clone(s.meeting);
    },
    take_stop_prompt: () => {
      const id = stopPrompt;
      stopPrompt = null;
      return id;
    },
    dismiss_call_end_notice: () => {
      live.call_ended = false;
      callEndHeldByPause = false;
      emitLive();
      return null;
    },
    stop_meeting: () => {
      const s = liveStore();
      if (!s) throw 'Aucune réunion en cours.';
      finishMeeting(s);
      return null;
    },
    set_mic_muted: (a) => {
      live.mic_muted = !!a.on;
      emitLive();
      return null;
    },
    set_aside: (a) => {
      // Like the core: no effect outside a meeting.
      if (!liveStore()) return null;
      live.aside = !!a.on;
      emitLive();
      return null;
    },
    set_live_language: (a) => {
      const code = (a.language as string | null) || null;
      const s = liveStore();
      if (!s) nextLanguage = code;
      else if (code) textLanguages.set(s.meeting.id, code);
      else textLanguages.delete(s.meeting.id);
      return null;
    },
    set_live_confidential: (a) => {
      const s = liveStore();
      if (!s) {
        nextConfidential = !!a.on;
        return null;
      }
      if (a.on) {
        markExtractsOf(s.meeting.id);
        dropExtracts(s.meeting.id);
      }
      s.meeting.confidential = !!a.on;
      emitLive();
      emit('steno://meetings', null);
      if (a.on) spreadAndTell();
      return null;
    },
    dictation_state: () => clone(dictation),
    start_dictation: (a) => {
      const s = liveStore();
      if (s?.meeting.call_app === 'room') throw 'Dictée indisponible pendant une réunion en personne';
      if (dictation.state === 'recording' || dictation.state === 'transcribing') throw 'une dictée est déjà en cours';
      const memoId = a.memoId == null ? null : Number(a.memoId);
      if (memoId != null && !memos.some((m) => m.id === memoId)) throw 'note introuvable';
      dictationSeq += 1;
      dictationStartedAt = Date.now();
      dictationHold = !!a.hold;
      dictationUndelivered = null;
      const memoConf = memoId != null && !!memos.find((m) => m.id === memoId)?.confidential;
      dictation = {
        id: `d-${dictationSeq}`,
        state: 'recording',
        memo_id: memoId,
        text: null,
        confidential: !!(s?.meeting.confidential || memoConf),
        error: null,
        level: -24.0,
      };
      emitDictation();
      return clone(dictation);
    },
    stop_dictation: () => {
      if (dictation.state !== 'recording') return null;
      if (dictationHold && Date.now() - dictationStartedAt < 400) {
        dictation = { id: null, state: 'idle', memo_id: null, text: null, confidential: false, error: null, level: null };
        emitDictation();
        return null;
      }
      const id = dictation.id;
      const memoId = dictation.memo_id;
      const conf = dictation.confidential;
      dictation = { id, state: 'transcribing', memo_id: memoId, text: null, confidential: conf, error: null, level: null };
      emitDictation();
      const text = 'Relire le devis Hublot demain matin.';
      if (memoId == null) {
        const s = liveStore();
        const now = iso(new Date());
        const created: Memo = {
          id: nextMemoId++,
          title: '',
          body: text,
          project_id: s?.meeting.project_id ?? null,
          confidential: !!(s?.meeting.confidential),
          source: 'dictated',
          tags: [],
          created_at: now,
          updated_at: now,
          revision: 1,
        };
        memos.unshift(created);
        emit('steno://memos', { id: created.id, change: 'body', memo: summaryOf(created), write_id: null, links_changed: false });
        dictation = {
          id,
          state: 'done',
          memo_id: created.id,
          text: created.confidential ? null : text,
          confidential: created.confidential,
          error: null,
          level: null,
        };
      } else {
        dictation = { id, state: 'done', memo_id: memoId, text, confidential: conf, error: null, level: null };
        if (id) dictationUndelivered = { id, memoId, text };
      }
      emitDictation();
      return null;
    },
    cancel_dictation: () => {
      dictation = { id: null, state: 'idle', memo_id: null, text: null, confidential: false, error: null, level: null };
      emitDictation();
      return null;
    },
    hand_over_dictation: (a) => {
      const id = String(a.id ?? '');
      if (dictation.id === id && dictation.state === 'recording' && dictation.memo_id != null) {
        appendDictation(id, dictation.memo_id, 'Relire le devis Hublot demain matin.');
      } else if (dictationUndelivered?.id === id) {
        const { memoId, text } = dictationUndelivered;
        dictationUndelivered = null;
        appendDictation(id, memoId, text);
      }
      return null;
    },
    ask: (a) => {
      // Notes, « annule » et « arrête l'écoute » restent possibles : seules les questions vont à l'agent.
      if (!/^(note|retiens|ajoute|annule|arrete)/.test(fold(String(a.query ?? '').trim()))) requireAgentFeatures();
      return createRequest(a.query as string, (a.meetingId as string) ?? null, 'text');
    },
    ask_history: (a) => {
      requireAgentFeatures();
      if (a.projectId && findProject(a.projectId).confidential) throw 'Projet confidentiel : aucun appel IA.';
      const r = createRequest(a.query as string, null, 'text', 'history');
      if (a.projectId) {
        const stored = historyRequests.find((x) => x.id === r.id);
        if (stored) stored.project_id = Number(a.projectId);
        r.project_id = Number(a.projectId);
      }
      return r;
    },
    cancel_request: (a) => {
      const r = allRequests().find((x) => x.id === a.id);
      if (r && (r.status === 'queued' || r.status === 'running')) {
        r.status = 'cancelled';
        r.finished_at = iso(new Date());
        emit('steno://request', r);
        emitLive();
        if (r.asked_about) countElsewhere(r.asked_about);
      }
      return null;
    },
    // As the core: no aside, nothing of a confidential meeting or project; newest first, and the
    // next page starts after the request `before`.
    recent_requests: (a) => {
      const meetingOf = (r: Request) => meetings.find((m) => m.meeting.id === r.meeting_id)?.meeting;
      const project = a.projectId ? Number(a.projectId) : null;
      const list = allRequests()
        .filter((r) => r.origin !== 'hotkey' && !meetingOf(r)?.confidential && !projectConfidential(r.project_id))
        .filter((r) => !project || r.project_id === project || meetingOf(r)?.project_id === project)
        .sort((x, y) => y.created_at.localeCompare(x.created_at));
      const from = a.before ? list.findIndex((r) => r.id === a.before) + 1 : 0;
      return clone(a.before && !from ? [] : list.slice(from, from + ((a.limit as number) ?? 5)));
    },
    list_meetings: (a) => {
      const f = (a.filter ?? {}) as MeetingFilter;
      let list = meetings.slice();
      if (f.query?.trim()) list = list.filter((s) => matches(s, f.query!.trim()));
      if (f.from) list = list.filter((s) => s.meeting.started_at.slice(0, 10) >= f.from!);
      if (f.to) list = list.filter((s) => s.meeting.started_at.slice(0, 10) <= f.to!);
      if (f.correlated !== undefined) list = list.filter((s) => !!s.reports.at(-1)?.correlated === f.correlated);
      if (f.openActions) list = list.filter((s) => s.actions.some((x) => x.status === 'open'));
      if (f.planned !== undefined) list = list.filter((s) => (s.meeting.status === 'planned') === f.planned);
      if (f.projectId) list = list.filter((s) => s.meeting.project_id === f.projectId);
      else if (f.noProject) list = list.filter((s) => !s.meeting.project_id);
      const tag = cleanTag(f.tag ?? '');
      if (tag) list = list.filter((s) => (s.tags ?? []).some((t) => tagKey(t) === tagKey(tag)));
      // Like the core: newest first, ties by id, so the pages asked with `offset` do not overlap.
      list.sort((x, y) => y.meeting.started_at.localeCompare(x.meeting.started_at) || y.meeting.id.localeCompare(x.meeting.id));
      const off = f.offset ?? 0;
      return list.slice(off, off + (f.limit ?? 200)).map((s) => summary(s, f.query?.trim()));
    },
    get_meeting: (a) => {
      const s = find(a.id as string);
      const detail: MeetingDetail = {
        meeting: s.meeting, speakers: s.speakers, notes: s.notes, requests: s.requests,
        report: s.reports.at(-1) ?? null,
        ...(correctedReport(s) ? { corrected_report: correctedReport(s) } : {}),
        ...(s.reports.length ? { translations: translations.of(s.meeting.id, summaryText(s), cannotTranslate(s)) } : {}),
        ...(s.meeting.status !== 'live' && saidOf(s).length
          ? { transcript_translations: transcriptTranslations.of(s.meeting.id, saidOf(s), cannotTranslate(s)) }
          : {}),
        report_versions: s.reports.map((r) => ({ version: r.version, generated_at: r.generated_at, correlated: r.correlated, edited: r.edited })),
        // As the core sends them: a meeting's own actions carry neither its title nor the name of their owner.
        refs: s.refs, decisions: s.decisions, actions: s.actions, drafts: s.drafts,
        ...(imports.has(s.meeting.id) ? { import: imports.get(s.meeting.id) } : {}),
        ...(origins.has(s.meeting.id) ? { origin: origins.get(s.meeting.id) } : {}),
        ...(s.tags?.length ? { tags: sortTags(s.tags) } : {}),
        ...(() => {
          const people = meetingPeople(s.meeting.id);
          return people.length ? { people } : {};
        })(),
        ...(notePoints(s).length ? { point_states: notePoints(s) } : {}),
        ...(() => {
          const said = s.meeting.confidential ? [] : meetings.flatMap((o) => o.actions.map(actionWithMeeting)).filter((x) => x.status === 'open' && x.said_done?.meeting_id === s.meeting.id);
          return said.length ? { actions_said_done: said } : {};
        })(),
      };
      return clone(detail);
    },
    get_transcript: (a) => clone(find(a.id as string).segments.filter((x) => a.includePrivate || !x.private)),
    get_report_version: (a) => {
      const r = find(a.id as string).reports.find((x) => x.version === a.version);
      if (!r) throw 'Version introuvable.';
      return clone(r);
    },
    edit_report: (a) => {
      const s = find(a.id as string);
      const current = s.reports.at(-1);
      if (!current) throw 'Pas encore de compte rendu à modifier.';
      const markdown = String(a.markdown);
      if (!markdown.trim()) throw 'Le compte rendu est vide.';
      if (markdown !== current.markdown) {
        s.reports.push({ ...current, markdown, generated_at: iso(new Date()), version: s.reports.length + 1, edited: true });
        emit('steno://report', { meeting_id: s.meeting.id, version: s.reports.length });
      }
      return clone(s.reports.at(-1) ?? current);
    },
    restore_report_version: (a) => {
      const s = find(a.id as string);
      const old = s.reports.find((x) => x.version === a.version);
      if (!old) throw 'Version introuvable.';
      const current = s.reports.at(-1) ?? old;
      if (old.markdown !== current.markdown) {
        s.reports.push({ ...old, version: s.reports.length + 1 });
        emit('steno://report', { meeting_id: s.meeting.id, version: s.reports.length });
      }
      return clone(s.reports.at(-1) ?? old);
    },
    rename_meeting: (a) => {
      const s = find(a.id as string);
      s.meeting.title = String(a.title);
      s.meeting.title_source = 'user';
      emit('steno://meetings', null);
      emitLive();
      return null;
    },
    set_meeting_tags: (a) => {
      const s = find(a.id as string);
      const tags = typedTags(a.tags);
      if (tags.length > 30) throw 'Trop d’étiquettes sur une réunion (plus de 30).';
      const before = s.tags;
      s.tags = [];
      try {
        addTags(s, tags);
      } catch (e) {
        s.tags = before;
        throw e;
      }
      emit('steno://meetings', null);
      return sortTags(s.tags);
    },
    tag_meetings: (a) => {
      const ids = bulkIds<string>(a.ids, (x) => typeof x === 'string' && /^[A-Za-z0-9_-]{1,128}$/.test(x));
      const remove = typedTags(a.remove).map(tagKey);
      const add = typedTags(a.add).filter((t) => !remove.includes(tagKey(t)));
      const stores = ids.map((id) => meetings.find((m) => m.meeting.id === id)).filter((m): m is MeetingStore => !!m);
      if (stores.some((m) => (m.tags ?? []).filter((t) => !remove.includes(tagKey(t))).length + add.filter((t) => !(m.tags ?? []).some((o) => tagKey(o) === tagKey(t))).length > 30))
        throw 'Trop d’étiquettes sur une réunion (plus de 30).';
      let changed = 0;
      for (const m of stores) {
        const before = m.tags?.length ?? 0;
        m.tags = (m.tags ?? []).filter((t) => !remove.includes(tagKey(t)));
        if (addTags(m, add) || m.tags.length !== before) changed++;
      }
      if (changed) emit('steno://meetings', null);
      return changed;
    },
    list_tags: () => {
      const counts = new Map<string, TagCount>();
      for (const m of meetings) for (const t of m.tags ?? []) {
        const c = counts.get(tagKey(t)) ?? { tag: t, meetings: 0, memos: 0 };
        c.meetings++;
        counts.set(tagKey(t), c);
      }
      for (const m of memos) for (const t of m.tags) {
        const c = counts.get(tagKey(t)) ?? { tag: t, meetings: 0, memos: 0 };
        c.memos++;
        counts.set(tagKey(t), c);
      }
      const order = sortTags([...counts.values()].map((c) => c.tag));
      return order.map((t) => counts.get(tagKey(t))!);
    },
    get_person: (a) => personPage(personGiven(a.key)),
    find_people: (a) => {
      const q = personKey(personGiven(a.query));
      if (!q) return [];
      const seen = namesSeen();
      const roots: string[] = [];
      for (const s of seen) if (!roots.includes(personRoot(s.key))) roots.push(personRoot(s.key));
      const out: PersonSummary[] = [];
      for (const r of roots) {
        const f = personFound(r, seen);
        if (![...f.forms.keys()].some((k) => k.includes(q))) continue;
        const last = seen.find((s) => personRoot(s.key) === r)!.m.meeting.started_at;
        out.push({ key: r, name: f.name, meetings: f.met.size, last_met: last });
      }
      return out.slice(0, 20);
    },
    merge_people: (a) => {
      const [k, o] = [personKey(personGiven(a.key)), personKey(personGiven(a.other))];
      const seen = namesSeen();
      const [keep, other] = [personRoot(k), personRoot(o)];
      if (!k || !o || !personFound(keep, seen).met.size || !personFound(other, seen).met.size) throw 'Personne introuvable.';
      if (keep === other) throw 'C’est déjà la même personne.';
      for (const [name, root] of personMerges) if (root === other) personMerges.set(name, keep);
      personMerges.delete(keep);
      personMerges.set(other, keep);
      emit('steno://meetings', null);
      return personPage(keep)!;
    },
    separate_person: (a) => {
      const done = personMerges.delete(personKey(personGiven(a.key)));
      if (done) emit('steno://meetings', null);
      return done;
    },
    set_confidential: (a) => {
      const m = find(a.id as string).meeting;
      if (!a.on && m.project_id && findProject(m.project_id).confidential) throw 'Le projet de cette réunion est confidentiel.';
      if (a.on) withdrawn(find(a.id as string));
      if (a.on) markExtractsOf(m.id);
      if (a.on) dropExtracts(m.id);
      if (a.on) {
        const store = find(a.id as string);
        store.suggestions = [];
        if (!m.confidential) store.chapters = [];
      }
      m.confidential = !!a.on;
      // D-001: ended without a summary, the local AI writes it.
      const store = find(a.id as string);
      if (a.on && settings.report.auto_summary && confidentialSummary() && !store.reports.length && (m.status === 'ended' || m.status === 'done')) scheduleReport(store, Date.now() + 1000);
      emit('steno://meetings', null);
      // As the core (`settle`): the notes citing it, or what it holds, become confidential.
      if (a.on) spreadAndTell();
      return null;
    },
    get_meeting_audio: (a) => audioOf(String(a.id)),
    set_keep_audio: (a) => {
      const id = String(a.id);
      const s = find(id);
      if (a.on) {
        if (s.meeting.confidential) throw 'L’audio d’une réunion confidentielle n’est jamais conservé.';
        const ended = s.meeting.status !== 'live' && s.meeting.status !== 'planned';
        if (ended && audioOf(id).state === 'off') throw 'L’enregistrement de cette réunion n’est plus disponible.';
        if (!ended && !keptAudio.has(id)) keptAudio.set(id, { ...offAudio(id), state: 'on' });
      } else keptAudio.delete(id);
      emitLive();
      emit('steno://meetings', null);
      return audioOf(id);
    },
    delete_meeting: (a) => {
      // Like the core: the meeting being listened to is never deleted (listening never stops on its own).
      if (find(a.id as string).meeting.status === 'live') throw 'Arrêtez l’écoute avant de supprimer cette réunion.';
      withdrawn(find(a.id as string));
      keptAudio.delete(String(a.id));
      dropExtracts(a.id as string);
      meetings = meetings.filter((m) => m.meeting.id !== a.id);
      emit('steno://meetings', null);
      emitLive();
      return null;
    },
    trash_meeting: (a): MeetingDeletion => {
      const trashed = trashMeeting(String(a.id));
      emit('steno://meetings', null);
      emitLive();
      return { trashed };
    },
    trash_meetings: (a) => {
      const out = bulkMeetings(a.ids, false);
      for (const id of out.deleted) trashMeeting(id);
      if (out.deleted.length) {
        emit('steno://meetings', null);
        emitLive();
      }
      return out;
    },
    list_trashed_meetings: (a): MeetingTrashPage => {
      const limit = Math.min(Math.max(Number(a.limit ?? 50), 1), 200);
      const offset = Math.max(Number(a.offset ?? 0), 0);
      const page = trashedMeetings.slice(offset, offset + limit);
      return { meetings: page.map((t) => ({ ...t.store.meeting, deleted_at: t.deleted_at })), total: trashedMeetings.length };
    },
    restore_meeting: (a) => {
      const id = String(a.id);
      if (!restoreMeetings([id]).restored.length) throw 'réunion introuvable';
      return { ...find(id).meeting };
    },
    restore_meetings: (a) => restoreMeetings(bulkIds<string>(a.ids, (x) => typeof x === 'string')),
    permanently_delete_meeting: (a) => {
      if (!trashedMeetings.some((t) => t.store.meeting.id === a.id)) throw 'réunion introuvable';
      purgeMeetings([String(a.id)]);
      return null;
    },
    empty_meeting_trash: () => purgeMeetings(trashedMeetings.map((t) => t.store.meeting.id)),
    preview_delete_meetings: (a) => bulkMeetings(a.ids, false),
    delete_meetings: (a) => bulkMeetings(a.ids, true),
    meeting_voices: (a) => voices.meetingVoices(a.meetingId as string),
    refuse_voice: (a) => {
      voices.refuse(a.meetingId as string);
      return null;
    },
    list_remembered_voices: () => voices.list(),
    forget_voice: (a) => {
      voices.forget(String(a.id));
      return null;
    },
    forget_all_voices: () => {
      voices.forgetAll();
      return null;
    },
    rename_speaker: (a) => {
      const s = find(a.meetingId as string);
      const sp = s.speakers.find((x) => x.label === a.label);
      const name = String(a.displayName).trim() || null;
      if (sp) sp.display_name = name;
      else s.speakers.push({ label: String(a.label), display_name: name });
      voices.named(a.meetingId as string, String(a.label), name ?? '', a.rememberVoice === true);
      return null;
    },
    add_note: (a) => {
      const s = find(a.meetingId as string);
      const text = String(a.text).trim();
      if (!text) throw 'La note est vide.';
      return clone((typeof a.before === 'number' ? noteBefore(s, text, a.before) : null) ?? liveNote(s, text, 'text'));
    },
    mark_moment: (a) => {
      const s = a.meetingId ? find(a.meetingId as string) : liveStore();
      if (!s || s.meeting.status !== 'live') throw 'Aucune réunion en cours pour cette note.';
      return clone(liveNote(s, '', 'mark'));
    },
    update_note: (a) => {
      for (const s of meetings) {
        const n = s.notes.find((x) => x.id === a.id);
        if (n) n.text = String(a.text);
      }
      return null;
    },
    restore_note: (a) => {
      const s = find(String(a.meetingId));
      const listening = s.meeting.status === 'live';
      const n: Note = {
        id: nextIds.note(),
        meeting_id: s.meeting.id,
        // One in UTC is kept in the time of here.
        ts: /z$/i.test(String(a.ts)) ? iso(new Date(String(a.ts))) : String(a.ts),
        text: String(a.text),
        source: a.source === 'voice' || a.source === 'shared' ? a.source : 'user',
        at_s: typeof a.atS === 'number' ? a.atS : null,
        kind: a.kind === 'mark' ? 'mark' : 'text',
        // Never less private than asked: restored during an aside, it is private.
        private: !!a.private || (listening && live.aside),
      };
      s.notes.push(n);
      s.notes.sort(byStart);
      emit('steno://notes', { meeting_id: s.meeting.id });
      return clone(n);
    },
    delete_note: (a) => {
      for (const s of meetings) {
        if (!s.notes.some((x) => x.id === a.id)) continue;
        s.notes = s.notes.filter((x) => x.id !== a.id);
        emit('steno://notes', { meeting_id: s.meeting.id });
      }
      return null;
    },
    set_point_state: (a) => {
      const s = meetings.find((x) => x.notes.some((n) => n.id === a.noteId));
      const note = s?.notes.find((n) => n.id === a.noteId);
      const point = s && plannedPoints(s.notes, s.meeting).find((p) => p.noteId === a.noteId);
      if (!s || !note || !point) throw 'Cette ligne n’est pas un point à aborder.';
      if (point.ticked && a.state !== 'covered') {
        note.text = note.text.replace(/\[[xX]\]/, '[ ]');
        emit('steno://notes', { meeting_id: s.meeting.id });
      }
      Object.assign(pointOf(note.id), { state: a.state as PointState, by: 'user' });
      emit('steno://meetings', null);
      return null;
    },
    carry_points: (a) => {
      const from = find(String(a.meetingId));
      const to = find(String(a.targetId));
      if (to.meeting.status !== 'planned' || to === from) throw 'Cette réunion n’est pas une réunion prévue.';
      if (from.meeting.confidential && !to.meeting.confidential) throw 'Les points d’une réunion confidentielle ne se reportent que vers une réunion confidentielle.';
      const kept = new Map(notePoints(from).map((p) => [p.note_id, p]));
      const carried = plannedPoints(from.notes, from.meeting).filter((p) => canCarry(p, kept.get(p.noteId))).map((p) => {
        const add = (text: string) => {
          const n: Note = { id: nextIds.note(), meeting_id: to.meeting.id, ts: iso(new Date()), text, source: 'user', at_s: null, kind: 'text', private: false };
          to.notes.push(n);
          return n.id;
        };
        const copy_id = add(`- [ ] ${p.text}`);
        const detail_ids = p.details.map((l) => add(/^\s/.test(l) ? l : `  ${l}`));
        pointOf(p.noteId).carried_to = to.meeting.id;
        return { note_id: p.noteId, copy_id, detail_ids };
      });
      if (carried.length) {
        emit('steno://notes', { meeting_id: to.meeting.id });
        emit('steno://meetings', null);
      }
      return carried;
    },
    undo_carry_points: (a) => {
      for (const c of a.carried as CarriedPoint[]) {
        const p = pointStates.get(c.note_id);
        const to = meetings.find((x) => x.meeting.id === p?.carried_to);
        if (!p?.carried_to) continue;
        p.carried_to = null;
        if (!to) continue;
        to.notes = to.notes.filter((n) => n.id !== c.copy_id && !c.detail_ids.includes(n.id));
        emit('steno://notes', { meeting_id: to.meeting.id });
      }
      emit('steno://meetings', null);
      return null;
    },
    list_extracts: (a) =>
      extracts
        .map((x) => extractView(x))
        .filter((e): e is Extract => !!e && (!a.meetingId || e.meeting_id === a.meetingId) && (!a.projectId || e.project_id === Number(a.projectId)))
        .sort((p, q) => q.meeting_started_at.localeCompare(p.meeting_started_at) || (p.t0 ?? 0) - (q.t0 ?? 0) || p.id - q.id),
    get_extract: (a) => {
      const found = extracts.find((e) => e.id === Number(a.id));
      return found ? extractView(found) : null;
    },
    create_extract: (a) => {
      const s = find(a.meetingId as string);
      if (s.meeting.confidential) throw 'Réunion confidentielle : pas d’extrait.';
      let title = extractTitle(a.title);
      let ids = Array.isArray(a.segmentIds) ? [...new Set((a.segmentIds as unknown[]).map(Number))] : [];
      if (a.noteId != null) {
        const n = s.notes.find((x) => x.id === Number(a.noteId));
        if (!n) throw 'Moment marqué introuvable.';
        if (n.kind !== 'mark' || n.private) throw 'Seul un moment marqué hors aparté peut devenir un extrait.';
        if (n.at_s == null) throw 'Ce moment marqué n’a pas d’heure dans la transcription.';
        const at = n.at_s;
        title ??= extractTitle(n.text);
        ids = s.segments.filter((x) => !x.private && !x.is_echo && (x.t1 ?? x.t0 ?? -1e9) >= at - 30 && (x.t0 ?? -1e9) <= at + 30).map((x) => x.id);
        if (!ids.length) throw 'Aucune phrase transcrite autour de ce moment.';
      }
      if (!ids.length) throw 'Choisissez au moins une phrase pour l’extrait.';
      const segs = ids.map((id) => s.segments.find((x) => x.id === id));
      if (segs.some((x) => !x)) throw 'Phrase introuvable dans cette réunion.';
      if (segs.some((x) => x!.private)) throw 'Une phrase dite en aparté ne va jamais dans un extrait.';
      if (segs.some((x) => x!.is_echo)) throw 'Un écho ne va pas dans un extrait.';
      const starts = segs.map((x) => x!.t0).filter((t): t is number => t != null);
      const ends = segs.map((x) => x!.t1 ?? x!.t0).filter((t): t is number => t != null);
      const now = iso(new Date());
      const x: MockExtract = {
        id: nextExtractId++, meeting_id: s.meeting.id, segment_ids: ids, t0: starts.length ? Math.min(...starts) : null,
        t1: ends.length ? Math.max(...ends) : null, title, created_at: now, updated_at: now,
      };
      extracts.push(x);
      emit('steno://meetings', null);
      return extractView(x)!;
    },
    rename_extract: (a) => {
      const { x } = findExtract(a.id);
      x.title = extractTitle(a.title);
      x.updated_at = iso(new Date());
      return extractView(x)!;
    },
    delete_extract: (a) => {
      findExtract(a.id);
      extracts = extracts.filter((e) => e.id !== Number(a.id));
      emit('steno://meetings', null);
      return null;
    },
    list_chapters: (a) => chaptersOf(find(String(a.meetingId))),
    list_extract_suggestions: (a) => {
      const s = find(String(a.meetingId));
      return (s.suggestions ?? []).map((x) => suggestionView(s, x)).filter((v): v is ExtractSuggestion => !!v).sort((p, q) => (p.t0 ?? 0) - (q.t0 ?? 0));
    },
    keep_extract_suggestion: (a) => {
      const { s, x } = findSuggestion(a.id);
      if (s.meeting.confidential) throw 'Réunion confidentielle : pas d’extrait.';
      const view = suggestionView(s, x);
      if (!view) throw 'Ce passage n’est plus dans la transcription.';
      const now = iso(new Date());
      const kept: MockExtract = {
        id: nextExtractId++, meeting_id: s.meeting.id, segment_ids: view.sentences.map((y) => y.segment_id), t0: view.t0, t1: view.t1,
        title: extractTitle(a.title) ?? x.title, created_at: now, updated_at: now,
      };
      extracts.push(kept);
      s.suggestions = (s.suggestions ?? []).filter((y) => y.id !== x.id);
      emit('steno://meetings', null);
      return extractView(kept)!;
    },
    dismiss_extract_suggestion: (a) => {
      const { s, x } = findSuggestion(a.id);
      s.suggestions = (s.suggestions ?? []).filter((y) => y.id !== x.id);
      emit('steno://meetings', null);
      return null;
    },
    export_extract: (a) => {
      const { view } = findExtract(a.id);
      const en = settings.profile.language === 'en';
      const context = extractContext(view, en);
      const clock = (t: number | null) => {
        const s = Math.floor(t ?? 0);
        return `${String(Math.floor(s / 60)).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;
      };
      const lines = view.sentences.map((x) => `[${clock(x.t0)}] ${x.display_name ?? x.speaker}${en ? ': ' : ' : '}${x.text}`);
      if (a.format === 'markdown') return `## ${view.title ?? (en ? 'Extract' : 'Extrait')}\n\n_${context}_\n\n${lines.map((l) => `> ${l}  `).join('\n')}\n`;
      return `${view.title ? `${view.title}\n` : ''}${context}\n\n${lines.join('\n')}\n`;
    },
    save_extract: () => null,
    // The fake backend writes JSON instead of a zip, as for a meeting file: a meeting of its own
    // holding only the extract's sentences.
    export_extract_file: async (a) => {
      if (typeof a.password === 'string') checkPassword(a.password);
      const { view } = findExtract(a.id);
      const s = find(view.meeting_id);
      if (!view.sentences.length) throw 'Ce passage n’est plus dans la transcription.';
      const file = mockMeetingFile(s, true, new Date().toISOString());
      const ids = view.sentences.map((x) => x.segment_id);
      const data = utf8Base64(JSON.stringify({
        ...file, share_id: `share-extract-${view.id}`, report: null, decisions: [], actions: [], refs: [],
        meeting: { ...file.meeting, title: `${s.meeting.title ?? 'Réunion'} — ${view.title ?? 'extrait'}` },
        segments: file.segments.filter((x) => ids.includes(x.id)),
      }));
      return typeof a.password === 'string' ? lockStenoFile(data, a.password) : data;
    },
    save_extract_file: () => null,
    // As the core: refused without kept audio, for a confidential meeting, and when no sentence of the
    // extract has audio. The fake backend writes nothing: it answers the name the app would propose.
    save_extract_audio: (a) => {
      const { view } = findExtract(a.id);
      const s = find(view.meeting_id);
      if (s.meeting.confidential) throw 'Réunion confidentielle : pas d’audio d’extrait.';
      const audio = audioOf(view.meeting_id);
      if (audio.state !== 'kept') throw 'L’audio de cette réunion n’est pas conservé sur cet ordinateur.';
      if (!view.sentences.length) throw 'Ce passage n’est plus dans la transcription.';
      if (view.sentences.every((x) => audio.no_audio.includes(x.segment_id))) throw 'Aucune phrase de cet extrait n’a d’audio sur cet ordinateur.';
      return `${view.meeting_started_at.slice(0, 10)}-extrait-${view.id}.wav`;
    },
    regenerate_report: (a) => {
      const s = find(a.id as string);
      if (s.meeting.confidential && !confidentialSummary()) throw 'Réunion confidentielle : aucun compte rendu n’est généré.';
      if (quotaWaits.has(s.meeting.id)) {
        retryAfterQuota(s, Date.now() + 800);
        return null;
      }
      if (runningJobs.get(s.meeting.id)?.has('report')) throw 'Un compte rendu est déjà en cours de rédaction.';
      const prevStatus = s.meeting.status;
      s.meeting.status = 'processing';
      jobRuns(s.meeting.id, 'report', true);
      emit('steno://meetings', null);
      const write = () => {
        // As the core: a summary asked for before the text is written comes after it.
        if ((recordedHere.get(s.meeting.id)?.text ?? 'written') !== 'written') return void setTimeout(write, 500);
        jobRuns(s.meeting.id, 'report', false);
        const last = s.reports.at(-1);
        const md = last ? last.markdown.split('\n## Liens avec le code')[0] : `# ${s.meeting.title}\n\n## En bref\n- Compte rendu régénéré.`;
        s.reports.push({ meeting_id: s.meeting.id, markdown: md, generated_at: iso(new Date()), provider: s.meeting.confidential ? 'local' : settings.agent.provider, model: settings.agent.models.summary || null, correlated: false, edited: false, version: s.reports.length + 1 });
        s.meeting.status = prevStatus === 'processing' ? 'done' : prevStatus === 'ended' ? 'done' : prevStatus;
        summaryPoints(s);
        emit('steno://report', { meeting_id: s.meeting.id, version: s.reports.length });
        emit('steno://meetings', null);
      };
      setTimeout(write, 2500);
      return null;
    },
    correlate: (a) => {
      requireAgentFeatures();
      const s = find(a.id as string);
      if (s.meeting.confidential) throw 'Vérification avec le code et les outils impossible : réunion confidentielle : aucun appel IA';
      if (s.meeting.correlation === 'off') throw 'Vérification avec le code et les outils impossible : la vérification avec le code et les outils est désactivée';
      const last = s.reports.at(-1);
      if (!last) throw 'aucun compte rendu à vérifier avec le code';
      if (runningJobs.get(s.meeting.id)?.has('correlate')) throw 'une vérification avec le code et les outils est déjà en cours';
      jobRuns(s.meeting.id, 'correlate', true);
      emit('steno://meetings', null);
      setTimeout(() => {
        jobRuns(s.meeting.id, 'correlate', false);
        const base = last.markdown.split('\n## Liens avec le code')[0];
        s.reports.push({ ...last, markdown: `${base}\n\n## Liens avec le code et les outils\n- Rien de contradictoire trouvé dans les dépôts cochés.\n- Tickets cités vérifiés dans Jira.`, generated_at: iso(new Date()), correlated: true, version: s.reports.length + 1 });
        emit('steno://report', { meeting_id: s.meeting.id, version: s.reports.length });
        emit('steno://meetings', null);
      }, 3000);
      return null;
    },
    transcript_translation_plan: (a) => {
      const s = find(a.meetingId as string);
      const reason = cannotTranslate(s);
      if (reason) throw reason;
      const have = new Set(transcriptTranslations.done(s.meeting.id, String(a.language), saidOf(s)).map((x) => x.segment_id));
      const missing = saidOf(s).filter((x) => !have.has(x.id));
      if (!missing.length) throw 'La transcription est déjà traduite dans cette langue.';
      const local = meetingConfidential(s);
      const bytes = missing.reduce((n, x) => n + x.text.length + 6, 0);
      return { sentences: missing.length, requests: Math.ceil(bytes / (local ? 6000 : 12000)), agent: local ? 'local' : tierAgent('summary') };
    },
    translate_transcript: (a) => {
      const s = find(a.meetingId as string);
      const reason = cannotTranslate(s);
      if (reason) throw reason;
      const agent = meetingConfidential(s) ? 'local' : tierAgent('summary');
      transcriptTranslations.start(s.meeting.id, () => saidOf(s), String(a.language), agent);
      return null;
    },
    transcript_translation: (a) => {
      const s = find(a.meetingId as string);
      const sentences = transcriptTranslations.done(s.meeting.id, String(a.language), saidOf(s));
      if (!sentences.length) throw 'Aucune traduction dans cette langue.';
      return sentences;
    },
    cancel_transcript_translation: (a) => {
      transcriptTranslations.cancel(a.meetingId as string);
      return null;
    },
    delete_transcript_translation: (a) => {
      transcriptTranslations.remove(a.meetingId as string, String(a.language));
      return null;
    },
    translate_report: (a) => {
      const s = find(a.meetingId as string);
      if (!s.reports.length) throw 'Pas encore de compte rendu à traduire.';
      const reason = cannotTranslate(s);
      if (reason) throw reason;
      const agent = meetingConfidential(s) ? 'local' : tierAgent('summary');
      translations.start(s.meeting.id, summaryText(s), String(a.language), agent);
      return null;
    },
    report_translation: (a) => translations.text(a.meetingId as string, String(a.language)),
    cancel_report_translation: (a) => {
      translations.cancel(a.meetingId as string);
      return null;
    },
    delete_report_translation: (a) => {
      translations.remove(a.meetingId as string, String(a.language));
      return null;
    },
    export_meeting: (a) => {
      const s = find(a.id as string);
      const transcript = a.format === 'txt' || a.format === 'srt' || a.format === 'vtt';
      const other = new Map(
        transcript && a.language ? transcriptTranslations.done(s.meeting.id, String(a.language), saidOf(s)).map((x) => [x.segment_id, x.text]) : [],
      );
      const report = a.language && !transcript
        ? translations.text(s.meeting.id, String(a.language))
        : s.reports.at(-1)?.markdown ?? `# ${s.meeting.title ?? s.meeting.id}`;
      // A Word file travels in base64; the fake one is not a real document.
      if (a.format === 'docx') return utf8Base64(report);
      const segs = s.segments.filter((x) => !x.private && !x.is_echo).map((x) => ({ ...x, text: other.get(x.id) ?? x.text }));
      const who = (l: string) => s.speakers.find((p) => p.label === l)?.display_name ?? l;
      const st = (t: number, sep: string) => {
        const ms = Math.round(Math.max(0, t) * 1000);
        const p = (n: number, w = 2) => String(n).padStart(w, '0');
        return `${p(Math.floor(ms / 3600000))}:${p(Math.floor(ms / 60000) % 60)}:${p(Math.floor(ms / 1000) % 60)}${sep}${p(ms % 1000, 3)}`;
      };
      if (a.format === 'txt') return `${s.meeting.title ?? 'Réunion'}\n\n${segs.map((x) => `[${x.ts.slice(11, 19)}] ${who(x.speaker)} : ${x.text}`).join('\n')}\n`;
      if (a.format === 'srt') return segs.map((x, i) => `${i + 1}\n${st(x.t0 ?? 0, ',')} --> ${st(x.t1 ?? (x.t0 ?? 0) + 2, ',')}\n${who(x.speaker)} : ${x.text}\n`).join('\n');
      if (a.format === 'vtt') return `WEBVTT\n\n${segs.map((x) => `${st(x.t0 ?? 0, '.')} --> ${st(x.t1 ?? (x.t0 ?? 0) + 2, '.')}\n<v ${who(x.speaker)}>${x.text}\n`).join('\n')}`;
      const tr = segs.map((x) => `- **${who(x.speaker)}** (${x.ts.slice(11, 19)}) : ${x.text}`);
      return `${report}\n\n## Transcription\n\n${tr.join('\n')}\n`;
    },
    save_export: () => null,
    // `.steno` files: the fake backend writes JSON instead of a zip (only it reads them back).
    export_meeting_file: async (a) => {
      if (typeof a.password === 'string') checkPassword(a.password);
      const s = find(a.id as string);
      if (s.meeting.confidential) throw 'Réunion confidentielle : partage impossible.';
      if (s.meeting.status === 'planned') throw 'Cette réunion n’a pas encore eu lieu.';
      if (s.meeting.status === 'live') throw 'La réunion est encore en cours.';
      const data = utf8Base64(JSON.stringify(mockMeetingFile(s, !!a.transcript, new Date().toISOString())));
      return typeof a.password === 'string' ? lockStenoFile(data, a.password) : data;
    },
    // Either kind, as the core does.
    inspect_meeting_file: async (a) => {
      const file = readStenoFile(await unlockStenoFile(a.data as string, a.password));
      const existing = (m: MockStenoFile) => {
        const merged = mergedMeeting(m.share_id);
        if (merged) return { meeting_id: merged.meeting_id, newer: merged.exported_at < file.exported_at, from: merged.from, merged: true };
        const local = localMeeting(m.share_id);
        if (!local) return null;
        return { meeting_id: local, newer: (importedAt.get(local) ?? file.exported_at) < file.exported_at, from: imports.get(local)?.from ?? null, merged: false };
      };
      const meetingPreview = (m: MockStenoFile) => ({
        share_id: m.share_id, title: m.meeting.title ?? '', started_at: m.meeting.started_at, ended_at: m.meeting.ended_at,
        segments: m.segments.length, decisions: m.decisions.length, actions: m.actions.length, refs: m.refs?.length ?? 0,
        existing: existing(m),
      });
      if (file.kind === 'project') {
        const localId = [...projectShareIds].find(([id, s]) => s === file.share_id && projects.some((p) => p.id === id))?.[0];
        const local = localId ? findProject(localId) : null;
        const preview: SharePreview = {
          kind: 'project', sender: file.sender, exported_at: file.exported_at, transcript: file.transcript,
          meetings: file.meetings.map(meetingPreview), existing: null,
          project: { share_id: file.share_id, name: file.project.name, existing: local ? { project_id: local.id, name: local.name, archived: local.archived } : null },
        };
        return preview;
      }
      const known = existing(file);
      const preview: SharePreview = {
        kind: 'meeting', sender: file.sender, exported_at: file.exported_at, transcript: file.transcript,
        meetings: [meetingPreview(file)], existing: known, project: null, merge_candidates: known ? [] : mockMergeCandidates(file),
      };
      return preview;
    },
    import_meeting_file: async (a) => {
      const file = readStenoFile(await unlockStenoFile(a.data as string, a.password));
      if (file.kind === 'project') throw 'Ce fichier Khairan contient un projet, pas une réunion.';
      const out = importMockMeeting(file, a.projectId ? Number(a.projectId) : null, !!a.confidential, !!a.update);
      if (out.status !== 'existing') emit('steno://meetings', null);
      return out;
    },
    // Merged into one of the user's meetings (as the core does: what it does not have yet is added).
    merge_meeting_file: async (a) => {
      const file = readStenoFile(await unlockStenoFile(a.data as string, a.password));
      if (file.kind === 'project') throw 'Ce fichier Khairan contient un projet, pas une réunion.';
      const s = find(a.meetingId as string);
      if (s.meeting.status === 'live') throw 'La réunion est encore en cours.';
      if (s.meeting.status === 'planned') throw 'Cette réunion n’a pas encore eu lieu.';
      const own = localMeeting(file.share_id);
      if (own) throw own === s.meeting.id ? 'Ce fichier est déjà cette réunion.' : 'Ce fichier est déjà une autre réunion : ouvrez-la.';
      const merged = mergedMeeting(file.share_id);
      if (merged && merged.meeting_id !== s.meeting.id) throw 'Ce fichier a déjà été fusionné dans une autre réunion.';
      const out = mergeMockMeeting(file, s);
      emit('steno://meetings', null);
      return out;
    },
    // A project as a `.steno` file (the meetings each as a meeting file holds them).
    preview_project_file: (a) => {
      const { kept, leftOut } = projectFileMeetings(findProject(a.id));
      return { meetings: kept.length, left_out: leftOut } satisfies ProjectFilePreview;
    },
    export_project_file: async (a) => {
      if (typeof a.password === 'string') checkPassword(a.password);
      const p = findProject(a.id);
      const { kept, leftOut } = projectFileMeetings(p);
      const plain = utf8Base64(JSON.stringify(mockProjectFile(p, kept, !!a.transcript, new Date().toISOString())));
      const data = typeof a.password === 'string' ? await lockStenoFile(plain, a.password) : plain;
      return { data, left_out: leftOut } satisfies ProjectFileExport;
    },
    import_project_file: async (a) => {
      const file = readStenoFile(await unlockStenoFile(a.data as string, a.password));
      if (file.kind !== 'project') throw 'Ce fichier Khairan contient une réunion, pas un projet.';
      let project: ProjectDetail;
      if (a.projectId) {
        project = findProject(a.projectId);
        if (project.archived) throw 'Ce projet est archivé.';
      } else {
        // As `import_project`: the template's format only when this Khairan knows it.
        const tpl = file.project.template && templatesList().some((x) => x.id === file.project.template) ? file.project.template : null;
        project = handlers.create_project({ name: file.project.name }) as ProjectDetail;
        project = handlers.update_project({ id: project.id, name: file.project.name, context: file.project.context, template: tpl, language: file.project.language }) as ProjectDetail;
        if (a.confidential) {
          const secret = { repoIds: null, connectors: null, correlation: null, confidential: true, retentionDays: null };
          project = handlers.set_project_settings({ id: project.id, settings: secret }) as ProjectDetail;
        }
      }
      // The project takes the file's share id when neither has one: a later file goes to it by default.
      if (![...projectShareIds.values()].includes(file.share_id) && !projectShareIds.has(project.id)) projectShareIds.set(project.id, file.share_id);
      const outcomes = file.meetings.map((m) => importMockMeeting(m, project.id, !!a.confidential, !!a.update));
      emit('steno://meetings', null);
      return { project_id: project.id, project_created: !a.projectId, meetings: outcomes } satisfies ProjectImportOutcome;
    },
    save_project_file: () => null,
    // App only: the save window and the files the OS opens (the page downloads and picks files itself).
    save_meeting_file: () => null,
    take_opened_files: () => [],
    pick_recording: () => '/home/demo/Enregistrements/Atelier_Hublot.m4a',
    inspect_recording: (a) => {
      const { path, name } = checkedRecording(a.path);
      return { path, file_name: name, size: 18_400_000, title: recordingTitle(name), started_at: iso(new Date(Date.now() - 86_400_000)) } satisfies RecordingPreview;
    },
    import_recording: (a) => {
      const { path, name } = checkedRecording(a.path);
      if (live.meeting) throw 'Une réunion est en cours d’écoute : importez l’enregistrement une fois l’écoute arrêtée.';
      if (recording?.state === 'running') throw 'Un enregistrement est déjà en cours d’import.';
      const project = a.projectId ? findProject(Number(a.projectId)) : null;
      if (project?.archived) throw 'Ce projet est archivé.';
      const title = String(a.title ?? '').trim() || recordingTitle(name);
      const startedAt = String(a.startedAt ?? '').trim() || iso(new Date(Date.now() - 86_400_000));
      const confidential = !!a.confidential || !!project?.confidential;
      const total = 612.5;
      const r: RecordingImport = {
        id: `import-${Date.now()}`, file_name: name, title, state: 'running', stage: 'starting', done: 0, total: 0,
        sentences: 0, confidential, meeting_id: null, error: null, cancelled_by: null,
      };
      recording = r;
      // Simulated: decoding, transcription, voices, then the meeting; a file named « damaged » fails.
      const steps: [RecordingImport['stage'], number][] = [['decode', 0], ['decode', total], ['transcribe', 0], ['transcribe', total / 2], ['transcribe', total], ['diarize', 0], ['diarize', total], ['saving', total]];
      let step = 0;
      recordingTimer = setInterval(() => {
        if (recording !== r || r.state !== 'running') return;
        if (/damaged|endommag/i.test(path) && step === 1) {
          if (recordingTimer) clearInterval(recordingTimer);
          r.state = 'failed';
          r.error = 'Ce fichier est endommagé ou incomplet.';
        } else if (step < steps.length) {
          [r.stage, r.done] = steps[step];
          r.total = total;
          r.sentences = r.stage === 'decode' ? 0 : Math.round((RECORDING_SENTENCES.length * r.done) / total);
          step++;
        } else {
          if (recordingTimer) clearInterval(recordingTimer);
          const id = `${startedAt.slice(0, 10)}-rec-${Date.now()}`;
          const meeting: Meeting = {
            id, title, title_source: 'user', started_at: startedAt, ended_at: iso(new Date(new Date(startedAt).getTime() + total * 1000)),
            status: 'done', confidential, agent_provider: null, correlation: 'auto', call_app: null, project_id: project?.id ?? null,
          };
          const at = (t: number) => iso(new Date(new Date(startedAt).getTime() + t * 1000));
          meetings.unshift({
            meeting, speakers: [{ label: 'Eux-1', display_name: null }, { label: 'Eux-2', display_name: null }], notes: [], requests: [], refs: [], drafts: [],
            segments: RECORDING_SENTENCES.map(([t0, t1, speaker, text], i) => ({
              id: nextIds.seg(), meeting_id: id, seq: i + 1, ts: at(t0), t0, t1, channel: 'them' as const, speaker, text, private: false, is_echo: false, request_id: null, original_text: null,
            })),
            reports: [], decisions: [], actions: [],
          });
          const context = String(a.context ?? '').trim();
          if (context) ctxOf(id).text = context;
          r.state = 'done';
          r.meeting_id = id;
          r.sentences = RECORDING_SENTENCES.length;
          emit('steno://meetings', null);
        }
        emit('steno://recording-import', clone(r));
      }, 120);
      emit('steno://recording-import', clone(r));
      return clone(r);
    },
    cancel_recording_import: (a) => {
      if (recording && recording.id === a.id && recording.state === 'running') {
        if (recordingTimer) clearInterval(recordingTimer);
        recording.state = 'cancelled';
        emit('steno://recording-import', clone(recording));
      }
      return null;
    },
    recording_import: () => (recording ? clone(recording) : null),
    pick_transcript: () => '/home/demo/Transcriptions/atelier-hublot.vtt',
    inspect_transcript: (a) => {
      const { path, name, format } = checkedTranscript(a.path);
      const existing = [...origins].find(([, o]) => o.name === name && format === 'md')?.[0] ?? null;
      return {
        path, file_name: name, size: 1_240, format, title: recordingTitle(name).replace('Enregistrement importé', 'Transcription importée'),
        started_at: iso(new Date(Date.now() - 2 * 86_400_000)), sentences: TRANSCRIPT_SENTENCES.length,
        speakers: ['Inès Moreau', 'Sacha Lefèvre', 'Lou Martin'], notes: format === 'md', timed: format !== 'md' && format !== 'txt', duration: 21, existing,
      } satisfies TranscriptPreview;
    },
    import_transcript: (a) => {
      const { name, format } = checkedTranscript(a.path);
      // A Markdown file giving an id is imported once (the fake backend: its name stands for the id).
      const existing = [...origins].find(([, o]) => o.name === name && format === 'md')?.[0];
      if (existing) return { meeting_id: existing, created: false } satisfies TranscriptImported;
      return { meeting_id: mockTranscriptMeeting(a, name, format, 'file'), created: true } satisfies TranscriptImported;
    },
    pick_transcript_batch: (a) => (a.folder ? '/home/demo/Granola' : '/home/demo/Téléchargements/granola-export.csv'),
    inspect_transcript_batch: (a) => mockBatch(a.path),
    import_transcript_batch: (a) => {
      const batch = mockBatch(a.path);
      const project = a.projectId ? findProject(Number(a.projectId)) : null;
      if (a.projectId && !project) throw 'Projet introuvable.';
      if (project?.archived) throw 'Ce projet est archivé.';
      const keys = Array.isArray(a.keys) ? (a.keys as string[]) : [];
      const out: TranscriptBatchOutcome = { created: [], existing: 0, failed: [] };
      for (const item of batch.items) {
        if (keys.length && !keys.includes(item.key)) continue;
        if (item.error) out.failed.push({ key: item.key, title: item.title, error: item.error });
        else if (item.existing) out.existing += 1;
        else {
          const id = mockTranscriptMeeting(
            { title: item.title, startedAt: item.started_at, projectId: a.projectId, confidential: a.confidential },
            batch.name, 'md', item.granola ? 'granola' : 'file', false,
          );
          batchImports.set(`${batch.path}#${item.key}`, id);
          out.created.push(id);
        }
      }
      if (out.created.length) emit('steno://meetings', null);
      return out;
    },
    pick_memo_import: (a) => (a.folder ? '/home/demo/Coffre' : '/home/demo/Téléchargements/notes.zip'),
    pick_memo_sync_folder: () => '/home/demo/Depots/Hublot',
    inspect_memo_import: (a) => mockMemoImport(a.path),
    import_memos: (a) => {
      // A folder gives the notes its project (#1243); a `projectId` given must be the folder's.
      const folder = a.folderId == null ? null : findFolder(a.folderId);
      if (folder && a.projectId != null && Number(a.projectId) !== folder.project_id) throw 'Ce dossier n’est pas dans ce projet.';
      const preview = mockMemoImport(a.path);
      const projectId = folder ? folder.project_id : a.projectId ? Number(a.projectId) : null;
      const project = projectId !== null ? findProject(projectId) : null;
      if (project?.archived) throw 'Ce projet est archivé.';
      const keys = Array.isArray(a.keys) ? (a.keys as string[]) : [];
      const out: MemoImportOutcome = { created: [], existing: 0, attachments: 0, links_converted: 0, failed: [] };
      const now = iso(new Date());
      for (const item of preview.items) {
        if (keys.length && !keys.includes(item.key)) continue;
        if (item.error) out.failed.push({ key: item.key, title: item.title, error: item.error });
        else if (item.existing !== null) out.existing += 1;
        else {
          // Into the folder matching its path in the import (#1221).
          const dirs = item.key.split('/').slice(0, -1).map(importedFolderName).filter((n): n is string => n !== null);
          const folder_id = folderForPath(project?.id ?? null, dirs, folder?.id ?? null);
          const id = nextMemoId++;
          const memo: Memo = {
            id,
            title: item.title,
            body: `Contenu importé de ${item.key}.`,
            project_id: project?.id ?? null,
            folder_id,
            confidential: !!a.confidential || !!project?.confidential,
            source: 'imported',
            tags: [...item.tags],
            created_at: item.created_at ?? now,
            updated_at: item.updated_at ?? now,
            revision: 1,
          };
          memos.unshift(memo);
          memoImports.set(`${preview.path}#${item.key}`, id);
          out.created.push(id);
          out.links_converted += item.links;
          out.attachments += item.attachments;
        }
      }
      if (out.created.length) emit('steno://memos', MANY_MEMOS);
      return out;
    },
    open_meeting_file: () => {
      throw 'Ouvrir un fichier par son chemin : seulement dans l’app.';
    },
    // Several meetings or projects shared at once: one file each, in one archive (as the core does).
    preview_share_selection: (a) => mockSelection(a).share,
    export_selection_archive: async (a) => {
      if (typeof a.password === 'string') checkPassword(a.password);
      const { share, kept, keptProjects } = mockSelection(a);
      if (!share.files) throw 'Aucun élément à partager.';
      const exportedAt = new Date().toISOString();
      const taken = new Set<string>();
      const files: MockArchive['files'] = [];
      const add = async (name: string, file: MockStenoFile | MockProjectFile) => {
        const plain = utf8Base64(JSON.stringify(file));
        files.push({ name: uniqueName(name, taken), data: typeof a.password === 'string' ? await lockStenoFile(plain, a.password) : plain });
      };
      for (const s of kept) await add(`${s.meeting.id}.khairan`, mockMeetingFile(s, !!a.transcript, exportedAt));
      for (const p of keptProjects) await add(mockProjectFileName(p), mockProjectFile(p, projectFileMeetings(p).kept, !!a.transcript, exportedAt));
      const archive: MockArchive = { format: 'steno-mock-archive', files };
      const name = `khairan-${a.meetingIds ? 'reunions' : 'projets'}-${exportedAt.slice(0, 10)}.zip`;
      return { ...share, data: utf8Base64(JSON.stringify(archive)), name } satisfies SelectionArchive;
    },
    // The save window: app only (the page downloads the archive).
    save_selection_archive: () => null,
    inspect_archive: async (a) => {
      const archive = readMockArchive(a.data as string);
      if (!archive.files.length) throw 'Aucun fichier Khairan dans cette archive.';
      if (archive.files.some((f) => isLocked(f.data)) && typeof a.password !== 'string') {
        throw { message: 'Ce fichier Khairan est protégé par un mot de passe.', code: 'password_required' };
      }
      // The password must open the first protected file; a later one it does not open is listed.
      let unlocked = false;
      const files: ArchiveFilePreview[] = [];
      for (const f of archive.files) {
        try {
          const preview = (await handlers.inspect_meeting_file({ data: f.data, password: a.password })) as SharePreview;
          files.push({ name: f.name, preview: { ...preview, merge_candidates: [] }, error: null });
          unlocked ||= isLocked(f.data);
        } catch (e) {
          if (isLocked(f.data) && !unlocked && errorText(e) === 'Mot de passe incorrect ou fichier endommagé.') throw e;
          files.push({ name: f.name, preview: null, error: errorText(e) });
        }
      }
      return { files } satisfies ArchivePreview;
    },
    import_archive: async (a) => {
      if (a.projectId && findProject(a.projectId).archived) throw 'Ce projet est archivé.';
      const preview = (await handlers.inspect_archive(a)) as ArchivePreview;
      const archive = readMockArchive(a.data as string);
      const files: ArchiveFileOutcome[] = [];
      for (const [i, f] of archive.files.entries()) {
        const error = preview.files[i].error;
        if (error) {
          files.push({ name: f.name, meeting: null, project: null, error });
          continue;
        }
        const file = readStenoFile(await unlockStenoFile(f.data, a.password));
        if (file.kind === 'project') {
          // Into the project already imported from it when it is not archived, otherwise a new one.
          const known = [...projectShareIds].find(([id, s]) => s === file.share_id && projects.some((p) => p.id === id && !p.archived))?.[0];
          const out = (await handlers.import_project_file({ data: f.data, password: a.password, projectId: known, confidential: a.confidential, update: a.update })) as ProjectImportOutcome;
          files.push({ name: f.name, meeting: null, project: out, error: null });
        } else {
          files.push({ name: f.name, meeting: importMockMeeting(file, a.projectId ? Number(a.projectId) : null, !!a.confidential, !!a.update), project: null, error: null });
        }
      }
      emit('steno://meetings', null);
      return { files } satisfies ArchiveImportOutcome;
    },
    print_window: () => null,
    open_main: () => null,
    // No window to open or close in a browser: told to the page, for the tests.
    capture_window: (a) => {
      window.dispatchEvent(new CustomEvent('khairan:capture-window', { detail: a.action }));
      return null;
    },
    set_unsaved_changes: () => null,
    notes_saved: () => null,
    pause_meeting: () => {
      if (live.state !== 'listening') throw 'Aucune écoute en cours.';
      live.state = 'paused';
      if (live.call_ended) callEndHeldByPause = true;
      live.call_ended = false;
      emitLive();
      return null;
    },
    resume_meeting: () => {
      if (live.state !== 'paused') throw 'L’écoute n’est pas en pause.';
      live.state = 'listening';
      if (onPhone) live.interrupted = null;
      if (callEndHeldByPause) live.call_ended = true;
      callEndHeldByPause = false;
      emitLive();
      return null;
    },
    search: (a) => {
      const q = String(a.query ?? '').trim();
      if (!q) return [];
      const fq = fold(q);
      const hits: SearchHit[] = [];
      const tag = cleanTag(String(a.tag ?? ''));
      const tagged = (s?: MeetingStore) => !tag || (s?.tags ?? []).some((t) => tagKey(t) === tagKey(tag));
      const inReach = meetings.filter((m) => (!a.projectId || m.meeting.project_id === Number(a.projectId)) && tagged(m));
      const phrases = searchPhrases(q);
      // By their title, the latest first (`search_titles`).
      const titles = inReach
        .filter((s) => phrases && searchNotes([indexNote(s.meeting.title ?? '', '')], phrases).length)
        .sort((x, y) => Date.parse(y.meeting.started_at) - Date.parse(x.meeting.started_at))
        .slice(0, 100)
        .map(({ meeting: m }): SearchHit => ({ meeting_id: m.id, title: m.title, started_at: m.started_at, kind: 'title', snippet: m.title ?? '', ts: null, segment_id: null }));
      for (const s of inReach) {
        for (const seg of s.segments) {
          if (!seg.private && !seg.is_echo && fold(seg.text).includes(fq))
            hits.push({ meeting_id: s.meeting.id, title: s.meeting.title, started_at: s.meeting.started_at, kind: 'segment', snippet: seg.text, ts: seg.ts, segment_id: seg.id });
        }
        for (const n of s.notes) {
          if (!n.private && fold(n.text).includes(fq))
            hits.push({ meeting_id: s.meeting.id, title: s.meeting.title, started_at: s.meeting.started_at, kind: 'note', snippet: n.text, ts: n.ts, segment_id: null });
        }
        const md = s.reports.at(-1)?.markdown;
        if (md) {
          for (const line of md.split('\n')) {
            if (fold(line).includes(fq) && !line.startsWith('# '))
              hits.push({ meeting_id: s.meeting.id, title: s.meeting.title, started_at: s.meeting.started_at, kind: 'report', snippet: line.replace(/^[#\-|*\s]+/, '').replace(/[`*]/g, '').replace(/\s*\|\s*/g, ' · ').replace(/ · $/, ''), ts: null, segment_id: null });
          }
        }
      }
      // The user's extracts, by title or comment (never sent to the agent).
      for (const e of extracts.map((x) => extractView(x))) {
        if (!e?.title || !fold(e.title).includes(fq) || (a.projectId && e.project_id !== Number(a.projectId))) continue;
        if (!tagged(meetings.find((m) => m.meeting.id === e.meeting_id))) continue;
        const first = e.sentences[0];
        hits.push({ meeting_id: e.meeting_id, title: e.meeting_title, started_at: e.meeting_started_at, kind: 'extract', snippet: e.title, ts: first?.ts ?? null, segment_id: first?.segment_id ?? null, extract_id: e.id });
      }
      // Like the core: the latest five by their title, at most 100 sentences, then at most 100 notes, then at most 100 summary lines,
      // then the extracts and the others by their title.
      const kind = (k: SearchHit['kind']) => hits.filter((h) => h.kind === k).slice(0, 100);
      // The user's notes outside meetings, last (never sent to the agent).
      // As the core (`search_memos`): matched by the full-text index, best match first; the
      // snippet is the first line of its search text holding the first word (FTS5 cuts its own).
      const matched = [...(memoMatches(q) ?? new Map<Memo, number>())]
        .filter(([m]) => (!a.projectId || m.project_id === Number(a.projectId)) && (!tag || m.tags.some((t) => tagKey(t) === tagKey(tag))))
        .sort((x, y) => y[1] - x[1]);
      for (const [m] of matched.slice(0, 100)) {
        const line = referenceText(m.body).split('\n').find((l) => phrases && searchNotes([indexNote('', l)], phrases.slice(0, 1)).length) ?? m.title;
        hits.push({ meeting_id: '', title: m.title || null, started_at: m.updated_at, kind: 'memo', snippet: line, ts: null, segment_id: null, memo_id: m.id });
      }
      // The files attached to them, by name or text, under their note (their own index in the core).
      for (const f of memoFiles) {
        const m = memos.find((x) => x.id === f.memo_id);
        if (!m || (a.projectId && m.project_id !== Number(a.projectId))) continue;
        if (tag && !m.tags.some((t) => tagKey(t) === tagKey(tag))) continue;
        if (!fold(`${f.name}\n${f.text}`).includes(fq)) continue;
        const line = f.text.split('\n').find((l) => fold(l).includes(fq)) ?? f.name;
        hits.push({ meeting_id: '', title: m.title || null, started_at: m.updated_at, kind: 'memo_file', snippet: line, ts: null, segment_id: null, memo_id: m.id, file_id: f.id, file_name: f.name });
      }
      return [...titles.slice(0, 5), ...kind('segment'), ...kind('note'), ...kind('report'), ...kind('extract'), ...titles.slice(5), ...kind('memo'), ...kind('memo_file')];
    },
    list_actions: (a) => {
      const f = (a.filter ?? {}) as ActionFilter;
      return meetings
        .flatMap((s) => s.actions.map(actionWithMeeting))
        .filter((x) => (!f.status || x.status === f.status) && (!f.owner || x.owner === f.owner))
        .filter((x) => !f.projectId || projectOfMeeting(x.meeting_id) === f.projectId)
        .filter((x) => (!f.from || (x.meeting_started_at ?? '').slice(0, 10) >= f.from) && (!f.to || (x.meeting_started_at ?? '').slice(0, 10) <= f.to))
        .map((x) => (askAgain(x) ? { ...x, ask_again: true } : x))
        .sort((x, y) => (y.meeting_started_at ?? '').localeCompare(x.meeting_started_at ?? ''));
    },
    set_action_status: (a) => {
      for (const s of meetings) {
        const x = s.actions.find((y) => y.id === a.id);
        if (x) x.status = a.status as Action['status'];
      }
      emit('steno://meetings', null);
      return null;
    },
    update_action: (a) => {
      const [s, x] = findItem('actions', a.id as number);
      const owner = a.owner as string | null | undefined;
      const due = a.due as string | null | undefined;
      if (a.text != null) x.text = String(a.text);
      if (owner != null) {
        x.owner = owner || null;
        x.owner_display_name = undefined;
      }
      if (due != null) {
        x.due = due || null;
        keptActions.add(x.id);
      }
      if (a.text != null) delete x.said_done;
      corrected(s);
      return null;
    },
    update_decision: (a) => {
      const [s, x] = findItem('decisions', a.id as number);
      x.text = String(a.text);
      corrected(s);
      return null;
    },
    remove_action: (a) => {
      const [s, x] = findItem('actions', a.id as number);
      removedActions.set(x.id, { meeting: s, action: x, index: s.actions.indexOf(x) });
      s.actions.splice(s.actions.indexOf(x), 1);
      corrected(s);
      return null;
    },
    restore_action: (a) => {
      const gone = removedActions.get(a.id as number);
      if (!gone) throw 'Action introuvable.';
      removedActions.delete(a.id as number);
      gone.meeting.actions.splice(gone.index, 0, gone.action);
      corrected(gone.meeting);
      return null;
    },
    list_decisions: (a) =>
      clone(meetings.flatMap((s) => s.decisions.map((d) => ({ ...d, meeting_title: s.meeting.title }))).filter((d) => !a.since || d.created_at >= (a.since as string))
        .filter((d) => !a.projectId || projectOfMeeting(d.meeting_id) === Number(a.projectId))
        .sort((x, y) => y.created_at.localeCompare(x.created_at))),
    list_projects: (a) =>
      projects.filter((p) => a.includeArchived || !p.archived).map(projectSummary)
        .sort((x, y) => Number(x.archived) - Number(y.archived) || (y.last_meeting_at ?? y.created_at).localeCompare(x.last_meeting_at ?? x.created_at)),
    get_project: (a) => {
      const p = findProject(a.id);
      return clone({ ...p, series: [...seriesLinks].filter(([, l]) => l.project === p.id).map(([series, l]) => ({ series, title: l.title })) });
    },
    list_calendar_sources: () => clone(calendarSources),
    add_calendar_source: (a) => {
      const source = String(a.source ?? '').trim().replace(/^"(.*)"$/, '$1');
      if (!source) throw t('Indiquez l’adresse ou le fichier d’un calendrier.');
      if (/^http:\/\//i.test(source)) throw t('Les adresses en http:// sont refusées, le calendrier circulerait en clair : utilisez l’adresse en https://.');
      // The checks of the core (`calendar_list.rs`), in the same order.
      const unreadable = 'Cette adresse de calendrier n’est pas lisible : copiez-la de nouveau en entier.';
      if ([...source].length > 2048 || /\p{Cc}/u.test(source) || source.startsWith('#')) throw t(unreadable);
      const address = source.match(/^(?:https|webcal):\/\/(.*)$/i);
      const host = address?.[1].split(/[/?#]/)[0] ?? '';
      if (address) {
        if (/[\\\s]/.test(address[1])) throw t(unreadable);
        if (host.includes('@')) throw t('Les adresses qui contiennent un identifiant ou un mot de passe sont refusées.');
        if (!host || host.startsWith(':')) throw t(unreadable);
      } else {
        if (/^[a-z][a-z0-9+.-]+:/i.test(source)) throw t('Seules les adresses en https:// ou webcal:// sont lues.');
        const device = /^(?:con|prn|aux|nul|conin\$|conout\$|(?:com|lpt)[0-9¹²³])\s*(?:\.|$)/i;
        const windows = /^~[\\/]/.test(source)
          || (/^[a-z]:[\\/]./i.test(source) && !source.slice(3).includes(':') && !source.slice(3).split(/[\\/]/).some((part) => device.test(part)));
        const unix = /^(?:~\/|\/(?!\/))/.test(source);
        // A browser elsewhere takes either: the file it offers to pick is a Windows one.
        if (!(isWindows ? windows : isLinux ? unix : windows || unix))
          throw t('Choisissez un fichier .ics de cet ordinateur (pas un dossier du réseau), ou une adresse en https://.');
      }
      const same = source.replace(/^(?:https|webcal):\/\//i, 'https://');
      if ([...calendarEntries.values()].includes(same)) throw t('Ce calendrier est déjà dans la liste.');
      const id = `cal-${++lastCalendar}`;
      calendarEntries.set(id, same);
      const down = /injoignable|unreachable/i.test(source);
      calendarSources.push({
        id,
        kind: address ? 'address' : 'file',
        label: address ? host : source.split(/[\\/]/).pop()!,
        name: down ? null : address ? 'Équipe CYGNE' : 'Travail',
        state: down ? 'unreachable' : 'ok',
        by_hand: false,
      });
      return clone(calendarSources);
    },
    remove_calendar_source: (a) => {
      calendarSources = calendarSources.flatMap((s) => (s.id === a.id ? leftByHand(s) : [s]));
      calendarEntries.delete(String(a.id));
      return clone(calendarSources);
    },
    pick_calendar_file: () => (isLinux ? '/home/camille/Documents/travail.ics' : 'C:\\Users\\camille\\Documents\\travail.ics'),
    link_calendar_series: (a) => {
      const id = String(a.meetingId);
      const s = meetingSeries.get(id);
      if (!s) throw 'Cette réunion ne vient pas d’un événement récurrent du calendrier.';
      if (!a.link) {
        seriesLinks.delete(s.series);
        emit('steno://meetings', null);
        return 0;
      }
      const pid = projectOfMeeting(id);
      if (!pid) throw 'Choisissez d’abord le projet de la réunion.';
      seriesLinks.set(s.series, { project: pid, title: s.title });
      let n = 0;
      for (const [mid, ms] of meetingSeries) {
        const st = meetings.find((x) => x.meeting.id === mid);
        if (ms.series === s.series && st && !st.meeting.project_id) {
          st.meeting.project_id = pid;
          n++;
        }
      }
      emit('steno://meetings', null);
      return n;
    },
    unlink_calendar_series: (a) => {
      if (!seriesLinks.delete(String(a.series))) throw 'Série introuvable.';
      emit('steno://meetings', null);
      return null;
    },
    create_project: (a) => {
      const p: ProjectDetail = {
        id: nextProjectId++, name: projectName(a.name), context: '', template: null, archived: false, created_at: iso(new Date()), updated_at: null,
        files: [], doc_chars: 0, doc_limit: PROJECT_DOC_LIMIT,
      };
      projects.push(p);
      emit('steno://meetings', null);
      return clone(p);
    },
    update_project: (a) => {
      const p = findProject(a.id);
      const t = (a.template as string | null) || null;
      if (t && !templatesList().some((x) => x.id === t)) throw `Format de compte rendu inconnu : ${t}`;
      const lang = (a.language as string | null) || null;
      if (lang && !['fr', 'en', 'es', 'de', 'it', 'pt', 'nl'].includes(lang)) throw `Langue inconnue : ${lang}`;
      Object.assign(p, { name: projectName(a.name), context: a.context == null ? p.context : String(a.context).trim(), template: t, language: lang, updated_at: iso(new Date()) });
      emit('steno://meetings', null);
      return clone(p);
    },
    set_project_settings: (a) => {
      const p = findProject(a.id);
      strictSettings(a.settings);
      const s = a.settings as {
        repoIds?: number[] | null; connectors?: string[] | null; correlation?: string | null; confidential?: boolean; retentionDays?: number | null;
        agent?: { search: { agent: string; model: string; effort: string }; summary: { agent: string; model: string; effort: string }; quick: { agent: string; model: string; effort: string } } | null;
      };
      if (s.agent) for (const c of [s.agent.search, s.agent.summary, s.agent.quick]) {
        if (c.agent && !agents.some((x) => x.id === c.agent)) throw `Agent inconnu : ${c.agent}`;
      }
      const blank = (c?: { agent: string; model: string; effort: string }) => !c || (!c.agent && !c.model && !c.effort);
      if (s.correlation && !['off', 'on_demand', 'auto'].includes(s.correlation)) throw `mode inconnu de vérification avec le code et les outils : ${s.correlation}`;
      const global = settings.privacy.transcript_retention_days;
      if (s.retentionDays != null && (s.retentionDays <= 0 || (global && s.retentionDays > global)))
        throw `La conservation d’un projet ne peut pas dépasser celle des réglages (${global} jours).`;
      Object.assign(p, {
        repo_ids: s.repoIds ? s.repoIds.filter((id) => repos.some((r) => r.id === id)) : null,
        connectors: s.connectors ? s.connectors.filter((n) => connectors.some((c) => c.name === n)) : null,
        correlation: s.correlation ?? null, confidential: !!s.confidential, retention_days: s.retentionDays ?? null,
        agent: s.agent && !(blank(s.agent.search) && blank(s.agent.summary) && blank(s.agent.quick)) ? clone(s.agent) : null,
      });
      // As the core: `steno://memos` only when notes were made confidential, its own or those
      // citing it, its meetings or its notes (`links::spread`).
      let notesMade = 0;
      if (p.confidential) {
        for (const m of meetings) if (m.meeting.project_id === p.id && !m.meeting.confidential) {
          markExtractsOf(m.meeting.id);
          m.meeting.confidential = true;
          dropExtracts(m.meeting.id);
        }
        for (const m of memos) if (m.project_id === p.id && !m.confidential) {
          m.confidential = true;
          m.revision++;
          notesMade++;
        }
        notesMade += spread().length;
        forgetStatus(p.id);
      }
      emit('steno://meetings', null);
      if (notesMade) emit('steno://memos', MANY_MEMOS);
      return clone(p);
    },
    export_project: (a) => {
      const p = findProject(a.id);
      const q = (v: string) => JSON.stringify(v);
      return [
        '# Modèle de projet Khairan (sans dépôts, connecteurs, documents ni réunions)',
        `name = ${q(p.name)}`, `context = ${q(p.context)}`,
        ...(p.template ? [`template = ${q(p.template)}`] : []), ...(p.language ? [`language = ${q(p.language)}`] : []),
        ...(p.correlation ? [`correlation = ${q(p.correlation)}`] : []), `confidential = ${!!p.confidential}`,
      ].join('\n') + '\n';
    },
    merge_projects: (a) => {
      const src = findProject(a.from);
      const dst = findProject(a.into);
      if (src.id === dst.id) throw 'Un projet ne peut pas être fusionné avec lui-même.';
      if (dst.archived) throw 'Ce projet est archivé.';
      if (src.confidential && !dst.confidential) throw 'Un projet confidentiel ne peut pas être fusionné dans un projet qui ne l’est pas.';
      const a1 = dst.context.trim();
      const b1 = src.context.trim();
      const merged = b1 && a1 !== b1 ? (a1 ? `${a1}\n\n${b1}` : b1) : dst.context;
      if ([...merged].length > 60_000) throw 'Le contexte fusionné dépasserait 60000 caractères.';
      const docChars = (x: ProjectDetail) => x.files.reduce((n, f) => n + f.chars, 0);
      if (src.files.length && docChars(src) + docChars(dst) > 100_000) throw 'Les documents fusionnés dépasseraient 100000 caractères.';
      for (const m of meetings) {
        if (m.meeting.project_id === src.id) {
          m.meeting.project_id = dst.id;
          if (dst.confidential) m.meeting.confidential = true;
        }
      }
      dst.context = merged;
      forgetStatus(dst.id);
      dst.files.push(...src.files.map((f) => ({ ...f, project_id: dst.id })));
      for (const m of memos) {
        if (m.project_id === src.id) {
          m.project_id = dst.id;
          if (dst.confidential) m.confidential = true;
          m.revision++;
        }
      }
      // Its folders follow, with their notes (#1221).
      for (const f of memoFolders) if (f.project_id === src.id) f.project_id = dst.id;
      projects = projects.filter((x) => x.id !== src.id);
      // The notes citing what turned confidential follow (`links::spread`); the lists read again anyway.
      if (dst.confidential) spread();
      emit('steno://meetings', null);
      emit('steno://memos', MANY_MEMOS);
      return clone(dst);
    },
    export_project_markdown: (a) => {
      const p = findProject(a.id);
      const ms = meetings.filter((m) => m.meeting.project_id === p.id).sort((x, y) => x.meeting.started_at.localeCompare(y.meeting.started_at));
      const acts = ms.flatMap((m) => m.actions);
      const line = (x: Action) => `- ${x.owner ? `**${x.owner}** — ` : ''}${x.text}`;
      return [
        `# ${p.name}`, '', '_Exporté de Khairan_',
        ...(p.context ? ['', '## Contexte de base', '', p.context] : []),
        '', '## Actions en attente', '', ...acts.filter((x) => x.status === 'open').map(line),
        '', '## Décisions', '', ...ms.flatMap((m) => m.decisions).filter((d) => !d.replaced_in).map((d) => `- ${d.text}`),
        '', '## Comptes rendus',
        ...ms.filter((m) => m.reports.length).flatMap((m) => ['', `### ${m.meeting.title ?? 'Réunion sans titre'} — ${m.meeting.started_at.slice(0, 10)}`, '', m.reports.at(-1)!.markdown.replace(/^# .*\n/, '').replace(/^(#+) /gm, '##$1 ')]),
      ].join('\n') + '\n';
    },
    import_project: (a) => {
      const toml = String(a.toml ?? '');
      const get = (k: string) => toml.match(new RegExp(`^${k}\\s*=\\s*"((?:[^"\\\\]|\\\\.)*)"`, 'm'))?.[1];
      const name = get('name');
      if (!name) throw 'TOML invalide';
      const p = handlers.create_project({ name }) as ProjectDetail;
      const tpl = get('template');
      return handlers.update_project({ id: p.id, name, context: get('context') ?? '', template: tpl && templatesList().some((x) => x.id === tpl) ? tpl : null, language: get('language') ?? null });
    },
    check_project_actions: (a) => {
      requireAgentFeatures();
      const p = findProject(a.id);
      if (p.confidential) throw 'Vérification des actions impossible : projet confidentiel, aucun appel IA.';
      if (settings.correlation.mode === 'off' || p.correlation === 'off') throw 'Vérification des actions impossible : la vérification avec le code et les outils est désactivée';
      const open = meetings.filter((m) => m.meeting.project_id === p.id && !m.meeting.confidential).flatMap((m) => m.actions).filter((x) => x.status === 'open');
      if (!open.length) throw 'Aucune action en attente à vérifier.';
      if (p.check_job && p.check_job.state !== 'error') throw 'Une vérification des actions est déjà en cours.';
      p.check_job = { state: 'running', error: null, finished_at: null };
      setTimeout(() => {
        p.check_job = null;
        open.forEach((x, k) => {
          x.check = k === 0
            ? { status: 'done', evidence: 'Fusionné dans `src/export.rs:12` (commit a1b2c3d).', url: 'https://code.example.test/nova/commit/a1b2c3d', checked_at: new Date().toISOString() }
            : { status: k === 1 ? 'in_progress' : 'unknown', evidence: k === 1 ? 'Branche `export-csv` ouverte, pas encore fusionnée.' : 'Rien de vérifiable dans les sources.', url: null, checked_at: new Date().toISOString() };
        });
        emit('steno://meetings', null);
      }, 600);
      return null;
    },
    refresh_project_status: (a) => {
      requireAgentFeatures();
      const p = findProject(a.id);
      if (p.confidential) throw 'État du projet impossible : projet confidentiel, aucun appel IA.';
      const ms = meetings.filter((m) => m.meeting.project_id === p.id && !m.meeting.confidential && m.reports.length);
      if (!ms.length) throw 'Aucun compte rendu dans ce projet.';
      if (p.status_job && p.status_job.state !== 'error') throw 'L’état du projet est déjà en cours de mise à jour.';
      p.status_job = { state: 'running', error: null, finished_at: null };
      setTimeout(() => {
        p.status_job = null;
        p.status = {
          markdown: `## Où en est le projet\n- ${ms.length} réunion(s) suivie(s) ; dernière : ${ms[0].meeting.title ?? 'sans titre'}.\n\n## Points d’attention\n- Rien à signaler.\n\n## Prochaines étapes\n- Mise en production prévue mardi.\n`,
          updated_at: new Date().toISOString(),
          context_proposal: p.context.includes('mardi') ? null : `${p.context.trim()} Mise en production prévue mardi.`.trim(),
          stale: false,
        };
        emit('steno://meetings', null);
      }, 600);
      return null;
    },
    apply_context_proposal: (a) => {
      const p = findProject(a.id);
      if (!p.status?.context_proposal) throw 'Aucune proposition de contexte.';
      if (a.proposal != null && a.proposal !== p.status.context_proposal) throw 'La proposition de contexte a changé : relisez-la avant de l’accepter.';
      p.context = p.status.context_proposal;
      p.status.context_proposal = null;
      emit('steno://meetings', null);
      return clone(p);
    },
    dismiss_context_proposal: (a) => {
      const p = findProject(a.id);
      if (p.status) p.status.context_proposal = null;
      emit('steno://meetings', null);
      return null;
    },
    meeting_brief: (a) => {
      // As the core (`recall.rs`): the brief of the project, else of the previous meeting of the
      // series, or without a series with the same invited people.
      const id = (a.meetingId as string | undefined) ?? eventLinks.get(String(a.eventId));
      const planned = id ? find(id).meeting : null;
      const ev = planned ? undefined : calendarEvents().find((e) => e.id === a.eventId);
      const nothing = { last_meeting: null, decisions: [], questions: '', actions: [] };
      if (!planned && !ev) return nothing;
      const series = planned ? meetingSeries.get(planned.id)?.series : ev!.series;
      const project = planned ? planned.project_id : projects.find((p) => p.id === seriesLinks.get(series ?? '')?.project && !p.archived)?.id;
      if (project) return handlers.project_brief({ id: project, meetingId: id });
      const before = Date.parse(planned ? planned.started_at : ev!.start);
      const people = (list: Participant[]) =>
        [...new Set(list.map((p) => p.name.trim()).filter((n) => !isSpeakerLabel(n)).map((n) => personRoot(personKey(n))).filter(Boolean))].sort().join('|');
      // The guests of the meeting being prepared: its participants, plus those of its event who declined.
      const linked = planned ? calendarEvents().find((e) => eventLinks.get(e.id) === planned.id) : ev;
      const coming = planned ? (participants.get(planned.id) ?? []) : guestsOf(ev!);
      const wanted = people(coming.length && linked ? [...coming, ...guestsOf(linked, true).filter((g) => !guestsOf(linked).some((x) => x.name === g.name))] : coming);
      const earlier = meetings
        .filter((s) => !['planned', 'live'].includes(s.meeting.status) && !s.meeting.confidential && s.meeting.id !== id && Date.parse(s.meeting.started_at) < before)
        .filter((s) => (series ? meetingSeries.get(s.meeting.id)?.series === series : !!wanted && people(participants.get(s.meeting.id) ?? []) === wanted))
        .sort((x, y) => Date.parse(y.meeting.started_at) - Date.parse(x.meeting.started_at));
      if (!earlier.length) return nothing;
      const actions = earlier.flatMap((s) => s.actions.map(actionWithMeeting)).filter((x) => x.status === 'open');
      return clone({ ...briefLast(earlier[0]), actions, ...(series ? {} : { same_invitees: true }) });
    },
    project_brief: (a) => {
      const p = findProject(a.id);
      // Instants, not strings: seeded dates carry the local offset, `Date.now()` is UTC.
      const before = a.meetingId ? Date.parse(find(a.meetingId as string).meeting.started_at) : Date.now();
      const ms = meetings.filter((s) => s.meeting.project_id === p.id && !s.meeting.confidential);
      const last = ms
        .filter((s) => !['planned', 'live'].includes(s.meeting.status) && s.meeting.id !== a.meetingId && Date.parse(s.meeting.started_at) < before)
        .sort((x, y) => Date.parse(y.meeting.started_at) - Date.parse(x.meeting.started_at))[0];
      return clone({ ...briefLast(last), actions: ms.flatMap((s) => s.actions.map(actionWithMeeting)).filter((x) => x.status === 'open') });
    },
    restore_decision: (a) => {
      const d = meetings.flatMap((m) => m.decisions).find((x) => x.id === a.id);
      if (!d) throw 'Décision introuvable.';
      d.replaced_in = null;
      d.replaced_by = null;
      emit('steno://meetings', null);
      return null;
    },
    dismiss_action_check: (a) => {
      const x = meetings.flatMap((m) => m.actions).find((y) => y.id === a.id);
      if (!x) throw 'Action introuvable.';
      delete x.check;
      emit('steno://meetings', null);
      return null;
    },
    leave_action_open: (a) => {
      const x = meetings.flatMap((m) => m.actions).find((y) => y.id === a.id);
      if (!x) throw 'Action introuvable.';
      delete x.said_done;
      keptActions.add(x.id);
      if (x.check?.status === 'done') delete x.check;
      emit('steno://meetings', null);
      return null;
    },
    keep_action: (a) => {
      const x = meetings.flatMap((m) => m.actions).find((y) => y.id === a.id);
      if (!x) throw 'Action introuvable.';
      keptActions.add(x.id);
      emit('steno://meetings', null);
      return null;
    },
    set_project_archived: (a) => {
      findProject(a.id).archived = !!a.on;
      emit('steno://meetings', null);
      return null;
    },
    delete_project: (a) => {
      const p = findProject(a.id);
      const ms = meetings.filter((m) => m.meeting.project_id === p.id);
      if (a.deleteMeetings) {
        if (ms.some((m) => m.meeting.status === 'live')) throw 'Une réunion du projet est en cours.';
        if (a.trashMeetings) for (const m of ms) trashMeeting(m.meeting.id);
        meetings = meetings.filter((m) => m.meeting.project_id !== p.id);
      } else {
        for (const m of ms) m.meeting.project_id = null;
      }
      for (const t of trashedMeetings) if (t.store.meeting.project_id === p.id) t.store.meeting.project_id = null;
      // Its notes stay, without a project; its folders too, with their notes (#1221).
      for (const m of [...memos, ...trashedMemos.map((e) => e.memo)]) if (m.project_id === p.id) m.project_id = null;
      for (const f of memoFolders) if (f.project_id === p.id) f.project_id = null;
      projects = projects.filter((x) => x.id !== p.id);
      emit('steno://meetings', null);
      emit('steno://memos', MANY_MEMOS);
      emitLive();
      return null;
    },
    preview_delete_projects: (a) => bulkProjects(a.ids, !!a.deleteMeetings, false),
    delete_projects: (a) => bulkProjects(a.ids, !!a.deleteMeetings, true, !!a.trashMeetings),
    add_project_file: (a) => {
      const p = findProject(a.id);
      const name = String(a.name);
      const kind = KINDS[name.split('.').pop()?.toLowerCase() ?? ''];
      if (!kind) throw `Format non pris en charge : « ${name} » (PDF, Excel, CSV, Word, Markdown ou texte)`;
      const size = Math.floor((String(a.data).length * 3) / 4);
      const f: ProjectFile = { id: nextProjectFileId++, project_id: p.id, name, kind, size, chars: Math.min(size, 60000), truncated: size > 60000, added_at: iso(new Date()) };
      p.files.push(f);
      p.doc_chars += f.chars;
      return clone(f);
    },
    delete_project_file: (a) => {
      for (const p of projects) {
        const f = p.files.find((x) => x.id === Number(a.fileId));
        if (f) {
          p.files = p.files.filter((x) => x !== f);
          p.doc_chars -= f.chars;
        }
      }
      return null;
    },
    list_project_reports: (a) => {
      const p = findProject(a.id);
      return meetings
        .filter((m) => m.meeting.project_id === p.id && !m.meeting.confidential && m.reports.length)
        .sort((x, y) => y.meeting.started_at.localeCompare(x.meeting.started_at))
        .map((m): ProjectReport => {
          const r = m.reports.at(-1)!;
          return { meeting_id: m.meeting.id, title: m.meeting.title, started_at: m.meeting.started_at, version: r.version, generated_at: r.generated_at, markdown: r.markdown };
        });
    },
    suggest_projects: () => {
      const groups = new Map<string, MeetingStore[]>();
      for (const m of meetings.slice().sort((x, y) => y.meeting.started_at.localeCompare(x.meeting.started_at))) {
        const { title, title_source, status, project_id } = m.meeting;
        if (project_id || !title || status === 'planned' || status === 'live' || !['user', 'calendar', 'call_window'].includes(title_source ?? '')) continue;
        const key = titleKey(title);
        if (!key || dismissedSuggestions.has(key)) continue;
        groups.set(key, [...(groups.get(key) ?? []), m]);
      }
      return [...groups.entries()].filter(([, ms]) => ms.length >= 2).map(([key, ms]): ProjectSuggestion => ({
        key, name: seriesName(ms[0].meeting.title!) || key,
        project_id: projects.find((p) => !p.archived && titleKey(p.name) === key)?.id ?? null,
        meetings: ms.map((m) => ({ id: m.meeting.id, title: m.meeting.title, started_at: m.meeting.started_at })),
      }));
    },
    set_meetings_project: (a) => {
      let n = 0;
      for (const id of (a.meetingIds as string[]) ?? []) {
        const m = find(id);
        const pid = a.projectId == null ? null : findProject(a.projectId).id;
        if (m.meeting.project_id !== pid) {
          handlers.set_meeting_project({ meetingId: id, projectId: pid });
          n++;
        }
      }
      return n;
    },
    suggest_project: (a) => {
      const m = a.meetingId ? find(String(a.meetingId)).meeting : null;
      if (m?.project_id) return null;
      const title = (a.title as string | undefined) ?? (m && m.title_source !== 'inferred' ? m.title : null);
      const key = title ? titleKey(title) : '';
      if (!key) return null;
      const hit = meetings
        .filter((x) => x.meeting.id !== m?.id && x.meeting.project_id && !findProject(x.meeting.project_id).archived && x.meeting.title)
        .sort((x, y) => y.meeting.started_at.localeCompare(x.meeting.started_at))
        .find((x) => titleKey(x.meeting.title!) === key);
      return hit?.meeting.project_id ?? null;
    },
    dismiss_project_suggestion: (a) => {
      dismissedSuggestions.add(titleKey(String(a.key)));
      return null;
    },
    set_meeting_project: (a) => {
      const m = find(String(a.meetingId));
      const pid = a.projectId == null ? null : findProject(a.projectId).id;
      if (pid && pid !== m.meeting.project_id && findProject(pid).archived) throw 'Ce projet est archivé.';
      if (pid !== m.meeting.project_id) withdrawn(m);
      m.meeting.project_id = pid;
      const secret = !!pid && !!findProject(pid).confidential && !m.meeting.confidential;
      if (secret) {
        markExtractsOf(m.meeting.id);
        m.meeting.confidential = true;
        dropExtracts(m.meeting.id);
      }
      contextTouched(m.meeting.id);
      emit('steno://meetings', null);
      emitLive();
      if (secret) spreadAndTell();
      return null;
    },
    get_settings: () => clone(settings),
    save_settings: (a) => {
      refuseShortcuts(settings, a.settings as Settings);
      settings = clone(a.settings as Settings);
      // As the core (#1291): the setting off removes the call-end message.
      if (!settings.audio.call_end_notice && live.call_ended) {
        live.call_ended = false;
        callEndHeldByPause = false;
        emitLive();
      }
      // Comme le cœur : formats perso nommés, identifiant unique dérivé du nom.
      if (settings.report) {
        const ids = new Set(MOCK_BUILTIN_TEMPLATES.map((t) => t.id));
        settings.report.templates = settings.report.templates
          .filter((t) => t.name.trim())
          .map((t) => {
            let id = t.id && !MOCK_BUILTIN_TEMPLATES.some((b) => b.id === t.id) ? t.id : `perso-${fold(t.name.trim()).replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')}`;
            const base = id;
            for (let n = 2; ids.has(id); n++) id = `${base}-${n}`;
            ids.add(id);
            return { ...t, id, name: t.name.trim() };
          });
      }
      storeSettings(settings);
      forgetDisabledCall();
      emit('steno://settings', clone(settings));
      return clone(settings);
    },
    export_settings: () => toToml(settings),
    import_settings: (a) => {
      settings = fromToml(String(a.toml));
      storeSettings(settings);
      forgetDisabledCall();
      emit('steno://settings', clone(settings));
      return clone(settings);
    },
    // As the core does for a program it does not find, in the language of the settings.
    detect_agents: () =>
      clone(agents).map((a) => {
        if (a.installed || a.error) return a;
        const bin = BINARIES[a.id] ?? a.id;
        return { ...a, error: settings.profile.language === 'en' ? `“${bin}” not found in PATH` : `« ${bin} » introuvable dans le PATH` };
      }),
    list_audio_devices: () => ({
      inputs: audioDevices.inputs.filter((d) => !unplugged.has(d.id)),
      outputs: audioDevices.outputs.filter((d) => !unplugged.has(d.id)),
    }),
    list_models: async (a) => {
      await sleep(250);
      return seedModels(String(a.provider));
    },
    test_agent: async (a) => {
      await sleep(1200);
      const ag = agents.find((x) => x.id === a.provider);
      if (!ag?.installed) return { ok: false, message: `${ag?.name ?? a.provider} n'est pas installé.`, duration_ms: 40 };
      const effort = typeof a.effort === 'string' ? a.effort : '';
      if (effort && !ag.efforts.includes(effort)) return { ok: false, message: `${ag.name} n'accepte pas le niveau de réflexion « ${effort} ».`, duration_ms: 60 };
      const extra = [typeof a.model === 'string' && a.model ? `modèle ${a.model}` : '', effort ? `réflexion ${effortLabel(effort).toLowerCase()}` : ''].filter(Boolean).join(', ');
      return { ok: true, message: `${ag.name} ${ag.version ?? ''} a répondu « OK » en mode non interactif${extra ? ` (${extra})` : ''}. Écriture bloquée : vérifié.`.replace('  ', ' '), duration_ms: 1184 };
    },
    list_connectors: () => clone(connectors),
    refresh_connectors: async () => {
      await sleep(900);
      // Detected again after "Delete everything", none of them chosen.
      const found = connectors.length ? connectors : seedConnectors().map((c) => ({ ...c, use_live: false, use_correlation: false }));
      connectors = found.map((c) => ({ ...c, detected_at: iso(new Date()) }));
      return clone(connectors);
    },
    update_connector: (a) => {
      const c = connectors.find((x) => x.id === a.id);
      if (!c) throw 'Connecteur introuvable.';
      if (!c.write_blockable && (a.useLive || a.useCorrelation))
        throw 'Ce connecteur ne peut pas être activé : l’agent ne sait pas bloquer ses outils d’écriture.';
      c.use_live = !!a.useLive;
      c.use_correlation = !!a.useCorrelation;
      return clone(c);
    },
    list_repos: () => clone(repos),
    add_repo: (a) => {
      const path = String(a.path);
      // As in the core: a folder already listed answers its entry, renamed only by an explicit label.
      const listed = repos.find((r) => r.path === path);
      if (listed) {
        if (typeof a.label === 'string' && a.label.trim()) listed.label = a.label;
        return clone(listed);
      }
      const r: Repo = { id: nextRepoId++, label: (a.label as string) || path.split('/').filter(Boolean).at(-1) || path, path, use_live: true, use_correlation: true, exclude_globs: '' };
      repos.push(r);
      return clone(r);
    },
    update_repo: (a) => {
      const r = a.repo as Repo;
      repos = repos.map((x) => (x.id === r.id ? clone(r) : x));
      return clone(r);
    },
    remove_repo: (a) => {
      repos = repos.filter((x) => x.id !== a.id);
      // As in the core: the id leaves every project's allowlist (an empty one reads no repository).
      for (const p of projects) if (p.repo_ids) p.repo_ids = p.repo_ids.filter((id) => id !== a.id);
      return null;
    },
    pick_folder: async () => {
      await sleep(300);
      const n = ['ms-stations', 'front-portail', 'lib-commons', 'ms-notify'];
      return `/Users/camille/dev/cygne/${n[repos.length % n.length]}`;
    },
    check_wake_word: (a) => {
      const word = String(a.word ?? '').trim();
      const res: WakeCheck = { warnings: [], errors: [], syllables: syllables(word), history_count: 0, meetings_scanned: Math.min(20, meetings.length) };
      if (!word) {
        res.errors.push('Le mot d’appel ne peut pas être vide.');
        return res;
      }
      if (/\s/.test(word) && word.split(/\s+/).length > 2) res.errors.push('Deux mots au maximum.');
      if (res.syllables < 2 && !a.strict) res.warnings.push('Moins de 2 syllabes : risque de faux déclenchements. Le mode strict réduit ce risque.');
      const common = ['bonjour', 'merci', 'alors', 'donc', 'ticket', 'service', 'point'];
      if (common.includes(fold(word))) res.warnings.push('Mot très courant en français : risque élevé de faux déclenchements.');
      const fw = fold(word);
      res.history_count = meetings.reduce((n, s) => n + s.segments.filter((x) => !x.request_id && fold(x.text).includes(fw)).length, 0);
      if (res.history_count > 0)
        res.warnings.push(`Ce mot apparaît ${res.history_count} fois dans vos ${res.meetings_scanned} dernières réunions sans être une commande.`);
      const names = meetings.flatMap((s) => s.speakers.map((x) => x.display_name).filter(Boolean)) as string[];
      if (names.some((n) => fold(n) === fw)) res.warnings.push('C’est le prénom d’un collègue repéré dans vos transcriptions.');
      return res;
    },
    generate_variants: (a) => {
      const w = fold(String(a.word ?? '').trim());
      if (!w) return { accepted: [], rejected: [] };
      const cands = new Set<string>([w, w.replace(/e$/, ''), w.replace(/c/g, 'k'), w + 's', w.replace(/i/g, 'y')]);
      if (w === 'steno') ['stenos', 'esteno', 'stenau', 'stenot', 'creneau', 'scenario', 'stylo'].forEach((x) => cands.add(x));
      if (w === 'khairan') ['kairan', 'khairane', 'kairane', 'creneau', 'scenario'].forEach((x) => cands.add(x));
      return checkVariants(w, [...cands]);
    },
    check_variants: (a) => checkVariants(String(a.word), (a.variants as string[]) ?? []),
    wake_detect: (a) => wakeDetect(String(a.text ?? '')),
    wake_test_record: async (a) => {
      const secs = Number(a.seconds) || 5;
      await sleep(Math.min(secs, 20) * 120 + 600);
      const w = settings.voice.wake_word;
      if (secs >= 10) {
        return { text: 'Le sténographe a noté le scénario du créneau de jeudi. Stéphane a prêté son stylo au ténor de la chorale. Il faudra rester sur le même tempo et étendre le délai. Tout est noté sur le tableau.' };
      }
      wakeTestCount++;
      const miss = wakeTestCount % 5 === 3;
      return { text: miss ? 'Scénario, cherche quelque chose.' : `${w}, cherche quelque chose.` };
    },
    doctor: async () => {
      await sleep(700);
      const system: DoctorItem[] = isLinux
        ? [
            { name: 'Système', status: 'ok', message: 'Ubuntu 24.04.1 LTS', fix: null },
            { name: 'Serveur son', status: 'ok', message: 'PulseAudio (on PipeWire 1.0.5)', fix: null },
            {
              name: 'Session',
              status: 'warn',
              message: 'Wayland : les raccourcis globaux de Khairan sont indisponibles',
              fix: 'Paramètres → Clavier → Raccourcis personnalisés : « /usr/bin/khairan-app --toggle » (démarrer/arrêter l’écoute), « /usr/bin/khairan-app --aside » (aparté), « /usr/bin/khairan-app --note » (demande rapide).',
            },
          ]
        : isWindows
        ? [
            { name: 'Windows', status: 'ok', message: 'Windows 11 (build 26100)', fix: null },
            { name: 'Micro', status: 'ok', message: 'autorisé', fix: null },
            { name: 'Audio du système', status: 'ok', message: 'autorisé', fix: null },
          ]
        : [
            { name: 'Microphone', status: 'ok', message: 'Autorisé.', fix: null },
            { name: 'Audio du système', status: 'warn', message: 'Pas encore demandé.', fix: 'Démarrez une réunion : macOS affichera la demande « Enregistrement audio du système ».' },
            { name: 'Accessibilité', status: 'error', message: 'Refusée : le titre des appels (Teams, Slack, Zoom…) ne sera pas lu.', fix: 'Réglages Système → Confidentialité et sécurité → Accessibilité → cochez Khairan.' },
          ];
      const items: DoctorItem[] = [
        ...system,
        { name: 'Apps de visio', status: 'ok', message: `Surveillées : ${settings.audio.call_apps.filter((x) => x.enabled).map((x) => x.name).join(', ') || 'aucune'}.`, fix: null },
        { name: 'Sidecar audio', status: 'ok', message: 'khairan-audio 0.1.0, modèle de transcription présent.', fix: null },
        { name: 'Agent IA', status: 'ok', message: `${agents.find((x) => x.id === settings.agent.provider)?.name ?? settings.agent.provider} détecté.`, fix: null },
        { name: 'Politique lecture seule', status: 'ok', message: 'Test « poste sur Slack » : refusé comme attendu.', fix: null },
      ];
      return items;
    },
    get_permissions: () => {
      // Windows: the sidecar reports the microphone's privacy setting; an app's sound and window
      // titles need no permission; the calendar is there once a file or an address was added.
      if (isWindows) return { ...permissions, system_audio: 'granted', accessibility: 'granted', calendar: calendarPermission(), available: true, platform: 'windows' };
      if (!isLinux) return { ...permissions, available: true, platform: 'macos' };
      // `?session=x11`: an X11 session where the app registered its global shortcuts.
      const x11 = typeof location !== 'undefined' && new URLSearchParams(location.search).get('session') === 'x11';
      return {
        ...permissions,
        microphone: 'granted',
        system_audio: 'granted',
        calendar: calendarPermission(),
        available: true,
        platform: 'linux',
        sound_server: 'PulseAudio (on PipeWire 1.0.5)',
        session: x11 ? 'x11' : 'wayland',
        global_shortcuts: x11,
        app_command: '/usr/bin/khairan-app',
      };
    },
    request_permission: (a) => {
      const k = String(a.kind) as PermissionKind;
      if (!(k in permissions)) throw `Permission inconnue : ${k}`;
      if (permissions[k] === 'unknown') setTimeout(() => (permissions[k] = 'granted'), 600);
      return null;
    },
    open_permission_settings: (a) => {
      const k = String(a.kind) as PermissionKind;
      if (!(k in permissions)) throw `Permission inconnue : ${k}`;
      // Simule l'utilisateur qui coche Khairan dans les Réglages Système.
      setTimeout(() => (permissions[k] = 'granted'), 1200);
      return null;
    },
    complete_onboarding: () => null,
    get_update_status: () => clone(updateStatus),
    agent_capabilities: () => ({ local_only: localOnly(), agent_features: !localOnly(), local_summary: tierAgent('summary') === 'local', confidential_summary: confidentialSummary(), local_ready: localReady() }),
    local_model_status: () => localStatus(),
    download_local_model: (a) => {
      const m = localModels.find((x) => x.id === a.id);
      if (!m) throw `modèle local inconnu : ${String(a.id)}`;
      if (installedModels.has(m.id)) return localStatus();
      if (localDownload && (localDownload.state === 'downloading' || localDownload.state === 'verifying'))
        throw 'un autre modèle local est en cours de téléchargement';
      localDownload = { model: m.id, received: 0, total: m.size, state: 'downloading', error: null };
      // Téléchargement simulé : dix étapes, puis vérification de la somme de contrôle.
      downloadTimer = setInterval(() => {
        if (!localDownload) return;
        localDownload.received = Math.min(localDownload.total, localDownload.received + Math.ceil(localDownload.total / 10));
        if (localDownload.received >= localDownload.total) {
          if (downloadTimer) clearInterval(downloadTimer);
          localDownload.state = 'done';
          installedModels.add(localDownload.model);
          syncLocalAgent();
        }
        emit('steno://local-model', clone(localDownload));
      }, 150);
      return localStatus();
    },
    delete_local_model: (a) => {
      const m = localModels.find((x) => x.id === a.id);
      if (!m) throw `modèle local inconnu : ${String(a.id)}`;
      if (localDownload?.model === m.id && localDownload.state === 'downloading') {
        if (downloadTimer) clearInterval(downloadTimer);
        localDownload = { ...localDownload, received: 0, state: 'cancelled' };
        emit('steno://local-model', clone(localDownload));
      }
      installedModels.delete(m.id);
      syncLocalAgent();
      return localStatus();
    },
    upcoming: () => ({
      planned: planned(),
      with_notes: meetings.filter((x) => x.meeting.status === 'planned' && x.notes.some((n) => n.text.trim())).map((x) => x.meeting.id),
      // Like the core (`planning.rs`): the events that overlap the coming hours, under way included.
      events: calendarPermission() === 'granted' ? calendarEvents().filter((e) => Date.parse(e.end) >= Date.now()).map((e) => ({ ...e, meeting_id: eventLinks.get(e.id) ?? null })) : [],
      calendar: isLinux && !world && calendarPermission() !== 'granted' ? 'none' : calendarPermission(),
    }),
    plan_meeting: (a) => planMeeting(String(a.title ?? ''), String(a.scheduledAt), (a.eventId as string) || undefined),
    start_planned: (a) => {
      const s = find(String(a.id));
      if (s.meeting.status !== 'planned') throw 'Cette réunion n’est pas une réunion prévue.';
      s.meeting.started_at = iso(new Date());
      return handlers.start_meeting({ inPerson: !!a.inPerson, planned: s.meeting.id });
    },
    get_participants: (a) => clone(participants.get(String(a.id)) ?? []),
    set_participants: (a) => {
      const list = (a.participants as Participant[]).filter((p) => p.name.trim());
      participants.set(String(a.id), list);
      return clone(list);
    },
    prepare_questions: () => (requireAgentFeatures(), [
      'Quel est l’objectif principal de cette réunion ?',
      'Quelles décisions doivent être prises ?',
      'Y a-t-il des chiffres ou des dates à surveiller ?',
    ]),
    prepare_apply: (a) => {
      requireAgentFeatures();
      const c = ctxOf(String(a.id));
      const lines = (a.answers as { question: string; answer: string }[]).filter((x) => x.answer.trim()).map((x) => `- ${x.answer.trim()}`);
      if (!lines.length) throw 'Aucune réponse.';
      c.text = [c.text.trim(), `Préparation\n${lines.join('\n')}`].filter(Boolean).join('\n\n');
      return clone(c);
    },
    check_update: () => {
      updateStatus.checked_at = iso(new Date());
      emitUpdate();
      return clone(updateStatus);
    },
    install_update: (a) => {
      if (liveStore()) throw 'Une réunion est en cours : installez la mise à jour après la réunion.';
      if (!updateStatus.available) throw 'Aucune nouvelle version à installer.';
      if (!updateStatus.can_install && !(a.prebuilt && updateStatus.prebuilt_fallback)) throw updateStatus.message ?? 'Installation impossible.';
      updateStatus.state = 'installing';
      updateStatus.message = `Installation de Khairan ${updateStatus.latest}… (quelques minutes)`;
      emitUpdate();
      setTimeout(() => {
        updateStatus.state = 'installed';
        updateStatus.message = `Khairan ${updateStatus.latest} est installé : redémarrez pour l'utiliser.`;
        emitUpdate();
      }, 1500);
      return null;
    },
    restart_app: () => {
      Object.assign(updateStatus, { current: updateStatus.latest, available: false, state: 'idle', message: null });
      emitUpdate();
      return null;
    },
    old_app_status: (): OldApp | null => {
      if (!oldApp || oldAppLater || oldAppDismissed()) return null;
      const shown = clone(oldApp);
      // Open when first seen: quit by the time the user checks again.
      oldApp.running = false;
      return shown;
    },
    dismiss_old_app: (a) => {
      oldAppLater = true;
      if (a.forever) {
        try {
          sessionStorage.setItem('steno-mock-old-app-dismissed', '1');
        } catch {
          // Storage unavailable: hidden until the page reloads.
        }
      }
      return null;
    },
    trash_old_app: (): OldApp | null => {
      if (!oldApp) return null;
      if (oldApp.running) return clone(oldApp);
      oldApp = null;
      return null;
    },
    retry_transcription: (a) => {
      const s = find(String(a.id));
      const here = recordedHere.get(s.meeting.id);
      if (here?.text !== 'failed' && !(here?.text === 'waiting' && here.error)) throw 'La transcription de cette réunion n’a pas échoué.';
      writeHere(s);
      emit('steno://meetings', null);
      return null;
    },
    get_meeting_context: (a) => {
      const p = pendingReports.get(String(a.id));
      const q = quotaWaits.get(String(a.id));
      const c = clone(ctxOf(String(a.id)));
      const pid = projectOfMeeting(String(a.id));
      const fromProject = !c.template && pid ? projects.find((x) => x.id === pid)?.template ?? null : null;
      return {
        ...c, recorded_here: clone(recordedHere.get(String(a.id)) ?? null), language: textLanguages.get(String(a.id)) ?? null, report_at: p && p.at > Date.now() + 1000 ? new Date(p.at).toISOString() : null,
        resumable_until: resumableUntil(String(a.id)),
        inherited_template: fromProject, inherited_source: fromProject ? 'project' : null,
        series: meetingSeries.get(String(a.id))?.series ?? null,
        series_title: meetingSeries.get(String(a.id))?.title ?? null,
        series_project_id: seriesLinks.get(meetingSeries.get(String(a.id))?.series ?? '')?.project ?? null,
        quota: q ? { kind: 'report', agent: q.agent, until: new Date(q.until).toISOString() } : null,
        in_progress: [...(runningJobs.get(String(a.id)) ?? [])],
        failure: lacksAgent.has(String(a.id)) ? { kind: 'report', error: 'Claude Code (« claude ») introuvable' } : null,
      };
    },
    retry_with_agent: (a) => {
      const store = find(String(a.id));
      if (store.meeting.confidential) throw 'Réunion confidentielle : aucun appel IA.';
      const q = quotaWaits.get(store.meeting.id);
      // As the core: a failed summary takes another agent only while its own is not installed.
      const missing = lacksAgent.has(store.meeting.id) && !agents.find((x) => x.id === tierAgent('summary'))?.installed;
      if (!q && !missing) throw 'Rien n’attend le quota de l’agent.';
      if (!agents.some((x) => x.id === a.agent && x.installed && x.id !== 'custom' && x.name !== q?.agent)) throw `Agent indisponible : ${a.agent}`;
      lacksAgent.delete(store.meeting.id);
      if (q) retryAfterQuota(store, Date.now() + 800);
      else scheduleReport(store, Date.now() + 800);
      return null;
    },
    report_now: (a) => {
      const store = find(String(a.id));
      if (quotaWaits.has(store.meeting.id)) retryAfterQuota(store, Date.now() + 800);
      else if (pendingReports.has(store.meeting.id)) scheduleReport(store, Date.now() + 800);
      else if (!runningJobs.get(store.meeting.id)?.has('report')) handlers.regenerate_report({ id: store.meeting.id });
      emit('steno://meetings', null);
      return null;
    },
    set_meeting_context: (a) => {
      const c = ctxOf(String(a.id));
      const t = (a.template as string | null) || null;
      if (t && !templatesList().some((x) => x.id === t)) throw `Format de compte rendu inconnu : ${t}`;
      c.text = String(a.text ?? '').trim();
      c.template = t;
      contextTouched(c.meeting_id);
      return handlers.get_meeting_context({ id: c.meeting_id });
    },
    add_context_file: (a) => {
      const c = ctxOf(String(a.id));
      const name = String(a.name);
      const kind = KINDS[name.split('.').pop()?.toLowerCase() ?? ''];
      if (!kind) throw `Format non pris en charge : « ${name} » (PDF, Excel, CSV, Word, Markdown ou texte)`;
      const size = Math.floor((String(a.data).length * 3) / 4);
      const f: ContextFile = { id: nextFileId++, meeting_id: c.meeting_id, name, kind, size, chars: Math.min(size, 60000), truncated: size > 60000, added_at: iso(new Date()) };
      c.files.push(f);
      contextTouched(c.meeting_id);
      return clone(f);
    },
    delete_context_file: (a) => {
      for (const c of contexts.values()) c.files = c.files.filter((f) => f.id !== Number(a.fileId));
      return null;
    },
    list_report_templates: () => templatesList(),
    steno_skill_status: () => clone(skillStatus),
    install_steno_skill: () => {
      for (const t of skillStatus.targets) t.state = 'current';
      // `?mcpError` : the agent's CLI refuses to declare the server, and says why.
      const fail = typeof location !== 'undefined' && new URLSearchParams(location.search).has('mcpError');
      for (const m of skillStatus.mcp) {
        m.registered = !fail;
        m.error = fail ? 'error: unknown option \'--scope\'' : undefined;
        if (!fail) m.stale = undefined;
      }
      return clone(skillStatus);
    },
    link_cli: (): CliLink => {
      const target = '/Applications/Khairan.app/Contents/MacOS/khairan';
      skillStatus.cli = '~/.local/bin/khairan';
      skillStatus.offer_cli_link = false;
      // A login shell without ~/.local/bin in its PATH: the line to add.
      return { state: 'created', link: '~/.local/bin/khairan', target, path_line: 'export PATH="$HOME/.local/bin:$PATH"', profile: '~/.zprofile' };
    },
    template_from_example: (a) => {
      requireAgentFeatures();
      if (String(a.example ?? '').trim().length < 40) throw 'Exemple trop court : collez un compte rendu complet.';
      return {
        name: 'Note de synthèse',
        instructions:
          'Commence par « ## En bref » (3 puces). Puis « ## Décisions » et « ## Actions » (`**Qui** — quoi — échéance`). Ton direct, 20 lignes au plus.',
      };
    },
    delete_segment: (a) => {
      const id = Number(a.id);
      const s = meetings.find((x) => x.segments.some((g) => g.id === id));
      if (!s) throw 'Phrase introuvable.';
      s.segments = s.segments.filter((g) => g.id !== id);
      emit('steno://segment_deleted', { meeting_id: s.meeting.id, id });
      return null;
    },
    // Like the core (`Core::edit_segment`): `text: null` (or the transcribed text) restores it.
    edit_segment: (a) => {
      const id = Number(a.id);
      const s = meetings.find((x) => x.segments.some((g) => g.id === id));
      const g = s?.segments.find((x) => x.id === id);
      if (!s || !g) throw 'Phrase introuvable.';
      if (s.meeting.status === 'live') throw 'Réunion en cours d’écoute : corrigez la phrase une fois l’écoute arrêtée.';
      const original = g.original_text ?? g.text;
      const text = a.text == null ? null : String(a.text).trim();
      if (text === '') throw 'La phrase est vide : supprimez-la plutôt.';
      const next: Segment = text === null || text === original ? { ...g, text: original, original_text: null } : { ...g, text, original_text: original };
      s.segments = s.segments.map((x) => (x.id === id ? next : x));
      emit('steno://segment', next);
      return next;
    },
    delete_all_data: () => {
      translations.forget();
      transcriptTranslations.forget();
      if (liveStore()) throw 'Arrêtez l’écoute avant de tout supprimer.';
      voices.forgetAll();
      // As the core: what a user of Linux wrote by hand stays.
      calendarSources = calendarSources.flatMap(leftByHand);
      calendarEntries.clear();
      meetings = [];
      trashedMeetings = [];
      projects = [];
      // As the core: the notes outside meetings, their tags, references and attached files go too.
      memos = [];
      trashedMemos = [];
      memoVersions.clear();
      memoFolders = [];
      memoSyncLinks = [];
      deviceSync().leave();
      memoLinks.clear();
      searchIndex.clear();
      memoFiles = [];
      awaitedFiles.clear();
      noteTemplates.clear();
      dayNotes.clear();
      extracts = [];
      historyRequests = [];
      askedElsewhere = [];
      repos = [];
      connectors = [];
      shareIds.clear();
      importedAt.clear();
      imports.clear();
      merges.clear();
      live.state = 'idle';
      live.meeting = null;
      emitLive();
      emit('steno://data-deleted', null);
      emit('steno://meetings', null);
      emit('steno://memos', MANY_MEMOS);
      return null;
    },
  };

  /** Test helper: commands that fail, and what they say (see `mockApi.fail`). */
  const failing = new Map<string, string>();
  /** Test helper: extra time a command takes to answer (see `mockApi.slow`). */
  const slowed = new Map<string, number>();
  /** Test helper: how many times each command has been invoked (see `mockApi.callCount`). */
  const invoked = new Map<string, number>();
  /** Test helper: JSON bytes answered since the last reset (see `mockApi.responseBytes`). */
  let answered = 0;
  const backend: Backend = {
    async invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
      invoked.set(cmd, (invoked.get(cmd) ?? 0) + 1);
      // The projects come first, always: on the Live page, their field moves the start button when it comes after it, and
      // a browser test that clicks the button just then clicks beside it.
      const latency = cmd === 'list_projects' ? 0 : 25 + Math.random() * 40;
      await sleep(latency + (slowed.get(cmd) ?? 0));
      const failure = failing.get(cmd);
      if (failure !== undefined) throw failure;
      const h = handlers[cmd];
      if (!h) throw `Commande inconnue du faux backend : ${cmd}`;
      const result = await h(args);
      answered += JSON.stringify(result ?? null).length;
      return result as T;
    },
    async listen(name, cb): Promise<Unlisten> {
      let set = listeners.get(name);
      if (!set) listeners.set(name, (set = new Set()));
      const fn = cb as (p: unknown) => void;
      set.add(fn);
      return () => set!.delete(fn);
    },
    async openMain(route) {
      if (route) location.hash = '#' + route;
      else if (location.hash.startsWith('#/tray')) location.hash = '#/meetings';
    },
    async hideCurrent() {},
    async openExternal(url) {
      console.info('[mock] lien externe ignoré :', url);
    },
    async audioUrl(meetingId) {
      return silentWavUrl(Math.min(audioOf(meetingId).duration_s || 60, 1_800));
    },
    async memoFileUrl(id) {
      const f = memoFiles.find((x) => x.id === id);
      if (!f) throw 'Pièce jointe introuvable.';
      return `data:${f.mime};base64,${f.data}`;
    },
  };

  // Exposé pour le débogage dans la console du navigateur (mode faux backend uniquement).
  const mockApi = {
    emit,
    live,
    get meetings() { return meetings; },
    /** Simule une phrase entendue (par défaut sur le micro) pendant l'écoute. */
    say(text: string, speaker = 'Moi') {
      const store = liveStore();
      if (!store || live.state !== 'listening') return false;
      hear(store, speaker, text);
      return true;
    },
    /**
     * Simule le début d'un appel dans une app de visio (`slack`, `zoom`…), ou sa fin avec
     * `app = null`. Aucun effet sur l'écoute ; une app désactivée dans les réglages est ignorée.
     */
    call(app: string | null, title: string | null = null): boolean {
      if (app && !settings.audio.call_apps.some((a) => a.id === app && a.enabled)) return false;
      const ended = live.call.active ? live.call.app : null;
      live.call = app ? { active: true, app, app_name: appName(app), title } : { active: false, app: null, app_name: null, title: null };
      // As the core does (#1291): the end of the call a meeting listened to started from says that
      // listening goes on. The core waits 30 s before saying it; the fake backend says it at once.
      const callOfMeeting = liveStore()?.meeting.call_app;
      if (app && app === callOfMeeting) {
        live.call_ended = false;
        callEndHeldByPause = false;
      }
      else if (!app && ended && ended === callOfMeeting && live.state === 'listening' && settings.audio.call_end_notice) live.call_ended = true;
      emitLive();
      return true;
    },
    /** Simule le débranchement (ou le rebranchement avec `false`) d'un périphérique audio. */
    unplug(id: string, out = true): void {
      if (out) unplugged.add(id);
      else unplugged.delete(id);
    },
    /** Simule un quota d'agent épuisé : le compte rendu de la réunion attend `minutes` avant un nouvel essai. */
    quota(id: string, minutes = 15, agent = 'Claude Code'): void {
      waitForQuota(find(id), agent, minutes);
    },
    /** Test helper: `agent` gets installed, or removed, on this computer: the next detection says it. */
    installAgent(id: string, installed = true): void {
      const found = agents.find((x) => x.id === id);
      if (found) Object.assign(found, { installed, version: installed ? '1.0' : null, error: null });
    },
    /** Simulates a summary that failed because `agent` is not installed: the meeting has no report. */
    agentMissing(id: string, agent = 'claude-code'): void {
      const found = agents.find((x) => x.id === agent);
      if (found) Object.assign(found, { installed: false, error: null });
      const store = find(id);
      store.reports = [];
      store.meeting.status = 'error';
      lacksAgent.add(id);
      emit('steno://meetings', null);
    },
    /** Starts listening as the desktop shortcut or the menu bar would (no window involved). */
    startListening(): boolean {
      if (liveStore()) return false;
      handlers.start_meeting({});
      return true;
    },
    /** Test helper: makes a command fail, with these words if given (or work again with `false`). */
    fail(cmd: string, how: boolean | string = true): void {
      if (how === false) failing.delete(cmd);
      else failing.set(cmd, how === true ? `Échec simulé : ${cmd}` : how);
    },
    /** Test helper: makes a command answer `ms` later (0 to restore). */
    slow(cmd: string, ms: number): void {
      if (ms > 0) slowed.set(cmd, ms);
      else slowed.delete(cmd);
    },
    /** Test helper: sets a permission's state (`calendar: 'unknown'` shows « Afficher les réunions de mon calendrier »). */
    permission(kind: PermissionKind, value: PermissionValue): void {
      permissions[kind] = value;
    },
    /** Test helper: how many times a command has been invoked since the page loaded (or `resetCounts`). */
    callCount(cmd: string): number {
      return invoked.get(cmd) ?? 0;
    },
    /** Test helper: a note of the day `day` (`YYYY-MM-DD`), as written that day. Returns its id. */
    seedDayNote(day: string, title: string, body = ''): number {
      return addDayNote(day, title, body);
    },
    /**
     * Test helper: adds `n` made-up notes (20 % untitled, 30 % in projects, ~4 KB, 3 references
     * each) and, with `bigBytes`, one note of that size, on many short lines or, with
     * `bigSingleLine`, on a single line; one `{ id: null }` event; returns the big note's id.
     */
    seedMemos(n: number, opts?: { bigBytes?: number; bigSingleLine?: boolean; dayNotes?: number }): { bigId: number | null } {
      return seedManyMemos(n, opts);
    },
    /** Test helper: zeroes `callCount` and the response byte counter. */
    resetCounts(): void {
      invoked.clear();
      answered = 0;
      referenceChars = 0;
    },
    /** Test helper: characters of note bodies the full reference scanner read since the last reset (`resetCounts`). */
    referenceChars(): number {
      return referenceChars;
    },
    /** Test helper: bytes of JSON answered by the mock since the last reset (`JSON.stringify(result).length`). */
    responseBytes(): number {
      return answered;
    },
    /** Test helper: creates a note with the given body (even a very long one) and returns its id. */
    createMemo(title: string, body: string): number {
      const m = handlers.create_memo({ title, body }) as { id: number };
      return m.id;
    },
    /** Test helper: runs a command at once, without the simulated delay (to time the fake backend itself). */
    invokeNow(cmd: string, args: Record<string, unknown> = {}): unknown {
      return handlers[cmd](args);
    },
    /** Test helper: the saved body of a note. */
    memoBody(id: number): string {
      return (handlers.get_memo({ id }) as { body: string }).body;
    },
    /** Test helper: changes a note as another window would (no `writeId`): its event reaches every open editor. */
    editMemo(id: number, patch: { title?: string; body?: string }): void {
      handlers.update_memo({ id, ...patch });
    },
    /** Test helper: a file attached to the note on another device, and not here yet: its text may cite it by `steno:file/~<uid>`. */
    awaitFile(memoId: number, file: Omit<AwaitedFile, 'embeds' | 'inline'>): void {
      awaitedFiles.set(memoId, [...(awaitedFiles.get(memoId) ?? []), { ...file, inline: file.mime.startsWith('image/'), embeds: [] }]);
      emit('steno://memos', { id: memoId, change: 'body', memo: null, write_id: null, links_changed: false });
    },
    /** Test helper: such a file comes. As the core: the text of the note cites it by its address here. */
    fileComes(uid: string, data: string): void {
      const [memoId, waiting] = [...awaitedFiles].find(([, files]) => files.some((f) => f.uid === uid))!;
      const { uid: _uid, ...file } = waiting.find((f) => f.uid === uid)!;
      const id = nextMemoFileId++;
      memoFiles.push({ ...file, id, memo_id: memoId, added_at: iso(new Date()), data, text: '' });
      awaitedFiles.set(memoId, waiting.filter((f) => f.uid !== uid));
      const m = findMemo(memoId);
      m.body = m.body.replaceAll(`steno:file/~${uid}`, `steno:file/${id}`);
      m.revision += 1;
      emit('steno://memos', { id: memoId, change: 'body', memo: summaryOf(m), write_id: null, links_changed: false });
    },
    /** Test helper: a link with a folder on disk changes as a pass of the core would leave it (#1245), and says so. */
    setMemoSync(id: number, patch: Partial<MemoSyncLink>): void {
      const l = findSyncLink(id);
      Object.assign(l, patch);
      emit('steno://memo-sync', clone(l));
    },
    /** Test helper: the update of the app takes this state, and says so. */
    setUpdate(patch: Partial<UpdateStatus>): void {
      Object.assign(updateStatus, patch);
      emitUpdate();
    },
    /** Test helper: the sync between the user's devices takes this state, and says so. */
    setDeviceSync(patch: Partial<DeviceSyncStatus>): void {
      deviceSync().set(patch);
    },
    /** Test helper: the linked devices answer nothing from now on, as the core does not know yet. */
    silenceDeviceSync(): void {
      deviceSync().silence();
    },
    setDeviceSyncWaiting(waiting: DeviceSyncWaiting): void {
      deviceSync().setWaiting(waiting);
    },
    /** Phone: what the user wants before the rest, the images of a note or a file (`filesAsked`). It comes when a test says so (`fileComes`). */
    filesAsked: [] as { memo: number; uid: string | null }[],
    fetchFiles(memo: number, uid: string | null): void {
      mockApi.filesAsked.push({ memo, uid });
    },
    filesAnyNetwork: (on: boolean): DeviceSyncStatus => deviceSync().setAnyNetwork(on),
    /** Phone: a summary asked for from there. The computer hears of it, then writes it. */
    askReport(id: string): void {
      mockApi.answerReport(id, 'waiting');
      // As the core: nothing is written before the text is there.
      const soon = () => {
        if (meetings.find((x) => x.meeting.id === id)?.meeting.status !== 'done') return void asksUnderWay.set(id, [setTimeout(soon, 500)]);
        asksUnderWay.set(id, [setTimeout(() => tellAsked(id, 'writing'), 1000), setTimeout(() => {
          askedOf.delete(id);
          handlers.regenerate_report({ id });
        }, 3000)]);
      };
      soon();
    },
    askedReports: () => [...askedOf].map(([meeting_id, state]) => ({ meeting_id, computer: deviceSync().status().devices.find((d) => d.type === 'computer')?.name ?? '', state })),
    /** Phone: a question about a meeting, for the AI of the computer. */
    askQuestion(meeting: string, question: string): Request {
      const store = find(meeting);
      const text = asksOf(question);
      if (store.meeting.confidential) throw 'Réunion confidentielle : aucun appel IA.';
      return askComputer(text, { meeting_id: store.meeting.id }, store.requests, { from: ANSWERS, sources: () => lastSaid(store) });
    },
    /** Phone: a question about a meeting that a computer has, by what the devices call it. */
    askElsewhere(meeting: string, question: string): Request {
      const there = deviceSync().status().elsewhere.find((m) => m.meeting === meeting);
      if (!there) throw 'Réunion introuvable.';
      if (there.here) return mockApi.askQuestion(there.here, question);
      const req = askComputer(asksOf(question), { meeting_id: null, asked_about: meeting }, askedElsewhere, { from: ANSWERS_THERE, sources: () => ['[10:52] Karim', '[11:36] Sophie'], by: there.device });
      countElsewhere(meeting);
      return req;
    },
    askedElsewhere(meeting: string): Request[] {
      const here = deviceSync().status().elsewhere.find((m) => m.meeting === meeting)?.here;
      return clone(here ? find(here).requests : askedElsewhere.filter((r) => r.asked_about === meeting));
    },
    /** Test helper: what becomes of a meeting that a computer listens to. `'here'`: it comes, with what was asked about it; `null`: it never will. */
    elsewhere(meeting: string, next: Partial<DeviceSyncElsewhere> | 'here' | null): void {
      const mine = askedElsewhere.filter((r) => r.asked_about === meeting);
      if (next === null || next === 'here') askedElsewhere = askedElsewhere.filter((r) => !mine.includes(r));
      if (next !== 'here') return deviceSync().elsewhere(meeting, next);
      const there = deviceSync().status().elsewhere.find((m) => m.meeting === meeting)!;
      const id = `${meeting}-ici`;
      for (const r of mine) Object.assign(r, { meeting_id: id, asked_about: undefined });
      meetings.unshift({
        meeting: {
          id, title: there.title, title_source: 'call_window', started_at: there.started_at, ended_at: iso(new Date()), status: 'done', confidential: false,
          agent_provider: 'claude-code', correlation: 'on_demand', call_app: there.call_app, project_id: there.project_id,
        },
        segments: [], speakers: [], notes: [], requests: mine, reports: [], refs: [], decisions: [], actions: [], drafts: [],
      });
      deviceSync().elsewhere(meeting, { state: 'over', asked: 0, here: id });
      emit('steno://meetings', null);
    },
    /** Test helper: what becomes of the last question put, or of the question `id`, and no more. */
    answerQuestion(patch: Partial<Request>, id?: string): void {
      const req = allRequests().find((r) => r.id === (id ?? `req-${reqSeq}`))!;
      clearTimeout(answering.get(req.id));
      emit('steno://request', Object.assign(req, patch));
    },
    /** Test helper: what the computer says of it, and no more. */
    answerReport(id: string, state: 'waiting' | 'writing' | 'failed'): void {
      asksUnderWay.get(id)?.forEach(clearTimeout);
      tellAsked(id, state);
    },
    /** Test helper: the recorder of the phone is there (`live`), and the text of this meeting stands so (`here`), with no more
     *  than its first `sentences`. */
    recorder(o: { live?: Partial<LiveState>; here?: RecordedHere & { id: string; status: Meeting['status']; sentences?: number } }): void {
      clearTimeout(writingHere);
      if (o.here) {
        const { id, status, sentences, ...here } = o.here;
        const store = meetings.find((x) => x.meeting.id === id)!;
        recordedHere.set(id, here);
        store.meeting.status = status;
        if (store.segments.splice(sentences ?? Infinity).length) emit('steno://transcript', { meeting_id: id });
        // As the core: everyone has the same name until the voices are told apart.
        if (here.no_voices) for (const s of store.segments) s.speaker = 'Salle';
      }
      Object.assign(live, o.live);
      emitLive();
      emit('steno://meetings', null);
    },
    /** Test helper: this meeting was recorded around another device, which sent it here without its sound. */
    comesFromAnother(id: string): void {
      recordedHere.delete(id);
      Object.assign(find(id).meeting, { call_app: 'room', status: 'done' });
      emit('steno://meetings', null);
    },
    /** Raccourci : appel Teams (ou fin d'appel avec `false`). */
    teams(active: boolean, title: string | null = TEAMS_TITLE): boolean {
      return mockApi.call(active ? 'teams' : null, active ? title : null);
    },
  };
  (window as unknown as { __stenoMock?: unknown }).__stenoMock = mockApi;
  return backend;
}
