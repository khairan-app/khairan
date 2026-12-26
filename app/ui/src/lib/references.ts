// `steno:` references in note bodies: the TypeScript mirror of the core's grammar and scanner
// (`crates/khairan-core/src/inbound/links.rs`, `docs/contracts.md` §9). Both pass the shared tables
// in `fixtures/references/`. Offsets are UTF-16 (JavaScript strings); the length limits are in
// UTF-8 bytes, as in the core.
import { extractRouteOf } from './extracts';
import type { LinkKind, LinkRef, MemoFile, ResolvedLink } from './types';

export const LINK_KINDS: readonly LinkKind[] = ['note', 'meeting', 'extract', 'person', 'project', 'action', 'decision'];

/** Longest whole destination, in bytes. */
const MAX_ADDRESS = 512;
/** Longest raw label, in bytes. */
const MAX_LABEL = 1_000;
/** Longest person key, in characters, once decoded. */
const MAX_PERSON = 200;
const MAX_ID = '9223372036854775807';

/** A reference found in a text. */
export type ScannedReference = {
  /** The whole `[label](dest)` (or `![label](dest)`). */
  from: number;
  to: number;
  /** The raw text between the brackets. */
  labelFrom: number;
  labelTo: number;
  /** The label, unescaped. */
  label: string;
  ref: LinkRef;
  embed: boolean;
};

/** An attached-file reference (`[label](steno:file/<id>)` or `![label](steno:file/<id>)`). */
export type ScannedFileRef = {
  from: number;
  to: number;
  labelFrom: number;
  labelTo: number;
  label: string;
  fileId: number;
  embed: boolean;
};

/**
 * What another device holds and is not here yet, cited by the name it has on every device until it comes
 * (`[label](steno:file/~<uid>)`, `docs/contracts.md` §10). `url`: the whole address.
 */
export type ScannedNamed = Omit<ScannedFileRef, 'fileId'> & { url: string };

/** An external `http(s)://` link cited in a note body (never fetched). */
export type ExternalLink = {
  label: string;
  url: string;
  host: string;
};

/** A wikilink (`[[Name]]`, `[[folder/Name#Heading|label]]`), as Obsidian writes it. */
export type ScannedWikilink = {
  /** The whole `[[…]]`. */
  from: number;
  to: number;
  /** The file it names, as typed: without its heading, its label or a `.md`. */
  name: string;
  /** What it shows: its label, else what it names with its heading. */
  text: string;
};

const BACKSLASH = 0x5c;
const BACKTICK = 0x60;
const OPEN = 0x5b;
const CLOSE = 0x5d;
const PAREN_OPEN = 0x28;
const PAREN_CLOSE = 0x29;
const BANG = 0x21;

/** Rust's `u8::is_ascii_punctuation`. */
const punct = (c: number) => (c >= 33 && c <= 47) || (c >= 58 && c <= 64) || (c >= 91 && c <= 96) || (c >= 123 && c <= 126);
/** Rust's `char::is_whitespace` (the Unicode `White_Space` property). */
const WHITESPACE = /[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]/;
const ONLY_WHITESPACE = /^[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]*$/;
/** Rust's `char::is_control` (general category Cc). */
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;

/** UTF-8 length of one UTF-16 code unit (a surrogate counts half of its pair's 4 bytes). */
const unitBytes = (c: number) => (c < 0x80 ? 1 : c < 0x800 || (c >= 0xd800 && c <= 0xdfff) ? 2 : 3);

function utf8Length(s: string, from = 0, to = s.length): number {
  let n = 0;
  for (let i = from; i < to; i++) n += unitBytes(s.charCodeAt(i));
  return n;
}

/** A positive decimal id: digits only, no leading zero, within `i64`. */
const validId = (s: string) => /^[1-9][0-9]*$/.test(s) && (s.length < MAX_ID.length || (s.length === MAX_ID.length && s <= MAX_ID));
const validMeetingId = (s: string) => /^[A-Za-z0-9_-]{1,128}$/.test(s);

function hex(b: number | undefined): number | null {
  if (b === undefined) return null;
  if (b >= 0x30 && b <= 0x39) return b - 0x30;
  if (b >= 0x61 && b <= 0x66) return b - 0x61 + 10;
  if (b >= 0x41 && b <= 0x46) return b - 0x41 + 10;
  return null;
}

function percentDecode(s: string): string | null {
  const bytes = new TextEncoder().encode(s);
  const out: number[] = [];
  for (let i = 0; i < bytes.length; ) {
    if (bytes[i] === 0x25) {
      const hi = hex(bytes[i + 1]);
      const lo = hex(bytes[i + 2]);
      if (hi === null || lo === null) return null;
      out.push((hi << 4) | lo);
      i += 3;
    } else out.push(bytes[i++]);
  }
  try {
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(new Uint8Array(out));
  } catch {
    return null;
  }
}

function percentEncode(s: string): string {
  let out = '';
  for (const b of new TextEncoder().encode(s)) {
    const c = String.fromCharCode(b);
    out += /[A-Za-z0-9\-._~]/.test(c) ? c : `%${b.toString(16).toUpperCase().padStart(2, '0')}`;
  }
  return out;
}

