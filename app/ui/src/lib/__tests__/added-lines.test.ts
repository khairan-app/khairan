// Lines added elsewhere (a line of the note of the day, from the home screen or from another device) while the note is being
// typed in: both are kept, nobody is asked.
import { describe, expect, it, vi } from 'vitest';
import { withAddedLines } from '../addedLines';
import { ApiError } from '../errors';
import { MemoAutosave, type MemoAutosaveIo, type MemoText } from '../memos';
import type { Memo } from '../types';

const DAY = '- **09:10** Relire le plan Hublot\n- **09:40** Appeler le port';
const LINE = '\n- **10:05** Commander les bouées';

describe('withAddedLines', () => {
  it('puts what was added after what was typed at the end', () => {
    expect(withAddedLines(`${DAY} demain`, DAY, DAY + LINE)).toBe(`${DAY} demain${LINE}`);
    expect(withAddedLines(`${DAY}\n- à vérifier`, DAY, DAY + LINE)).toBe(`${DAY}\n- à vérifier${LINE}`);
    // A paragraph, after a blank line.
    expect(withAddedLines('Un mot de plus', 'Un mot', `Un mot\n${LINE}`)).toBe(`Un mot de plus\n${LINE}`);
  });

  it('puts it where it was added, before or after what was typed', () => {
    const more = DAY.replace('\n', `${LINE}\n`);
    expect(withAddedLines(DAY.replace('Relire', 'Bien relire'), DAY, more)).toBe(more.replace('Relire', 'Bien relire'));
    expect(withAddedLines(DAY.replace('Appeler', 'Rappeler'), DAY, more)).toBe(more.replace('Appeler', 'Rappeler'));
    // Two lines that begin the same, one between two others, one at the very start.
    expect(withAddedLines('- a\n- b !', '- a\n- b', '- a\n- a2\n- b')).toBe('- a\n- a2\n- b !');
    expect(withAddedLines('a !\nb', 'a\nb', 'x\na\nb')).toBe('x\na !\nb');
  });

  it('keeps the empty lines being typed at the end, which the core leaves out when it adds one', () => {
    expect(withAddedLines(`${DAY}\n\nPuis`, `${DAY}\n\n`, DAY + LINE)).toBe(`${DAY}\n\nPuis${LINE}`);
    expect(withAddedLines(`${DAY}\n`, `${DAY}\n`, DAY + LINE)).toBe(`${DAY}\n${LINE}`);
    // A note that was still blank.
    expect(withAddedLines('Bonjour', '', LINE.slice(1))).toBe(`Bonjour\n${LINE}`);
  });

  it('gives nothing for any other change', () => {
    const others: [string, string, string][] = [
      ['Texte ici', 'Texte', 'Texte ailleurs'], // the same line, longer
      [`${DAY} !`, DAY, DAY.replace('Relire', 'Lire')], // a word changed
      [`${DAY} !`, DAY, DAY.split('\n')[0]], // a line taken away
      [`${DAY} !`, DAY, `${DAY.replace('plan', 'devis')}${LINE}`], // a word changed and a line added
      ['ab !\nc', 'ab\nc', 'a\nb\nc'], // a line cut in two
      ['Du neuf', `Avant\n\nAprès`, `Avant\nEntre\n\nAprès`], // added in what was replaced here
      [`${DAY}\n !`, `${DAY}\n`, DAY], // only an empty line taken away
    ];
    for (const [mine, before, after] of others) expect(withAddedLines(mine, before, after), JSON.stringify(after)).toBeNull();
  });
});

