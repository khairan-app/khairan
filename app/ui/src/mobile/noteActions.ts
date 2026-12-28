// What a note's menu does on the phone, and the swipes on its line. The screens follow `steno://memos`.
import { api } from '../lib/api';
import { shortDate } from '../lib/format';
import { i18n, t } from '../lib/i18n.svelte';
import { copyRich } from '../lib/exporting';
import { announceMemoDeletion } from '../lib/memoDeletion';
import { memoListLabel } from '../lib/memos';
import { isLong, noteHtml, noteText, paperImage, type PaperImage } from '../lib/noteExport';
import type { MemoFile } from '../lib/types';
import { confirmDialog, selectDialog, toast, toastError } from '../lib/ui.svelte';
import { shareText, sharePdf } from './native';
import { nav, pop, push } from './nav.svelte';
import { time } from './numbers';
import { openNote, type NoteOfMenu } from './sheets.svelte';
import { isAndroid } from './system.svelte';

/** What was typed in the note, if it is open, is saved first; `false`: it could not be, and it was said. */
export const settled = async (id: number): Promise<boolean> => (await openNote(id)?.save()) ?? true;

/** Moves the note to the trash, without a question: « Annuler » brings it back, to its page if it was open. */
export async function trashNote(id: number): Promise<void> {
  const open = nav.piles[nav.tab].find((e) => e.page.kind === 'note' && e.page.id === id);
  const page = open?.page;
  if (page && !(await settled(id))) return;
  try {
    // Left first: the page would say that its note was deleted elsewhere.
    if (open) await pop({ force: true, key: open.key });
    const outcome = await api.deleteMemo(id);
    announceMemoDeletion(outcome, () => {
      api.restoreMemo(id).then(() => page && push(page), toastError);
    });
  } catch (e) {
    toastError(e);
  }
}

/** The note whole, its references read as an export reads them. */
async function whole(id: number): Promise<{ title: string; body: string; files: MemoFile[]; updated_at: string; confidential: boolean } | null> {
  if (!(await settled(id))) return null;
  const [memo, files] = await Promise.all([api.getMemo(id), api.listMemoFiles(id)]);
  if (!memo) throw new Error(t('Note introuvable'));
  return { title: memo.title, body: await api.renderMemoCopy(id, memo.body), files: files ?? [], updated_at: memo.updated_at, confidential: memo.confidential };
}

/** Something confidential says that it leaves the phone before it does. */
export function letOut(confidential: boolean, what: 'note' | 'meeting'): Promise<boolean> {
  if (!confidential) return Promise.resolve(true);
  return confirmDialog({
    title: t('Partager malgré la confidentialité ?'),
    message: what === 'note' ? t('Cette note est confidentielle. Partagée, elle quitte ce téléphone.') : t('Cette réunion est confidentielle. Partagé, son compte rendu quitte ce téléphone.'),
    confirm: t('Partager quand même'),
  });
}

/** Wide enough for a sheet of paper; a photo as it was taken would make a PDF of tens of megabytes. */
const PAPER_PX = 1600;
const HEAVY = 600_000;
/** An iPhone draws nothing in a larger canvas. */
const CANVAS_PX = 16_000_000;
/** How much smaller an image is drawn for paper. A long one keeps the width of the others: it is read over several sheets. */
export function paperScale(width: number, height: number): number {
  const side = isLong(width, height) ? width : Math.max(width, height);
  return Math.min(1, PAPER_PX / side, Math.sqrt(CANVAS_PX / (width * height)));
}
async function dataUrl(url: string): Promise<string> {
  let blob = await (await fetch(url)).blob();
  if (blob.size > HEAVY) {
    const whole = await createImageBitmap(blob);
    const k = paperScale(whole.width, whole.height);
    const canvas = document.createElement('canvas');
    canvas.width = Math.round(whole.width * k);
    canvas.height = Math.round(whole.height * k);
    const g = canvas.getContext('2d');
    if (g) {
      // Paper shows through what the image leaves clear.
      g.fillStyle = '#fff';
      g.fillRect(0, 0, canvas.width, canvas.height);
      g.drawImage(whole, 0, 0, canvas.width, canvas.height);
      blob = (await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.85))) ?? blob;
    }
    whole.close();
  }
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

