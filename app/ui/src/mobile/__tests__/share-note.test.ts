// A note shared as a PDF: its photos are asked for as they go on paper. A PDF holds a photo as it is, and
// the photo would say where it was taken.
import { afterEach, expect, it, vi } from 'vitest';
import { imagesLoad } from '../../lib/__tests__/imagesLoad';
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

const src = `data:image/jpeg;base64,${btoa('image')}`;
afterEach(() => vi.unstubAllGlobals());

it('a note shared as a PDF asks for its photos as they go on paper', async () => {
  imagesLoad({ [src]: [4000, 3000] });
  vi.stubGlobal('fetch', async (url: string) => (phone.asked.push(url), { blob: async () => new Blob(['image'], { type: 'image/jpeg' }) }));
  const { shareNote } = await import('../noteActions');
  await shareNote(note as unknown as NoteOfMenu);
  expect(phone.asked).toEqual(['stenofile://localhost/1?paper']);
  expect(phone.papers).toHaveLength(1);
  const paper = new DOMParser().parseFromString(phone.papers[0], 'text/html');
  expect([...paper.images].map((i) => [i.alt, i.getAttribute('src')])).toEqual([['Le balcon', src]]);
  expect(paper.querySelector('img.long')).toBeNull();
});

it('a scrolled screenshot is said to be long, for paper to keep it readable', async () => {
  vi.stubGlobal('fetch', async () => ({ blob: async () => new Blob(['image'], { type: 'image/jpeg' }) }));
  imagesLoad({ [src]: [1080, 9000] });
  const { shareNote } = await import('../noteActions');
  await shareNote(note as unknown as NoteOfMenu);
  expect(new DOMParser().parseFromString(phone.papers.at(-1)!, 'text/html').querySelector('img.long')).not.toBeNull();
});
