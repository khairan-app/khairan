// Where a file put in a note goes. Storing it takes a while, during which the user goes on writing,
// or leaves the note.
import { Text, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

/** A place in a text, followed through its changes. */
export type Place = {
  at: number;
  /** After the last word of its line: what is typed on that line meanwhile is the end of the sentence. */
  readonly ends: boolean;
  /** Nothing was written since, anywhere. */
  still: boolean;
};

const endsLine = (doc: Text, at: number): boolean => {
  const line = doc.lineAt(at);
  return at === line.to && line.text.trim() !== '';
};

/** The places followed in one editor, in the order they were taken. */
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

  follow(doc: Text, at: number): Place {
    const inside = Math.max(0, Math.min(at, doc.length));
    const place = { at: inside, ends: endsLine(doc, inside), still: true };
    this.followed.add(place);
    return place;
  }

  /** `place` got its file, which ends at `end`: those taken there later come after it. */
  filled(place: Place, end: number): void {
    let later = false;
    for (const p of this.followed) {
      if (p === place) later = true;
      else if (later && p.at === place.at) p.at = end;
    }
    this.followed.delete(place);
  }

  /** [`fileChange`] in `text`, the last one of an editor that is gone: the other places follow it there. */
  write(text: string, place: Place, markdown: string, block: boolean): string {
    const { from, insert } = changeOf(text, place, markdown, block);
    for (const p of this.followed) if (p !== place && p.at > from) p.at += insert.length;
    this.filled(place, from + insert.length);
    return text.slice(0, from) + insert + text.slice(from);
  }

  /** Nothing goes there. */
  forget(place: Place): void {
    this.followed.delete(place);
  }
}

/** `markdown` on lines of its own, in place of `from`..`to`. */
export function onItsOwnLine(doc: Text, from: number, to: number, markdown: string): { from: number; to: number; insert: string } {
  const line = doc.lineAt(from);
  const lead = line.text.slice(0, from - line.from).trim() !== '';
  return { from, to, insert: `${lead ? '\n' : ''}${markdown}\n` };
}

/** What writes `markdown` at `place` of `doc`. `block`: an image, on a line of its own and never through the sentence being typed. */
export function fileChange(doc: Text, place: Place, markdown: string, block: boolean): { from: number; to: number; insert: string } {
  const at = Math.min(place.at, doc.length);
  if (!block) return { from: at, to: at, insert: markdown };
  const from = place.ends ? doc.lineAt(at).to : at;
  return onItsOwnLine(doc, from, from, markdown);
}

const changeOf = (text: string, place: Place, markdown: string, block: boolean) => fileChange(Text.of(text.split('\n')), place, markdown, block);

/** `text` with images at its end, for those that lost their place. */
export function withFilesLast(text: string, markdown: string): string {
  const { insert } = changeOf(text, { at: text.length, ends: true, still: false }, markdown, true);
  return text + insert;
}