/** Whether `target` is the canonical, valid target of `kind`. */
function validTarget(kind: LinkKind, target: string): boolean {
  switch (kind) {
    case 'note':
    case 'extract':
    case 'project':
      return validId(target);
    case 'meeting':
      return validMeetingId(target);
    case 'action':
    case 'decision': {
      const at = target.indexOf('/');
      return at >= 0 && validMeetingId(target.slice(0, at)) && validId(target.slice(at + 1));
    }
    case 'person': {
      const n = [...target].length;
      return n >= 1 && n <= MAX_PERSON && !CONTROL.test(target);
    }
  }
}

/** Parses a whole link destination (`steno:meeting/…`). `null` when it is not a valid address. */
export function parseAddress(url: string): LinkRef | null {
  if (!url.startsWith('steno:') || utf8Length(url) > MAX_ADDRESS) return null;
  const rest = url.slice('steno:'.length);
  const at = rest.indexOf('/');
  if (at < 0) return null;
  const kind = LINK_KINDS.find((k) => k === rest.slice(0, at));
  if (!kind) return null;
  const raw = rest.slice(at + 1);
  const target = kind === 'person' ? percentDecode(raw) : raw;
  return target !== null && validTarget(kind, target) ? { kind, target } : null;
}

/** The address of a reference: the inverse of [`parseAddress`]. */
export function formatAddress(r: LinkRef): string {
  return `steno:${r.kind}/${r.kind === 'person' ? percentEncode(r.target) : r.target}`;
}

/**
 * Parses the address of an attached file (`steno:file/<id>`, #1095): its positive id, or `null`.
 * Not a `LinkKind`: a file belongs to one note, and only that note's own references resolve.
 */
export function parseFileAddress(url: string): number | null {
  if (!url.startsWith('steno:file/') || utf8Length(url) > MAX_ADDRESS) return null;
  const raw = url.slice('steno:file/'.length);
  if (!validId(raw)) return null;
  const n = Number(raw);
  return Number.isSafeInteger(n) && n > 0 ? n : null;
}

const NAMED = /^steno:[a-z]+\/~[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/;

/** `url` itself when it cites what is not here yet ([`ScannedNamed`]), `null` otherwise. */
const parseNamed = (url: string) => (NAMED.test(url) ? url : null);

/** The address by which a note's text cites a file that is not here yet. */
export const awaitedFileAddress = (uid: string) => `steno:file/~${uid}`;

/** Markdown written into a note when attaching a file (`![name](steno:file/id)` for inline images). */
export function fileMarkdown(file: Pick<MemoFile, 'id' | 'name' | 'inline'>): string {
  const label = titleLabel(file.name) || String(file.id);
  return `${file.inline ? '!' : ''}[${label}](steno:file/${file.id})`;
}

/**
 * Turns a pasted bare `http(s)://…` URL into `[domain](url)` (`www.` stripped), without fetching
 * anything from the site. Returns `null` when `text` is not a single bare URL.
 */
export function pastedUrlMarkdown(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed || !/^https?:\/\//i.test(trimmed) || WHITESPACE.test(trimmed) || CONTROL.test(trimmed)) return null;
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return null;
  }
  if ((parsed.protocol !== 'http:' && parsed.protocol !== 'https:') || !parsed.hostname) return null;
  const host = parsed.hostname.replace(/^www\./i, '');
  if (!host) return null;
  // Encode parentheses and angle brackets so the Markdown link destination cannot break early.
  const dest = trimmed.replace(/[()<>]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);
  return `[${escapeLabel(host)}](${dest})`;
}

/** Puts a backslash before `\`, `[` and `]`. */
export function escapeLabel(s: string): string {
  return s.replace(/[\\[\]]/g, '\\$&');
}

/**
 * A target's title as the label of a reference: runs of whitespace (newlines included) become one
 * space and the ends are trimmed, so the reference stays on one line and reads back as one.
 */
export function titleLabel(title: string): string {
  return escapeLabel(title.replace(/\s+/g, ' ').trim());
}

function unescapeLabel(raw: string): string {
  let out = '';
  for (let i = 0; i < raw.length; i++) {
    if (raw.charCodeAt(i) === BACKSLASH && i + 1 < raw.length && punct(raw.charCodeAt(i + 1))) i++;
    out += raw[i];
  }
  return out;
}

/** `kind/target`: the key of a reference in maps and sets. */
export function refKey(r: LinkRef): string {
  return `${r.kind}/${r.target}`;
}

/** First index of the sorted `starts` that is not below `at`. */
function partitionPoint(starts: number[], at: number): number {
  let lo = 0;
  let hi = starts.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (starts[mid] < at) lo = mid + 1;
    else hi = mid;
  }
  return lo;
}

type ParsedMatch<T> = {
  from: number;
  to: number;
  labelFrom: number;
  labelTo: number;
  label: string;
  value: T;
  embed: boolean;
};

/**
 * A line being scanned, with its bracket and backtick indexes built once so every scan of the
 * line stays linear (as `Line` in the core).
 */
