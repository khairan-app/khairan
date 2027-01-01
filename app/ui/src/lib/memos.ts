// Notes outside meetings (#1081): what the list shows for a note.
import { withAddedLines } from './addedLines';
import { arrivals, withArrivals } from './arrivals';
import { MEMO_CONFLICT, errorCode } from './errors';
import { inWords } from './format';
import { t } from './i18n.svelte';
import { plainLine } from './plainLine';
import type { Memo, MemoDeletion, MemoSummary, MemosChanged, SearchHit } from './types';

/**
 * First line of a body that holds text, as plain text ([`plainLine`], as the core reads it);
 * `''` when there is none. Only for the editor's own label and a search hit: a list reads
 * `first_line` from the note's summary.
 */
export function memoFirstLine(body: string): string {
  for (const line of body.split('\n')) {
    const text = plainLine(line);
    if (text) return text;
  }
  return '';
}

/** What names a note in a list: its title, else its first line, else its creation date. */
export function memoLabel(m: Pick<MemoSummary, 'title' | 'first_line' | 'created_at'>, lang: string): string {
  const title = m.title.trim();
  if (title) return title;
  const line = m.first_line.trim();
  if (line) return line;
  const d = new Date(m.created_at);
  if (!Number.isFinite(d.getTime())) return m.created_at;
  return inWords(d, { day: 'numeric', month: 'long', year: 'numeric' }, lang === 'en' ? 'en-GB' : 'fr-FR');
}

/**
 * The second line of text of a note, for a list: its first line when the note has a title (the
 * label is then the title), its next one otherwise, as the core gives them (plain text already: not
 * read again, an escaped `\*` stays a star), cut at `max` characters with `…`. Empty for a
 * confidential note: its text is never shown in a list.
 */
export function memoExcerpt(m: Pick<MemoSummary, 'title' | 'first_line' | 'excerpt' | 'confidential'>, max = 80): string {
  if (m.confidential) return '';
  const text = (m.title.trim() ? m.first_line : m.excerpt).trim();
  return text.length > max ? text.slice(0, max) + '…' : text;
}

/** What names a note in a mixed list: [`memoLabel`], but an untitled confidential note never gives its text. */
export function memoListLabel(m: Pick<MemoSummary, 'title' | 'first_line' | 'created_at' | 'confidential'>, lang: string): string {
  if (m.confidential && !m.title.trim()) return t('Note confidentielle');
  return memoLabel(m, lang);
}

/**
 * What names a note found by the search, by the rule of [`memoLabel`] with what the hit carries:
 * its title, else the first line of its excerpt (without the ellipsis the excerpt starts with),
 * else its date (`started_at`: when the note was last changed).
 */
export function memoHitLabel(h: Pick<SearchHit, 'title' | 'snippet' | 'started_at'>, lang: string): string {
  return memoLabel({ title: h.title ?? '', first_line: memoFirstLine(h.snippet.replace(/^\s*(…|\.\.\.)/, '')), created_at: h.started_at }, lang);
}

export type MemoListOrder = 'recent' | 'fixed';

/**
 * `recent` order: most recently updated first, then the highest id (as `list_memo_summaries`). By
 * instant: a date carries the offset of when it was written, and its text does not sort across a
 * clock change or a time zone (#1151).
 */
export const recentFirst = (a: MemoSummary, b: MemoSummary) => Date.parse(b.updated_at) - Date.parse(a.updated_at) || b.id - a.id;

/**
 * The list after one `steno://memos` event, or `null` when the caller must fetch again: the event
 * names no note, or a row left a list that was full at `limit`. `recent`: by (updated_at, id) desc,
 * a row sorting after the last one is left for a later page unless `complete`. `fixed`: rows are
 * only replaced or removed, never inserted or moved (search results).
 */
