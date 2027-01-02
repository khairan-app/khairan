// Types de l'API de l'app — copie fidèle de docs/contracts.md §5 (et §4 pour Settings).

export type Channel = 'me' | 'them';

export type Meeting = {
  id: string;
  title: string | null;
  title_source: string | null;
  started_at: string;
  ended_at: string | null;
  status: 'planned' | 'live' | 'ended' | 'processing' | 'done' | 'error';
  confidential: boolean;
  agent_provider: string | null;
  /** `null` for a meeting with no mode stored. */
  correlation: 'off' | 'on_demand' | 'auto' | null;
  /** Agent session of the meeting; the interface does not use it. */
  agent_session_id?: string | null;
  /** Identifiant de l'app de l'appel (teams, slack…) ; `null` si l'écoute a démarré sans appel. */
  call_app: string | null;
  /** Projet de la réunion (un au plus) ; `null` ou absent : sans projet. */
  project_id?: number | null;
};

export type MeetingSummary = Meeting & {
  correlated: boolean;
  open_actions: number;
  segment_count: number;
  snippet: string | null;
  /** Ended, without a summary, none on its way and none that failed (#1292); absent otherwise. */
  summary_missing?: boolean;
  /** The user's tags (#1034), in reading order; absent when none. */
  tags?: string[];
};

/** A tag used on meetings or notes, with how many meetings and notes have it (`list_tags`); `meetings` is 0 for a tag only notes use. */
export type TagCount = { tag: string; meetings: number; memos: number };

/** A note outside meetings (#1081): typed by the user, filed in a project or not, tagged, confidential or not. */
/** What replaced the text a version of a note keeps, or what a new text is (`updateMemo`, `replacing`, #1168). */
export type MemoVersionReason = 'edit' | 'ai' | 'restore' | 'conflict' | 'sync' | 'device';

/** An earlier text of a note, without the text (#1168). */
export type MemoVersion = {
  id: number;
  /** When the text was replaced. */
  saved_at: string;
  /** When the text was last written: the date to show. */
  written_at: string;
  reason: MemoVersionReason;
  chars: number;
};

/** A version with its text. */
export type MemoVersionText = MemoVersion & { body: string };

/** A waiting AI rewrite proposal for a note (#1084). */
export type MemoRewrite = {
  body: string;
  base_revision: number;
  agent: string;
  created_at: string;
};

/** What the user asks their remote agent to do on a public note or selection (#1101). */
export type MemoAssistAction =
  | 'fix'
  | 'clarify'
  | 'shorten'
  | 'expand'
  | 'translate'
  | 'structure'
  | 'link'
  | 'extract_actions';

/** A verified link suggestion returned by `assist_memo(action: 'link')` (#1101). */
export type AssistLinkSuggestion = {
  quote: string;
  kind: LinkKind;
  target: string;
  title: string;
};

/** An action item extracted by `assist_memo(action: 'extract_actions')` (#1101). */
export type AssistActionItem = {
  text: string;
  owner?: string | null;
  due?: string | null;
};

/** A waiting remote agent assist proposal for a public note (`memo_assists`, #1101). */
export type MemoAssist = {
  action: MemoAssistAction;
  selection?: string | null;
  original: string;
  text?: string | null;
  links?: AssistLinkSuggestion[];
  actions?: AssistActionItem[];
  base_revision: number;
  agent: string;
  created_at: string;
};

export type Memo = {
  id: number;
  /** One line, may be empty. */
  title: string;
  /** Markdown as typed. */
  body: string;
  project_id: number | null;
  confidential: boolean;
  /** `typed` for a note written by the user. */
  source: string;
  tags: string[];
  created_at: string;
  updated_at: string;
  /** Raised by every write that changes the title, the body, the project, the confidentiality or the tags (#1152). */
  revision: number;
  /** Waiting AI rewrite proposal (#1084), if any. */
  rewrite?: MemoRewrite | null;
  /** True while a rewrite job is pending or running for this note (#1084). */
  rewrite_pending?: boolean;
  /** Waiting remote agent assist proposal (#1101), if any. */
  assist?: MemoAssist | null;
  /** True while a remote agent assist job is pending or running for this note (#1101). */
  assist_pending?: boolean;
  /** RFC 3339 when pinned (#1171); absent/null when not pinned. Local presentation only. */
  pinned_at?: string | null;
  /** The folder holding the note (#1221), one of its project's; null at the project's root. */
  folder_id?: number | null;
};

/** Sort order of unpinned notes in `list_memo_summaries` (#1171). */
export type MemoSort = 'updated' | 'created' | 'title';

/** The filter of `list_memos` and `list_memo_summaries`: everything unset keeps every note; `query` searches the title and the body. */
export type MemoFilter = {
  query?: string;
  projectId?: number;
  noProject?: boolean;
  tag?: string;
  /** The notes of this folder and of its sub-folders (#1221). */
  folderId?: number;
  limit?: number;
  offset?: number;
  /** Keyset paging: the notes after this one in the list's order. */
  after?: MemoCursor;
  /** RFC 3339: the notes created at or after this instant. */
  createdFrom?: string;
  /** With `query` (`list_memo_summaries` only): best match first, the 200 best at most, no next page. */
  ranked?: boolean;
  /** Sort order for unpinned notes (#1171); defaults to `updated`. */
  sort?: MemoSort;
  /** When true, pinned notes are returned on the first page (`MemoPage.pinned`) and omitted from `MemoPage.memos` (#1171). */
  pinsFirst?: boolean;
  /** The « Notes » list (#1178): the notes of the day leave the list, `list_day_notes` gives them apart. */
  groupDayNotes?: boolean;
};

/** A note without its body (#1111): what lists show. */
export type MemoSummary = {
  id: number;
  title: string;
  /** The first line of the body with text, references read as their labels, 200 characters at most. */
  first_line: string;
  /** The next line with text, read the same way. */
  excerpt: string;
  project_id: number | null;
  confidential: boolean;
  source: string;
  tags: string[];
  created_at: string;
  updated_at: string;
  /** The note's revision (`Memo.revision`). */
  revision: number;
  /** RFC 3339 when pinned (#1171); absent/null when not pinned. */
  pinned_at?: string | null;
  /** RFC 3339 when moved to the 30-day trash (#1169); absent/null for active notes. */
  deleted_at?: string | null;
  /** The note's folder (`Memo.folder_id`, #1221). */
  folder_id?: number | null;
  /** `YYYY-MM-DD` when it is the note of that day (#1178); absent otherwise. */
  day?: string | null;
};

/**
 * A note folder (#1221): in one project (or « No project ») with its parent, which a sub-folder
 * shares. It has no confidentiality of its own.
 */
export type MemoFolder = {
  id: number;
  /** null for a folder at its project's root. */
  parent_id: number | null;
  project_id: number | null;
  name: string;
  /** Order among its siblings, from 0. */
  position: number;
  created_at: string;
  /** The notes directly in it (trash aside). */
  notes: number;
  /** The notes in it and in its sub-folders. */
  total: number;
};

/** A project's root in the folder tree (`project_id` null: « No project »). */
export type MemoFolderRoot = {
  project_id: number | null;
  /** The notes at the root, in no folder. */
  notes: number;
  /** Every note of the project. */
  total: number;
};

/** `list_memo_folders`: every folder, by `position` then id, and the root of « No project » (always, first) and of each project with notes. */
export type MemoFolderTree = { folders: MemoFolder[]; roots: MemoFolderRoot[] };

/**
 * Where a link between notes and a folder on disk stands (#1245): `syncing` before its first pass; `paused_confidential`,
 * its project is confidential (nothing written); `paused_deletions`, many files disappeared at once and wait for the
 * user (`resumeMemoSync`); `paused_elsewhere`, the folder is left to another of the user's computers (`kept_by`);
 * `missing`, the folder is gone (comes back by itself).
 */
export type MemoSyncState = 'syncing' | 'active' | 'paused_confidential' | 'paused_deletions' | 'paused_elsewhere' | 'missing';

/** A file of a linked folder the last pass could not read or write (`error` in the interface's language). */
export type MemoSyncFileError = { path: string; error: string };

/** A project root (`project_id`) or a note folder (`folder_id`) kept in step with the folder `dir` on disk (#1245). */
export type MemoSyncLink = {
  id: number;
  project_id: number | null;
  folder_id: number | null;
  dir: string;
  state: MemoSyncState;
  last_sync_at: string | null;
  last_error: string | null;
  /** Files written for its notes. */
  files: number;
  /** Conflict copies still out of the trash. */
  conflicts: number;
  /** Confidential notes of its scope, never written to the folder. */
  withheld: number;
  /** Files gone at once, waiting for the user's choice (`paused_deletions`). */
  pending_deletions: number;
  /** The computer that keeps the same folder (`paused_elsewhere`); `null`: none does any more, the user has one take over. */
  kept_by: string | null;
  /** Nothing is read nor written there until the user's devices are in step for the first time. */
  waiting: boolean;
  /** At most 20. */
  file_errors: MemoSyncFileError[];
  /** The folder is in a git repository: its history may keep what Khairan removes. */
  git: boolean;
  /** Wikilinks waiting for the user's choice after notes were renamed (#1279). */
  pending_wikilinks: PendingWikilinks | null;
};

/**
 * `notes` notes still name `renamed` renamed notes by their old name (`[[Name]]`), too many to be changed without
 * asking (`updateRenamedWikilinks`); `title`: the note renamed last.
 */
