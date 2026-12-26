// What a note names and that is not here yet comes from another device (`steno:file/~<uid>` becomes `steno:file/12`): never a
// change made elsewhere to someone who types.
import { describe, expect, it, vi } from 'vitest';
import { arrivals, withArrivals } from '../arrivals';
import { ApiError } from '../errors';
import { MemoAutosave, type MemoAutosaveIo } from '../memos';
import type { Memo } from '../types';

const PLAN = '0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f';
const QUOTE = '0191e0a0-7c1e-7cc3-98c4-dc0c0c073990';
const before = `Avant\n\n![Le plan](steno:file/~${PLAN})\n\nVoir [le devis](steno:file/~${QUOTE}), puis [Atelier](steno:note/~${QUOTE})`;

describe('arrivals', () => {
  it('gives the addresses that became local, when nothing else changed', () => {
    const after = before.replace(`file/~${PLAN}`, 'file/12').replace(`note/~${QUOTE}`, 'note/7');
    expect([...arrivals(before, after)!]).toEqual([[`steno:file/~${PLAN}`, 'steno:file/12'], [`steno:note/~${QUOTE}`, 'steno:note/7']]);
    const meeting = `[Point](steno:meeting/~${PLAN})`;
    expect([...arrivals(meeting, '[Point](steno:meeting/2026-11-26-0930-daily-cygne)')!]).toEqual([[`steno:meeting/~${PLAN}`, 'steno:meeting/2026-11-26-0930-daily-cygne']]);
  });

  it('gives nothing when the text changed too, or when nothing came', () => {
    const after = before.replace(`file/~${PLAN}`, 'file/12');
    for (const other of [before, `${after} !`, after.replace('Avant', 'Après'), after.replace('le devis', 'la facture'), after.slice(0, -1), before.replace(`steno:file/~${PLAN}`, 'steno:note/12'), before.replace(`steno:file/~${PLAN}`, ''), 'Tout autre chose'])
      expect(arrivals(before, other), other).toBeNull();
    expect(arrivals('Une ligne', 'Une ligne')).toBeNull();
    expect(arrivals('![Le plan](steno:file/12)', `![Le plan](steno:file/~${PLAN})`)).toBeNull();
  });

  it('is written into another text, that may have moved it or taken it away', () => {
    const found = arrivals(before, before.replace(`file/~${PLAN}`, 'file/12'))!;
    expect(withArrivals(`Du neuf\n![Plan](steno:file/~${PLAN}) ![bis](steno:file/~${PLAN}) [x](steno:file/~${QUOTE})`, found)).toBe(
      `Du neuf\n![Plan](steno:file/12) ![bis](steno:file/12) [x](steno:file/~${QUOTE})`,
    );
    expect(withArrivals('Du neuf', found)).toBe('Du neuf');
  });
});

describe('a file that comes while the note is open', () => {
  const memo = (body: string, revision: number): Memo =>
    ({ id: 1, title: 'Plans', body, revision, tags: [], project_id: null, confidential: false, source: 'typed', created_at: '', updated_at: '' }) as unknown as Memo;
  const named = `![Le plan](steno:file/~${PLAN})`;
  const local = '![Le plan](steno:file/12)';

  /** A note open in an editor, and what the core holds of it. */
  function open(body: string) {
    const editor = { title: 'Plans', body };
    let stored = memo(body, 1);
    const conflict = vi.fn();
    const update = vi.fn(async (_id: number, patch: { title?: string; body?: string }, base?: number) => {
      if (base !== stored.revision) throw new ApiError('Note modifiée ailleurs.', 'memo_conflict');
      stored = { ...stored, ...patch, revision: stored.revision + 1 };
      return stored;
    });
    const io = {
      read: () => ({ ...editor }), size: () => editor.body.length, create: vi.fn(), update, get: async () => stored,
      remove: vi.fn(async () => null), stored: vi.fn(), failed: vi.fn(), conflict,
    } as unknown as MemoAutosaveIo;
    const saver = new MemoAutosave(io, { creates: false });
    saver.loaded(stored);
    return {
      editor, saver, conflict, update,
      stored: () => stored,
      /** The core has it: the text of the note names it by its address here. */
      comes: (text = local) => (stored = { ...stored, body: stored.body.replace(named, text), revision: stored.revision + 1 }),
      /** The page hears of it. `writing`: a character is being composed. */
      hears: (writing = false) => {
        const set = saver.merge(stored, { title: false, body: writing }, stored.revision);
        if (set.body !== undefined) editor.body = set.body;
        return set;
      },
    };
  }

  it('is shown at once in a text nobody touched', () => {
    const n = open(`${named}\n\nUne ligne`);
    n.comes();
    expect(n.hears()).toEqual({ body: `${local}\n\nUne ligne` });
  });

  it('leaves what is being typed, and what is typed then is saved', async () => {
    for (const writing of [false, true]) {
      const n = open(`${named}\n\nUne ligne`);
      n.editor.body += ' de plus';
      n.saver.typed();
      n.comes();
      expect(n.hears(writing)).toEqual({ body: `${local}\n\nUne ligne de plus` });
      await n.saver.save();
      expect([n.conflict.mock.calls, n.stored().body]).toEqual([[], `${local}\n\nUne ligne de plus`]);
      expect(n.update.mock.calls).toHaveLength(1);
    }
  });

  it('refuses nothing to a save that goes before the page hears of it', async () => {
    const n = open(`${named}\n\nUne ligne`);
    n.editor.body += ' de plus';
    n.comes();
    n.saver.typed();
    await n.saver.save();
    expect([n.conflict.mock.calls, n.stored().body]).toEqual([[], `${local}\n\nUne ligne de plus`]);
    // The editor still has the name: it is shown the address, and nothing is written again.
    expect(n.hears()).toEqual({ body: `${local}\n\nUne ligne de plus` });
    n.saver.typed();
    await n.saver.save();
    expect(n.stored().revision).toBe(3);
    expect(n.saver.conflicted).toBe(false);
  });

  it('takes nothing from a real change made elsewhere', async () => {
    const n = open(`${named}\n\nUne ligne`);
    n.editor.body += ' de plus';
    n.saver.typed();
    n.comes(`${local}\n\nÉcrit ailleurs`);
    expect(n.hears()).toEqual({});
    await n.saver.save();
    expect(n.conflict.mock.calls).toEqual([[true]]);
  });

  it('follows a file whose reference was taken away, or copied, in what is typed', async () => {
    const n = open(`${named}\n\nUne ligne`);
    n.editor.body = `Sans le plan, puis ${named} ${named}`;
    n.saver.typed();
    n.comes();
    n.hears();
    await n.saver.save();
    expect(n.stored().body).toBe(`Sans le plan, puis ${local} ${local}`);
  });
});
