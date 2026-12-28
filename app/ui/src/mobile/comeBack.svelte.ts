// The system closes an app that is out of sight when it wants its memory back, and starts it from nothing once it is opened again.
// The user then finds Khairan where they left it, and not on « Aujourd’hui »: which pages were open, and how far down they were, is
// noted as the app goes out of sight. Never a word that was typed or looked for there.
import { EditorView } from '@codemirror/view';
import { holdPlace } from './keepPlace';
import { photoLeft } from './native';
import { nav, reopen, TABS, topEntry, type AwaitedPhoto, type Page, type Piles } from './nav.svelte';
import { rec, shownPage, showPage, type RecordingPage } from './recording.svelte';
import { isAndroid } from './system.svelte';

const KEY = 'khairan.phone.left';
/** Later than that, the day has gone on: « Aujourd’hui » says more. */
const LASTS_MS = 60 * 60_000;

/** How far down a page is, in points. In a note, from the start of a line, `from`: the height of those not drawn yet is only guessed. */
type Depth = { points: number; from?: number };
type Left = Piles & {
  /** When the app went out of sight. */
  at: number;
  /** Of the pages of the tab shown, its own first. */
  down: Depth[];
  /** The page of the recording was above them. */
  recording?: RecordingPage;
};

/** The camera is open for the note of the page `key`. Android's is an app of its own, and takes the memory for which this one is closed. */
let camera = $state.raw<{ key: number; photo: AwaitedPhoto } | null>(null);
/** `at`: where the photo goes in the text of that note. `null`: it came, or the user took none. */
export function awaitPhoto(key: number, at: number | null): void {
  if (at !== null) camera = { key, photo: { at, since: Date.now() } };
  else if (camera?.key === key) camera = null;
}

/** `null`: not opened again. It holds what was typed or chosen, or opens the camera. */
function again(page: Page, photo?: AwaitedPhoto): Page | null {
  switch (page.kind) {
    case 'note':
      // With no text yet, a new one is only found again for its photo.
      if (page.id === null) return photo ? { kind: 'note', id: null, project: page.project, folder: page.folder, photo } : null;
      return { kind: 'note', id: page.id, photo };
    case 'meeting':
      return { kind: 'meeting', id: page.id };
    case 'history':
    case 'days':
    case 'example':
    case 'trash':
    case 'settings':
    case 'sync':
    case 'device':
    case 'held':
      return page;
    default:
      return null;
  }
}

/** The pages of the tab shown: its own, then those above it. */
const drawn = () => [...document.querySelectorAll<HTMLElement>(`.pg[data-page][data-tab="${nav.tab}"]:not([data-left])`)];

/** Points of a note that are above the top of its page. */
const over = (page: HTMLElement, text: EditorView) => page.getBoundingClientRect().top - text.documentTop;
function depth(page: HTMLElement | undefined): Depth {
  if (!page?.scrollTop) return { points: 0 };
  const text = EditorView.findFromDOM(page);
  const above = text ? over(page, text) : 0;
  if (!text || above <= 0) return { points: page.scrollTop };
  const line = text.lineBlockAtHeight(above);
  return { points: above - line.top, from: line.from };
}
/** Points still to go down. `null`: the text is not there yet. */
function toGo(page: HTMLElement, { points, from }: Depth): number | null {
  if (from === undefined) return points - page.scrollTop;
  const text = EditorView.findFromDOM(page);
  return text && text.lineBlockAt(Math.min(from, text.state.doc.length)).top + points - over(page, text);
}

/** The sentence in the middle of the transcript, when it is open above the meeting: the page brings it back there. */
function sentence(): number | undefined {
  const all = [...document.querySelectorAll<HTMLElement>('.in-sheet [data-segment]')];
  const box = all[0]?.closest('.in-sheet')?.getBoundingClientRect();
  const read = box && (all.find((s) => s.getBoundingClientRect().bottom > box.top + box.height / 2) ?? all.at(-1));
  return read && Number(read.dataset.segment);
}