export function applyMemoChange(
  list: readonly MemoSummary[],
  ev: MemosChanged,
  opts: { keep?: (m: MemoSummary) => boolean; order?: MemoListOrder; complete?: boolean; limit?: number } = {},
): MemoSummary[] | null {
  const { keep = () => true, order = 'recent', complete = false, limit } = opts;
  if (ev.id === null) return null;
  const memo = ev.change === 'deleted' ? null : ev.memo;
  // A change without the note as stored now: nothing to patch with.
  if (ev.change !== 'deleted' && !memo) return null;
  const at = list.findIndex((m) => m.id === ev.id);
  const full = limit !== undefined && list.length >= limit;
  if (!memo || !keep(memo)) {
    if (at < 0) return [...list];
    // The row that would come next is not loaded: only the core knows it.
    if (full) return null;
    return list.filter((_, i) => i !== at);
  }
  if (order === 'fixed') {
    if (at < 0) return [...list];
    const out = [...list];
    out[at] = memo;
    return out;
  }
  const rest = at < 0 ? [...list] : list.filter((_, i) => i !== at);
  const before = rest.findIndex((m) => recentFirst(memo, m) < 0);
  if (before >= 0) rest.splice(before, 0, memo);
  else if (complete) rest.push(memo);
  // Sorting after every loaded row: it belongs to a later page. Moved there from a full list, the
  // row that takes its place is not loaded.
  else if (at >= 0 && full) return null;
  return limit === undefined ? rest : rest.slice(0, limit);
}

/** What the user types in a note: its title and its body. */
export type MemoText = { title: string; body: string };
export type MemoField = keyof MemoText;
const FIELDS: readonly MemoField[] = ['title', 'body'];

/** Wait after the last key before a note is saved, as for the meeting notepad. */
export const MEMO_SAVE_AFTER_MS = 400;
/** The longest wait, for a note of [`MEMO_SAVE_SLOW_FROM`] characters or more. */
const MEMO_SAVE_AFTER_MAX_MS = 1500;
/** Below this size a note waits [`MEMO_SAVE_AFTER_MS`]. */
const MEMO_SAVE_SLOW_AFTER = 100_000;
const MEMO_SAVE_SLOW_FROM = 500_000;

/**
 * Wait after the last key before a note of `chars` characters is saved: [`MEMO_SAVE_AFTER_MS`]
 * below 100,000 characters, 1.5 s from 500,000, linear in between. Each save of a large note
 * serializes and sends all of it: a pause in typing is worth waiting a little longer for.
 */
export function memoSaveDelay(chars: number): number {
  const at = Math.min(Math.max((chars - MEMO_SAVE_SLOW_AFTER) / (MEMO_SAVE_SLOW_FROM - MEMO_SAVE_SLOW_AFTER), 0), 1);
  return Math.round(MEMO_SAVE_AFTER_MS + at * (MEMO_SAVE_AFTER_MAX_MS - MEMO_SAVE_AFTER_MS));
}

/** While the user keeps typing, a note is still saved at least this often (#1149). */
export const MEMO_SAVE_MAX_WAIT_MS = 5_000;
/** Waits before a failed write is tried again, the last one repeated (#1149). */
export const MEMO_RETRY_MS: readonly number[] = [5_000, 15_000, 60_000];
/**
 * Times in a row a refused write is made again on the revision stored now, when only something else
 * than the text changed (a tag, the project: [`MemoAutosave`]).
 */
const MEMO_REBASES = 3;
/** The core's limit for a note's text, in UTF-8 bytes (`MAX_BODY_BYTES`). */
export const MEMO_MAX_BODY_BYTES = 1_048_576;
/** From this many bytes the editor says how full the note is. */
export const MEMO_NEAR_FULL_BYTES = Math.floor(MEMO_MAX_BODY_BYTES * 0.9);

/**
 * The size of a body in UTF-8 bytes, as the core counts it, when it may be near the limit; `null`
 * when it is surely below [`MEMO_NEAR_FULL_BYTES`] (a UTF-16 unit is 3 bytes at most): a small
 * note is never encoded to be measured.
 */
export function memoBodyBytes(body: string): number | null {
  if (body.length * 3 < MEMO_NEAR_FULL_BYTES) return null;
  return new TextEncoder().encode(body).length;
}

/** A note with neither a title nor a body (white space aside): the core refuses to create one. */
export const blankMemo = (x: MemoText) => !x.title.trim() && !x.body.trim();

/**
 * What a note is besides its text: what the editor keeps from a read (`Memo`) or a save
 * (`MemoSummary`, which `update_memo` answers with).
 */
export type MemoMeta = Omit<MemoSummary, 'first_line' | 'excerpt'>;

