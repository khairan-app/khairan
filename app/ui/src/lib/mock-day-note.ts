// The fake backend's note of the day (#1178), with the core's rules (`core/day_notes.rs`,
// `db/day_notes.rs`). No runtime import: `mock.ts` and `api.ts` import each other, and this must be
// loaded before them.
import type { DayNote, DayNoteLine, Memo } from './types';

const MAX_BYTES = 1_048_576;
const two = (n: number) => String(n).padStart(2, '0');

/** `YYYY-MM-DD` in the computer's time zone. */
const dayOf = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;

const isItem = (line: string) => /^\s*([-*+]|\d+[.)]) /.test(line);

function endsInAList(body: string): boolean {
  for (const line of body.split('\n').reverse()) {
    if (!line.trim()) continue;
    if (isItem(line)) return true;
    if (!/^( {2}|\t)/.test(line)) return false;
  }
  return false;
}

function withItem(body: string, item: string): string {
  const kept = body.replace(/(\n\s*)+$/, '');
  if (!kept.trim()) return item;
  return `${kept}${endsInAList(kept) ? '\n' : '\n\n'}${item}`;
}

/** Enough of `plain_line` for what the fake data holds. */
const plain = (line: string) =>
  line
    .trim()
    .replace(/^(>\s*|[-*+]\s+(\[[ xX]\]\s+)?|\d+[.)]\s+|#{1,6}\s+)+/, '')
    .replace(/^(`{3,}|~{3,}).*$|^([-*_=])\2{2,}$/, '')
    .replace(/\[((?:\\.|[^\]\\])*)\]\([^)]*\)/g, '$1')
    .replace(/(\*\*|~~|`)/g, '')
    .trim();

function lastLines(body: string): { lines: DayNoteLine[]; line_count: number } {
  const all: DayNoteLine[] = [];
  let inItem = false;
  for (const raw of body.split('\n')) {
    if (!raw.trim()) continue;
    if (inItem && /^( {2}|\t)/.test(raw)) {
      const last = all[all.length - 1];
      last.text = `${last.text} ${plain(raw)}`.slice(0, 200);
      continue;
    }
    const timed = /^- \*\*([01]\d|2[0-3]):([0-5]\d)\*\*( .*)?$/.exec(raw);
    const text = plain(timed ? (timed[3] ?? '') : raw).slice(0, 200);
    inItem = !!timed && !!text;
    if (text) all.push({ time: timed ? `${timed[1]}:${timed[2]}` : null, text });
  }
  return { lines: all.slice(-3), line_count: all.length };
}

export function mockDayNotes(core: {
  memos: () => Memo[];
  project: (id: number | null) => { archived: boolean; confidential?: boolean } | undefined;
  english: () => boolean;
  create: (args: Record<string, unknown>) => Memo;
  update: (args: Record<string, unknown>) => unknown;
}) {
  /** A note's day, by id: the notes in the trash keep theirs until a new note takes it. */
  const days = new Map<number, string>();
  const today = () => core.memos().find((m) => days.get(m.id) === dayOf(new Date()));
  const card = (m: Memo): DayNote => {
    const confidential = m.confidential || !!core.project(m.project_id)?.confidential;
    return { id: m.id, day: days.get(m.id)!, confidential, ...(confidential ? { lines: [], line_count: 0 } : lastLines(m.body)) };
  };
  return {
    clear: () => days.clear(),
    get: (): DayNote | null => {
      const m = today();
      return m ? card(m) : null;
    },
    add: (a: Record<string, unknown>): DayNote => {
      const [first, ...rest] = String(a.text ?? '')
        .split(/\r?\n/)
        .map((l) => l.trim())
        .filter(Boolean);
      if (!first) throw 'La note est vide.';
      const now = new Date();
      const item = [`- **${two(now.getHours())}:${two(now.getMinutes())}** ${first}`, ...rest.map((l) => `  ${l}`)].join('\n');
      const found = today();
      if (found && core.project(found.project_id)?.archived) throw 'Le projet de la note du jour est archivé.';
      const body = found ? withItem(found.body, item) : item;
      if (new TextEncoder().encode(body).length > MAX_BYTES) throw 'La note du jour est pleine (1 Mio au plus).';
      if (found) {
        core.update({ id: found.id, body, writeId: a.writeId });
        return card(found);
      }
      const day = dayOf(now);
      for (const [id, d] of days) if (d === day) days.delete(id);
      const date = new Intl.DateTimeFormat(core.english() ? 'en-GB' : 'fr-FR', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }).format(now);
      const title = (date.charAt(0).toUpperCase() + date.slice(1)).replace(',', '');
      const { id } = core.create({ title, body, writeId: a.writeId });
      days.set(id, day);
      return card(core.memos().find((m) => m.id === id)!);
    },
  };
}