/** Android prints without margins. The iPhone's are the app's own (`PdfMaker.swift`). */
const margins = () => (isAndroid ? '@page{margin:48pt}' : '');

/** A page for paper: it holds its images and asks for nothing outside. An image is whole on one sheet, but a long one (`paperImage`). */
export function paper(lang: string, title: string, html: string): string {
  const escaped = title.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  return `<!doctype html><html lang="${lang}"><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'"><title>${escaped}</title><style>
${margins()}body{margin:0;color:#15211c;background:#fff;font:11pt/1.5 -apple-system,system-ui,Roboto,sans-serif}h1{font-size:20pt;line-height:1.2;margin:0 0 6pt}h2{font-size:14pt}h3{font-size:12pt}h1,h2,h3{break-after:avoid}
img{max-width:100%;max-height:22.5cm;border-radius:6pt}.long{display:block;position:relative;max-width:100%}.long img{position:absolute;inset:0;width:100%;height:100%;max-height:none}table{border-collapse:collapse}td,th{border:.5pt solid #ccd5d0;padding:3pt 7pt;text-align:left}pre{white-space:pre-wrap;background:#f4f7f3;padding:7pt;border-radius:5pt}blockquote{margin:0;padding-left:10pt;border-left:2pt solid #ccd5d0;color:#495952}a{color:#104e3a}
</style></head><body>${html}</body></html>`;
}

/** Which way it is shared, `pdf` being what its choice says. `null`: they changed their mind. */
export const textOrPdf = (pdf: string): Promise<string | null> =>
  selectDialog({
    title: t('Partager'),
    label: t('Partager'),
    options: [
      { value: 'text', label: t('Texte') },
      { value: 'pdf', label: pdf },
    ],
    value: '',
  });

export async function shareNote(m: NoteOfMenu): Promise<void> {
  const title = memoListLabel(m, i18n.lang);
  const how = await textOrPdf(t('PDF avec les images'));
  if (!how) return;
  try {
    const note = await whole(m.id);
    if (!note || !(await letOut(note.confidential, 'note'))) return;
    if (how === 'text') {
      if ((await shareText(title, noteText(note))) === 'copied') toast(t('Note copiée.'), 'ok');
      return;
    }
    const images = new Map<number, PaperImage>();
    // An image that cannot be read is printed as its name.
    for (const f of note.files) if (f.inline) await api.memoFileUrl(f.id, 'paper').then(dataUrl).then(paperImage).then((image) => images.set(f.id, image), () => {});
    const date = t('{date} à {time}', { date: shortDate(note.updated_at), time: time(note.updated_at) });
    await sharePdf(title, paper(i18n.lang, title, noteHtml(note, images, date)));
  } catch (e) {
    toastError(e);
  }
}

/** Formatted, and as plain text. The clipboard is only given during the tap: the note is read inside its write. */
export async function copyWholeNote(id: number): Promise<void> {
  const note = whole(id).then((n) => n ?? Promise.reject(new Error(t('Copie impossible.'))));
  try {
    const copied = await copyRich(note.then((n) => noteHtml(n)), note.then(noteText));
    if (copied) toast(t('Note copiée.'), 'ok');
    else toastError(t('Copie impossible.'));
  } catch (e) {
    toastError(e);
  }
}

export async function setNoteConfidential(m: NoteOfMenu, on: boolean): Promise<boolean> {
  try {
    if (!(await settled(m.id))) return false;
    await api.updateMemo(m.id, { confidential: on });
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** A new note, filed where the Notes list is. */
export function writeNote(place: { project?: number | null; folder?: number | null } = {}): void {
  // The list stays under the page: the way back leads there.
  push({ kind: 'note', id: null, ...place });
}
export const openNotePage = (id: number, find?: string) => push({ kind: 'note', id, ...(find ? { find } : {}) });
