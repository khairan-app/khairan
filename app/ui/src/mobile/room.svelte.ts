// How the screen is shared out: one page with the tabs at the bottom, or the tabs on a side and two pages next to each other,
// or a phone half folded on a table. Only the room there is decides, never the name of a phone: an unfolded one, one that is
// turned and an app given half of a tablet are the same thing here.
import { untrack } from 'svelte';
import { keepPlaces } from './keepPlace';
import { isList, nav, setTwo, topEntry } from './nav.svelte';
import { screenShape, type Shape } from './native';
import { screen } from './system.svelte';

/** Points across from which the tabs leave the bottom. */
export const WIDE = 600;
/** The column of the tabs, with their names. */
const RAIL = 88;
/** A margin this wide is a strip the phone keeps for its clock and its camera: the tabs go under them. */
const STRIP = 56;
/** A page and a list are never narrower than this many characters: with a large text, one page rather than two narrow ones. */
const PAGE_CHARS = 28;
const LIST_CHARS = 24;
/** Of a character of a note, of a line of a list, at the usual size; and the margins of a page. */
const PAGE_CHAR = 8.5;
const LIST_CHAR = 8;
const MARGINS = 40;
/** The list, as drawn: a part of the room on a tablet, and less than the page on an open phone held upright. */
const LIST = 322;
const LIST_PART = 0.38;
const LIST_UPRIGHT = 0.44;
const LIST_MOST = 400;
/** Each half of a phone on a table holds something. */
const HALF = 260;

export type Room = { width: number; height: number; /** Of the system's text, 1 to 2. */ scale: number; /** The margins the system keeps on each side. */ left: number; right: number; shape: Shape };
export type Layout = {
  /** Where the tabs and the microphone are. `none`: at the bottom. */
  side: 'none' | 'left' | 'right';
  /** Their width, and where they may start. */
  rail: number;
  from: number;
  /** A list and a page. `list`: its width; `gap`: the fold between the two. */
  two: boolean;
  list: number;
  gap: number;
  /** Half folded, the fold across: what is above it and what is below. */
  table: { top: number; bottom: number } | null;
};

export function layoutOf(r: Room): Layout {
  const { fold, taken } = r.shape;
  const strip = r.right >= STRIP ? 'right' : r.left >= STRIP ? 'left' : null;
  const wide = r.width >= WIDE;
  const side: Layout['side'] = strip ?? (wide ? 'left' : 'none');
  const rail = strip ? r[strip] : wide ? RAIL + r.left : 0;
  const inRail = (b: { x: number; width: number }) => (side === 'right' ? b.x + b.width > r.width - rail : b.x < rail);
  const from = side === 'none' ? 0 : Math.max(0, ...taken.filter(inRail).map((b) => b.y + b.height));

  const page = PAGE_CHARS * PAGE_CHAR * r.scale + MARGINS;
  const least = LIST_CHARS * LIST_CHAR * r.scale + MARGINS;
  const room = r.width - rail - (side === 'left' ? r.right : r.left);
  const table = fold?.half && fold.width > fold.height && fold.y >= HALF && r.height - fold.y - fold.height >= HALF ? { top: fold.y, bottom: fold.y + fold.height } : null;
  if (table) return { side, rail, from, two: room >= page, list: 0, gap: 0, table };

  const alone = { side, rail, from, two: false, list: 0, gap: 0, table };
  if (!wide || room < least + page) return alone;
  // Held like a book: the two pages are on each side of the fold.
  const start = side === 'left' ? rail : r.left;
  if (fold && fold.height > fold.width && (fold.half || fold.width > 0)) {
    const list = fold.x - start;
    if (list >= least && room - list - fold.width >= page) return { ...alone, two: true, list, gap: fold.width };
  }
  return { ...alone, two: true, list: Math.round(Math.min(Math.max(least, Math.min(LIST, room * LIST_UPRIGHT), Math.min(LIST_MOST, room * LIST_PART)), room - page)) };
}

/** In the list that comes beside the page that had the screen, the line of that page. */
const OPENED = '.pane:not(.off) > [data-place="list"] [aria-current="true"]';

export const layout = $state<Layout>({ side: 'none', rail: 0, from: 0, two: false, list: 0, gap: 0, table: null });

let shape: Shape = { fold: null, taken: [] };
/** As large as the page, inside the margins of the system, which only the style sheet knows. */
let ruler: HTMLElement | undefined;
function rule(): HTMLElement {
  if (!ruler) {
    ruler = document.createElement('div');
    ruler.style.cssText = 'position:fixed;inset:0;box-sizing:border-box;visibility:hidden;pointer-events:none;padding:0 var(--safe-r) 0 var(--safe-l)';
    document.body.append(ruler);
  }
  return ruler;
}

function measure(): void {
  const all = rule();
  const m = getComputedStyle(all);
  const next = layoutOf({ width: all.offsetWidth, height: all.offsetHeight, scale: screen.scale, left: parseFloat(m.paddingLeft) || 0, right: parseFloat(m.paddingRight) || 0, shape });
  Object.assign(layout, next);
  const root = document.documentElement;
  const px = (name: string, n: number) => root.style.setProperty(name, `${n}px`);
  px('--rail-l', next.side === 'left' ? next.rail : 0);
  px('--rail-r', next.side === 'right' ? next.rail : 0);
  px('--rail-from', next.from);
  px('--list-w', next.list);
  px('--gap', next.gap);
  px('--fold-top', next.table?.top ?? 0);
  px('--fold-bottom', next.table?.bottom ?? 0);
  for (const [name, on] of Object.entries({ side: next.side !== 'none', 'side-right': next.side === 'right', two: next.two, table: !!next.table })) root.classList.toggle(name, on);
  setTwo(next.two);
}

/** Follows the size of the screen, its fold and the size of the text. */
export function startRoom(): () => void {
  const places = keepPlaces();
  const again = () => {
    nav.instant = true;
    const top = topEntry();
    const opens = !layout.two && !!top && !isList(top.page);
    measure();
    places.back(opens && layout.two ? OPENED : undefined);
  };
  const reshaped = () =>
    void screenShape().then((s) => {
      shape = s;
      again();
    });
  measure();
  reshaped();
  addEventListener('resize', again);
  // An iPhone says it has another size before its page has it, and nothing more once it does.
  const seen = new ResizeObserver(again);
  seen.observe(rule());
  addEventListener('shapechange', reshaped);
  const stop = $effect.root(() => {
    $effect(() => {
      void screen.scale;
      untrack(measure);
    });
  });
  return () => {
    stop();
    places.stop();
    removeEventListener('resize', again);
    seen.disconnect();
    removeEventListener('shapechange', reshaped);
  };
}