export type PendingWikilinks = { notes: number; renamed: number; title: string };

/** A folder about to be linked (`inspect_memo_sync_folder`): read without opening a file. */
export type MemoSyncPreview = { dir: string; name: string; git: boolean; notes: number; truncated: boolean };

/** What to do with the notes of the files gone at once (`resume_memo_sync`). */
export type MemoSyncDeletions = 'trash' | 'restore';

/** An address the other devices can reach this computer at. */
export type DeviceSyncAddress = { kind: 'wifi' | 'tailscale'; value: string };

/** An AI as its user knows it, and the company that offers it. Without a name: a command of their own, or one the computer does not say. */
export type DeviceSyncAi = { name?: string; company?: string };

/** Another device of the user, linked to this computer. */
export type DeviceSyncDevice = {
  id: string;
  name: string;
  type: 'computer' | 'phone';
  /** `never`: linked, but nothing was exchanged with it yet. */
  state: 'up_to_date' | 'syncing' | 'unreachable' | 'never';
  /** The way the two are in step by, else that of their last exchange. */
  via: 'wifi' | 'tailscale' | 'space' | null;
  /** The last complete exchange; by the space, when the other device wrote what was read last. */
  last_at: string | null;
  /** What keeps it from being synced, in the interface's language. */
  error: string | null;
  /** Its version of Khairan next to this one's: the older of the two leaves aside what the other one added. */
  version: 'same' | 'older' | 'newer';
  /** A computer whose version answers what is asked of its AI from another device, as far as is known. */
  answers: boolean;
  /** Its AIs that read what is asked of it: the `report` of a meeting, or a `question`. None: what they read stays on that computer. */
  ai: { report: DeviceSyncAi[]; question: DeviceSyncAi[] };
  /** It gave no answer when this device last went to it, whatever `state` says of when the two were last in step. */
  silent: boolean;
};

/** What became of the code made here: `shown`, it can be used; `used`, it linked `device`; `over`, tried too many times. */
export type DeviceSyncCodeState = { state: 'shown' | 'over' } | { state: 'used'; device: string };

/** Where the encrypted files go; `folder`: a folder the user picked, of no known service. */
export type DeviceSyncService = 'icloud' | 'google_drive' | 'onedrive' | 'dropbox' | 'nextcloud' | 'folder';

/**
 * The sync between the user's own devices, whole each time (`device_sync_status`, `steno://device-sync`): directly
 * (`direct`), through encrypted files in a folder of their online space (`space`), or both.
 */
export type DeviceSyncStatus = {
  /** This computer, as the others show it. */
  name: string;
  /** `addresses`: what a code can carry; `error`: why it cannot be reached. */
  direct: { on: boolean; port: number | null; addresses: DeviceSyncAddress[]; error: string | null };
  /**
   * `missing`: the folder is not there for now, the sync goes on once it is back. `last_at`: when it was last read and
   * written to the end, to the minute. `error`: what keeps it from being used, or that something in it could not be saved.
   */
  space: { service: DeviceSyncService; dir: string; state: 'active' | 'missing' | 'error'; last_at: string | null; error: string | null } | null;
  devices: DeviceSyncDevice[];
  /** The first link under way: objects done, out of `total`. */
  progress: { done: number; total: number } | null;
  /** Deleted on another device, too many to do the same here without asking (`deviceSyncAnswerDeletions`). */
  held: { notes: number; meetings: number; projects: number; folders: number } | null;
  /** The code made last, until it is cancelled (`deviceSyncCancelCode`). */
  code: DeviceSyncCodeState | null;
  /** Stopped until this computer is linked again: its data was `copied` from another one, or another device `removed` it. */
  paused: 'copied' | 'removed' | null;
  /**
   * On a phone: the images and files of its notes that are still on another device. `left`: how many, of `bytes` in all.
   * `waits`: what keeps them from coming by themselves, a `network` that costs nothing or `room` on the phone.
   * `any_network`: the user lets them come by any (`files_any_network`, `src/mobile/native.ts`). `null` on a computer.
   */
  files: { left: number; bytes: number; waits: 'network' | 'room' | null; any_network: boolean } | null;
  /** On a phone: those its computers listen to first, then those they listened to and those that something was asked about. */
  elsewhere: DeviceSyncElsewhere[];
};

/** A meeting that a linked computer listens to, or listened to. Nothing of what is said in it is on this phone. */
export type DeviceSyncElsewhere = {
  /** What the user's devices call it: `Request.asked_about` until it comes. */
  meeting: string;
  /** Which of `devices`. */
  device: string;
  /** Empty when it has none. */
  title: string;
  project_id: number | null;
  call_app: string | null;
  started_at: string;
  /** `away`: that computer is not heard for now. `over`: it comes once its summary is written there. */
  state: 'listening' | 'paused' | 'over' | 'away';
  /** When its computer was last heard, for one that is `away`; `null`: not since the app opened. */
  heard_at: string | null;
  /** Questions that wait for it here (`askedElsewhere`). */
  asked: number;
  /** Its id on this phone, once it came. */
  here: string | null;
};

/** One of the things `held` counts. `title`: empty for a note without a word, or a confidential one without a title; `at`: when a note was last written or a meeting started. */
export type DeviceSyncHeldItem = { kind: 'note' | 'meeting' | 'project' | 'folder'; id: string; title: string; at: string | null; confidential: boolean };

/** What was written here and that no other device was told of yet, by id (`device_sync_waiting`). `actions`: of meetings where nothing else was written. */
export type DeviceSyncWaiting = { notes: number[]; meetings: string[]; actions: number[] };

/** What links another device: good for 10 minutes, once. `qr`: the same as a QR code, one path on a grid of `size`, without its margin. */
export type DeviceSyncCode = { code: string; qr: { size: number; path: string }; expires_at: string };

/** A folder of an online space found on this computer. */
export type DeviceSyncSpaceChoice = { service: DeviceSyncService; dir: string };

/** Where a page of `list_memo_summaries` ends: its last note, given back as `after`. */
export type MemoCursor = { updated_at: string; id: number; key?: string | null };

/** A page of `list_memo_summaries`. `next`: null on the last page and for a ranked search; `total`: all pages together. */
export type MemoPage = { memos: MemoSummary[]; pinned?: MemoSummary[]; next: MemoCursor | null; total: number };

/** What `delete_memo` did (#1169): `trashed` false for a blank note deleted outright (nothing to restore). */
export type MemoDeletion = { trashed: boolean };
/** A line of the note of the day as the home screen shows it (#1178): plain text, `time` (`HH:MM`) for a line added from there. */
export type DayNoteLine = { time: string | null; text: string };
/** What the home screen shows of today's note: its last three lines, none when the note or its project is confidential. */
export type DayNote = { id: number; day: string; confidential: boolean; lines: DayNoteLine[]; line_count: number };
/** Some of the notes of the day, latest day first; `next`: the `before` of the next page, null on the last one. */
export type DayNotePage = { memos: MemoSummary[]; next: string | null; total: number };
/** A note of the day and the notes of the nearest days before (`previous`) and after it (`next`). */
export type DayNoteAround = { memo: MemoSummary; previous: number | null; next: number | null };

/** A meeting's notepad as the « Notes » list shows it (`list_meeting_notes`, #1297). `first_line` is empty for a confidential meeting; `updated_at`: when its last line was written. */
export type MeetingNoteSummary = { meeting_id: string; title: string | null; started_at: string; project_id: number | null; confidential: boolean; first_line: string; updated_at: string };
/** Where a page ends: the sort value of its last row (a date, or the normalized title) and its meeting. */
export type MeetingNoteCursor = { key: string; id: string };
export type MeetingNotesPage = { meetings: MeetingNoteSummary[]; next: MeetingNoteCursor | null; total: number };

/** What `delete_memos` did with several notes (#1242), each list in the order given. */
export type MemosDeletion = {
  /** Moved to the trash. */
  trashed: number[];
  /** Blank notes deleted outright: nothing to restore. */
  removed: number[];
  /** Unknown, or already in the trash: left alone. */
  not_found: number[];
};

/** What `move_memos` did with several notes (#1242), each list in the order given. */
export type MemosMove = {
  /** Now at the destination (those already there included). */
  moved: number[];
  /** Unknown or trashed: left alone. */
  not_found: number[];
};

/** A meeting of the trash (`list_trashed_meetings`, #1258). */
export type TrashedMeeting = Meeting & { deleted_at: string };
/** A page of the meetings' trash. */
export type MeetingTrashPage = { meetings: TrashedMeeting[]; total: number };
/** What `trash_meeting` did: `trashed` false for a blank planned meeting, removed at once. */
export type MeetingDeletion = { trashed: boolean };
/** What `restore_meetings` did. */
export type MeetingsRestoration = { restored: string[]; not_found: string[] };
/** A page of trashed notes (`list_trashed_memos`, #1169). */
export type MemoTrashPage = { memos: MemoSummary[]; total: number };

/**
 * A file attached to a note (#1095). Its content is never in the API's data: shown or downloaded from
 * `stenofile://localhost/<id>` (app) or `/api/files/<id>` (`steno serve`). `inline`: a PNG, JPEG, GIF or
 * WebP image (read from its content) shown in the note; any other file is served as a download.
 */
export type MemoFile = {
  id: number; memo_id: number; name: string; mime: string; size: number; added_at: string; inline: boolean;
  /** The paths by which the note's text embeds it (`![[image.png]]`, `![](Images/image.png)`), as typed (#1277). */
  embeds: string[];
};