class Line<T> {
  /** For each `[` a backslash does not escape, the offset of its matching `]`; -1 when none. */
  private readonly matches: Int32Array;
  /** `bytes[i]`: the UTF-8 length of `text[0, i)`, so any span's length is one subtraction. */
  private readonly bytes: Int32Array;
  /** The starts of the maximal backtick runs, by run length, in increasing order. */
  private readonly runs = new Map<number, number[]>();

  constructor(
    private readonly text: string,
    private readonly start: number,
    private readonly parse: (dest: string) => T | null,
    codeSpans = true,
  ) {
    const n = text.length;
    this.matches = new Int32Array(n).fill(-1);
    this.bytes = new Int32Array(n + 1);
    for (let i = 0; i < n; i++) this.bytes[i + 1] = this.bytes[i] + unitBytes(text.charCodeAt(i));
    const open: number[] = [];
    for (let i = 0; i < n; i++) {
      const c = text.charCodeAt(i);
      if (c === BACKSLASH && i + 1 < n && punct(text.charCodeAt(i + 1))) i++;
      else if (c === OPEN) open.push(i);
      else if (c === CLOSE) {
        const o = open.pop();
        if (o !== undefined) this.matches[o] = i;
      }
    }
    // Without code spans no run has a closer, so backticks read as plain text.
    for (let i = 0; codeSpans && i < n; ) {
      if (text.charCodeAt(i) !== BACKTICK) {
        i++;
        continue;
      }
      const run = this.runAt(i);
      const starts = this.runs.get(run);
      if (starts) starts.push(i);
      else this.runs.set(run, [i]);
      i += run;
    }
  }

  private runAt(i: number): number {
    let j = i;
    while (j < this.text.length && this.text.charCodeAt(j) === BACKTICK) j++;
    return j - i;
  }

  /**
   * Tries to read a reference whose `[` is at `open` (`start` is the `!` when embedded). With
   * `checkLabel`, a candidate whose label itself holds a reference is not one (a link cannot
   * contain a link): the caller goes on inside the label and finds the inner one.
   */
  private parseAt(start: number, open: number, embed: boolean, checkLabel: boolean): [ParsedMatch<T>, number] | null {
    const text = this.text;
    const close = this.matches[open];
    const labelStart = open + 1;
    if (close < 0) return null;
    // The cheap check first: most brackets are not followed by `(`. The label's length is then
    // two lookups, never a walk over the label (nested brackets would make that quadratic).
    if (close + 1 >= text.length || text.charCodeAt(close + 1) !== PAREN_OPEN) return null;
    if (this.bytes[close] - this.bytes[labelStart] > MAX_LABEL) return null;
    const destStart = close + 2;
    // The destination is searched within its length limit only (`MAX_ADDRESS + 1` bytes).
    let destEnd = -1;
    for (let j = destStart, bytes = 0; j < text.length && bytes <= MAX_ADDRESS; j++) {
      const c = text.charCodeAt(j);
      if (c === PAREN_CLOSE) {
        destEnd = j;
        break;
      }
      // `(`, `<`, `>`, space, tab, CR, vertical tab, form feed.
      if (c === PAREN_OPEN || c === 0x3c || c === 0x3e || c === 0x20 || c === 0x09 || c === 0x0d || c === 0x0b || c === 0x0c)
        return null;
      bytes += unitBytes(c);
    }
    if (destEnd < 0) return null;
    const dest = text.slice(destStart, destEnd);
    if (WHITESPACE.test(dest)) return null;
    const value = this.parse(dest);
    if (value === null) return null;
    const raw = text.slice(labelStart, close);
    if (checkLabel && raw.includes('[') && this.holdsReference(labelStart, close)) return null;
    const end = destEnd + 1;
    return [
      {
        from: this.start + start,
        to: this.start + end,
        labelFrom: this.start + labelStart,
        labelTo: this.start + close,
        label: unescapeLabel(raw),
        value,
        embed,
      },
      end,
    ];
  }

  /**
   * Reads the references lying within `text[from, to)`, in order, and gives each to `found`
   * until it returns `false`. With `checkLabels`, a candidate whose label holds a reference is
   * skipped and the scan goes on inside its label.
   */
  scan(from: number, to: number, checkLabels: boolean, found: (r: ParsedMatch<T>) => boolean): void {
    const text = this.text;
    let i = from;
    while (i < to) {
      const c = text.charCodeAt(i);
      let candidate: [ParsedMatch<T>, number] | null = null;
      if (c === BACKSLASH && i + 1 < text.length && punct(text.charCodeAt(i + 1))) {
        i += 2;
        continue;
      } else if (c === BACKTICK) {
        const n = this.runAt(i);
        const after = i + n;
        const starts = this.runs.get(n);
        const closer = starts?.[partitionPoint(starts, after)];
        i = closer !== undefined ? closer + n : after;
        continue;
      } else if (c === BANG && text.charCodeAt(i + 1) === OPEN) candidate = this.parseAt(i, i + 1, true, checkLabels);
      else if (c === OPEN) candidate = this.parseAt(i, i, false, checkLabels);
      if (candidate && candidate[1] <= to) {
        if (!found(candidate[0])) return;
        i = candidate[1];
      } else i++;
    }
  }

