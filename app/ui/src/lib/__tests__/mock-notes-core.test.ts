// The fake backend behaves like the core for notes (#1148): confidentiality spreads to the notes
// that cite something, an export leaves no `steno:` address, search matches word starts and ranks
// as bm25, and the small rules of the core's note commands.
import { describe, expect, it } from 'vitest';
import type { Memo, MemoDeletion, MemoFile, MemoPage, MemosChanged, ResolvedLink, Segment, SearchHit, Settings, Extract } from '../types';
import { createMockBackend } from '../mock';

const fresh = () => createMockBackend();
const refuses = async (p: Promise<unknown>) => {
  try {
    await p;
  } catch (e) {
    return String(e);
  }
  throw new Error('expected a refusal');
};
const cite = (label: string, kind: string, target: string) => `Voir [${label}](steno:${kind}/${target}).`;
const SECRET = { repoIds: null, connectors: null, correlation: null, confidential: true, retentionDays: null };
type B = ReturnType<typeof fresh>;
const memo = async (b: B, id: number) => b.invoke<Memo>('get_memo', { id });
/** The `steno://memos` that tell every list to read again. */
const bulk = async (b: B) => {
  const seen: MemosChanged[] = [];
  await b.listen('steno://memos', (e) => seen.push(e));
  return () => seen.filter((e) => e.id === null).length;
};

describe('mock: confidentiality spreads to the notes that cite something (links::spread)', () => {
  it('a meeting made confidential makes the notes citing it confidential, with one bulk event', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: 'Suite', body: cite('Daily', 'meeting', 'daily-cygne') });
    const other = await b.invoke<Memo>('create_memo', { title: 'Sans lien', body: 'Rien.' });
    expect(m.confidential).toBe(false);
    const many = await bulk(b);
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    // Flagged by the spread: one revision more, as the core (#1152).
    expect(await memo(b, m.id)).toMatchObject({ confidential: true, revision: m.revision + 1 });
    expect((await memo(b, other.id)).confidential).toBe(false);
    expect(many()).toBe(1);
    // The seeded note citing it too.
    expect((await memo(b, 4)).confidential).toBe(true);
    // Made public again: the notes stay confidential, and nothing is said.
    await b.invoke('set_confidential', { id: 'daily-cygne', on: false });
    expect((await memo(b, m.id)).confidential).toBe(true);
    expect(many()).toBe(1);
  });

  it('a project made confidential, or a meeting moved into one, makes the notes citing them confidential', async () => {
    const b = fresh();
    const p = await b.invoke<Memo>('create_memo', { title: 'Projet', body: cite('Le projet', 'project', '2') });
    const daily = await b.invoke<Memo>('create_memo', { title: 'Daily', body: cite('Daily', 'meeting', 'daily-cygne') });
    const many = await bulk(b);
    await b.invoke('set_project_settings', { id: 2, settings: SECRET });
    expect((await memo(b, p.id)).confidential).toBe(true);
    expect((await memo(b, daily.id)).confidential).toBe(false);
    expect(many()).toBe(1);
    await b.invoke('set_meeting_project', { meetingId: 'daily-cygne', projectId: 2 });
    expect((await memo(b, daily.id)).confidential).toBe(true);
    expect(many()).toBe(2);
  });

  it('spreads along notes citing notes, and to a note that cited a confidential note ahead of it', async () => {
    const b = fresh();
    const c = await b.invoke<Memo>('create_memo', { title: 'C', body: 'Texte.' });
    const bNote = await b.invoke<Memo>('create_memo', { title: 'B', body: cite('C', 'note', String(c.id)) });
    const a = await b.invoke<Memo>('create_memo', { title: 'A', body: cite('B', 'note', String(bNote.id)) });
    // Typed ahead: the next note's id, not there yet.
    const ahead = await b.invoke<Memo>('create_memo', { title: 'Avant', body: cite('Plus tard', 'note', String(a.id + 2)) });
    const many = await bulk(b);
    await b.invoke('update_memo', { id: c.id, confidential: true });
    expect([(await memo(b, bNote.id)).confidential, (await memo(b, a.id)).confidential]).toEqual([true, true]);
    expect(many()).toBe(1);
    expect((await memo(b, ahead.id)).confidential).toBe(false);
    const later = await b.invoke<Memo>('create_memo', { title: 'Plus tard', body: 'Secret.', confidential: true });
    expect(later.id).toBe(a.id + 2);
    expect((await memo(b, ahead.id)).confidential).toBe(true);
    expect(many()).toBe(2);
  });

  it('a confidential target that is deleted keeps its flag: resolved `deleted` and confidential, and a new note citing it is confidential', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: 'Suite', body: cite('Daily', 'meeting', 'daily-cygne') });
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    await b.invoke('delete_meeting', { id: 'daily-cygne' });
    const [gone] = await b.invoke<ResolvedLink[]>('resolve_links', { links: [{ kind: 'meeting', target: 'daily-cygne' }] });
    expect(gone).toMatchObject({ status: 'deleted', confidential: true });
    expect((await memo(b, m.id)).confidential).toBe(true);
    const again = await b.invoke<Memo>('create_memo', { title: 'Encore', body: cite('Daily', 'meeting', 'daily-cygne') });
    expect(again.confidential).toBe(true);
    expect(await refuses(b.invoke('update_memo', { id: again.id, confidential: false }))).toBe('cette note cite du contenu confidentiel : « Daily »');
    // A public target deleted resolves public.
    await b.invoke('delete_memo', { id: 1 });
    const [note] = await b.invoke<ResolvedLink[]>('resolve_links', { links: [{ kind: 'note', target: '1' }] });
    expect(note).toMatchObject({ status: 'deleted', confidential: false });
  });

  it('a note citing an extract becomes confidential with its meeting, and the extract resolves deleted and confidential', async () => {
    const b = fresh();
    const [seg] = await b.invoke<Segment[]>('get_transcript', { id: 'daily-cygne' });
    const x = await b.invoke<Extract>('create_extract', { meetingId: 'daily-cygne', segmentIds: [seg.id], title: 'Le passage' });
    const m = await b.invoke<Memo>('create_memo', { title: 'Extrait', body: cite('Le passage', 'extract', String(x.id)) });
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    expect((await memo(b, m.id)).confidential).toBe(true);
    const [r] = await b.invoke<ResolvedLink[]>('resolve_links', { links: [{ kind: 'extract', target: String(x.id) }] });
    expect(r).toMatchObject({ status: 'deleted', confidential: true });
  });
});