/** What the note editor gives [`MemoAutosave`]: its fields, the API, and where results go. */
export type MemoAutosaveIo = {
  /** The text in the editor now. Costly for a large note: read only when it is needed, never per key. */
  read: () => MemoText;
  /** The size of the body now, in characters, without serializing it (the title is ignored). */
  size: () => number;
  create: (text: MemoText) => Promise<Memo>;
  /**
   * Writes `patch`; `baseRevision`, the revision the text was last read or written at: a note changed
   * since then is not written, and the call fails with the code `memo_conflict` (#1152).
   */
  update: (id: number, patch: Partial<MemoText>, baseRevision?: number) => Promise<MemoSummary>;
  /** Reads the note as stored now (to resolve a conflict). */
  get: (id: number) => Promise<Memo>;
  /** Deletes the note: to the trash, or outright when it is blank (`trashed: false`, #1169). */
  remove: (id: number) => Promise<MemoDeletion | null>;
  /**
   * A write went through: the note as stored now (without its text); `created` for the write that
   * created it; `fields`, the text fields it wrote.
   */
  stored: (m: MemoMeta, created: boolean, fields: readonly MemoField[]) => void;
  /** A write failed after the ones before went through: reported once, not at every try. */
  failed: (e: unknown) => void;
  /**
   * Whether the text is saved: the error of the last write while writes fail (the text is kept
   * and tried again), `null` once one goes through.
   */
  unsaved?: (e: unknown) => void;
  /** The body's size in bytes at each write when it may be near the limit ([`memoBodyBytes`]). */
  bytes?: (n: number | null) => void;
  /**
   * Whether the note was changed elsewhere since the text shown was based on it (#1152): `true` when
   * a save is refused for that (nothing more is written until the user chooses), `false` once
   * resolved ([`keepMine`], [`takeTheirs`]).
   */
  conflict?: (on: boolean) => void;
  /** Shows `body`, the text being typed with the lines added elsewhere ([`withAddedLines`]). */
  show?: (body: string) => void;
  /** Whether the note has attached files (#1095): leaving it with blank text never deletes it. */
  hasFiles?: () => boolean;
};

/**
 * Saves the note being edited (#1081). Every write, and every reload the editor asks for, goes
 * through one queue: two writes never overlap, the note is created only once however fast the
 * user types, and a reload never reads the note in the middle of one of the editor's own writes.
 *
 * - Each write is made on the revision the text shown is based on ([`revision`], #1152): the
 *   revision last read or written, taken from a change made elsewhere only once its text is shown
 *   here too. A note whose text changed elsewhere since is not written over: the core refuses the
 *   write (`memo_conflict`), nothing more is saved, and the user chooses ([`keepMine`],
 *   [`takeTheirs`]). When only its tags, project or confidentiality changed, or when lines were only
 *   added to it ([`withAddedLines`]: a line of the note of the day), the write is made again on the
 *   revision stored now, with those lines, without asking.
 *
 * - A new note (`creates`) is created at the first character that is not white space; the text
 *   typed meanwhile is written once the core has answered. After a failed creation, it is tried
 *   again like any save, after the usual wait: not at every key, each failure being reported.
 * - The text is written [`memoSaveDelay`] after the last change ([`typed`]: 400 ms, up to 1.5 s
 *   for a large note), when a field is left and when the editor is ([`save`], [`leave`]); only
 *   the fields that changed are sent. A key reads the text only for a note not created yet.
 * - A note is never written empty. One the user emptied is deleted when the editor is left.
 * - A reload ([`merge`]) changes a field only when it has no unsaved change and no focus; the
 *   value for a focused field waits until it is left ([`blurred`]).
 */
/** The note editors open now, and those still writing after being left (#1124). */
const openSavers = new Set<MemoAutosave>();

/**
 * Writes now what was typed in every open note, without waiting for the save delay; resolves once
 * those writes, and the ones already queued, are done. The app asks for it before quitting.
 */
export async function saveOpenNotes(): Promise<void> {
  await Promise.all([...openSavers].map((s) => s.save()));
}

