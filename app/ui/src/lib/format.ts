// Formatage des dates, durées et libellés (langue de l'interface).

import { locale, t, tk, type Lang } from './i18n.svelte';
import { plainText } from './markdown';
import type { Request } from './types';

/**
 * `Intl` formatters, kept by locale and options: making one costs as much as writing twenty dates. Each keeps the time zone it is
 * made with, when a computer travels with the app open: they all write the time of Greenwich, and `written` gives them ours as if
 * it were that one.
 */
const cache = new Map<string, Intl.DateTimeFormat>();
/** `d` as `Intl` writes it with `o`, in the time zone of now. */
export function written(d: Date, o: Intl.DateTimeFormatOptions, tag = locale()): string {
  const k = tag + JSON.stringify(o);
  let f = cache.get(k);
  if (!f) cache.set(k, (f = new Intl.DateTimeFormat(tag, { ...o, timeZone: 'UTC' })));
  // To the second: `getTimezoneOffset` rounds to the minute, and the hour of Paris was not whole before 1911.
  return f.format(Date.UTC(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds()));
}
/**
 * A date in words. French says « 1er janvier », as the core writes the title of a note of the day, and `Intl` « 1 janvier »:
 * a day is written with this function, never with `Intl` alone.
 */
export function inWords(d: Date, o: Intl.DateTimeFormatOptions, tag = locale()): string {
  const words = written(d, o, tag);
  return o.month && tag.startsWith('fr') ? words.replace(/\b1(?=\s\p{L})/u, '1er') : words;
}
const O_TIME: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit' };
const O_TIME_S: Intl.DateTimeFormatOptions = { hour: '2-digit', minute: '2-digit', second: '2-digit' };
const O_DAY: Intl.DateTimeFormatOptions = { weekday: 'long', day: 'numeric', month: 'long' };
const O_DAY_Y: Intl.DateTimeFormatOptions = { ...O_DAY, year: 'numeric' };
const O_SHORT: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'short' };
const O_SHORT_Y: Intl.DateTimeFormatOptions = { ...O_SHORT, year: 'numeric' };
const O_FULL: Intl.DateTimeFormatOptions = { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' };
const O_LONG: Intl.DateTimeFormatOptions = { day: 'numeric', month: 'long', year: 'numeric' };

/**
 * A date-only `YYYY-MM-DD` (an action's due date) is a calendar day: built at local midnight,
 * whereas `new Date()` reads it as UTC midnight, the day before west of UTC (#428). An
 * impossible day gives an invalid date. Any other value is parsed by `new Date()`.
 */
export function calendarDate(s: string): Date {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(s);
  if (!m) return new Date(s);
  const [y, mo, d] = [Number(m[1]), Number(m[2]) - 1, Number(m[3])];
  const date = new Date(y, mo, d);
  return date.getFullYear() === y && date.getMonth() === mo && date.getDate() === d ? date : new Date(NaN);
}

/** Formate une date ISO ; une valeur qui n'est pas une date (ex. « vendredi ») est rendue telle quelle. */
function safe(o: Intl.DateTimeFormatOptions, iso: string | null | undefined, lang?: Lang): string {
  if (!iso) return '';
  const d = calendarDate(iso);
  return Number.isFinite(d.getTime()) ? inWords(d, o, locale(lang)) : String(iso);
}

export const time = (iso: string | null | undefined, lang?: Lang) => safe(O_TIME, iso, lang);
/** Longer than « 09:30 », as « 12:45 PM » or « 12 h 45 »: a column of hours is wider. */
export const wideClock = (): boolean => time('2026-01-01T12:45').length > 5;
export const timeS = (iso: string | null | undefined) => safe(O_TIME_S, iso);
/** A date of another year than the current one shows its year (#429). */
const otherYear = (d: Date) => d.getFullYear() !== new Date().getFullYear();
/** « 24 nov. », « 24 nov. 2025 » for another year. */
export const shortDate = (iso: string, lang?: Lang) => safe(otherYear(calendarDate(iso)) ? O_SHORT_Y : O_SHORT, iso, lang);
export const fullDate = (iso: string) => cap(safe(O_FULL, iso));
/** « 24 novembre 2026 », within a sentence. */
export const longDate = (iso: string) => safe(O_LONG, iso);

export function cap(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}
/** What the core says of an error, among sentences: it writes it without a capital or a full stop. */
export const sentence = (s: string): string => cap(s) + (/[.!?…]$/.test(s) ? '' : '.');

function startOfDay(d: Date): number {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/** « Aujourd'hui », « Hier », « Lundi 24 novembre », « Lundi 24 novembre 2025 » for another year… */
export function dayLabel(iso: string): string {
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return iso;
  const diff = Math.round((startOfDay(new Date()) - startOfDay(d)) / 86400000);
  if (diff === 0) return t("Aujourd'hui");
  if (diff === 1) return t('Hier');
  return cap(inWords(d, otherYear(d) ? O_DAY_Y : O_DAY));
}

/** « Lun », « Mar »… */
const shortWeekday = (d: Date) => cap(written(d, { weekday: 'short' }).replace('.', ''));

export function relDay(iso: string): string {
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return iso;
  const diff = Math.round((startOfDay(new Date()) - startOfDay(d)) / 86400000);
  if (diff === 0) return time(iso);
  if (diff === 1) return t('Hier');
  if (diff < 7) return shortWeekday(d);
  return shortDate(iso);
}

/** A past instant after « depuis »: « 14:32 » today, « hier », « lundi » within the week, « le 12 déc. » beyond. */
export function sinceDay(iso: string): string {
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return iso;
  const diff = Math.round((startOfDay(new Date()) - startOfDay(d)) / 86400000);
  if (diff <= 0) return time(iso);
  if (diff === 1) return t('hier');
  if (diff < 7) return written(d, { weekday: 'long' });
  return t('le {date}', { date: shortDate(iso) });
}

/**
 * Day of an upcoming meeting, without its time (the rows add it): « Aujourd'hui », « Demain »,
 * the weekday within the coming week, a date beyond (#447). A planned meeting stays listed for a
 * day after its start: « Hier ».
 */
export function upcomingDay(iso: string): string {
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return iso;
  const ahead = Math.round((startOfDay(d) - startOfDay(new Date())) / 86400000);
  if (ahead === 0) return t("Aujourd'hui");
  if (ahead === 1) return t('Demain');
  if (ahead === -1) return t('Hier');
  if (ahead > 1 && ahead < 7) return shortWeekday(d);
  return shortDate(iso);
}

export function duration(fromIso: string, toIso: string | null, now = Date.now()): string {
  const s = Math.max(0, Math.round(((toIso ? new Date(toIso).getTime() : now) - new Date(fromIso).getTime()) / 1000));
  return clockDuration(s, false);
}

/** Durée courte d'une tâche : « 8 s », « 1 min 36 s ». `null` si une borne manque. */
export function shortDuration(fromIso: string | null, toIso: string | null): string | null {
  if (!fromIso || !toIso) return null;
  const s = Math.round((new Date(toIso).getTime() - new Date(fromIso).getTime()) / 1000);
  if (!Number.isFinite(s) || s < 0) return null;
  return secondsDuration(s);
}

/** Short duration from a number of seconds: "45 s", "1 min 30 s", "10 min". */
export function secondsDuration(s: number): string {
  if (s < 60) return t('{s} s', { s });
  const m = Math.floor(s / 60);
  return s % 60 ? t('{m} min {s} s', { m, s: s % 60 }) : t('{m} min', { m });
}

export function clockDuration(totalSeconds: number, withSeconds = true): string {
  const h = Math.floor(totalSeconds / 3600);
  const m = Math.floor((totalSeconds % 3600) / 60);
  const s = Math.floor(totalSeconds % 60);
  if (!withSeconds) return h ? t('{h} h {mm}', { h, mm: String(m).padStart(2, '0') }) : t('{m} min', { m });
  return (h ? `${h}:${String(m).padStart(2, '0')}` : String(m)) + ':' + String(s).padStart(2, '0');
}

/** Décalage mm:ss depuis le début de la réunion. */
export function offset(t0: number | null): string {
  if (t0 == null) return '';
  return clockDuration(Math.max(0, t0));
}

export const isoDate = (d: Date) =>
  `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;

/** Libellés (français, marqués `tk`) : à traduire à l'affichage avec `t(...)`. */
export const STATUS_LABEL: Record<string, string> = {
  queued: tk('En attente'),
  running: tk('En cours'),
  done: tk('Terminée'),
  error: tk('Erreur'),
  cancelled: tk('Annulée'),
  refused: tk('Refusée'),
};
/**
 * What a screen reader is told when a request finishes (#289), or `null`: only when it leaves the
 * queue (or is first seen finished) as answered, failed or refused. Cancelled requests, and the
 * voice commands that cancel a request or stop the listening, are not answers.
 */
export function requestAnnouncement(prev: Request | undefined, next: Request): string | null {
  if (prev && prev.status !== 'queued' && prev.status !== 'running') return null;
  if (next.intent === 'cancel' || next.intent === 'stop') return null;
  const query = next.query;
  if (next.status === 'done') {
    const summary = plainText(next.summary);
    return summary ? t('Réponse prête pour « {query} » : {summary}', { query, summary }) : t('Réponse prête : {query}', { query });
  }
  if (next.status === 'error') return t('La demande a échoué : {query}', { query });
  if (next.status === 'refused') return t('Demande refusée : {query}', { query });
  return null;
}
export const STATUS_CLASS: Record<string, string> = {
  queued: '',
  running: 'warn',
  done: 'ok',
  error: 'err',
  cancelled: '',
  refused: 'err',
};
export const INTENT_LABEL: Record<string, string> = {
  search: tk('Recherche'),
  check: tk('Vérification'),
  note: tk('Note'),
  recap: tk('Récap'),
  cancel: tk('Annulation'),
  stop: tk('Arrêt de l’écoute'),
  history: tk('Historique'),
};
export const ORIGIN_LABEL: Record<string, string> = {
  voice: tk('à la voix'),
  text: tk('tapée'),
  hotkey: tk('raccourci'),
  cli: tk('en ligne de commande'),
};
export const MEETING_STATUS: Record<string, string> = {
  planned: tk('Prévue'),
  live: tk('En direct'),
  ended: tk('Terminée'),
  processing: tk('Traitement'),
  done: tk('Terminée'),
  error: tk('Erreur'),
};

/** Calls `fn` once `ms` have passed without another call; `cancel` drops the call still waiting. */
export function debounce<A extends unknown[]>(fn: (...a: A) => void, ms: number): ((...a: A) => void) & { cancel: () => void } {
  let t: ReturnType<typeof setTimeout> | undefined;
  const later = (...a: A) => {
    clearTimeout(t);
    t = setTimeout(() => fn(...a), ms);
  };
  return Object.assign(later, { cancel: () => clearTimeout(t) });
}

const escapeHtml = (s: string) =>
  s.replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]!);

/** Lowercase, without diacritics: how the full-text index (`unicode61 remove_diacritics`) sees a character. */
const foldChar = (c: string) => c.normalize('NFD').toLowerCase().replace(/\p{M}/gu, '');

/**
 * Folded copy of `text`, with, for each UTF-16 unit of the copy, the range of `text` it comes
 * from (a character can fold to several units, or to none, like a combining accent).
 */
function foldWithMap(text: string): { folded: string; from: number[]; to: number[] } {
  let folded = '';
  const from: number[] = [];
  const to: number[] = [];
  let i = 0;
  for (const c of text) {
    const f = foldChar(c);
    folded += f;
    for (let k = 0; k < f.length; k++) {
      from.push(i);
      to.push(i + c.length);
    }
    i += c.length;
  }
  return { folded, from, to };
}

const WORD_CHAR = /[\p{L}\p{N}]/u;

/** The character (code point) that ends at `i` in `s`, or '' at the start. */
function charBefore(s: string, i: number): string {
  const low = s.charCodeAt(i - 1);
  return s.slice(low >= 0xdc00 && low <= 0xdfff ? Math.max(0, i - 2) : Math.max(0, i - 1), i);
}

/**
 * Escapes the text, then highlights the query terms the way the full-text search matches them
 * (`fts_query` in `search.rs`): case and accents ignored, punctuation in the query ignored, each
 * term matched at the start of a word. The original text (with its accents) is highlighted.
 */
export function highlight(text: string, query: string): string {
  const terms = query
    .split(/[^\p{L}\p{N}_-]+/u)
    // "-" and "_" separate words in the index: "APP-1260" also matches "APP 1260".
    .map((t) => [...t.replace(/^[-_]+|[-_]+$/g, '')].map(foldChar).join(''))
    .filter((t) => t.length > 1)
    // Longest first, so that the alternation prefers it. Terms hold only letters, digits, "-"
    // and "_": nothing to escape for the regex.
    .sort((a, b) => b.length - a.length)
    .map((t) => t.split(/[-_]+/).join('[^\\p{L}\\p{N}]+'));
  if (!terms.length) return escapeHtml(text);
  const { folded, from, to } = foldWithMap(text);
  const re = new RegExp(terms.join('|'), 'gu');
  let out = '';
  let done = 0;
  for (let m = re.exec(folded); m; m = re.exec(folded)) {
    // Prefix search: a term matches at the start of a word only.
    if (WORD_CHAR.test(charBefore(folded, m.index))) {
      re.lastIndex = m.index + 1;
      continue;
    }
    const start = from[m.index]!;
    if (start < done) continue; // starts inside a character the previous match ended in
    let end = to[m.index + m[0].length - 1]!;
    // Keep the accents that follow the match (decomposed text) inside it.
    while (end < text.length) {
      const next = String.fromCodePoint(text.codePointAt(end)!);
      if (foldChar(next) !== '') break;
      end += next.length;
    }
    out += escapeHtml(text.slice(done, start)) + '<mark>' + escapeHtml(text.slice(start, end)) + '</mark>';
    done = end;
  }
  return out + escapeHtml(text.slice(done));
}

/**
 * Readable search excerpt: removes the markdown syntax of reports and notes (headings, bullets, the boxes of a to-do list, bold,
 * code, the address of what is cited) and normalises ellipses. The core's `snippet()` calls add no marker around the matched terms
 * (the UI highlights them itself), so quotation marks in the text are the speaker's own and are
 * kept. `_query` is unused; it stays so the callers need no change.
 */
export function cleanSnippet(snippet: string, _query?: string): string {
  return snippet
    .replace(/(^|\s)#{1,6}\s+/g, '$1')
    // What a line of a meeting's notes cites, whole or cut by the end of the excerpt.
    .replace(/!?\[([^\][]*)\]\(steno[^\s()…]*(?:\)|(?=…?$))/g, '$1')
    // An excerpt starts at a word: `x` for a ticked box.
    .replace(/^(…?)[xX]\]\s+/, '$1')
    .replace(/(^|\s)([-*])\s+\[[ xX]\](?=\s)/g, '$1$2')
    .replace(/^[-*]\s+/, '')
    .replace(/\s[-*]\s+(?=\S)/g, ' · ')
    .replace(/(\*\*|__|`)/g, '')
    .replace(/\.\.\./g, '…')
    .replace(/\s{2,}/g, ' ')
    .trim();
}

/** Message du backend sans pictogramme en tête (l'interface affiche déjà le sien). */
export function stripLeadingIcon(msg: string): string {
  return msg.replace(/^[\s⚠❌✅✓✕✖️]+/u, '');
}

/** Human-readable byte size (`12 o`, `42 Ko`, `1,4 Mo`, `2,1 Go`; `1.4 MB` in English). */
export function formatBytes(bytes: number): string {
  const b = Math.max(0, Math.round(bytes));
  const tenths = (n: number) => n.toLocaleString(locale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 });
  if (b < 1024) return t('{n} o', { n: b });
  if (b < 1024 * 1024) return t('{n} Ko', { n: Math.round(b / 1024) });
  if (b < 1024 * 1024 * 1024) return t('{n} Mo', { n: tenths(b / (1024 * 1024)) });
  return t('{n} Go', { n: tenths(b / (1024 * 1024 * 1024)) });
}
