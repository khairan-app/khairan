// Where a file chosen for a note goes: storing it takes a while, during which the user goes on
// writing, or leaves.
import { Text, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

/** A place in a text, followed through its changes. */
export type Place = { at: number; /** Nothing was written since, anywhere. */ still: boolean };

/** The places followed in one editor, and what follows them. */
export class Places {
  private readonly followed = new Set<Place>();

  readonly extension: Extension = EditorView.updateListener.of((u) => {
    if (!u.docChanged) return;
    for (const p of this.followed) {
      // What is written at the very place comes after it.
      p.at = u.changes.mapPos(p.at, -1);
      p.still = false;
    }
  });

  follow(at: number): Place {
    const place = { at, still: true };
    this.followed.add(place);
    return place;
  }

  forget(place: Place): void {
    this.followed.delete(place);
  }
}

/** What writes `markdown` for the place `at` of `doc`. `below`: under its line, never through a word. */
export function fileChange(doc: Text, at: number, markdown: string, below: boolean): { from: number; insert: string } {
  const place = Math.max(0, Math.min(at, doc.length));
  if (!below) return { from: place, insert: markdown };
  const line = doc.lineAt(place);
  return { from: line.to, insert: `${line.text.trim() ? '\n' : ''}${markdown}\n` };
}

/** [`fileChange`] on a text no editor holds any more. */
export function withFiles(text: string, at: number, markdown: string, below: boolean): string {
  const { from, insert } = fileChange(Text.of(text.split('\n')), at, markdown, below);
  return text.slice(0, from) + insert + text.slice(from);
}