export class MemoAutosave {
  /** The note, once loaded or created; `null` before. */
  id: number | null = null;
  /** The text as stored: last read or last written. */
  private saved: MemoText = { title: '', body: '' };
  /**
   * The note's revision that [`saved`] is: what the next write is made on. `null` before the note is
   * read or created.
   */
  revision: number | null = null;
  /** Newer stored values seen while their field had focus. */
  private later: Partial<MemoText> = {};
  /** The revision [`later`] holds the values of: taken once they are all shown. */
  private laterRevision: number | null = null;
  /** The core refused a write because the note changed elsewhere: nothing is written until resolved. */
  private conflicting = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private queue: Promise<unknown> = Promise.resolve();
  private creating = false;
  /** The last creation failed: the next one waits for the usual delay after typing. */
  private createFailed = false;
  /** The user changed the text in this editor (a note only looked at is never deleted). */
  private touched = false;
  /** When the text typed since the last save must be written at the latest (0: nothing waits). */
  private due = 0;
  /** The error of the last write, while writes fail; `null` once one goes through. */
  private failure: unknown = null;
  private retries = 0;
  private retryTimer: ReturnType<typeof setTimeout> | undefined;
  /** Deleted, or left for good: nothing more is written. */
  private done = false;
  /** Deleted, by the user or when left emptied. */
  private removed = false;
  /** The addresses that became local while the note is open ([`arrivals`]), which the text typed may still name. */
  private arrived = new Map<string, string>();
  private readonly creates: boolean;

  constructor(
    private io: MemoAutosaveIo,
    opts: { creates?: boolean } = {},
  ) {
    this.creates = opts.creates ?? true;
    openSavers.add(this);
  }

  /** The text in the editor now, with the addresses of what has come since it was read. */
  private local(): MemoText {
    const text = this.io.read();
    return { title: text.title, body: withArrivals(text.body, this.arrived) };
  }

  /**
   * Whether `body` is the text stored before with nothing more than the addresses of what has come from another device
   * since: nobody changed it, and it is the one the text shown is based on from now on.
   */
  private cameFor(body: string): boolean {
    const found = arrivals(this.saved.body, body);
    if (!found) return false;
    for (const [named, address] of found) this.arrived.set(named, address);
    this.saved.body = body;
    return true;
  }

  /** The note as read from the core: what the editor shows from now on. */
  loaded(m: Memo): void {
    this.id = m.id;
    this.saved = { title: m.title, body: m.body };
    this.revision = m.revision;
    this.later = {};
    this.laterRevision = null;
    this.resolved();
  }

  /** The user changed the text: saved shortly, or created now for a new note's first character. */
  typed(): void {
    if (this.done) return;
    this.touched = true;
    clearTimeout(this.timer);
    // Changed elsewhere: nothing is written until the user chooses.
    if (this.conflicting) return;
    if (this.id === null && this.creates && !this.creating && !this.createFailed && !blankMemo(this.io.read())) {
      void this.save();
      return;
    }
    // After the pause in typing, but never later than the longest wait since the first key.
    const now = Date.now();
    if (!this.due) this.due = now + MEMO_SAVE_MAX_WAIT_MS;
    this.timer = setTimeout(() => void this.save(), Math.min(memoSaveDelay(this.io.size()), Math.max(0, this.due - now)));
  }

  /** Whether the last write failed: the text shown is not saved (kept, and tried again). */
  get failing(): boolean {
    return this.failure !== null;
  }

  /** Whether the note changed elsewhere and the text shown is not saved until the user chooses. */
  get conflicted(): boolean {
    return this.conflicting;
  }

  /**
   * Whether a change at `revision`, of which only some fields are known (a `meta` event: the title),
   * is the next one after [`revision`]: the fields it does not carry are then as this editor knows
   * them. Otherwise the note must be read again to know what changed.
   */
  follows(revision: number): boolean {
    return this.revision !== null && revision === this.revision + 1;
  }

  /**
   * Whether the text shown is the note's body as stored at `revision`, nothing typed since: what a
   * proposal written from that revision may replace without losing an edit (saved or not).
   */
  unchangedSince(revision: number): boolean {
    return this.revision === revision && this.local().body === this.saved.body;
  }

  /** Whether `revision` is one this editor's text is already based on, or older. */
  knows(revision: number): boolean {
    return this.revision !== null && revision <= this.revision;
  }

  /** Writes the text now (after the writes already queued), if it changed. */
  save(): Promise<void> {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    this.due = 0;
    if (this.id === null && this.creates && !blankMemo(this.io.read())) this.creating = true;
    return this.run(() => this.write()).finally(() => (this.creating = false));
  }