/**
 * A file attached to a note on another of the user's devices, whose content has not come here yet. `uid`: its name on
 * every device, by which the note's text cites it (`steno:file/~<uid>`) until it comes. `inline`, `embeds`: as in `MemoFile`.
 */
export type AwaitedFile = { uid: string; name: string; mime: string; size: number; inline: boolean; embeds: string[] };

/** A note template as the menus list it (#1172): no text. `id` is negative for a built-in one. */
export type NoteTemplate = { id: number; name: string; confidential: boolean; builtin: boolean };

/** What a note made from a template takes (#1172). `project_id`: `null` when gone or archived. */
export type NoteTemplateText = { body: string; tags: string[]; project_id: number | null; confidential: boolean };

/** Space the attached files take on disk (`files/` in the data folder), each content once. */
export type MemoFilesUsage = { files: number; bytes: number };

/** What a write did to a note: created or body changed (`body`), something else (`meta`), deleted. */
export type MemoChangeKind = 'body' | 'meta' | 'deleted';

/**
 * Payload of `steno://memos`: which note changed, how, and its summary as stored now (`null` when
 * deleted). `id: null`: several notes changed at once (a project change, notes made confidential
 * by a reference); the lists read again.
 */
/** `write_id`: the `writeId` given to the `create_memo` or `update_memo` that made the change (#1125), `null` for any other write. */
/**
 * `links_changed`: the write changed what the note cites (a reference added or removed, a new note that cites
 * something); an open « Cité dans » reads again only then, on a deletion and for several notes (#1094).
 */
export type MemosChanged = { id: number | null; change: MemoChangeKind; memo: MemoSummary | null; write_id: number | null; links_changed: boolean };

/** What a note can cite (#1092): the kind of a `steno:` address. */
export type LinkKind = 'note' | 'meeting' | 'extract' | 'person' | 'project' | 'action' | 'decision';
/** A reference: a decimal id (note, extract, project), the meeting id, the person's key, or `<meeting id>/<id>` (action, decision). */
export type LinkRef = { kind: LinkKind; target: string };
/**
 * A note that cites something, as « Cité dans » lists it (`list_backlinks`, #1094). `title`: as the lists name the
 * note (« Note confidentielle » for a confidential one without title). `snippet`: the line that cites the target, as
 * plain text, cut around the reference; empty for a confidential note.
 */
export type Backlink = { memo_id: number; title: string; confidential: boolean; updated_at: string; snippet: string };
/** A page of `list_backlinks`: `next` is the `cursor` of the next page; `total`, how many notes cite the target. */
export type BacklinkPage = { backlinks: Backlink[]; next: MemoCursor | null; total: number };
/** What `find_link_targets` offers (`[[` and `@` autocomplete). */
export type LinkTarget = {
  kind: LinkKind;
  target: string;
  /** The current title (a note's is cut to 120 characters). */
  title: string;
  /** A note's last change, a meeting's start, the start of the meeting of an extract, an action or a decision, a person's last meeting; null for a project. */
  date: string | null;
  /** The title of the meeting of an extract, an action or a decision. */
  meeting: string | null;
  project_id: number | null;
  project: string | null;
  /** Always false for a person. */
  confidential: boolean;
  /** What a `[[Name]]` names this note by in the citing note (`memoId`): both are in one linked folder. */
  wikilink?: string | null;
};
/** `deleted`: the target is gone (or the address is not valid); `not_in_report`: an action or a decision a new summary replaced. */
export type LinkStatus = 'found' | 'deleted' | 'not_in_report';
/** What a chip shows (`resolve_links`). */
export type ResolvedLink = {
  kind: LinkKind;
  /** As given. */
  target: string;
  status: LinkStatus;
  /** The current title; null when the target is not found, and for an action or a decision without text. */
  title: string | null;
  date: string | null;
  /** The meeting of a meeting, an extract, an action or a decision (also when `not_in_report`). */
  meeting_id: string | null;
  /** The first sentence of an extract. */
  segment_id: number | null;
  /** The key of the person a spelling was merged into. */
  person_key: string | null;
  /** The current flag; the last one seen for a target that is gone. */
  confidential: boolean;
  /** Whether the action found is done; absent for anything else. */
  done?: boolean;
};

/** A person met in meetings (#1035), as a link to their page (`#/people/<key>`). */
export type PersonRef = { key: string; name: string };
/** A person found by `find_people`. */
export type PersonSummary = { key: string; name: string; meetings: number; last_met: string };
/** One way a person's name is written in the meetings; `merged`: merged by hand into them. */
export type PersonSpelling = { name: string; key: string; merged: boolean };
/** A meeting of a person's page, with what they were in it. */
export type PersonMeeting = Meeting & { roles: ('guest' | 'speaker' | 'owner')[] };
/** A person's page (`get_person`), built from the meetings only. */
export type Person = {
  key: string;
  name: string;
  spellings: PersonSpelling[];
  meetings: PersonMeeting[];
  open_actions: Action[];
  decisions: Decision[];
};

export type Segment = {
  id: number;
  meeting_id: string;
  seq: number;
  ts: string;
  t0: number | null;
  t1: number | null;
  channel: Channel;
  speaker: string;
  text: string;
  private: boolean;
  is_echo: boolean;
  request_id: string | null;
  /** Corrected by hand (`edit_segment`): the text it was transcribed with; `null` otherwise. */
  original_text: string | null;
};

export type Speaker = { label: string; display_name: string | null };

/** What is known of the voice of one speaker of a meeting (`meeting_voices`, D-027). */
export type MeetingVoice = {
  label: string;
  /** Naming this speaker may remember their voice. */
  can_remember: boolean;
  /** The name this speaker has is one of the remembered people. */
  remembered: boolean;
  /** The remembered person this voice sounds like, to accept or refuse. */
  proposed_name: string | null;
};

/** A person whose voice is remembered on this computer. */
export type RememberedVoice = {
  id: string;
  name: string;
  /** Start of the last meeting their voice comes from (RFC 3339). */
  last_meeting: string;
  /** Meetings their voice comes from. */
  meetings: number;
};

/** A line of the notepad (#944). `text` is Markdown as typed: a `#` heading or a `-` list item keeps the outline. */
/** A sentence of an extract, read from the transcript as it is now. */
export type ExtractSentence = {
  segment_id: number;
  ts: string;
  t0: number | null;
  t1: number | null;
  /** The speaker's label (`Moi`, `Eux-2`…). */
  speaker: string;
  /** The name the user gave that speaker, if any. */
  display_name: string | null;
  text: string;
};

/**
 * A passage of a meeting's transcript the user saved (issue #947): it points at its sentences
 * (never an aside or an echo), so a retranscription or a renamed speaker shows in it.
 */
export type Extract = {
  id: number;
  meeting_id: string;
  meeting_title: string | null;
  meeting_started_at: string;
  project_id: number | null;
  /** Start and end of the passage on the transcript's timeline (seconds); null without times. */
  t0: number | null;
  t1: number | null;
  /** The user's one-line title or comment. */
  title: string | null;
  created_at: string;
  updated_at: string;
  /** Empty when the passage is no longer in the transcript. */
  sentences: ExtractSentence[];
};

/**
 * A chapter of a meeting's transcript (issue #1030): a topic its summary found, starting at a
 * sentence (never an aside or an echo). Replaced when the summary is written again.
 */
export type Chapter = {
  id: number;
  meeting_id: string;
  /** The sentence it starts at, its time (RFC 3339) and its start on the transcript's timeline. */
  segment_id: number;
  ts: string;
  t0: number | null;
  /** One line, 120 characters at most. */
  title: string;
};

/**
 * An extract the summary suggests for a moment behind a decision or an action (issue #1030): it is
 * not an extract until the user keeps it. Never of a confidential meeting.
 */
export type ExtractSuggestion = {
  id: number;
  meeting_id: string;
  /** What it is about (the decision or the action). */
  title: string;
  t0: number | null;
  t1: number | null;
  sentences: ExtractSentence[];
};

export type Note = {
  id: number;
  meeting_id: string;
  /** When it was started (RFC 3339). */
  ts: string;
  text: string;
  source: 'user' | 'voice' | 'shared' | 'import';
  /** Seconds on the transcript's timeline when started while listening; null after the meeting. */
  at_s: number | null;
  /** `mark`: "mark this moment" (`text`: an optional label). */
  kind: 'text' | 'mark';
  /** Started during an aside: shown to the user only. */
  private: boolean;
};

export type RequestStatus = 'queued' | 'running' | 'done' | 'error' | 'cancelled' | 'refused';
export type Intent = 'search' | 'check' | 'note' | 'recap' | 'cancel' | 'stop' | 'history';
export type Tier = 'quick' | 'search' | 'summary';

export type Request = {
  id: string;
  meeting_id: string | null;
  created_at: string;
  origin: 'voice' | 'text' | 'hotkey' | 'cli';
  intent: Intent;
  query: string;
  context_seconds: number | null;
  tier: Tier;
  status: RequestStatus;
  started_at: string | null;
  finished_at: string | null;
  error: string | null;
  summary: string | null;
  answer_md: string | null;
  tools_used: string[];
  /** Question sur les réunions de ce projet seulement. */
  project_id?: number | null;
  /** The meeting on a linked computer that it is about (`DeviceSyncElsewhere.meeting`), until `meeting_id` takes its place. */
  asked_about?: string | null;
};

