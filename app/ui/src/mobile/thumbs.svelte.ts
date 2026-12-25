// The picture on a note's line, and how many images the note holds. The core gives no reduced image,
// and a photo decoded whole takes tens of megabytes: each is shrunk once, one at a time, and only for
// the lines that come into view.
import { api } from '../lib/api';
import type { MemoSummary } from '../lib/types';

export type Pictures = { count: number; url: string | null };
/** Drawn at 58 points, three pixels each at most. */
const SIDE = 174;
const KEPT = 200;

const known = new Map<string, Promise<Pictures>>();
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

async function read(id: number): Promise<Pictures> {
  const images = ((await api.listMemoFiles(id)) ?? []).filter((f) => f.inline);
  if (!images.length) return { count: 0, url: null };
  const url = await api.memoFileUrl(images[0].id).then(shrink).catch(() => null);
  return { count: images.length, url };
}

/** Never for a confidential note: its line shows nothing of what it holds. */
export function picturesOf(m: Pick<MemoSummary, 'id' | 'updated_at' | 'confidential'>): Promise<Pictures> {
  if (m.confidential) return Promise.resolve({ count: 0, url: null });
  const key = `${m.id} ${m.updated_at}`;
  const had = known.get(key);
  if (had) return had;
  const next = (queue = queue.then(() => read(m.id)).catch(() => ({ count: 0, url: null }))) as Promise<Pictures>;
  known.set(key, next);
  if (known.size > KEPT) {
    const [oldest, gone] = known.entries().next().value!;
    known.delete(oldest);
    // A line that still shows it keeps it a while; it is drawn again if it comes back.
    void gone.then((p) => p.url && setTimeout(() => URL.revokeObjectURL(p.url!), 60_000));
  }
  return next;
}