describe('lines added to a note while it is typed in', () => {
  const memo = (body: string, revision: number): Memo =>
    ({ id: 1, title: 'Jeudi 17 décembre 2026', body, revision, tags: [], project_id: null, confidential: false, source: 'typed', created_at: '', updated_at: '' }) as unknown as Memo;

  /** A note open in an editor, and what the core holds of it. */
  function open(body: string) {
    const editor: MemoText = { title: 'Jeudi 17 décembre 2026', body };
    let stored = memo(body, 1);
    const conflict = vi.fn();
    const update = vi.fn(async (_id: number, patch: Partial<MemoText>, base?: number) => {
      if (base !== stored.revision) throw new ApiError('Note modifiée ailleurs.', 'memo_conflict');
      stored = { ...stored, ...patch, revision: stored.revision + 1 };
      return stored;
    });
    const io = {
      read: () => ({ ...editor }), size: () => editor.body.length, create: vi.fn(), update, get: async () => stored,
      show: (b: string) => void (editor.body = b),
      remove: vi.fn(async () => null), stored: vi.fn(), failed: vi.fn(), conflict,
    } as unknown as MemoAutosaveIo;
    const saver = new MemoAutosave(io, { creates: false });
    saver.loaded(stored);
    return {
      editor, saver, conflict, update,
      stored: () => stored,
      elsewhere: (change: Partial<MemoText>) => (stored = { ...stored, ...change, revision: stored.revision + 1 }),
      type(more: string) {
        editor.body += more;
        saver.typed();
      },
      /** The page hears of it. `writing`: a character is being composed. */
      hears(writing = false) {
        const set = saver.merge(stored, { title: false, body: writing }, stored.revision);
        if (set.body !== undefined) editor.body = set.body;
        return set;
      },
    };
  }

  it('shows them after what is typed and not saved yet, then saves both, once', async () => {
    for (const writing of [false, true]) {
      const n = open(DAY);
      n.type(' demain');
      n.elsewhere({ body: DAY + LINE });
      expect(n.hears(writing)).toEqual({ body: `${DAY} demain${LINE}` });
      await n.saver.save();
      expect([n.conflict.mock.calls, n.stored().body, n.update.mock.calls.length]).toEqual([[], `${DAY} demain${LINE}`, 1]);
    }
  });

  it('refuses nothing to a save that goes before the page hears of it', async () => {
    const n = open(DAY);
    n.type(' demain');
    n.elsewhere({ body: DAY + LINE });
    await n.saver.save();
    expect([n.conflict.mock.calls, n.stored().body, n.editor.body]).toEqual([[], `${DAY} demain${LINE}`, `${DAY} demain${LINE}`]);
    expect(n.hears()).toEqual({});
    // Typing goes on from there.
    n.editor.body = n.editor.body.replace('demain', 'demain matin');
    n.saver.typed();
    await n.saver.save();
    expect([n.stored().body, n.stored().revision]).toEqual([`${DAY} demain matin${LINE}`, 4]);
  });

  it('keeps a key typed while the note is read again', async () => {
    const n = open(DAY);
    n.type(' demain');
    n.elsewhere({ body: DAY + LINE });
    const saving = n.saver.save();
    await Promise.resolve();
    n.editor.body = n.editor.body.replace(' demain', ' demain !');
    await saving;
    await n.saver.save();
    expect([n.stored().body, n.editor.body, n.saver.conflicted]).toEqual([`${DAY} demain !${LINE}`, `${DAY} demain !${LINE}`, false]);
  });

  it('writes both when the note is left', async () => {
    const n = open(DAY);
    n.type(' demain');
    n.elsewhere({ body: DAY + LINE });
    await n.saver.leave();
    expect(n.stored().body).toBe(`${DAY} demain${LINE}`);
  });

  it('takes several of them, one after the other', async () => {
    const n = open(DAY);
    n.type(' demain');
    n.elsewhere({ body: DAY + LINE });
    n.hears();
    n.elsewhere({ body: `${DAY}${LINE}\n- **10:06** Et les cordages` });
    n.hears();
    await n.saver.save();
    expect([n.conflict.mock.calls, n.stored().body]).toEqual([[], `${DAY} demain${LINE}\n- **10:06** Et les cordages`]);
  });

  it('still asks when something else changed: the text, or the title too', async () => {
    for (const change of [{ body: DAY.replace('Relire', 'Lire') + LINE }, { title: 'Un autre titre', body: DAY + LINE }]) {
      const n = open(DAY);
      n.type(' demain');
      n.elsewhere(change);
      await n.saver.save();
      expect([n.conflict.mock.calls, n.editor.body]).toEqual([[[true]], `${DAY} demain`]);
      // Not settled behind the user's back once the question is asked.
      n.elsewhere({});
      n.hears();
      await n.saver.save();
      expect([n.saver.conflicted, n.editor.body]).toEqual([true, `${DAY} demain`]);
    }
  });

  it('a note over its maximum size says so instead', async () => {
    const n = open('a');
    n.type(` ${'é'.repeat(524_280)}`);
    n.elsewhere({ body: `a${LINE}` });
    await n.saver.save();
    expect([n.saver.failing, n.saver.conflicted, n.stored().body]).toEqual([true, false, `a${LINE}`]);
  });
});