export type Report = {
  meeting_id: string;
  markdown: string;
  generated_at: string;
  provider: string | null;
  model: string | null;
  correlated: boolean;
  version: number;
  /** Written by hand (`edit_report`), not by the agent. */
  edited: boolean;
  /** True when the correlation ran with `steno` ticked and a public note has since turned confidential or been deleted (#1191). */
  correlation_stale?: boolean;
};

export type ReportVersion = { version: number; generated_at: string; correlated: boolean; edited: boolean };

export type ReportRef = {
  id: number;
  kind: string;
  ref: string;
  title: string | null;
  url: string | null;
  verified: boolean;
  note: string | null;
};

export type Decision = {
  id: number;
  meeting_id: string;
  text: string;
  created_at: string;
  /** Réunion du projet dont une décision a remplacé celle-ci ; absent tant qu'elle tient. */
  replaced_in?: string | null;
  /** Texte de la décision qui l'a remplacée. */
  replaced_by?: string | null;
  /** Title of its meeting, given by `list_decisions` only. */
  meeting_title?: string | null;
  /** Transcript sentences its summary names; absent when none. */
  source?: ItemSource;
};

/** Transcript sentences a decision or an action comes from: in transcript order, never an aside or an echo. */
export type ItemSource = { segment_ids: number[]; t0: number | null; t1: number | null };

export type Action = {
  id: number;
  meeting_id: string;
  owner: string | null;
  /** Name given to the owner's speaker label in its meeting, when there is one (listed actions). */
  owner_display_name?: string | null;
  text: string;
  due: string | null;
  status: 'open' | 'done';
  meeting_title?: string | null;
  meeting_started_at?: string;
  /** Dernière vérification par l'agent : une proposition que l'utilisateur confirme. */
  check?: ActionCheck;
  /** Transcript sentences its summary names; absent when none. */
  source?: ItemSource;
  /** What a later meeting says of it, when that is « done » and the user has not answered (#1664). */
  said_done?: ActionSaidDone;
  /** Open, without a due date, and not a word of it for a month (`list_actions` only). */
  ask_again?: boolean;
};

/** A meeting that says an open action is done: the sentences that say it. A suggestion, never an action ticked. */
export type ActionSaidDone = {
  meeting_id: string;
  meeting_title: string | null;
  meeting_started_at: string;
  quote: string;
  source: ItemSource;
};

export type ActionCheck = {
  status: 'done' | 'in_progress' | 'not_started' | 'unknown';
  evidence: string;
  url: string | null;
  checked_at: string;
  /** True when this check ran with `steno` ticked and a public note has since turned confidential or been deleted (#1191). */
  stale?: boolean;
};

export type Draft = { id: number; kind: string; target: string | null; body: string; created_at: string };

export type MeetingDetail = {
  meeting: Meeting;
  speakers: Speaker[];
  notes: Note[];
  requests: Request[];
  report: Report | null;
  /** The current summary with its decisions and actions as corrected, when that differs from `report.markdown`. */
  corrected_report?: string;
  /** The summary in other languages (#1028); absent without a summary. */
  translations?: ReportTranslations;
  /** The transcript in other languages (#1028); absent while listening and without a sentence. */
  transcript_translations?: TranscriptTranslations;
  report_versions: ReportVersion[];
  refs: ReportRef[];
  decisions: Decision[];
  actions: Action[];
  drafts: Draft[];
  /** Origin of a meeting imported from a `.steno` file; absent for the user's own meetings. */
  import?: MeetingImport | null;
  /** Imported from another tool's file (`import_transcript`); absent otherwise. */
  origin?: MeetingOrigin | null;
  /** The meeting's tags (#1034), in reading order; absent when none. */
  tags?: string[];
  /** The people of the meeting (#1035), links to their page, in reading order; absent when none. */
  people?: PersonRef[];
  /** What is kept about its points to raise (#1098); absent when nothing is. */
  point_states?: NotePoint[];
  /** The open actions of the project's earlier meetings that this one says are done; absent when none. */
  actions_said_done?: Action[];
};

/**
 * The translations of a meeting's summary (#1028), without their text (`report_translation`).
 * `job`: the one being written (no `error`) or the last one that failed; `unavailable`: why none can
 * be asked, in the interface language.
 */
export type ReportTranslations = {
  source_language?: string;
  list: ReportTranslation[];
  job?: TranslationJob;
  unavailable?: string;
};
export type ReportTranslation = { language: string; agent: string; created_at: string; outdated: boolean };
export type TranslationJob = {
  language: string;
  error?: string;
  quota_agent?: string;
  quota_until?: string;
  waiting_local?: boolean;
};
/**
 * The translations of a meeting's transcript (#1028), without their text (`transcript_translation`).
 * `total`: the sentences a translation covers; `job` and `unavailable` as for the summary.
 */
export type TranscriptTranslations = {
  total: number;
  list: TranscriptTranslation[];
  job?: TranslationJob;
  unavailable?: string;
};
/** `done`: sentences translated; `agent` and `created_at`: of the last one. */
export type TranscriptTranslation = { language: string; done: number; agent: string; created_at: string };
export type TranslatedSentence = { segment_id: number; text: string };
/** What a translation would send; `agent` `local`: the local AI, on this computer. */
export type TranscriptTranslationPlan = { sentences: number; requests: number; agent: string };
/** A point's state: covered, not covered, or not checked. */
export type PointState = 'covered' | 'not_covered' | 'unverified';
/** The planned meeting a point was carried over to; `started_at` is null once it is deleted. */
export type CarriedTo = { meeting_id: string; title: string | null; started_at: string | null };
/** What is kept about a point to raise, on its line of the notepad. */
export type NotePoint = { note_id: number; state: PointState | null; by: 'summary' | 'user' | null; at_s: number | null; segment_id: number | null; carried: CarriedTo | null };
/** A point just carried over: its line, and the lines added to the other meeting. */
export type CarriedPoint = { note_id: number; copy_id: number; detail_ids: number[] };

/** Where a meeting imported from another tool's file comes from. */
export type MeetingOrigin = {
  /** `file`: a transcript file; `granola`: a Granola export. */
  kind: 'file' | 'granola';
  /** The file's name. */
  name: string;
  imported_at: string;
};

export type MeetingImport = {
  /** Name of the person who shared it, when the file gives one. */
  from: string | null;
  imported_at: string;
  /** When the file was written (its revision), RFC 3339 UTC. */
  exported_at: string;
};

/** What a `.steno` file holds, a meeting or a project (`inspect_meeting_file`); nothing is written. */
export type SharePreview = {
  kind: 'meeting' | 'project';
  sender: string | null;
  exported_at: string;
  transcript: boolean;
  meetings: SharedMeetingPreview[];
  /** A meeting file: the local meeting it already is. Always `null` for a project file (each meeting says it). */
  existing: ExistingMeeting | null;
  /** A project file: its project, and the local project that has its share id; `null` for a meeting file. */
  project?: SharedProjectPreview | null;
  /**
   * A meeting file not here yet: the user's meetings that took place at the same time, where it may
   * be merged (the longest overlap first). Empty otherwise.
   */
  merge_candidates?: MergeCandidate[];
};

/**
 * The local meeting a shared one already is (the user's own, one imported before, or the one it was
 * merged into: `merged`). `from`: sender named by the file it was imported (or merged) from (`null`
 * for the user's own meeting). Names are free text, informative only: show both before the user
 * chooses to update.
 */
export type ExistingMeeting = { meeting_id: string; newer: boolean; from: string | null; merged?: boolean };

/** A meeting of the user's that took place while the file's meeting did: where it may be merged. */
export type MergeCandidate = {
  meeting_id: string;
  title: string | null;
  started_at: string;
  ended_at: string | null;
  /** Whole seconds both meetings lasted at the same time. */
  overlap_seconds: number;
  confidential: boolean;
};

/** A meeting file merged into one of the user's meetings (`merge_meeting_file`). */
export type MergeOutcome = {
  meeting_id: string;
  sentences_added: number;
  /** Sentences of the file the meeting already had (its own kept). */
  sentences_skipped_as_duplicates: number;
  actions_added: number;
  decisions_added: number;
  refs_added: number;
  /** A new summary is queued (as « Régénérer » does). */
  summary_queued: boolean;
};

export type SharedMeetingPreview = {
  share_id: string;
  title: string;
  started_at: string;
  ended_at: string | null;
  segments: number;
  decisions: number;
  actions: number;
  /** The summary's links to code and tools. */
  refs: number;
  /** The local meeting it already is. */
  existing?: ExistingMeeting | null;
};

/** The project of a `.steno` project file, and the local project that has its share id (where its meetings go by default). */
export type SharedProjectPreview = {
  share_id: string;
  name: string;
  existing: { project_id: number; name: string; archived: boolean } | null;
};

export type ImportOutcome = { meeting_id: string; status: 'created' | 'existing' | 'updated' };

/** A meeting of a project left out of its `.steno` file, named before the file is written. */
export type LeftOutMeeting = { meeting_id: string; title: string | null; started_at: string; reason: 'confidential' | 'live' };

/** What a project's `.steno` file would hold now (`preview_project_file`); nothing is written. */
export type ProjectFilePreview = { meetings: number; left_out: LeftOutMeeting[] };

/** A project's `.steno` file (`export_project_file`): the file in base64 and the meetings left out of it. */
export type ProjectFileExport = { data: string; left_out: LeftOutMeeting[] };