  /**
   * Reads the files embedded by their path (`![[image.png|label]]`, `![label](image.png)`), as the
   * core's `embeds`: an address with a scheme, a note and a path of more than 1,000 bytes are not.
   */
  embeds(found: (e: ScannedEmbed) => void): void {
    const text = this.text;
    for (let i = 0; i < text.length; ) {
      const c = text.charCodeAt(i);
      if (c === BACKSLASH && i + 1 < text.length && punct(text.charCodeAt(i + 1))) i += 2;
      else if (c === BACKTICK) {
        const n = this.runAt(i);
        const starts = this.runs.get(n);
        const closer = starts?.[partitionPoint(starts, i + n)];
        i = closer !== undefined ? closer + n : i + n;
      } else if (c === BANG && text.charCodeAt(i + 1) === OPEN) {
        const read = this.wikiEmbedAt(i) ?? this.markdownEmbedAt(i);
        if (read && read.target !== null)
          found({ from: this.start + i, to: this.start + read.to, label: read.label, target: read.target });
        i = read ? read.to : i + 1;
      } else i++;
    }
  }

  /** First index from `from`, within the length limit, whose code unit `stop` accepts; -1 when none. */
  private within(from: number, stop: (c: number) => boolean): number {
    for (let i = from; i < this.text.length && this.bytes[i] - this.bytes[from] <= MAX_LABEL; i++)
      if (stop(this.text.charCodeAt(i))) return i;
    return -1;
  }

  /** The `![[…]]` at `at` (`target: null`: it names no file). */
  private wikiEmbedAt(at: number): { target: string | null; label: string; to: number } | null {
    const text = this.text;
    if (text.charCodeAt(at + 2) !== OPEN) return null;
    const close = this.within(at + 3, (c) => c === OPEN || c === CLOSE);
    if (close < 0 || text.charCodeAt(close) !== CLOSE || text.charCodeAt(close + 1) !== CLOSE) return null;
    if (text.charCodeAt(close + 2) === PAREN_OPEN) return null;
    const raw = text.slice(at + 3, close);
    const bar = raw.indexOf('|');
    const typed = bar < 0 ? raw : raw.slice(0, bar).replace(/\\$/, '');
    const target = embedTarget(typed.split('#', 1)[0].replace(TRIM, '').replace(/^\/+/, ''));
    return { target: target !== null && SCHEME.test(target) ? null : target, label: bar < 0 ? '' : embedLabel(raw.slice(bar + 1)), to: close + 2 };
  }

  /** The `![label](path)` at `at`; `<…>` holds a path with spaces, a title may follow. */
  private markdownEmbedAt(at: number): { target: string; label: string; to: number } | null {
    const text = this.text;
    const close = this.matches[at + 1];
    if (close < 0 || text.charCodeAt(close + 1) !== PAREN_OPEN || this.bytes[close] - this.bytes[at + 2] > MAX_LABEL) return null;
    const blank = (i: number) => {
      while (text.charCodeAt(i) === 0x20 || text.charCodeAt(i) === 0x09) i++;
      return i;
    };
    const from = blank(close + 2);
    let dest: string;
    let i: number;
    if (text.charCodeAt(from) === 0x3c) {
      const end = this.within(from + 1, (c) => c === 0x3c || c === 0x3e);
      if (end < 0 || text.charCodeAt(end) === 0x3c) return null;
      dest = text.slice(from + 1, end);
      i = end + 1;
    } else {
      let depth = 0;
      i = this.within(from, (c) => {
        if (c === 0x20 || c === 0x09) return true;
        if (c === PAREN_OPEN) depth++;
        else if (c === PAREN_CLOSE) return depth-- === 0;
        return false;
      });
      if (i < 0) return null;
      dest = text.slice(from, i);
    }
    const quote = blank(i);
    if (quote > i && (text.charCodeAt(quote) === 0x22 || text.charCodeAt(quote) === 0x27)) {
      const end = this.within(quote + 1, (c) => c === text.charCodeAt(quote));
      if (end < 0) return null;
      i = end + 1;
    }
    const to = blank(i);
    if (text.charCodeAt(to) !== PAREN_CLOSE) return null;
    let path = dest.split('#', 1)[0];
    if (SCHEME.test(path)) return null;
    try {
      path = decodeURIComponent(path);
    } catch {
      // Not an encoded path: as typed.
    }
    const target = embedTarget(path);
    return target === null ? null : { target, label: unescapeLabel(embedLabel(text.slice(at + 2, close))), to: to + 1 };
  }

  /** Whether `text[from, to)` holds a reference. */
  private holdsReference(from: number, to: number): boolean {
    let any = false;
    this.scan(from, to, false, () => {
      any = true;
      return false;
    });
    return any;
  }
}

/**
 * The references of one line of text (no fence handling), at `start` in the whole text. Without
 * `codeSpans`, backticks are plain text: for a piece of a line, whose code spans may open before it.
 */