describe('mock: export_memo renders references as the core does', () => {
  it('leaves no steno: address: a target by its current title, a person by its label, a target gone by its label and « (supprimé) »', async () => {
    const b = fresh();
    const body = [
      `Suite du [vieux titre](steno:meeting/daily-cygne) avec [Inès](steno:person/ines).`,
      `Voir ![la note](steno:note/2) et [projet](steno:project/1).`,
      `Plus là : [ancienne](steno:note/999). Code : \`[x](steno:note/2)\``,
    ].join('\n');
    const m = await b.invoke<Memo>('create_memo', { title: 'Export', body });
    const md = await b.invoke<string>('export_memo', { id: m.id });
    expect(md).toContain('Suite du Daily CYGNE avec Inès.');
    expect(md).toContain('Voir Atelier du jeudi et ');
    expect(md).toContain('Plus là : ancienne (supprimé).');
    // Inline code is text, kept as typed.
    expect(md).toContain('`[x](steno:note/2)`');
    expect(md.replace(/`[^`]*`/g, '')).not.toContain('steno:');
    const settings = await b.invoke<Settings>('get_settings');
    await b.invoke('save_settings', { settings: { ...settings, profile: { ...settings.profile, language: 'en' } } });
    expect(await b.invoke<string>('export_memo', { id: m.id })).toContain('ancienne (deleted).');
  });

  it('a confidential note shows a confidential target by its title', async () => {
    const b = fresh();
    await b.invoke('set_confidential', { id: 'daily-cygne', on: true });
    const m = await b.invoke<Memo>('create_memo', { title: 'Secret', body: cite('lien', 'meeting', 'daily-cygne') });
    expect(m.confidential).toBe(true);
    expect(await b.invoke<string>('export_memo', { id: m.id })).toContain('Voir Daily CYGNE.');
  });
});

describe('mock: search matches word starts of the search text, ranked as bm25', () => {
  const titles = async (b: B, query: string, ranked = false) =>
    (await b.invoke<MemoPage>('list_memo_summaries', { filter: { query, ranked } })).memos.map((m) => m.title);

  it('matches the start of a word, without case or accents, never inside a word nor in an address', async () => {
    const b = fresh();
    expect(await titles(b, 'atel')).toContain('Atelier du jeudi');
    expect(await titles(b, 'ATÉLIER')).toContain('Atelier du jeudi');
    expect(await titles(b, 'telier')).not.toContain('Atelier du jeudi');
    // The label of a reference is text; its address is not.
    expect(await titles(b, 'cygne')).toContain('Idées pour la reprise sur erreur');
    expect(await titles(b, 'meeting')).toEqual([]);
    // Every word must be there; punctuation only matches nothing.
    expect(await titles(b, 'atelier jeudi')).toEqual(['Atelier du jeudi']);
    expect(await titles(b, 'atelier vendredi')).toEqual([]);
    expect(await b.invoke<MemoPage>('list_memo_summaries', { filter: { query: ' ?! ' } })).toEqual({ memos: [], next: null, total: 0 });
    // A hyphenated word is a phrase: its parts one after the other.
    await b.invoke('create_memo', { title: 'Bilan', body: 'Le portail ms-booking tient.' });
    expect(await titles(b, 'ms-book')).toEqual(['Bilan']);
    expect(await titles(b, 'booking-ms')).toEqual([]);
  });

  it('ranks the notes where the words come back most first', async () => {
    const b = fresh();
    await b.invoke('create_memo', { title: 'Une fois', body: `Le verger.\n${'Texte sans rapport. '.repeat(20)}` });
    await b.invoke('create_memo', { title: 'Souvent', body: 'Verger, verger et verger : le verger.' });
    expect(await titles(b, 'verger', true)).toEqual(['Souvent', 'Une fois']);
  });

  it('the global search finds a note by a word start, and not inside a word', async () => {
    const b = fresh();
    const memoHits = async (query: string) => (await b.invoke<SearchHit[]>('search', { query })).filter((h) => h.kind === 'memo');
    expect((await memoHits('salle')).map((h) => h.memo_id)).toEqual([1]);
    expect(await memoHits('alle')).toEqual([]);
    expect((await memoHits('cygne'))[0]).toMatchObject({ memo_id: 4, snippet: 'Voir Daily CYGNE pour le contexte.' });
  });

  it('createdFrom: an RFC 3339 date only, a bare date refused (summaries) or matching nothing (list_memos)', async () => {
    const b = fresh();
    expect(await refuses(b.invoke('list_memo_summaries', { filter: { createdFrom: '2026-12-16' } }))).toMatch(/createdFrom/);
    expect(await b.invoke<Memo[]>('list_memos', { filter: { createdFrom: '2026-12-16' } })).toEqual([]);
    const all = await b.invoke<Memo[]>('list_memos');
    const page = await b.invoke<MemoPage>('list_memo_summaries', { filter: { createdFrom: '2000-01-01t00:00:00+01:00' } });
    expect(page.total).toBe(all.length);
    expect((await b.invoke<MemoPage>('list_memo_summaries', { filter: { createdFrom: '2999-01-01 00:00:00Z' } })).total).toBe(0);
  });
});

describe('mock: the small rules of the core’s note commands', () => {
  it('ignores a title or a body given as null', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: 'Plan', body: 'Texte' });
    await b.invoke('update_memo', { id: m.id, title: null, body: null });
    expect(await memo(b, m.id)).toMatchObject({ title: 'Plan', body: 'Texte' });
  });

  it('collapses runs of white space in a title, and counts its length as given', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: '  Plan \t du  jour\n', body: '' });
    expect(m.title).toBe('Plan du jour');
    expect(await refuses(b.invoke('create_memo', { title: `Plan${' '.repeat(500)}` }))).toBe('Titre de la note trop long (plus de 500 caractères).');
  });

  it('keeps tags in reading order', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: 'Tags', body: '' });
    expect(await b.invoke<string[]>('set_memo_tags', { id: m.id, tags: ['Zèbre', 'budget', 'à relire'] })).toEqual(['à relire', 'budget', 'Zèbre']);
    expect((await memo(b, m.id)).tags).toEqual(['à relire', 'budget', 'Zèbre']);
  });

  it('fails resolve_links for a reference of an unknown kind', async () => {
    const b = fresh();
    expect(await refuses(b.invoke('resolve_links', { links: [{ kind: 'note', target: '1' }, { kind: 'carnet', target: '1' }] }))).toMatch(
      /^argument « links » invalide/,
    );
  });

  it('refuses an archived project with the core’s message, unless the note is already in it', async () => {
    const b = fresh();
    const m = await b.invoke<Memo>('create_memo', { title: 'Dedans', body: '', projectId: 2 });
    await b.invoke('set_project_archived', { id: 2, on: true });
    expect(await refuses(b.invoke('create_memo', { title: 'Plan', projectId: 2 }))).toBe('Ce projet est archivé.');
    const other = await b.invoke<Memo>('create_memo', { title: 'Ailleurs', body: '' });
    expect(await refuses(b.invoke('update_memo', { id: other.id, projectId: 2 }))).toBe('Ce projet est archivé.');
    expect((await b.invoke<Memo>('update_memo', { id: m.id, projectId: 2, title: 'Toujours dedans' })).project_id).toBe(2);
    expect(await refuses(b.invoke('create_memo', { title: 'Plan', projectId: 999 }))).toBe('Projet introuvable.');
  });
});

describe('mock: duplicate and delete as the core (#1171, #1169)', () => {
  it('a duplicate copies the attachments and cites its own copies; an archived project refuses it', async () => {
    const b = fresh();
    const src = await b.invoke<Memo>('create_memo', { title: 'Atelier Cygne', body: 'x', projectId: 2 });
    const png = await b.invoke<MemoFile>('add_memo_file', { memoId: src.id, name: 'plan.png', dataBase64: 'iVBORw0KGgoAAAANSUhEUg==' });
    const body = `Voir ![plan](steno:file/${png.id}) et \`[code](steno:file/${png.id})\`.`;
    await b.invoke('update_memo', { id: src.id, body });
    const copy = await b.invoke<Memo>('duplicate_memo', { id: src.id });
    const files = await b.invoke<MemoFile[]>('list_memo_files', { memoId: copy.id });
    expect(files.map((f) => [f.name, f.memo_id])).toEqual([['plan.png', copy.id]]);
    expect(files[0].id).not.toBe(png.id);
    expect(copy.body).toBe(`Voir ![plan](steno:file/${files[0].id}) et \`[code](steno:file/${png.id})\`.`);
    // The original deleted for good: the copy keeps its file.
    await b.invoke('delete_memo', { id: src.id });
    await b.invoke('permanently_delete_memo', { id: src.id });
    expect(await b.invoke<MemoFile[]>('list_memo_files', { memoId: copy.id })).toHaveLength(1);

    await b.invoke('set_project_archived', { id: 2, on: true });
    expect(await refuses(b.invoke('duplicate_memo', { id: copy.id }))).toBe('Ce projet est archivé.');
  });

  it('delete_memo tells a note moved to the trash from a blank note deleted outright', async () => {
    const b = fresh();
    const kept = await b.invoke<Memo>('create_memo', { title: 'Plan', body: '' });
    expect(await b.invoke<MemoDeletion>('delete_memo', { id: kept.id })).toEqual({ trashed: true });
    const blank = await b.invoke<Memo>('create_memo', { title: 'Brouillon', body: '' });
    await b.invoke('update_memo', { id: blank.id, title: '' });
    expect(await b.invoke<MemoDeletion>('delete_memo', { id: blank.id })).toEqual({ trashed: false });
    expect(await refuses(b.invoke('restore_memo', { id: blank.id }))).toBe('Note introuvable.');
  });
});