/** A project file imported: the project (`project_created`: made by this import) and each of its meetings. */
export type ProjectImportOutcome = { project_id: number; project_created: boolean; meetings: ImportOutcome[] };

/** Why an item of a bulk deletion is left out. */
export type BulkSkipReason = 'live' | 'planned' | 'not_found' | 'failed';

/** An item left out of a bulk deletion: never deleted, never silently. */
export type BulkSkipped<Id> = {
  id: Id;
  /** The meeting's title or the project's name; `null` when there is none, or not found. */
  title: string | null;
  reason: BulkSkipReason;
};

/**
 * Several meetings (`Id` = string) or projects (`Id` = number) deleted at once, or what would be
 * (preview): `deleted` in the order given, `skipped` with the reason.
 */
export type BulkOutcome<Id> = {
  deleted: Id[];
  skipped: BulkSkipped<Id>[];
  /** Projects only: meetings of the deleted projects, deleted with them or detached. */
  meetings?: number;
};

/** A `.steno` file read from a path (`open_meeting_file`): its content, imported as previewed. */
export type OpenedMeetingFile = {
  /** The file as read, in base64: what `import_meeting_file` takes. */
  data: string;
  preview: SharePreview;
};

/** The items shared at once in one archive: meetings, or projects (with their meetings). */
export type ShareSelection = { meetingIds: string[] } | { projectIds: number[] };

/** A selected item left out of the archive, named before it is written. */
export type SelectionLeftOut = {
  /** The meeting's id, or the project's. */
  id: string | number;
  /** The meeting's title or the project's name; `null` when there is none, or not found. */
  title: string | null;
  reason: 'confidential' | 'planned' | 'live' | 'not_found';
};

/** What sharing a selection does (`preview_share_selection`: nothing written; or once written). */
export type SelectionShare = {
  /** `.steno` files in the archive: one per meeting, or per project. */
  files: number;
  left_out: SelectionLeftOut[];
  /** Projects only: their meetings left out of their files. */
  meetings_left_out: LeftOutMeeting[];
};

/** The archive of a selection (`export_selection_archive`), in base64, with its proposed name. */
export type SelectionArchive = SelectionShare & { data: string; name: string };

/** The archive of a selection saved by the app (`save_selection_archive`). */
export type SavedSelectionArchive = SelectionShare & { path: string };

/** A `.steno` file of an archive (`inspect_archive`): what it holds, or why it cannot be read. */
export type ArchiveFilePreview = { name: string; preview: SharePreview | null; error: string | null };

/** What an archive of `.steno` files holds, file by file, in its order. */
export type ArchivePreview = { files: ArchiveFilePreview[] };

/** What importing a file of an archive did: a meeting file, a project file, or why it was not imported. */
export type ArchiveFileOutcome = {
  name: string;
  meeting: ImportOutcome | null;
  project: ProjectImportOutcome | null;
  error: string | null;
};

/** What importing an archive did (`import_archive`), file by file. */
export type ArchiveImportOutcome = { files: ArchiveFileOutcome[] };

export type SearchHit = {
  meeting_id: string;
  title: string | null;
  started_at: string;
  /** `title`: the meeting itself, found by its title. */
  kind: 'title' | 'segment' | 'report' | 'note' | 'extract' | 'memo' | 'memo_file';
  snippet: string;
  ts: string | null;
  /** The sentence a `segment` hit comes from, or an `extract` hit's first one (the transcript opens at it); null for a report. */
  segment_id: number | null;
  /** The extract an `extract` hit is; absent for the other kinds. */
  extract_id?: number | null;
  /** The note a `memo` hit is (its `meeting_id` is then empty), or the note of a `memo_file` hit's file; absent for the other kinds. */
  memo_id?: number | null;
  /** The attached file a `memo_file` hit is (its name or its text matched); absent for the other kinds. */
  file_id?: number | null;
  /** That file's name. */
  file_name?: string | null;
};

export type LiveState = {
  state: 'idle' | 'listening' | 'paused' | 'processing';
  meeting: Meeting | null;
  levels: { me: number; them: number };
  aside: boolean;
  /** Micro coupé dans Khairan : vos paroles ne sont pas transcrites. */
  mic_muted: boolean;
  sidecar: 'running' | 'starting' | 'stopped' | 'missing' | 'error';
  last_error: string | null;
  /** What is transcribed, when it is not the sound of the call's app: nobody until the model is downloaded, only the microphone for now, or all that the output plays. Nothing failed. */
  capture_notice?: string | null;
  pending_requests: number;
  /** Appel en cours dans une app de visio surveillée. N'entraîne jamais de démarrage automatique. */
  call: LiveCall;
  /** The call the meeting started from has ended and listening goes on (#1291). */
  call_ended: boolean;
  /** The meeting being listened to keeps its audio once it ends (D-004): shown while on. */
  keep_audio: boolean;
  /** Recorder inside the app (a phone): seconds of sound recorded so far, pauses left out. */
  recorded_s?: number | null;
  /** Same: paused by something else than the user, until they resume. `at_s`: the second of the recording it stopped at. */
  interrupted?: { reason: 'call' | 'app' | 'microphone'; at_s: number } | null;
  /** Same: seconds of sound the phone still has room for, when little is left. */
  space_left_s?: number | null;
  /** Same: how far the text of a stopped meeting is, in seconds of sound. */
  writing?: { meeting_id: string; speakers: boolean; done_s: number; total_s: number } | null;
};

/** State of an in-progress or last-finished voice dictation (`steno://dictation`, #1083). */
export type DictationStatus = {
  id: string | null;
  state: 'idle' | 'recording' | 'transcribing' | 'done' | 'empty' | 'error';
  /** Target note for in-editor dictation, or the newly created note once `done`. */
  memo_id: number | null;
  /** Transcribed text once `done` (`null` for standalone confidential notes and non-main windows). */
  text: string | null;
  confidential: boolean;
  error: string | null;
  /** Microphone level in dBFS while `recording` (`null` otherwise). */
  level: number | null;
};

/** Kept audio of a meeting (D-004). Never the audio itself: the player reads it from its own address. */
export type MeetingAudio = {
  meeting_id: string;
  /** `on`: kept once the meeting ends; `failed`: see `error`. */
  state: 'off' | 'on' | 'kept' | 'failed';
  /** Size on disk, in bytes. */
  bytes: number;
  /** Length, asides cut. */
  duration_s: number;
  mime: string | null;
  /** Spans of the sentence clock cut from the file (asides). */
  cuts: [number, number][];
  error: string | null;
  /** Sentences the audio has nothing for (merged from a received `.steno` file): never played. */
  no_audio: number[];
};

export type LiveCall = { active: boolean; app: string | null; app_name: string | null; title: string | null };

export type AgentInfo = {
  id: string;
  name: string;
  support: 'supported' | 'experimental' | 'generic';
  installed: boolean;
  version: string | null;
  error: string | null;
  capabilities: {
    resume_session: boolean;
    stream_json: boolean;
    read_only_files: boolean;
    tool_deny_list: boolean;
    extra_dirs: boolean;
    /** Khairan ne limite pas les fichiers lus par cet agent : un avertissement s’affiche quand on le choisit. */
    reads_any_file: boolean;
    /** L’agent peut écrire des fichiers malgré la lecture seule demandée par Khairan (D-008) : avertissement, sans blocage. */
    may_write_files: boolean;
  };
  /** Niveaux de réflexion acceptés par le CLI (ex. low…max) ; vide = non réglable. */
  efforts: string[];
  /** `true` : `list_models` interroge le CLI ; `false` : suggestions et saisie libre. */
  lists_models: boolean;
};

/** Modèle proposé par `list_models` (la saisie libre reste possible). */
export type ModelInfo = { id: string; name: string; note: string | null };

/** Périphérique audio (UID Core Audio stable d'un branchement à l'autre). */
export type AudioDevice = {
  id: string;
  name: string;
  /** Périphérique par défaut du système. */
  default: boolean;
  transport: 'builtin' | 'usb' | 'bluetooth' | 'virtual' | 'aggregate' | 'other';
};
export type AudioDevices = { inputs: AudioDevice[]; outputs: AudioDevice[] };

export type Connector = {
  id: number;
  provider: string;
  name: string;
  status: string;
  detected_at: string;
  use_live: boolean;
  use_correlation: boolean;
  write_blockable: boolean;
};

export type Repo = {
  id: number;
  label: string;
  path: string;
  use_live: boolean;
  use_correlation: boolean;
  exclude_globs: string;
};

export type WakeCheck = {
  warnings: string[];
  errors: string[];
  syllables: number;
  history_count: number;
  meetings_scanned: number;
};

export type VariantCheck = { accepted: string[]; rejected: { variant: string; reason: string }[] };

export type WakeDetect = { detected: boolean; intent: string | null; query: string | null };

/** What `wake_test_record` heard. */
export type WakeText = { text: string };

/** Droits demandés par Khairan (macOS ; sous Linux, seul l'état de la capture micro / audio des apps compte). */
/**
 * A calendar file or address of this computer (`list_calendar_sources`, Settings on Windows and Linux). A private address is a secret:
 * only its computer's name comes back, never the address nor the file's path; no label when that name is not sure.
 */
