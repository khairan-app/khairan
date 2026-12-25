// The fake backend's checkboxes of notes (#1324), with the core's rules (`core/note_boxes.rs`,
// `db/note_boxes.rs`). Type imports only: `mock.ts` and `api.ts` import each other, and this must
// be loaded before them.
import type { Memo, NoteBox, NoteBoxFilter, NoteBoxes, NoteBoxesPage } from './types';

/** Enough of the core's reading of task items for what the fake data holds: not in a code fence. */
const TASK = /^((?: {0,3}> ?)*\s*(?:[-*+]|\d{1,9}[.)]) +\[)([ xX])\](?=\s|$)/;
const SHOWN = 20;

type Deps = {
  memos: () => Memo[];
  confidential: (m: Memo) => boolean;
  /** Whether the item's words start with a reference to an action that exists. */
  citesAction: (words: string) => boolean;
  plain: (line: string) => string;
  update: (args: Record<string, unknown>) => unknown;
};

export function mockNoteBoxes(deps: Deps) {
  function read(body: string): NoteBox[] {
    let fence = '';
    return body.split('\n').flatMap((line, i): NoteBox[] => {
      const mark = /^(?: {0,3}> ?)*\s*(`{3,}|~{3,})/.exec(line)?.[1];
      if (mark) {
        if (!fence) fence = mark;
        else if (mark.startsWith(fence)) fence = '';
        return [];
      }
      const task = fence ? null : TASK.exec(line);
      if (!task) return [];
      const words = line.slice(task[0].length).trim();
      const text = deps.plain(line);
      if (!text || deps.citesAction(words)) return [];
      return [{ line: i + 1, text, find: words.slice(0, 100), done: task[2] !== ' ' }];
    });
  }
  const kept = (m: Memo, f: NoteBoxFilter) =>
    f.projectId != null && m.project_id !== f.projectId ? [] : read(m.body).filter((b) => !f.status || b.done === (f.status === 'done'));
  const seconds = (at: string) => Math.floor(Date.parse(at) / 1000);

  return {
    list(filter: NoteBoxFilter): NoteBoxesPage {
      const limit = Math.min(Math.max(filter.limit ?? 20, 1), 200);
      const ordered = [...deps.memos()].sort((a, b) => seconds(b.updated_at) - seconds(a.updated_at) || b.id - a.id);
      const after = filter.after;
      const found: { m: Memo; note: NoteBoxes }[] = ordered
        .filter((m) => !deps.confidential(m))
        .filter((m) => !after || seconds(m.updated_at) < seconds(after.updated_at) || (seconds(m.updated_at) === seconds(after.updated_at) && m.id < after.id))
        .flatMap((m) => {
          const boxes = kept(m, filter);
          if (!boxes.length) return [];
          const note = {
            id: m.id, title: m.title, first_line: deps.plain(m.body.split('\n').find((l) => deps.plain(l)) ?? ''),
            created_at: m.created_at, updated_at: m.updated_at, revision: m.revision, boxes: boxes.slice(0, SHOWN), more: Math.max(0, boxes.length - SHOWN),
          };
          return [{ m, note }];
        });
      const page = found.slice(0, limit);
      const last = page[page.length - 1];
      return {
        notes: page.map((x) => x.note),
        next: found.length > limit && last ? { updated_at: last.m.updated_at, id: last.m.id } : null,
        confidential_left_out: !after && deps.memos().some((m) => deps.confidential(m) && kept(m, filter).length > 0),
      };
    },
    tick(a: Record<string, unknown>): unknown {
      const gone = { message: 'Cette note a été modifiée ailleurs.', code: 'memo_conflict' };
      const m = deps.memos().find((x) => x.id === a.id);
      if (!m) throw 'Note introuvable.';
      const box = read(m.body).find((b) => b.line === a.line && b.text === a.text);
      if (m.revision !== a.revision || !box) throw gone;
      const lines = m.body.split('\n');
      lines[box.line - 1] = lines[box.line - 1].replace(TASK, (_, head: string) => `${head}${a.done ? 'x' : ' '}]`);
      return deps.update({ id: m.id, body: lines.join('\n'), baseRevision: a.revision, writeId: a.writeId });
    },
  };
}
