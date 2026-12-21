// Incremental tracking of lone embed lines (`embedLines.ts`, #1111): a change reads again only
// the lines it touched, and the result matches a full scan.
import { describe, expect, it } from 'vitest';
import { EditorState } from '@codemirror/state';
import { scanLineBlocks, updateLineBlocks, type LineBlock } from '../editor/embedLines';

type Block = LineBlock & { text: string };

describe('updateLineBlocks', () => {
  it('reads only the touched lines and agrees with a full scan', () => {
    let reads = 0;
    const read = (text: string, from: number, to: number): Block | null => {
      reads++;
      return text.trim().startsWith('![') ? { from, to, text } : null;
    };
    const filler = 'Ligne sans rien de spécial pour le test.\n'.repeat(20_000);
    let state = EditorState.create({ doc: `${filler}![A](steno:file/1)\n${filler}![B](steno:file/2)\n${filler}` });
    let blocks: readonly Block[] = scanLineBlocks(state.doc, 'steno:file/', read);
    expect(blocks.map((b) => b.text)).toEqual(['![A](steno:file/1)', '![B](steno:file/2)']);

    const edits = [
      { from: 0, insert: 'Titre\n' },
      { from: 100, insert: 'x' },
      { from: filler.length + 10, insert: ' ![C](steno:file/3)\n' },
      { from: 5, to: 50 },
    ];
    for (const changes of edits) {
      reads = 0;
      const tr = state.update({ changes });
      blocks = updateLineBlocks(blocks, tr, 'steno:file/', read);
      state = tr.state;
      // At most the edited lines are read, never the 60,000 others.
      expect(reads).toBeLessThanOrEqual(2);
      expect(blocks).toEqual(scanLineBlocks(state.doc, 'steno:file/', read));
    }

    // A change that touches no embed line and creates none keeps the same (empty) array.
    const empty: readonly Block[] = [];
    const tr = state.update({ changes: { from: 0, insert: 'a' } });
    expect(updateLineBlocks(empty, tr, 'nothing-here/', read)).toBe(empty);
  });
});