export type CalendarSource = {
  id: string;
  /** `list`: the list that a user of Linux writes by hand, when it cannot be read. */
  kind: 'address' | 'file' | 'refused' | 'list' | string;
  label: string | null;
  name: string | null;
  state: 'ok' | 'unreadable' | 'unreachable' | 'pending' | 'refused' | string | null;
  /** Linux: a line of the user's own `calendars.txt`, which Khairan shows and never changes. */
  by_hand: boolean;
};

export type PermissionKind = 'microphone' | 'system_audio' | 'accessibility' | 'calendar';
export type PermissionValue = 'granted' | 'denied' | 'unknown';
export type Permissions = Record<PermissionKind, PermissionValue> & {
  /** Capture audio démarrée : état à jour, demandes possibles. */
  available: boolean;
  /** Système du cœur (absent d'un cœur plus ancien). */
  platform?: 'macos' | 'linux' | 'windows' | 'other';
  /** Linux : serveur son joignable (« PulseAudio (on PipeWire 1.0.5) »), `null` s'il est introuvable. */
  sound_server?: string | null;
  /** Session graphique : `wayland`, `x11`, `null` si inconnue. */
  session?: string | null;
  /** Raccourcis globaux utilisables (`false` sous Wayland), `null` si l'app ne l'a pas encore indiqué. */
  global_shortcuts?: boolean | null;
  /** Ligne de commande de l'app à compléter par `--toggle`, `--aside`, `--note` ou `--show`. */
  app_command?: string | null;
};

export type DoctorItem = {
  name: string;
  status: 'ok' | 'warn' | 'error';
  message: string;
  fix: string | null;
};

export type TestAgentResult = { ok: boolean; message: string; duration_ms: number };

// --- Réglages (contracts.md §4) ---

export type VoiceVerbs = {
  search: string[];
  check: string[];
  note: string[];
  recap: string[];
  cancel: string[];
  stop: string[];
};

/** App de visio surveillée (réglage `audio.call_apps`). */
export type CallApp = {
  id: string;
  name: string;
  /** macOS : préfixes d'identifiant de bundle (auxiliaires compris). Linux : nom d'exécutable ou identifiant Flatpak / Snap (préfixe, sans casse). */
  bundles: string[];
  enabled: boolean;
  /** Navigateur : tout le son du navigateur est capté, autres onglets compris. */
  browser: boolean;
};

/** Choix pour un usage (contracts.md §4 `agent.tiers`) ; chaînes vides = défaut. */
export type AgentTier = {
  /** Vide = agent par défaut (`agent.provider`). */
  agent: string;
  /** Vide = modèle par défaut du CLI ; texte libre accepté. */
  model: string;
  /** Niveau de réflexion ; vide = défaut du CLI. */
  effort: string;
};
export type AgentTiers = { search: AgentTier; summary: AgentTier; quick: AgentTier };

export type Settings = {
  agent: {
    provider: string;
    /** Choix par usage : recherches, compte rendu, notes et récapitulatifs. */
    tiers: AgentTiers;
    /** Ancien format (modèle par niveau pour l'agent par défaut) : n'est plus affiché, conservé tel quel. */
    models: { quick: string; search: string; summary: string };
    custom_command: string;
    allow_api_key: boolean;
    max_parallel: number;
    timeouts_s: { quick: number; search: number; summary: number };
    live_tool_budget: number;
    live_context_seconds: number;
    /** Recherches : l'agent peut utiliser les skills de l'utilisateur (Claude Code). */
    use_skills: boolean;
    /** Agent de secours quand le quota de l'agent choisi est épuisé (identifiant ; vide = désactivé). */
    quota_backup?: string;
    /** Modèle local (identifiant du catalogue) qui rédige les comptes rendus avec l'agent `local` ; vide = celui par défaut. */
    local_model: string;
  };
  voice: {
    wake_word: string;
    strict: boolean;
    prefixes: string[];
    variants: string[];
    verbs: VoiceVerbs;
    feedback: 'none' | 'system' | 'headset';
    /** UID de la sortie où jouer le signal ; `null` = sortie par défaut. */
    feedback_device: string | null;
  };
  audio: {
    /** Proposer de démarrer l'écoute quand un appel commence dans une app surveillée (notification seulement). */
    auto_detect_calls: boolean;
    /** Signaler la fin de l'appel d'une réunion écoutée : l'écoute continue jusqu'à l'arrêt (#1291). */
    call_end_notice: boolean;
    /** UID du micro choisi ; `null` = micro par défaut du système. */
    input_device: string | null;
    /** Nom du micro au moment du choix (affiché s'il est débranché). */
    input_device_name: string | null;
    /** Apps de visio surveillées. */
    call_apps: CallApp[];
    silence_ms: number;
    vocabulary: string[];
    shortcuts: { toggle: string; aside: string; quick_note: string; mark: string; dictate: string; dictate_here: string; new_note: string; capture: string };
    /** « Dicter ici » (macOS): how its text goes where the cursor is; `paste` is never used in a confidential meeting. */
    dictation_insertion: 'type' | 'paste';
    /** « Dicter ici » also keeps the text as a dictated note; off by default. */
    dictation_keep_copy: boolean;
    /** Retranscription de fin de réunion, langue imposée (`fr`…) ; `off` = transcription du direct. `auto` (default): the interface language. */
    final_transcription?: string;
    /** macOS: island at the top centre of the screen while listening (the core fills it in: on by default). */
    island: boolean;
  };
  correlation: { mode: 'off' | 'on_demand' | 'auto'; budget: number; exclude_words: string[] };
  privacy: {
    audio_retention_days: number;
    transcript_retention_days: number | null;
    auto_export_dir: string | null;
    /** Note-vault format (Obsidian…) of the automatic export: readable names, YAML header, tasks. */
    auto_export_vault: boolean;
    /** Note-vault format: [[wikilinks]] to the project and the participants. */
    auto_export_wikilinks: boolean;
    excluded_titles: string[];
    /** Rappeler, au début de l'écoute, de prévenir les participants. */
    consent_reminder: boolean;
    /** Message d'information à coller dans le chat de l'appel. */
    consent_message: string;
    /** Compte rendu par l'IA locale pour les réunions confidentielles (D-001), si un modèle est téléchargé. */
    confidential_local_summary: boolean;
    /** New meetings keep their audio to play it from the transcript (D-004). Off by default. */
    keep_meeting_audio: boolean;
    /** « Retenir la voix des personnes » (D-027); off by default. */
    remember_voices: boolean;
  };
  profile: {
    name: string;
    role: string;
    team: string;
    jira_key_pattern: string;
    theme?: 'auto' | 'light' | 'dark';
    /** Colour theme (`COLOR_THEMES` in `themes.ts`), light or dark as `theme` says. */
    color_theme?: string;
    /** Dock (macOS) or window (Linux) icon (`theme` or one of `APP_ICONS` in `appIcons.ts`). */
    app_icon?: string;
    language?: 'auto' | 'fr' | 'en';
    /** Desktop app: start at login, in the menu bar without a window (`null` until chosen). */
    launch_at_login?: boolean | null;
    /** The `/` key alone jumps to the search field (WCAG 2.1.4: can be turned off). */
    slash_search?: boolean;
  };
  /** Comptes rendus : format par défaut, contexte proposé à l'arrêt, formats perso (enregistrés sur cet ordinateur). */
  report: ReportSettings;
  /** Mises à jour : vérification (API GitHub publique) et installation automatique hors réunion. */
  updates?: { check: boolean; auto_install: boolean };
};

export type CustomTemplate = { id: string; name: string; instructions: string };
export type ReportSettings = { default_template: string; ask_context_on_stop: boolean; auto_summary: boolean; context_delay_s: number; summary_choice_made: boolean; templates: CustomTemplate[] };

/** Format de compte rendu : intégré (`builtin`) ou perso. */
export type ReportTemplate = { id: string; name: string; description: string; instructions: string; builtin: boolean };
/** Skill « Khairan » et serveur MCP dans les agents de l'utilisateur. */
export type SkillStatus = {
  targets: { agents: string; path: string; state: 'missing' | 'current' | 'outdated' }[];
  /** `error` : ce que le CLI de l'agent a répondu au dernier essai de déclaration, s'il a échoué.
   * `stale`: the command the agent runs instead of the current `steno mcp` (`registered` is then false). */
  mcp: { agent: string; registered: boolean; error?: string; stale?: string }[];
  /** Agents present whose `steno` MCP server must be added by hand (OpenCode). */
  manual: string[];
  cli: string | null;
  /** macOS: `cli` is only the one inside Khairan.app; Settings offers `linkCli`. */
  offer_cli_link: boolean;
};
/** What `link_cli` did: `~/.local/bin/khairan` → the CLI inside Khairan.app.
 * `path_line`: the line to add to `profile` when `~/.local/bin` is not in the login shell's PATH. */
/** macOS: Sténo 1.x's app left next to Khairan (`old_app_status`); `running`: one of its processes runs, so it is not moved. */
export type OldApp = { path: string; running: boolean };
export type CliLink = { state: 'created' | 'present' | 'conflict'; link: string; target: string; path_line?: string; profile?: string };
/** Format proposé par l'agent à partir d'un exemple. */
export type TemplateDraft = { name: string; instructions: string };

export type ContextFile = {
  id: number;
  meeting_id: string;
  name: string;
  kind: 'pdf' | 'tableur' | 'csv' | 'document' | 'texte' | string;
  size: number;
  chars: number;
  truncated: boolean;
  added_at: string;
};