export function scanLine(text: string, start = 0, codeSpans = true): ScannedReference[] {
  const out: ScannedReference[] = [];
  new Line(text, start, parseAddress, codeSpans).scan(0, text.length, true, (r) => {
    out.push({ from: r.from, to: r.to, labelFrom: r.labelFrom, labelTo: r.labelTo, label: r.label, ref: r.value, embed: r.embed });
    return true;
  });
  return out;
}

/** The attached-file references of one line of text (no fence handling). */
export function scanFileLine(text: string, start = 0, codeSpans = true): ScannedFileRef[] {
  const out: ScannedFileRef[] = [];
  new Line(text, start, parseFileAddress, codeSpans).scan(0, text.length, true, (r) => {
    out.push({ from: r.from, to: r.to, labelFrom: r.labelFrom, labelTo: r.labelTo, label: r.label, fileId: r.value, embed: r.embed });
    return true;
  });
  return out;
}

/** What one line of text cites that is not here yet (no fence handling). */
export function scanNamedLine(text: string, start = 0, codeSpans = true): ScannedNamed[] {
  const out: ScannedNamed[] = [];
  if (!text.includes('/~')) return out;
  new Line(text, start, parseNamed, codeSpans).scan(0, text.length, true, (r) => {
    out.push({ from: r.from, to: r.to, labelFrom: r.labelFrom, labelTo: r.labelTo, label: r.label, url: r.value, embed: r.embed });
    return true;
  });
  return out;
}

/** A file embedded by its path: `target`, as the core's `MemoFile.embeds` holds it. */
export type ScannedEmbed = { from: number; to: number; label: string; target: string };

const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

/** The path of an embedded file; `null` when it names none (no extension, a note, too long). */
function embedTarget(typed: string): string | null {
  const path = typed.replace(TRIM, '');
  const name = path.slice(path.lastIndexOf('/') + 1);
  const dot = name.lastIndexOf('.');
  if (dot <= 0 || dot === name.length - 1 || /\.(?:md|markdown)$/i.test(name) || CONTROL.test(path)) return null;
  let bytes = 0;
  for (let i = 0; i < path.length; i++) bytes += unitBytes(path.charCodeAt(i));
  return bytes <= MAX_LABEL ? path : null;
}

/** What an embed's label says: its first part, cut by `|`, that is not an image size (`300x200`). */
function embedLabel(raw: string): string {
  const parts = raw.split('|').map((p) => p.replace(/\\$/, '').replace(TRIM, ''));
  return parts.find((p) => p && !/^\d+(?:x\d+)?$/.test(p)) ?? '';
}

/** The files embedded by their path in one line of text (no fence handling), as the core's `embeds`. */
export function scanEmbedLine(text: string, start = 0, codeSpans = true): ScannedEmbed[] {
  const out: ScannedEmbed[] = [];
  if (text.includes('![')) new Line(text, start, () => null, codeSpans).embeds((e) => out.push(e));
  return out;
}

/** The files a text embeds by their path, in document order, outside code. */
export function scanEmbeds(text: string): ScannedEmbed[] {
  const out: ScannedEmbed[] = [];
  if (text.includes('![')) walkNonCodeLines(text, (line, start) => out.push(...scanEmbedLine(line, start)));
  return out;
}

type Fence = { char: number; run: number };

/** Leading spaces of a line, when there are at most 3 of them (a fence's indentation). */
function indent(line: string): number | null {
  let n = 0;
  while (n < line.length && line.charCodeAt(n) === 0x20) n++;
  return n > 3 ? null : n;
}

function fenceOpen(line: string): Fence | null {
  const at = indent(line);
  if (at === null) return null;
  const char = line.charCodeAt(at);
  if (char !== BACKTICK && char !== 0x7e) return null;
  let end = at;
  while (end < line.length && line.charCodeAt(end) === char) end++;
  const run = end - at;
  if (run < 3 || (char === BACKTICK && line.includes('`', end))) return null;
  return { char, run };
}

function fenceClose(line: string, fence: Fence): boolean {
  const at = indent(line);
  if (at === null) return false;
  let end = at;
  while (end < line.length && line.charCodeAt(end) === fence.char) end++;
  return end - at >= fence.run && ONLY_WHITESPACE.test(line.slice(end));
}

/**
 * A block that holds other blocks, as far as fences need (the core's `Container`): a quote (`0`),
 * or a list item and the width a line needs in front of it to stay in that item.
 */
type Container = number;
const QUOTE: Container = 0;

/** Containers read on one line at most: past them, the rest of the line is text. */
const MAX_CONTAINERS = 32;

/** Spaces at `at`, counting at most `max`. */
function spaces(line: string, at: number, max: number): number {
  let n = 0;
  while (n < max && line.charCodeAt(at + n) === 0x20) n++;
  return n;
}

/** Whether `line` from `from` is a thematic break (`---`, `* * *`), which is not a list item. */
function thematicBreak(line: string, from: number): boolean {
  const indent = spaces(line, from, 4);
  const at = from + indent;
  const c = line.charCodeAt(at);
  if (indent > 3 || (c !== 0x2d && c !== 0x2a && c !== 0x5f)) return false;
  let n = 0;
  for (let i = at; i < line.length; i++) {
    const b = line.charCodeAt(i);
    if (b === c) n++;
    else if (b !== 0x20 && b !== 0x09) return false;
  }
  return n >= 3;
}

