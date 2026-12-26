// The fake backend's `list_meeting_notes` (#1297), as the core's (`db/meeting_notes.rs`): one row
// per meeting whose notepad holds text outside asides, no text for a confidential meeting.
import { linkKey } from './editor/linkMatch';
import { byStart } from './noteOrder';
import { plainLine } from './plainLine';
import type { MeetingStore } from './mock-data';
import { indexNote, searchNotes, searchPhrases, type SearchPhrase } from './mock-memo-search';
import type { MeetingNoteCursor, MeetingNoteSummary, MeetingNotesPage, MemoFilter, MemoSort } from './types';

const seconds = (date: string) => Math.floor(Date.parse(date) / 1000) || 0;
const compare = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export function meetingNotesPage(
  meetings: MeetingStore[],
  projects: { id: number; confidential?: boolean }[],
  args: Record<string, unknown>,
): MeetingNotesPage {
  const f = (args.filter ?? {}) as MemoFilter;
  const after = args.after as MeetingNoteCursor | undefined;
  const limit = Math.min(Math.max(Number(args.limit ?? 50), 1), 200);
  const phrases = f.query ? searchPhrases(f.query) : null;
  if (f.folderId != null || f.tag || (f.query && !phrases)) return { meetings: [], next: null, total: 0 };
  const sort: MemoSort = f.sort ?? 'updated';
  const found: { row: MeetingNoteSummary; lines: MeetingStore['notes'] }[] = [];
  for (const s of meetings) {
    const m = s.meeting;
    const project = m.project_id ?? null;
    if ((f.projectId != null && project !== f.projectId) || (f.noProject && project !== null)) continue;
    const lines = s.notes
      .filter((n) => !n.private && n.text.trim())
      .sort(byStart);
    if (!lines.length) continue;
    const confidential = m.confidential || projects.some((p) => p.id === project && !!p.confidential);
    const first = confidential ? '' : (lines.flatMap((n) => n.text.split('\n')).map(plainLine).find(Boolean) ?? '');
    const last = lines.reduce((a, b) => (seconds(b.ts) > seconds(a.ts) ? b : a));
    found.push({
      row: { meeting_id: m.id, title: m.title, started_at: m.started_at, project_id: project, confidential, first_line: first.slice(0, 200), updated_at: last.ts },
      lines,
    });
  }
  if (phrases) {
    const matches = searchMeetings(found, phrases);
    return { meetings: matches.slice(0, limit), next: null, total: matches.length };
  }
  const total = found.length;
  const key = (r: MeetingNoteSummary) => (sort === 'title' ? linkKey((r.title ?? '').trim()) : sort === 'created' ? r.started_at : r.updated_at);
  const order = (a: { key: string; id: string }, b: { key: string; id: string }) =>
    sort === 'title' ? compare(a.key, b.key) || compare(a.id, b.id) : seconds(b.key) - seconds(a.key) || compare(b.id, a.id);
  const placed = found.map(({ row }) => ({ key: key(row), id: row.meeting_id, row })).sort(order);
  const rest = after ? placed.filter((p) => order(p, after) > 0) : placed;
  const page = rest.slice(0, limit);
  const end = page[page.length - 1];
  return { meetings: page.map((p) => p.row), next: rest.length > limit && end ? { key: end.key, id: end.id } : null, total };
}

/** The rows holding every word, in their title or their lines, best first, as the core ranks them. */
function searchMeetings(found: { row: MeetingNoteSummary; lines: MeetingStore['notes'] }[], phrases: SearchPhrase[]): MeetingNoteSummary[] {
  const owners = found.flatMap(({ row, lines }) => lines.map(() => row.meeting_id));
  const index = found.flatMap(({ lines }) => lines.map((n) => indexNote('', n.text)));
  // For each word, the place of each meeting's best line.
  const ranks = phrases.map((p) => {
    const places = new Map<string, number>();
    for (const hit of searchNotes(index, [p]).sort((x, y) => y.score - x.score)) {
      if (!places.has(owners[hit.index])) places.set(owners[hit.index], places.size);
    }
    return places;
  });
  return found
    .flatMap(({ row }) => {
      const title = indexNote(row.title ?? '', '');
      let inTitle = 0;
      let inLines = 0;
      for (const [i, p] of phrases.entries()) {
        const titled = searchNotes([title], [p]).length > 0;
        const rank = ranks[i].get(row.meeting_id);
        if (!titled && rank === undefined) return [];
        inTitle += titled ? 1 : 0;
        inLines += rank ?? 0;
      }
      return [{ row, inTitle, inLines }];
    })
    .sort((x, y) => y.inTitle - x.inTitle || x.inLines - y.inLines || seconds(y.row.updated_at) - seconds(x.row.updated_at))
    .map((x) => x.row);
}