/** Contexte d'une réunion : texte libre, format choisi (`null` = défaut) et documents joints. */
export type MeetingContext = {
  meeting_id: string;
  text: string;
  template: string | null;
  files: ContextFile[];
  /** Until when (UTC) the meeting may be resumed; `null` when it may not. */
  resumable_until?: string | null;
  /** Heure (UTC) de départ de la rédaction si elle attend encore le délai de contexte. */
  report_at?: string | null;
  /** Format repris quand aucun n'est choisi ici : celui du projet, sinon de la dernière réunion du même titre. */
  inherited_template?: string | null;
  /** Origine de `inherited_template`. */
  inherited_source?: 'project' | 'title' | null;
  /** Série du calendrier de l'événement récurrent d'où vient la réunion, son titre, et le projet auquel elle est rattachée. */
  series?: string | null;
  series_title?: string | null;
  series_project_id?: number | null;
  /** Le compte rendu ou la corrélation attend le retour du quota de l'agent. */
  quota?: QuotaWait | null;
  /** Summary and correlation being written, or queued to start now (not those waiting for `report_at` or `quota`). */
  in_progress?: ('report' | 'correlate')[];
  /** The meeting's last summary or correlation, when it failed: which, and why (in the user's language). */
  failure?: JobFailure | null;
  /** Where the text of the meeting is, when it is written from its recording: any one recorded by this phone, and on a computer
      what was not written while the meeting was listened to. */
  recorded_here?: RecordedHere | null;
  /** The language chosen for its text (`set_live_language`), when one was. */
  language?: string | null;
};

/** `waiting`: for another meeting's, or for what writes it to be there; `error` then says why the last try did not work.
    `cut_at_s`: the recording did not end by the user's hand, but at that second; `no_space`: because the phone was full, the app
    was stopped in the middle otherwise. */
export type RecordedHere = {
  text: 'waiting' | 'writing' | 'failed' | 'written';
  error: string | null;
  cut_at_s: number | null;
  no_space: boolean;
  /** The text is written, but who says what could not be told. */
  no_voices: boolean;
};

export type JobFailure = {
  kind: 'report' | 'correlate';
  error: string;
};

/** Tâche en attente du quota de l'agent : laquelle, l'agent (nom affiché) et le prochain essai (UTC). */
export type QuotaWait = {
  kind: 'report' | 'correlate';
  agent: string;
  until: string;
};

export type MeetingFilter = {
  query?: string;
  from?: string;
  to?: string;
  correlated?: boolean;
  openActions?: boolean;
  /** `false`: leaves out the planned meetings; `true`: only them. */
  planned?: boolean;
  /** Réunions de ce projet seulement. */
  projectId?: number;
  /** Réunions sans projet seulement (ignoré avec `projectId`). */
  noProject?: boolean;
  /** Meetings with this tag only (compared without case). */
  tag?: string;
  limit?: number;
  offset?: number;
};

/** Participant d'une réunion (invité du calendrier ou saisi). */
export type Participant = { name: string; email: string | null; source: 'calendar' | 'manual' | string };

export type CalendarAttendee = { name: string | null; email: string | null; status: string; organizer: boolean; me: boolean };

/** Événement du calendrier (macOS), avec la réunion prévue qui lui correspond éventuellement. */
export type UpcomingEvent = {
  id: string;
  title: string;
  start: string;
  end: string;
  all_day: boolean;
  location: string | null;
  url: string | null;
  notes: string | null;
  calendar: string | null;
  attendees: CalendarAttendee[];
  /** Recurring series the occurrence belongs to; absent for a one-off event. */
  series?: string;
  meeting_id: string | null;
};

/** Réunions à venir : prévues dans Khairan, et événements du calendrier (selon la permission). */
export type Upcoming = {
  planned: Meeting[];
  /** Ids of the planned meetings that have notes (#1173). */
  with_notes: string[];
  events: UpcomingEvent[];
  /** `none`: a Linux computer with no calendar to read; one is added in Settings. */
  calendar: 'granted' | 'denied' | 'unknown' | 'unavailable' | 'none' | string;
};

export type PrepAnswer = { question: string; answer: string };

/** État des mises à jour (version publiée, installation depuis les sources). */
export type UpdateStatus = {
  current: string;
  latest: string | null;
  available: boolean;
  url: string | null;
  notes: string | null;
  published_at: string | null;
  checked_at: string | null;
  state: 'idle' | 'checking' | 'installing' | 'installed' | 'error';
  message: string | null;
  source_dir: string | null;
  can_install: boolean;
  /** Built from source but the sources cannot be updated: the verified prebuilt release can replace it, after confirmation. */
  prebuilt_fallback: boolean;
  log_path: string | null;
};

export type ActionFilter = { status?: 'open' | 'done'; owner?: string; from?: string; to?: string; projectId?: number };

// --- Checkboxes written in notes (#1324) ---

/** The filter of `list_note_boxes`: `projectId` is the note's project, `after` the `next` of the previous page. */
export type NoteBoxFilter = { status?: 'open' | 'done'; projectId?: number; after?: MemoCursor; limit?: number };
/** A checkbox written in a note: its line (from 1), its words as plain text, their start as typed. */
export type NoteBox = { line: number; text: string; find: string; done: boolean };
/** The boxes of one note: the first 20, and how many `more` it has. */
export type NoteBoxes = {
  id: number; title: string; first_line: string; created_at: string;
  /** With `id`, the `after` that resumes the list past this note. */
  updated_at: string;
  revision: number; boxes: NoteBox[]; more: number;
};
/** A page of `list_note_boxes`; `confidential_left_out` is said on the first page only. */
export type NoteBoxesPage = { notes: NoteBoxes[]; next: MemoCursor | null; confidential_left_out: boolean };

// --- Projets ---

/** Projet : réunions regroupées à la main, avec un contexte de base et un format communs. */
export type Project = {
  id: number;
  name: string;
  /** Contexte de base (texte libre), envoyé avec chaque réunion du projet. */
  context: string;
  /** Format du compte rendu (`null` = défaut des réglages). */
  template: string | null;
  archived: boolean;
  created_at: string;
  updated_at: string | null;
  /** Langue parlée des réunions (code ISO), `null` = celle des réglages. */
  language?: string | null;
  /** Dépôts lisibles (identifiants) parmi ceux cochés dans les réglages ; `null` = tous. */
  repo_ids?: number[] | null;
  /** Connecteurs (noms) parmi ceux cochés dans les réglages ; `null` = tous. */
  connectors?: string[] | null;
  /** Corrélation des réunions du projet ; `null` = celle de la réunion. */
  correlation?: 'off' | 'on_demand' | 'auto' | null;
  /** Projet confidentiel : ses réunions le sont aussi. */
  confidential?: boolean;
  /** Conservation des transcriptions (jours), jamais plus longue que celle des réglages. */
  retention_days?: number | null;
  /** Agent, modèle et réflexion par usage pour les réunions du projet ; champs vides = réglages. */
  agent?: AgentTiers | null;
};
/** Réglages qui restreignent les réglages globaux pour un projet. */
export type ProjectSettings = {
  repoIds: number[] | null;
  connectors: string[] | null;
  correlation: 'off' | 'on_demand' | 'auto' | null;
  confidential: boolean;
  retentionDays: number | null;
  agent?: AgentTiers | null;
};
export type ProjectSummary = Project & {
  meeting_count: number;
  open_actions: number;
  last_meeting_at: string | null;
  next_meeting_at: string | null;
};
export type ProjectFile = Omit<ContextFile, 'meeting_id'> & { project_id: number };
export type ProjectDetail = Project & {
  files: ProjectFile[];
  /** Caractères du texte des documents. */
  doc_chars: number;
  /** Caractères de documents envoyés avec chaque compte rendu ; au-delà, les derniers sont laissés de côté. */
  doc_limit: number;
  /** État du projet rédigé par l'agent ; absent tant qu'on ne l'a pas demandé. */
  status?: ProjectStatus | null;
  /** Séries du calendrier dont les occurrences rejoignent le projet. */
  series?: { series: string; title: string }[];
  /** Last status update while it waits or runs, or when it failed. */
  status_job?: ProjectJob | null;
  /** Last check of the open actions while it waits or runs, or when it failed. */
  check_job?: ProjectJob | null;
};
/** A project's job, shown until a run of it ends well (or is cancelled). */
export type ProjectJob = {
  state: 'pending' | 'running' | 'error';
  /** Why it failed (`error`), or why it waits (`pending`: agent out of quota), in the user's language. */
  error: string | null;
  /** When it failed. */
  finished_at: string | null;
};
/** Brief avant une réunion du projet, sans IA. */
export type ProjectBrief = {
  /** Dernière réunion du projet avant celle qu'on prépare (ou avant maintenant). */
  last_meeting: { id: string; title: string | null; started_at: string } | null;
  /** Ses décisions encore valables. */
  decisions: Decision[];
  /** Section « Questions ouvertes » de son compte rendu (markdown). */
  questions: string;
  /** Actions ouvertes du projet, avec leur vérification. */
  actions: Action[];
  /** The meeting recalled was found by its invited people (no project, no calendar series). */
  same_invitees?: boolean;
};
export type ProjectStatus = {
  markdown: string;
  updated_at: string;
  /** Nouveau contexte de base proposé par l'agent, appliqué seulement si on l'accepte. */
  context_proposal: string | null;
  /** Un compte rendu du projet a été rédigé depuis. */
  stale: boolean;
};
/** Réunions sans projet au même titre (dates et numéros mis à part) : projet à créer ou à rejoindre. */
export type ProjectSuggestion = {
  key: string;
  name: string;
  /** Projet existant du même nom : les réunions le rejoindraient. */
  project_id: number | null;
  /** De la plus récente à la plus ancienne. */
  meetings: { id: string; title: string | null; started_at: string }[];
};
export type ProjectReport = {
  meeting_id: string;
  title: string | null;
  started_at: string;
  version: number;
  generated_at: string;
  markdown: string;
};