/** Whether `line` from `at` is only Rust's `u8::is_ascii_whitespace` (space, tab, LF, FF, CR). */
function blankFrom(line: string, at: number): boolean {
  for (let i = at; i < line.length; i++) {
    const c = line.charCodeAt(i);
    if (c !== 0x20 && c !== 0x09 && c !== 0x0a && c !== 0x0c && c !== 0x0d) return false;
  }
  return true;
}

/**
 * Goes through the line's part of `containers`: a quote needs its `>`, a list item its width in
 * spaces (or a blank line). Returns how many of them the line continues and where they end.
 */
function continueContainers(line: string, containers: readonly Container[]): [number, number] {
  let at = 0;
  for (let k = 0; k < containers.length; k++) {
    const width = containers[k];
    if (width === QUOTE) {
      const p = at + spaces(line, at, 3);
      if (line.charCodeAt(p) !== 0x3e) return [k, at];
      at = p + 1;
      if (line.charCodeAt(at) === 0x20) at++;
    } else if (spaces(line, at, width) === width) at += width;
    else if (blankFrom(line, at)) at = line.length;
    else return [k, at];
  }
  return [containers.length, at];
}

/**
 * Reads the quote marks and list markers that open new containers from `at`, pushes them on
 * `stack`, and returns where the line's content starts.
 */
function openContainers(line: string, at: number, stack: Container[]): number {
  while (stack.length < MAX_CONTAINERS) {
    const indent = spaces(line, at, 4);
    const p = at + indent;
    if (indent > 3) break;
    const c = line.charCodeAt(p);
    if (c === 0x3e) {
      stack.push(QUOTE);
      at = p + 1;
      if (line.charCodeAt(at) === 0x20) at++;
      continue;
    }
    let marker = 0;
    if (c === 0x2d || c === 0x2a || c === 0x2b) marker = 1;
    else {
      let digits = 0;
      while (digits < 10 && line.charCodeAt(p + digits) >= 0x30 && line.charCodeAt(p + digits) <= 0x39) digits++;
      const end = line.charCodeAt(p + digits);
      if (digits >= 1 && digits <= 9 && (end === 0x2e || end === 0x29)) marker = digits + 1;
    }
    if (marker === 0 || thematicBreak(line, at)) break;
    const after = p + marker;
    const gap = spaces(line, after, 5);
    let width: number;
    let next: number;
    if (after === line.length) [width, next] = [indent + marker + 1, after];
    else if (gap === 0) break;
    else if (gap <= 4) [width, next] = [indent + marker + gap, after + gap];
    // Five spaces or more: the item's content is an indented code block.
    else [width, next] = [indent + marker + 1, after + 1];
    stack.push(width);
    at = next;
  }
  return at;
}

/** Calls `visit` on every line outside fenced code blocks, with its document start offset. */
function walkNonCodeLines(text: string, visit: (line: string, start: number) => void): void {
  let fence: { fence: Fence; containers: Container[] } | null = null;
  // The containers the last line left open, outside fences.
  let stack: Container[] = [];
  for (let start = 0; start <= text.length; ) {
    const nl = text.indexOf('\n', start);
    const end = nl < 0 ? text.length : nl;
    const line = text.slice(start, end);
    let at: number | null = null;
    let code = false;
    if (fence) {
      const [k, after] = continueContainers(line, fence.containers);
      if (k === fence.containers.length) {
        code = true;
        if (fenceClose(line.slice(after), fence.fence)) {
          stack = fence.containers.slice();
          fence = null;
        }
      } else {
        // A container ended: so did the fence. The line is read as any other.
        stack = fence.containers.slice(0, k);
        at = after;
        fence = null;
      }
    }
    if (!code) {
      if (at === null) {
        const [k, after] = continueContainers(line, stack);
        stack.length = k;
        at = after;
      }
      at = openContainers(line, at, stack);
      const f = fenceOpen(line.slice(at));
      if (f) fence = { fence: f, containers: stack.slice() };
      else visit(line, start);
    }
    if (nl < 0) break;
    start = nl + 1;
  }
}

/**
 * The references of a text, in document order. Fenced code blocks and inline code are skipped,
 * including a fence inside a quote or a list item (as the core's `references`).
 */
export function scanReferences(text: string): ScannedReference[] {
  const out: ScannedReference[] = [];
  walkNonCodeLines(text, (line, start) => {
    for (const r of scanLine(line, start)) out.push(r);
  });
  return out;
}

