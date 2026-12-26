// The picture on a note's line, and how many images the note holds. The core gives no reduced image,
// and a photo decoded whole takes tens of megabytes: each is shrunk once, one at a time, and only for
// the lines that come into view.
import { api } from '../lib/api';
import type { MemoSummary } from '../lib/types';

export type Pictures = { count: number; url: string | null };
/** Drawn at 58 points, three pixels each at most. */
const SIDE = 174;
const KEPT = 200;

const NONE: Pictures = { count: 0, url: null };
const small = new Map<number, Promise<string | null>>();
let queue: Promise<unknown> = Promise.resolve();

/** The centre of the image, square. */
async function shrink(url: string): Promise<string> {
  const whole = await createImageBitmap(await (await fetch(url)).blob());
  const side = Math.min(whole.width, whole.height);
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = Math.min(SIDE, side);
  canvas.getContext('2d')?.drawImage(whole, (whole.width - side) / 2, (whole.height - side) / 2, side, side, 0, 0, canvas.width, canvas.height);
  whole.close();
  const small = await new Promise<Blob | null>((done) => canvas.toBlob(done, 'image/jpeg', 0.8));
  if (!small) throw new Error('image');
  return URL.createObjectURL(small);
}

/** The small picture of a file, made once: a file never changes, when its note does at every save. */
function reduced(file: number): Promise<string | null> {
  const had = small.get(file);
  if (had) return had;
  const next = queue
    .then(() => api.memoFileUrl(file))
    .then(shrink)
    .catch(() => {
      small.delete(file);
      return null;
    });
  queue = next;
  small.set(file, next);
  if (small.size > KEPT) {
    const [oldest, gone] = small.entries().next().value!;
    small.delete(oldest);
    // A line that still shows it keeps it a while; it is drawn again if it comes back.
    void gone.then((url) => url && setTimeout(() => URL.revokeObjectURL(url), 60_000));
  }
  return next;
}

/** Never for a confidential note: its line shows nothing of what it holds. */
export async function picturesOf(m: Pick<MemoSummary, 'id' | 'confidential'>): Promise<Pictures> {
  if (m.confidential) return NONE;
  const images = ((await api.listMemoFiles(m.id).catch(() => null)) ?? []).filter((f) => f.inline);
  return images.length ? { count: images.length, url: await reduced(images[0].id) } : NONE;
}