// --- IA locale (comptes rendus) ---

/** Ce que permettent les agents des réglages (`agent_capabilities`). */
export type AgentCapabilities = {
  /** L'IA locale est le moteur principal : elle ne rédige que les comptes rendus et reformule les notes. */
  local_only: boolean;
  /** Questions, corrélation, vérification des actions, état du projet, formats, préparation. */
  agent_features: boolean;
  /** Les comptes rendus sont rédigés par l'IA locale. */
  local_summary: boolean;
  /** Une réunion confidentielle a un compte rendu rédigé par l'IA locale (D-001). */
  confidential_summary: boolean;
  /** Un modèle local est prêt sur cet ordinateur (utilisé pour reformuler une note confidentielle, #1084). */
  local_ready: boolean;
};

export type LocalModelQuality = { score: number; passed: boolean; minutes: number | null; measured_on: string };

/** Entrée du catalogue (`agent/local-models.json`) et son état sur cette machine. */
export type LocalModelEntry = {
  id: string;
  name: string;
  /** Famille du modèle (Ministral 3, Qwen3…) : les réglages regroupent le catalogue par famille. */
  family: string;
  size_class: 'fast' | 'balanced' | 'best' | string;
  file: string;
  url: string;
  sha256: string;
  /** Octets. */
  size: number;
  license: string;
  author: string;
  languages: string[];
  params_b: number;
  min_ram_gb: number;
  n_ctx: number;
  quality: LocalModelQuality | null;
  installed: boolean;
  /** `ok`, `slow` (sur le processeur) ou `insufficient`. */
  verdict: 'ok' | 'slow' | 'insufficient';
  minutes_per_meeting: number | null;
};

export type LocalDownload = {
  model: string;
  received: number;
  total: number;
  state: 'downloading' | 'verifying' | 'done' | 'failed' | 'cancelled';
  error: string | null;
};

export type LocalModelStatus = {
  /** Modèle choisi dans les réglages. */
  active: string;
  /** Le modèle conseillé pour cette machine ; `null` si aucun ne peut y tourner. */
  recommended: string | null;
  models: LocalModelEntry[];
  /** Le programme `khairan-llm` (livré avec l'app) est présent. */
  helper: boolean;
  machine: { ram_gb: number | null; cores: number; apple_silicon: boolean; cpu_supported: boolean };
  download: LocalDownload | null;
  /** Le catalogue vient de `agent/local-models.json` du dossier des données, pas de Khairan. */
  catalog_overridden: boolean;
};

/** An audio or video file before its import (`inspect_recording`): only its name, size and dates are read. */
export type RecordingPreview = {
  /** Absolute, links resolved. */
  path: string;
  file_name: string;
  size: number;
  /** From the file name. */
  title: string;
  /** The file's creation date, local time; `null` when the system does not tell. */
  started_at: string | null;
};

/** A transcript file before its import (`inspect_transcript`): read and parsed, nothing written. */
export type TranscriptPreview = {
  /** Absolute, links resolved. */
  path: string;
  file_name: string;
  size: number;
  format: 'vtt' | 'srt' | 'txt' | 'md';
  /** The file's title, else from its name. */
  title: string;
  /** The file's date, else its creation date, local time; `null` when unknown. */
  started_at: string | null;
  /** Sentences of its transcript (0: notes only). */
  sentences: number;
  /** Speakers' names, in order of first appearance (20 at most). */
  speakers: string[];
  /** It has notes (Markdown). */
  notes: boolean;
  /** Its sentences are timed. */
  timed: boolean;
  /** Length of the meeting in seconds, estimated when untimed. */
  duration: number;
  /** The meeting already imported from a file giving the same id. */
  existing: string | null;
};

/** A folder of transcripts or a Granola export before its import (`inspect_transcript_batch`). */
export type TranscriptBatchPreview = {
  /** Absolute, links resolved. */
  path: string;
  name: string;
  source: 'folder' | 'granola_csv';
  /** By path in a folder, by row in a CSV. */
  items: TranscriptBatchItem[];
  /** Files or rows left out past the limits (2,000 files, 5,000 rows). */
  truncated: boolean;
};

/** A file or a row of a batch. */
export type TranscriptBatchItem = {
  /** Its path in the folder, or `row-N`. */
  key: string;
  title: string;
  /** Local time; `null` when unknown. */
  started_at: string | null;
  sentences: number;
  notes: boolean;
  participants: number;
  /** It comes from Granola. */
  granola: boolean;
  /** The meeting already imported from it. */
  existing: string | null;
  /** Why it cannot be imported (translated); the other fields are empty then. */
  error: string | null;
};

/** What `import_transcript_batch` did. */
export type TranscriptBatchOutcome = {
  /** Meetings created, in order. */
  created: string[];
  /** Items already imported, left as they were. */
  existing: number;
  failed: { key: string; title: string; error: string }[];
};

/** What `inspect_memo_import` previews before importing notes (#1096). */
export type MemoImportPreview = {
  /** Absolute path, links resolved. */
  path: string;
  name: string;
  source: 'file' | 'folder' | 'zip';
  /** One item per discovered note file, sorted by key. */
  items: MemoImportItem[];
  /** Files or folders left out past traversal limits. */
  truncated: boolean;
  new_count: number;
  existing_count: number;
  error_count: number;
  links_converted: number;
  unresolved_links: number;
  attachments: number;
};

/** One note file inside `MemoImportPreview` (#1096). */
export type MemoImportItem = {
  /** Relative POSIX path in the folder or zip, or the file name. */
  key: string;
  title: string;
  created_at: string | null;
  updated_at: string | null;
  tags: string[];
  links: number;
  unresolved_links: number;
  attachments: number;
  /** Existing memo id if already imported from the same path and content. */
  existing: number | null;
  /** Why this file cannot be imported (translated). */
  error: string | null;
};

/** An item that could not be imported by `import_memos` (#1096). */
export type MemoImportFailure = {
  key: string;
  title: string;
  error: string;
};

/** What `import_memos` did (#1096). */
export type MemoImportOutcome = {
  /** Ids of created notes, in order. */
  created: number[];
  /** Selected items already imported and skipped. */
  existing: number;
  /** Attachments stored and linked across imported notes. */
  attachments: number;
  /** Intra-import links converted to `steno:note/<id>`. */
  links_converted: number;
  failed: MemoImportFailure[];
};

/** What `import_transcript` made, or found. */
export type TranscriptImported = {
  meeting_id: string;
  /** `false`: already imported, nothing written. */
  created: boolean;
};

/** The recording import in progress, or the last one since the app started. */
export type RecordingImport = {
  id: string;
  file_name: string;
  title: string;
  state: 'running' | 'done' | 'failed' | 'cancelled';
  stage: 'starting' | 'decode' | 'transcribe' | 'diarize' | 'saving';
  /** Seconds of the file done in this stage, and its length (0 while unknown). */
  done: number;
  total: number;
  sentences: number;
  confidential: boolean;
  meeting_id: string | null;
  /** Why it failed, in the settings' language. */
  error: string | null;
  /** `listening`: cancelled because listening started (`cancelled`); `null` when the user cancelled it. */
  cancelled_by: 'listening' | null;
};

// --- Événements ---

export type EventMap = {
  'steno://live': LiveState;
  'steno://dictation': DictationStatus;
  'steno://segment': Segment;
  'steno://segment_deleted': { meeting_id: string; id: number };
  'steno://notes': { meeting_id: string };
  /** Sentences of a meeting changed on another of the user's devices. */
  'steno://transcript': { meeting_id: string };
  'steno://request': Request;
  'steno://report': { meeting_id: string; version: number };
  'steno://meetings': null;
  /** A note was created, changed, tagged or deleted, or several were (`id: null`). */
  'steno://memos': MemosChanged;
  /** A link with a folder on disk was made, changed state, or synced something (#1245); main window only. */
  'steno://memo-sync': MemoSyncLink;
  /** The sync between the user's devices changed: all of it; main window only. */
  'steno://device-sync': DeviceSyncStatus;
  'steno://update': UpdateStatus;
  'steno://navigate': { route: string };
  /** « Tout supprimer » ran: a window keeping a text of the user's aside forgets it. */
  'steno://data-deleted': null;
  'steno://settings': Settings;
  'steno://local-model': LocalDownload;
  'steno://recording-import': RecordingImport;
  /** `.steno` files received from the OS wait for the main window (`take_opened_files`). */
  'steno://opened-files': null;
  /** The user stopped listening: the window after the stop waits (`take_stop_prompt`). */
  'steno://stop-prompt': null;
  /** Sent to the main window when the app quits or restarts: it saves its open notes, then calls `notes_saved`. */
  'steno://quitting': null;
  /** Sent to the island window (macOS): expanded or not, and the camera notch it merges with (points). */
  'steno://island': { expanded: boolean; notch?: { width: number; height: number } | null };
};
export type EventName = keyof EventMap;