  /**
   * The editor goes away: the text is written, or the note deleted if the user emptied it. In a
   * conflict, neither: the note keeps the version saved elsewhere.
   */
  /**
   * Ensures the note exists in the database and returns its id (used before attaching a file to a
   * brand-new note, #1095). Serialized with normal saves so the note is never created twice.
   * When the note is still blank, creates it with `fallbackTitle` (the core refuses blank notes).
   */
  ensureCreated(fallbackTitle: string): Promise<number | null> {
    clearTimeout(this.timer);
    return this.run(async () => {
      if (this.done || this.removed) return null;
      if (this.id !== null) return this.id;
      if (!this.creates) return null;
      const current = this.io.read();
      const text: MemoText = blankMemo(current)
        ? { title: fallbackTitle.trim() || t('Sans titre'), body: '' }
        : current;
      try {
        const m = await this.io.create(text);
        this.createFailed = false;
        this.id = m.id;
        this.saved = { ...text };
        this.revision = m.revision;
        this.later = {};
        this.succeeded();
        this.io.stored(m, true, FIELDS);
        return m.id;
      } catch (e) {
        this.createFailed = true;
        this.failedWrite(e);
        return null;
      }
    });
  }

  /**
   * Leaves the editor: saves what has not been saved yet, or deletes a note the user emptied
   * (unless it still has attached files, #1095). Nothing is written after.
   */
  leave(): Promise<void> {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    return this.run(async () => {
      if (this.done) return;
      if (this.conflicting) {
        // Nothing written over the other version (the user was asked before leaving).
      } else if (!blankMemo(this.io.read()) || this.keepsBlank()) await this.write();
      else if (this.id !== null && this.touched) {
        // Not something the user asked for in so many words: a failure (already deleted
        // elsewhere) is not reported.
        await this.io.remove(this.id).catch(() => {});
        this.removed = true;
      }
      this.done = true;
      openSavers.delete(this);
    });
  }

  /**
   * The editor was left, then its text changed (a note created from its `[[` menu got its
   * reference, #1108): writes `body`, after the writes already queued. `false` when there is no
   * note to write it to (never created, or deleted) or the write failed (reported).
   */
  amend(body: string): Promise<boolean> {
    return this.run(async () => {
      if (this.id === null || this.removed || this.conflicting) return false;
      try {
        const m = await this.io.update(this.id, { body }, this.revision ?? undefined);
        this.saved.body = body;
        this.revision = m.revision;
        return true;
      } catch (e) {
        this.io.failed(e);
        return false;
      }
    });
  }

  /** Whether the note was deleted, here or elsewhere ([`lost`]). */
  get gone(): boolean {
    return this.removed;
  }

  /** The note was deleted elsewhere: nothing more is written, and leaving deletes nothing. */
  lost(): void {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    this.removed = this.done = true;
    openSavers.delete(this);
  }

  /** The note deleted elsewhere was restored: writes go on, on what was read of it before ([`merge`] what it is now). */
  back(): void {
    if (!this.removed || this.id === null) return;
    this.removed = this.done = false;
    openSavers.add(this);
  }

  /**
   * "Supprimer": deletes the note, after the writes already queued; nothing is written after.
   * Gives what the core did (`null` for a note never created).
   */
  remove(): Promise<MemoDeletion | null> {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    return this.run(async () => {
      const outcome = this.id !== null ? await this.io.remove(this.id) : null;
      this.removed = this.done = true;
      openSavers.delete(this);
      return outcome;
    });
  }

  /** Runs `job` after the writes and reloads already queued, before the next ones. */
  run<T>(job: () => Promise<T>): Promise<T> {
    const p = this.queue.then(job);
    this.queue = p.catch(() => {});
    return p;
  }

  /**
   * The note read again from the core, or the fields an event carries (a `meta` event: the title):
   * the fields it may change now, with their new value. Only the fields given are looked at. A
   * field with an unsaved change keeps it (its next write then meets the conflict, #1152); a
   * `focused` one, whose text must not move now, keeps it until it is left or the window comes back
   * ([`parked`]).
   *
   * `revision`: the note's revision these values are at. A field not given must be as this editor
   * knows it at that revision (a whole read, or a change that [`follows`]). Once every field shows
   * those values, the next write is made on it; while a value waits for its field, once it is shown.
   */
  merge(server: Partial<MemoText>, focused: Record<MemoField, boolean>, revision?: number): Partial<MemoText> {
    if (server.body !== undefined) this.cameFor(server.body);
    const local = this.local();
    const set: Partial<MemoText> = {};
    let waits = false;
    let differs = false;
    for (const f of FIELDS) {
      const value = server[f];
      if (value === undefined) continue;
      delete this.later[f];
      if (value === this.saved[f]) continue;
      // The same change made here and there: nothing to show, nothing to write.
      if (local[f] === value) this.saved[f] = value;
      else if (f === 'body' && (this.touched || focused.body) && this.takesLines(local.body, value, (body) => (set.body = body))) continue;
      else if (local[f] !== this.saved[f]) differs = true;
      else if (focused[f]) {
        this.later[f] = value;
        waits = true;
      } else set[f] = this.saved[f] = value;
    }
    // Only addresses move, that the editor does not show: at once, even in what is being typed.
    if (set.body === undefined && this.arrived.size && this.io.read().body !== local.body) set.body = local.body;
    // A value parked before for a field not given here still waits.
    waits ||= FIELDS.some((f) => this.later[f] !== undefined);
    if (revision !== undefined && !this.knows(revision)) {
      if (differs) this.laterRevision = null;
      else if (waits) this.laterRevision = revision;
      else {
        this.revision = revision;
        this.laterRevision = null;
      }
    }
    return set;
  }

