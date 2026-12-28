// A note shared as a PDF: its photos are asked for as they go on paper. A PDF holds a photo as it is, and
// the photo would say where it was taken.
import { afterEach, expect, it, vi } from 'vitest';
import type { NoteOfMenu } from '../sheets.svelte';

const phone = vi.hoisted(() => ({ papers: [] as string[], asked: [] as string[] }));
const note = { id: 7, title: 'Balcon', body: '![Le balcon](steno:file/1)', updated_at: '2026-11-26T14:05:00+01:00', confidential: false };
const image = { id: 1, memo_id: 7, name: 'balcon.jpg', mime: 'image/jpeg', size: 10, inline: true, added_at: '', embeds: [] };

vi.mock('../../lib/api', () => ({
  api: {
    getMemo: async () => note,
    listMemoFiles: async () => [image, { ...image, id: 2, name: 'liste.pdf', mime: 'application/pdf', inline: false }],
    renderMemoCopy: async () => note.body,
    memoFileUrl: async (id: number, use?: string) => `stenofile://localhost/${id}${use ? `?${use}` : ''}`,
  },
  isTauri: true,
}));
vi.mock('../../lib/ui.svelte', () => ({ selectDialog: async () => 'pdf', confirmDialog: async () => true, toast: () => {}, toastError: (e: unknown) => Promise.reject(e) }));
vi.mock('../native', () => ({ sharePdf: async (_: string, html: string) => void phone.papers.push(html), shareText: async () => 'shared' }));

afterEach(() => vi.unstubAllGlobals());

it('a note shared as a PDF asks for its photos as they go on paper', async () => {
  vi.stubGlobal('fetch', async (url: string) => (phone.asked.push(url), { blob: async () => new Blob(['image'], { type: 'image/jpeg' }) }));
  const { shareNote } = await import('../noteActions');
  await shareNote(note as unknown as NoteOfMenu);
  expect(phone.asked).toEqual(['stenofile://localhost/1?paper']);
  expect(phone.papers).toHaveLength(1);
  const paper = new DOMParser().parseFromString(phone.papers[0], 'text/html');
  expect([...paper.images].map((i) => [i.alt, i.getAttribute('src')])).toEqual([['Le balcon', `data:image/jpeg;base64,${btoa('image')}`]]);
});