const TRIM = /^[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+|[\t-\r \u0085\u00a0\u1680\u2000-\u200a\u2028\u2029\u202f\u205f\u3000]+$/g;

/** What the text between a wikilink's brackets names and shows; `null` when it names no file. */
function readWikilink(raw: string): { name: string; text: string } | null {
  const bar = raw.indexOf('|');
  // `\|`: the bar of a wikilink in a table.
  const target = bar < 0 ? raw : raw.slice(0, bar).replace(/\\$/, '');
  const label = bar < 0 ? '' : raw.slice(bar + 1).replace(TRIM, '');
  const heading = target.indexOf('#');
  const name = (heading < 0 ? target : target.slice(0, heading)).replace(TRIM, '').replace(/^\/+/, '').replace(/\.(?:md|markdown)$/i, '');
  if (!name || CONTROL.test(name)) return null;
  return { name, text: label || target.replace(TRIM, '') };
}

/**
 * The wikilinks of one line of text (no fence handling), as the core's `wikilinks` reads them:
 * never in inline code (with `codeSpans`) nor inside a reference; an embed (`![[…]]`), a link to a
 * heading of the same note and a bracketed label (`[[1]](https://…)`) are not wikilinks.
 */
export function scanWikilinkLine(text: string, start = 0, codeSpans = true): ScannedWikilink[] {
  const out: ScannedWikilink[] = [];
  if (!text.includes('[[')) return out;
  const refs: { from: number; to: number }[] = text.includes('](steno:')
    ? [...scanLine(text, 0, codeSpans), ...scanFileLine(text, 0, codeSpans)].sort((a, b) => a.from - b.from)
    : [];
  // The starts of the maximal backtick runs, by run length: a span's closer is found by bisection.
  const runs = new Map<number, number[]>();
  if (codeSpans)
    for (const m of text.matchAll(/`+/g)) {
      const starts = runs.get(m[0].length);
      if (starts) starts.push(m.index);
      else runs.set(m[0].length, [m.index]);
    }
  let next = 0;
  for (let i = 0; i < text.length; ) {
    while (next < refs.length && refs[next].to <= i) next++;
    if (next < refs.length && refs[next].from <= i) {
      i = refs[next].to;
      continue;
    }
    const c = text.charCodeAt(i);
    if (c === BACKSLASH && i + 1 < text.length && punct(text.charCodeAt(i + 1))) {
      i += 2;
    } else if (c === BACKTICK) {
      let after = i;
      while (after < text.length && text.charCodeAt(after) === BACKTICK) after++;
      const starts = runs.get(after - i);
      const closer = starts?.[partitionPoint(starts, after)];
      i = closer !== undefined ? closer + (after - i) : after;
    } else if (c === OPEN && text.charCodeAt(i + 1) === OPEN) {
      // Looked for within the length limit only, and up to the first bracket: linear.
      let close = i + 2;
      for (let bytes = 0; close < text.length; close++) {
        const b = text.charCodeAt(close);
        if (b === OPEN || b === CLOSE) break;
        bytes += unitBytes(b);
        if (bytes > MAX_LABEL) break;
      }
      if (text.charCodeAt(close) !== CLOSE || text.charCodeAt(close + 1) !== CLOSE) {
        i++;
        continue;
      }
      const to = close + 2;
      const embed = i > 0 && text.charCodeAt(i - 1) === BANG;
      const read = embed || text.charCodeAt(to) === PAREN_OPEN ? null : readWikilink(text.slice(i + 2, close));
      if (read) out.push({ from: start + i, to: start + to, ...read });
      i = to;
    } else i++;
  }
  return out;
}

/** The wikilinks of a text, in document order, outside code blocks and inline code. */
export function scanWikilinks(text: string): ScannedWikilink[] {
  const out: ScannedWikilink[] = [];
  if (!text.includes('[[')) return out;
  walkNonCodeLines(text, (line, start) => {
    for (const w of scanWikilinkLine(line, start)) out.push(w);
  });
  return out;
}

/** `line` with each wikilink replaced by what it shows. */
export function wikilinksAsText(line: string): string {
  let out = '';
  let last = 0;
  for (const w of scanWikilinkLine(line)) {
    out += line.slice(last, w.from) + w.text;
    last = w.to;
  }
  return out + line.slice(last);
}

/** Attached-file references (`steno:file/<id>`) of a text, outside code blocks and inline code. */
export function scanFileReferences(text: string): ScannedFileRef[] {
  const out: ScannedFileRef[] = [];
  walkNonCodeLines(text, (line, start) => {
    for (const r of scanFileLine(line, start)) out.push(r);
  });
  return out;
}

/** What a text cites that is not here yet, outside code blocks and inline code. */
export function scanNamed(text: string): ScannedNamed[] {
  const out: ScannedNamed[] = [];
  if (!text.includes('/~')) return out;
  walkNonCodeLines(text, (line, start) => {
    for (const r of scanNamedLine(line, start)) out.push(r);
  });
  return out;
}

function parseExternalUrl(raw: string): { url: string; host: string } | null {
  if (!/^https?:\/\//i.test(raw) || CONTROL.test(raw) || WHITESPACE.test(raw)) return null;
  try {
    const u = new URL(raw);
    if ((u.protocol !== 'http:' && u.protocol !== 'https:') || !u.hostname) return null;
    return { url: raw, host: u.hostname.replace(/^www\./i, '') };
  } catch {
    return null;
  }
}

/**
 * External `http(s)://` links cited in a note body (Markdown `[label](url)` and bare URLs),
 * outside code blocks and inline code, deduplicated by URL in first-seen order. Nothing is fetched.
 */
export function scanExternalLinks(text: string): ExternalLink[] {
  const out: ExternalLink[] = [];
  const seen = new Set<string>();
  const add = (label: string, raw: string) => {
    const parsed = parseExternalUrl(raw);
    if (!parsed || seen.has(parsed.url)) return;
    seen.add(parsed.url);
    const clean = label.trim();
    out.push({ label: clean || parsed.host, url: parsed.url, host: parsed.host });
  };
  const BARE_URL = /https?:\/\/[^\s<>()[\]"'`]+/gi;
  walkNonCodeLines(text, (line) => {
    // Strip inline code spans first so URLs inside backticks are ignored.
    let stripped = '';
    for (let i = 0; i < line.length; ) {
      if (line.charCodeAt(i) === BACKTICK) {
        let j = i;
        while (j < line.length && line.charCodeAt(j) === BACKTICK) j++;
        const run = j - i;
        const close = line.indexOf('`'.repeat(run), j);
        if (close >= 0) {
          stripped += ' '.repeat(close + run - i);
          i = close + run;
          continue;
        }
        stripped += line.slice(i, j);
        i = j;
        continue;
      }
      stripped += line[i++];
    }
    // 1. Markdown links `[label](http(s)://...)` (not embedded images `![...]`).
    const covered: [number, number][] = [];
    const mdRe = /(!?)\[([^\]]*)\]\((https?:\/\/[^\s<>()]+)\)/gi;
    for (const m of stripped.matchAll(mdRe)) {
      const start = m.index ?? 0;
      const end = start + m[0].length;
      covered.push([start, end]);
      if (m[1] === '!') continue;
      add(unescapeLabel(m[2]), m[3]);
    }
    // 2. Bare URLs outside those Markdown links.
    for (const m of stripped.matchAll(BARE_URL)) {
      const start = m.index ?? 0;
      if (covered.some(([a, b]) => start >= a && start < b)) continue;
      const cleaned = m[0].replace(/[.,;:!?]+$/, '');
      add('', cleaned);
    }
  });
  return out;
}

/**
 * The text with every reference replaced by its unescaped label (what search reads): to a file too, and to what is not here
 * yet. The links first: an image that is one is read in its label.
 */
export function referenceText(markdown: string): string {
  const text = asLabels(markdown, scanReferences(markdown));
  const files: ParsedMatch<unknown>[] = [];
  walkNonCodeLines(text, (line, start) => {
    new Line<unknown>(line, start, (url) => parseFileAddress(url) ?? parseNamed(url)).scan(0, line.length, true, (r) => {
      files.push(r);
      return true;
    });
  });
  return asLabels(text, files);
}

function asLabels(text: string, references: { from: number; to: number; label: string }[]): string {
  let out = '';
  let last = 0;
  for (const r of references) {
    out += text.slice(last, r.from) + r.label;
    last = r.to;
  }
  return out + text.slice(last);
}

/** Where a chip leads in the app; `null` for a target that is gone. */
export function referenceRoute(r: ResolvedLink): string | null {
  if (r.status === 'deleted') return null;
  // An action or a decision is shown in its meeting's summary; one a newer summary replaced too.
  const meetingOf = () => r.meeting_id ?? r.target.split('/')[0];
  if (r.status === 'not_in_report' || r.kind === 'action' || r.kind === 'decision')
    return `/meetings/${meetingOf()}?tab=report`;
  switch (r.kind) {
    case 'note':
      return `/notes/${r.target}`;
    case 'meeting':
      return `/meetings/${r.target}`;
    case 'extract':
      return r.meeting_id ? extractRouteOf(r.meeting_id, r.segment_id) : null;
    case 'person':
      return `/people/${encodeURIComponent(r.person_key ?? r.target)}`;
    case 'project':
      return `/projects/${r.target}`;
  }
}

/** What precedes a reference that starts a task item (`- [ ] `, `> 1. [x] `), as the core (`export::task_mark`). */
const ITEM_BOX = /^((?:[ \t]*>)*[ \t]*(?:[-*+]|\d{1,9}[.)])[ \t]+\[)[ xX]\][ \t]+$/;

/**
 * `body` with the box of each item that starts with an action saying its status (#1097), as the
 * core's exports write it; `done` gives `undefined` for an action whose box stays as written.
 */
export function withActionStatuses(body: string, refs: readonly ScannedReference[], done: (ref: LinkRef) => boolean | undefined): string {
  const chars = new Map<number, string>();
  for (const r of refs) {
    if (r.embed || r.ref.kind !== 'action') continue;
    const start = body.lastIndexOf('\n', r.from - 1) + 1;
    const m = ITEM_BOX.exec(body.slice(start, r.from));
    const status = m && done(r.ref);
    if (!m || status === undefined || status === null) continue;
    const at = start + m[1].length;
    if (status === (body[at] === ' ')) chars.set(at, status ? 'x' : ' ');
  }
  let out = '';
  let last = 0;
  for (const [at, c] of chars) {
    out += body.slice(last, at) + c;
    last = at + 1;
  }
  return out + body.slice(last);
}