  /**
   * Whether `body`, stored now, only adds lines to the text `mine` is typed from: both are given to `show`, and typing goes on
   * from there. Not once the user was asked to choose.
   */
  private takesLines(mine: string, body: string, show: (both: string) => void): boolean {
    const both = this.conflicting ? null : withAddedLines(mine, this.saved.body, body);
    if (both === null) return false;
    this.saved.body = body;
    show(both);
    return true;
  }

  /** Field `f` was left: the newer stored value to show, if one came while it had focus and it was not changed. */
  blurred(f: MemoField): string | undefined {
    const v = this.later[f];
    delete this.later[f];
    if (v === undefined) return undefined;
    if (this.local()[f] !== this.saved[f]) {
      // Changed here meanwhile: the next write meets the conflict.
      this.laterRevision = null;
      return undefined;
    }
    this.saved[f] = v;
    if (this.laterRevision !== null && !FIELDS.some((g) => this.later[g] !== undefined)) {
      this.revision = this.laterRevision;
      this.laterRevision = null;
    }
    return v;
  }

  /**
   * The window came back: every value from elsewhere that waited for its field to be left, shown
   * now if the field was not changed since (#1152). A focused field keeps the focus in a window in
   * the background, and nothing else would show it.
   */
  parked(): Partial<MemoText> {
    const set: Partial<MemoText> = {};
    for (const f of FIELDS) {
      const v = this.blurred(f);
      if (v !== undefined) set[f] = v;
    }
    return set;
  }

  /**
   * « Garder ma version »: writes the text shown, title and body, over the version saved elsewhere,
   * on the revision stored now (read first). `false` when the note changed once more meanwhile (the
   * conflict stays) or the write failed (reported).
   */
  keepMine(): Promise<boolean> {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    return this.run(async () => {
      if (this.id === null || this.done) return false;
      const text = this.local();
      try {
        const stored = await this.io.get(this.id);
        const m = await this.io.update(this.id, { ...text }, stored.revision);
        this.saved = text;
        this.revision = m.revision;
        this.later = {};
        this.laterRevision = null;
        this.resolved();
        this.succeeded();
        this.io.stored(m, false, FIELDS);
        return true;
      } catch (e) {
        if (errorCode(e) !== MEMO_CONFLICT) this.io.failed(e);
        return false;
      }
    });
  }

  /**
   * « Prendre l'autre version »: the note as stored now, to show instead of the text typed here
   * (which is not written); saving goes on from it. `null` when it could not be read (reported).
   */
  takeTheirs(): Promise<Memo | null> {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    return this.run(async () => {
      if (this.id === null || this.done) return null;
      try {
        const m = await this.io.get(this.id);
        this.loaded(m);
        this.succeeded();
        return m;
      } catch (e) {
        this.io.failed(e);
        return null;
      }
    });
  }

  /** The conflict is over: writes go on. */
  private resolved(): void {
    if (!this.conflicting) return;
    this.conflicting = false;
    this.io.conflict?.(false);
  }

  /** An emptied note that stays because it still has attached files (#1095): its blank text is saved. */
  private keepsBlank(): boolean {
    return this.id !== null && (this.io.hasFiles?.() ?? false);
  }