function whereNow(at: number): Left {
  const left: Left = { at, tab: nav.tab, piles: { today: [], notes: [], meetings: [], actions: [] }, last: { today: -1, notes: -1, meetings: -1, actions: -1 }, down: [], recording: shownPage() };
  for (const tab of TABS) {
    const [own, ...above] = tab === nav.tab ? drawn() : [];
    const down = [depth(own)];
    nav.piles[tab].forEach(({ key, page }, i) => {
      const same = again(page, camera?.key === key ? camera.photo : undefined);
      if (same?.kind === 'meeting' && key === topEntry()?.key && !rec.open) same.read = sentence();
      if (same) {
        left.piles[tab].push(same);
        down.push(depth(above[i]));
      }
      // The page last touched, or the one under it that is opened again.
      if (key === nav.at[tab]) left.last[tab] = left.piles[tab].length - 1;
    });
    if (tab === nav.tab) left.down = down;
  }
  return left;
}

type Kept = { read(): string | null; keep(text: string): void };
const byThePage: Kept = { read: () => localStorage.getItem(KEY), keep: (text) => localStorage.setItem(KEY, text) };
/** Android's engine writes what a page keeps up to a second later, and the phone may have closed the app by then: there, the app writes
 * it itself, at once (`Left.kt`). */
const kept = () => (window as { khairanLeft?: Kept }).khairanLeft ?? byThePage;
function keep(left: Left | null): void {
  try {
    kept().keep(left ? JSON.stringify(left) : '');
  } catch {
    // Storage unavailable: the app opens on « Aujourd’hui ».
  }
}

let down: Depth[] = [];

/** Before the pages are made. */
export function comeBack(): void {
  reopenLeft();
  // A note that waits for a photo asks for it. Without one, none stays outside the app's data.
  const waits = TABS.some((tab) => nav.piles[tab].some(({ page }) => page.kind === 'note' && page.photo));
  if (isAndroid && !waits) void photoLeft(null).catch(() => {});
}

function reopenLeft(): void {
  try {
    const left = JSON.parse(kept().read() || 'null') as Left | null;
    // Once: an app that fails on the page it opens there starts afresh the next time. Started by the system, out of sight (iPhone,
    // for the watch), it was not opened again yet.
    if (document.visibilityState !== 'hidden') keep(null);
    if (!left) return;
    // A meeting may last longer than that.
    if (left.recording) showPage(left.recording);
    const ago = Date.now() - left.at;
    if (!(ago >= 0 && ago < LASTS_MS)) return;
    reopen(left);
    down = left.down;
  } catch {
    // Storage unavailable, or kept by a version that wrote it otherwise.
  }
}

/** Once they are: each goes down to where it was. */
export function findPlaces(): (() => void) | undefined {
  const places = drawn().flatMap((page, i) => (down[i]?.points || down[i]?.from ? [{ page, to: down[i] }] : []));
  down = [];
  if (!places.length) return;
  return holdPlace(() => {
    let moved = false;
    for (const { page, to } of places) {
      const off = toGo(page, to);
      if (off !== null && Math.abs(off) < 1) continue;
      page.scrollTop += off ?? 0;
      moved = true;
    }
    return moved;
  });
}

/** Notes where the user is for as long as the app is out of sight: a new note gets its number once it is saved, just after. */
export function followLeaving(): () => void {
  let out = $state<number | null>(null);
  const seen = () => {
    // Said again as the page is closed: it is out of sight since the first time.
    out = document.visibilityState === 'hidden' ? (out ?? Date.now()) : null;
    if (out === null) keep(null);
  };
  document.addEventListener('visibilitychange', seen);
  const stop = $effect.root(() => {
    $effect(() => {
      if (out !== null) keep(whereNow(out));
    });
  });
  return () => {
    stop();
    document.removeEventListener('visibilitychange', seen);
  };
}