  /** `attempt`: how many times this write was made again on a revision moved by a change of something else than the text. */
  private async write(attempt = 0, text = this.local()): Promise<void> {
    if (this.done || this.conflicting) return;
    // Emptied: nothing to write (leaving deletes it), unless the note stays for its attached
    // files: then its emptied text is saved, or the old one would come back.
    if (blankMemo(text) && !this.keepsBlank()) return this.succeeded();
    try {
      // Measured here, not at each key: a save of a large note waits 1 s or more already.
      const bytes = memoBodyBytes(text.body);
      this.io.bytes?.(bytes);
      if (bytes !== null && bytes > MEMO_MAX_BODY_BYTES && text.body !== this.saved.body) {
        // The core would refuse it: not sent (a megabyte over IPC for nothing), nor tried again
        // before the user shortens it.
        return this.failedWrite(new Error(t('Note trop longue pour être enregistrée : raccourcissez-la sous 1 Mo.')), false);
      }
      if (this.id === null) {
        if (!this.creates) return;
        let m: Memo;
        try {
          m = await this.io.create(text);
        } catch (e) {
          this.createFailed = true;
          throw e;
        }
        this.createFailed = false;
        this.id = m.id;
        this.saved = text;
        this.revision = m.revision;
        // What the user wrote is now the newest version: nothing from elsewhere waits for a blur.
        this.later = {};
        this.succeeded();
        this.io.stored(m, true, FIELDS);
        // What was typed while the core was creating it.
        return await this.write();
      }
      const patch: Partial<MemoText> = {};
      const fields = FIELDS.filter((f) => text[f] !== this.saved[f]);
      if (!fields.length) return this.succeeded();
      for (const f of fields) patch[f] = text[f];
      const m = await this.io.update(this.id, patch, this.revision ?? undefined);
      Object.assign(this.saved, patch);
      this.revision = m.revision;
      // A value from elsewhere waiting for these fields to be left is older than this write.
      for (const f of fields) delete this.later[f];
      this.io.stored(m, false, fields);
      this.succeeded();
    } catch (e) {
      if (errorCode(e) !== MEMO_CONFLICT) return this.failedWrite(e);
      let rebased: MemoText | null;
      try {
        rebased = attempt < MEMO_REBASES ? await this.rebase() : null;
      } catch (err) {
        return this.failedWrite(err);
      }
      if (rebased) return this.write(attempt + 1, rebased);
      this.refused();
    }
  }

  /**
   * After a refused write: the text to write again, without losing anything, when only something else
   * than the text changed since [`revision`] (the tags, the project, the confidentiality, from this
   * editor or elsewhere; the addresses of what has come from another device), or when lines were only
   * added to it. The stored title and body are then the ones the text is based on: their revision is
   * taken. `null` otherwise.
   */
  private async rebase(): Promise<MemoText | null> {
    if (this.id === null) return null;
    const m = await this.io.get(this.id);
    if (m.title !== this.saved.title) return null;
    let text: MemoText | undefined;
    if (m.body !== this.saved.body && !this.cameFor(m.body)) {
      const local = this.local();
      const show = (body: string) => {
        text = { ...local, body };
        this.io.show?.(body);
      };
      if (!this.takesLines(local.body, m.body, show)) return null;
    }
    this.revision = m.revision;
    return text ?? this.local();
  }

  /**
   * The core refused a write: the note changed elsewhere since the revision it was made on. The text
   * is kept and nothing more is written (no retry: the next one would be refused too) until the
   * user chooses; the failure of an earlier write is no longer shown, the conflict says more.
   */
  private refused(): void {
    clearTimeout(this.timer);
    clearTimeout(this.retryTimer);
    this.due = 0;
    this.succeeded();
    if (this.conflicting) return;
    this.conflicting = true;
    this.io.conflict?.(true);
  }

  /** A write went through, or nothing was left to write: the text shown is saved. */
  private succeeded(): void {
    this.retries = 0;
    if (this.failure === null) return;
    this.failure = null;
    this.io.unsaved?.(null);
  }

  /**
   * A write failed: the text is kept, the failure shown (reported once in a row) and the write
   * tried again a little later ([`MEMO_RETRY_MS`]), unless the user types first.
   */
  private failedWrite(e: unknown, retry = true): void {
    const first = this.failure === null;
    this.failure = e;
    this.io.unsaved?.(e);
    if (first) this.io.failed(e);
    if (this.done || !retry) return;
    clearTimeout(this.retryTimer);
    const wait = MEMO_RETRY_MS[Math.min(this.retries, MEMO_RETRY_MS.length - 1)];
    this.retries++;
    this.retryTimer = setTimeout(() => void this.save(), wait);
  }
}
