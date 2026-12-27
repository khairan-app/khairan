// The phone app in a browser of a phone's size, on the fake backend: opening it, and the fingers.
import { expect, type CDPSession, type Locator, type Page } from '@playwright/test';

export type Mock = {
  setDeviceSync: (patch: Record<string, unknown>) => void;
  setDeviceSyncWaiting: (waiting: Record<string, unknown>) => void;
  invokeNow: (cmd: string, args?: Record<string, unknown>) => unknown;
  emit: (name: string, payload: unknown) => void;
  recorder: (o: Recorder) => void;
  comesFromAnother: (id: string) => void;
  awaitFile: (memoId: number, file: Awaited) => void;
  fileComes: (uid: string, data: string) => void;
  filesAsked: FileAsked[];
  answerQuestion: (patch: Record<string, unknown>, id?: string) => void;
  elsewhere: (meeting: string, next: Record<string, unknown> | 'here' | null) => void;
  permission: (kind: 'calendar', value: 'unknown' | 'granted') => void;
};
/** A file attached to a note on another device, and not here yet. */
export type Awaited = { uid: string; name: string; mime: string; size: number };
/** The images of a note, or the file `uid` of it. */
export type FileAsked = { memo: number; uid: string | null };
/** How the recorder of the phone stands, and the text of a meeting it recorded. */
export type Recorder = { live?: Record<string, unknown>; here?: Record<string, unknown> & { id: string; status: string } };
export type Os = 'ios' | 'android';

/** A box of the screen, as the phone gives it (`native.ts`). */
type Box = { x: number; y: number; width: number; height: number };
/** A size of the app, what the system keeps of it on each side, its fold and what is cut out of the screen. */
export type Room = { width: number; height: number; safe: { t: number; b: number; l: number; r: number }; fold?: Box & { half: boolean }; taken?: Box[]; /** What the keyboard has of it. */ keyboard?: number };
/** The sizes of the drawings 40 to 45, as measured on the simulator of the iPhone Duo and on the emulator. */
export const ROOMS = {
  duoClosed: { width: 466, height: 678, safe: { t: 0, b: 34, l: 0, r: 84 }, taken: [{ x: 382, y: 0, width: 84, height: 174 }] },
  /** Closed and held sideways, its camera on the left, then on the right. */
  duoLeft: { width: 678, height: 466, safe: { t: 0, b: 34, l: 84, r: 0 }, taken: [{ x: 29, y: 29, width: 37, height: 37 }, { x: 0, y: 0, width: 84, height: 82 }] },
  duoRight: { width: 678, height: 466, safe: { t: 0, b: 34, l: 0, r: 84 }, taken: [{ x: 611, y: 399, width: 37, height: 37 }, { x: 594, y: 384, width: 84, height: 82 }] },
  duoOpen: { width: 951, height: 669, safe: { t: 0, b: 34, l: 0, r: 84 }, fold: { x: 475, y: 0, width: 0, height: 669, half: false }, taken: [{ x: 867, y: 0, width: 84, height: 124 }] },
  duoTable: { width: 669, height: 951, safe: { t: 82, b: 34, l: 0, r: 0 }, fold: { x: 0, y: 455, width: 669, height: 40, half: true }, taken: [{ x: 525, y: 0, width: 144, height: 82 }] },
  duoBook: { width: 951, height: 669, safe: { t: 0, b: 34, l: 0, r: 84 }, fold: { x: 455, y: 0, width: 40, height: 669, half: true }, taken: [{ x: 867, y: 0, width: 84, height: 124 }] },
  foldClosed: { width: 475, height: 751, safe: { t: 40, b: 24, l: 0, r: 0 } },
  foldOpen: { width: 933, height: 704, safe: { t: 36, b: 24, l: 0, r: 0 } },
  ultraOpen: { width: 859, height: 954, safe: { t: 36, b: 24, l: 0, r: 0 } },
  /** Half of an open phone, next to another app; and the smallest window Android gives. */
  half: { width: 466, height: 704, safe: { t: 36, b: 24, l: 0, r: 0 } },
  window: { width: 320, height: 480, safe: { t: 0, b: 0, l: 0, r: 0 } },
} as const satisfies Record<string, Room>;
/** Folds, unfolds, turns, or gives the app a part of the screen. */
export async function resize(page: Page, room: Room): Promise<void> {
  await page.evaluate((r) => {
    for (const [k, v] of Object.entries(r.safe)) document.documentElement.style.setProperty(`--sim-${k}`, `${v}px`);
    (window as unknown as { playedShape: unknown }).playedShape = { fold: r.fold ?? null, taken: r.taken ?? [], keyboard: !!r.keyboard };
  }, room);
  await page.setViewportSize({ width: room.width, height: room.height - (room.keyboard ?? 0) });
  await page.evaluate(async () => {
    window.dispatchEvent(new Event('shapechange'));
    await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  });
}

/** A keyboard as the phones show it: the page keeps its size, and less of it is seen. */
export const keyboard = (page: Page, height: number): Promise<void> =>
  page.evaluate((h) => {
    Object.defineProperty(visualViewport, 'height', { configurable: true, get: () => innerHeight - h });
    visualViewport!.dispatchEvent(new Event('resize'));
  }, height);

export type Phone = { os?: Os; /** Points across and down, when not the usual ones. */ size?: { width: number; height: number }; room?: Room; scale?: number; lang?: 'fr' | 'en' | 'auto'; at?: string; dark?: boolean; empty?: boolean; /** Its first opening. */ first?: boolean; /** The AIs the user agreed to: the one of the fake backend's computers, unless said. */ agreed?: Ai[]; /** Why Khairan cannot open, until `opens` is asked for and the page loaded again. */ closed?: string; /** The sync as it is then (`SCENES` in `mock-device-sync.ts`). */ sync?: string; camera?: 'denied' | 'none'; /** What the phone itself plays (`native.ts`): `mic`, `room`, `speech`… */ plays?: Record<string, string> };

type Ai = { name?: string; company?: string };
/** The one of the fake backend's computers (`mock-device-sync.ts`). */
export const AI: Ai = { name: 'Claude Code', company: 'Anthropic' };

// The own font of Linux, so of CI, is a fifth wider than the ones of a phone: this one is as wide. `PHONE_FONT` gives another:
// `Arial` shows on a Mac what CI sees, `Verdana` what a phone set to a wide font does.
const FONT = process.env.PHONE_FONT ?? (process.platform === 'linux' ? "'Liberation Sans', Arial, sans-serif" : null);

export async function openPhone(page: Page, o: Phone = {}): Promise<void> {
  const os = o.os ?? 'ios';
  if (o.size || os === 'android') await page.setViewportSize(o.size ?? { width: 412, height: 915 });
  await page.emulateMedia({ colorScheme: o.dark ? 'dark' : 'light', reducedMotion: 'reduce' });
  // The fake backend's day: a meeting held at 9:30, another planned at 16:30.
  await page.clock.install({ time: new Date(o.at ?? '2026-11-26T14:05:00+01:00') });
  // The status bar and the bar at the bottom, which a browser does not have.
  await page.addInitScript((android) => {
    document.addEventListener('DOMContentLoaded', () => {
      document.documentElement.style.setProperty('--sim-t', android ? '44px' : '62px');
      document.documentElement.style.setProperty('--sim-b', android ? '24px' : '34px');
    });
  }, os === 'android');
  if (FONT)
    await page.addInitScript((font) => document.addEventListener('DOMContentLoaded', () => ['--font', '--font-display'].forEach((name) => document.documentElement.style.setProperty(name, font))), FONT);
  if (!o.first) await page.addInitScript(() => localStorage.setItem('khairan.phone.welcomed', '1'));
  // Once: the page that is loaded again has what the user did since.
  await page.addInitScript((ais) => localStorage.setItem('khairan.phone.ai.agreed', localStorage.getItem('khairan.phone.ai.agreed') ?? JSON.stringify(ais)), o.agreed ?? [AI]);
  if (o.closed)
    await page.addInitScript(([lang, why]) => {
      if (lang && lang !== 'auto') localStorage.setItem('steno.language', lang);
      if (localStorage.getItem('khairan.test.opens')) return;
      Object.defineProperty(window, '__stenoMock', {
        configurable: true,
        set(mock: { fail: (cmd: string, why: string) => void }) {
          mock.fail('get_settings', why);
          Object.defineProperty(window, '__stenoMock', { value: mock });
        },
      });
    }, [o.lang, o.closed] as const);
  const asked = new URLSearchParams({ os, ...(o.scale && { scale: String(o.scale) }), ...(o.sync && { deviceSync: o.sync }), ...(o.camera && { camera: o.camera }), ...o.plays });
  await page.goto(`/mobile.html?${asked}`);
  await expect(o.closed ? page.locator('.start .bt').first() : o.first ? shown(page).getByRole('heading') : page.getByRole('navigation')).toBeVisible();
  // The frame is drawn before the fake backend has been loaded.
  await page.waitForFunction(() => '__stenoMock' in window);
  if (o.room) await resize(page, o.room);
  if (o.closed) return;
  if (o.lang) {
    await call(page, 'save_settings', { settings: await withLanguage(page, o.lang) });
    // Its words move what is touched next.
    if (o.lang !== 'auto') await expect(page.locator('html')).toHaveAttribute('lang', o.lang);
  }
  if (o.empty) await emptyPhone(page);
}

export const call = <T = unknown>(page: Page, cmd: string, args?: Record<string, unknown>) =>
  page.evaluate(([c, a]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow(c as string, a as Record<string, unknown>), [cmd, args ?? {}] as const) as Promise<T>;

/** The files a note waits for: its text cites them by `steno:file/~<uid>`, until `fileComes`. */
export const awaitFiles = (page: Page, memoId: number, files: Awaited[]) =>
  page.evaluate(([id, all]) => all.forEach((f) => (window as unknown as { __stenoMock: Mock }).__stenoMock.awaitFile(id, f)), [memoId, files] as const);
export const fileComes = (page: Page, uid: string, data: string) => page.evaluate(([u, d]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.fileComes(u, d), [uid, data] as const);

/** What the phone asked for before the rest, since the last time this was read. */
export const filesAsked = (page: Page) => page.evaluate(() => (window as unknown as { __stenoMock: Mock }).__stenoMock.filesAsked.splice(0));

/** What becomes of the last question put to the computer (`Request` in `types.ts`), and no more. */
export const answers = (page: Page, patch: Record<string, unknown>) => page.evaluate((p) => (window as unknown as { __stenoMock: Mock }).__stenoMock.answerQuestion(p), patch);

/** What becomes of the call that the computer listens to (`sync: 'listening'`): `'here'`, it comes with its questions; `null`, it never will. */
export const callBecomes = (page: Page, next: Record<string, unknown> | 'here' | null) =>
  page.evaluate((n) => (window as unknown as { __stenoMock: Mock }).__stenoMock.elsewhere('point-hublot', n), next);

export const recorder = (page: Page, o: Recorder) => page.evaluate((x) => (window as unknown as { __stenoMock: Mock }).__stenoMock.recorder(x), o);
/** The meeting `id` was recorded around another device, which sent it here without its sound. */
export const comesFromAnother = (page: Page, id: string) => page.evaluate((m) => (window as unknown as { __stenoMock: Mock }).__stenoMock.comesFromAnother(m), id);
/** Records the meeting offered, or another when there is none. */
export async function startsRecording(page: Page): Promise<string> {
  await page.locator('nav .rec').tap();
  await sheet(page).locator('[data-start]').tap();
  await page.locator('[data-recording]').waitFor();
  return (await call<{ meeting: { id: string } }>(page, 'live_state')).meeting.id;
}

/** The app goes out of sight, behind another one or the home screen, or is looked at again. */
export const inSight = (page: Page, on: boolean) =>
  page.evaluate((state) => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => state });
    document.dispatchEvent(new Event('visibilitychange'));
  }, on ? 'visible' : 'hidden');

/** What kept Khairan closed is over (`closed`). */
export const opens = (page: Page) => page.evaluate(() => localStorage.setItem('khairan.test.opens', '1'));

/** An event of the core. */
export const emit = (page: Page, name: string, payload: unknown) =>
  page.evaluate(([n, p]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.emit(n as string, p), [name, payload] as const);

async function withLanguage(page: Page, language: string) {
  const settings = await call<{ profile: Record<string, unknown> }>(page, 'get_settings');
  return { ...settings, profile: { ...settings.profile, language } };
}
async function emptyPhone(page: Page) {
  const meetings = await call<{ id: string }[]>(page, 'list_meetings', { filter: { limit: 5000 } });
  await call(page, 'delete_meetings', { ids: meetings.map((m) => m.id) });
  const notes = await call<{ memos: { id: number }[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } });
  await call(page, 'delete_memos', { ids: notes.memos.map((m) => m.id) });
}

const there = ':not([inert]):not([data-left])';
/** The page the user looks at: the only one, or the one beside its list; the list as long as nothing is chosen in it. */
export const shown = (page: Page) =>
  page.locator(`.pane:not(.off) > [data-page]:not([data-place='list'])${there}, .pane:not(.off):not(:has(> [data-page][data-place='page'])) > [data-place='list']${there}`);
/** The list, when a page is next to it. */
export const list = (page: Page) => page.locator(`.pane:not(.off) > [data-place='list']${there}`);
export const tab = (page: Page, name: 'today' | 'notes' | 'meetings' | 'actions') => page.locator(`[data-go="${name}"]`);
/** The sheet in front: a question, or a place where there is more to read. */
export const sheet = (page: Page) => page.locator('.sheet').last();

type Point = { x: number; y: number };
/** One session for the whole page: the browser follows a finger inside a session only. */
const fingers = new WeakMap<Page, Promise<CDPSession>>();
async function touch(page: Page, type: 'touchStart' | 'touchMove' | 'touchEnd', at?: Point) {
  if (!fingers.has(page)) fingers.set(page, page.context().newCDPSession(page));
  await (await fingers.get(page)!).send('Input.dispatchTouchEvent', { type, touchPoints: at ? [at] : [] });
}
/** A finger that goes from a point to another. `hold`: left there. */
export async function drag(page: Page, from: Point, to: Point, o: { hold?: boolean } = {}) {
  await touch(page, 'touchStart', from);
  const steps = 8;
  for (let i = 1; i <= steps; i++) {
    await touch(page, 'touchMove', { x: from.x + ((to.x - from.x) * i) / steps, y: from.y + ((to.y - from.y) * i) / steps });
  }
  if (!o.hold) await touch(page, 'touchEnd');
}
export const letGo = (page: Page) => touch(page, 'touchEnd');
export async function longPress(page: Page, target: Locator) {
  await target.scrollIntoViewIfNeeded();
  const box = (await target.boundingBox())!;
  await touch(page, 'touchStart', { x: box.x + box.width / 2, y: box.y + box.height / 2 });
  await page.clock.runFor(600);
  await touch(page, 'touchEnd');
}
/** Slides a line to the left or to the right, far enough for it to act. */
export async function slide(page: Page, line: Locator, side: 'left' | 'right') {
  await line.scrollIntoViewIfNeeded();
  const box = (await line.boundingBox())!;
  const y = box.y + box.height / 2;
  const [a, b] = side === 'left' ? [box.x + box.width - 60, box.x + 120] : [box.x + 80, box.x + 280];
  await drag(page, { x: a, y }, { x: b, y });
}

/** The sync as the core could announce it, and what waits here for a computer. */
export const setSync = (page: Page, patch: Record<string, unknown>) =>
  page.evaluate((p) => (window as unknown as { __stenoMock: Mock }).__stenoMock.setDeviceSync(p), patch);
/** The user chose `ais` on each of the computers: none is a local one. */
export async function setAis(page: Page, ais: Ai[]) {
  const { devices } = await call<{ devices: Record<string, unknown>[] }>(page, 'device_sync_status');
  await setSync(page, { devices: devices.map((d) => ({ ...d, ai: { report: ais, question: ais } })) });
}
export const setWaiting = (page: Page, waiting: { notes?: number[]; meetings?: string[]; actions?: number[] }) =>
  page.evaluate((w) => (window as unknown as { __stenoMock: Mock }).__stenoMock.setDeviceSyncWaiting(w), { notes: [], meetings: [], actions: [], ...waiting });
/** The camera reads `text`. */
export const showCode = (page: Page, text: string) => page.evaluate((t) => window.dispatchEvent(new CustomEvent('codeseen', { detail: t })), text);
/** The watch paired with the phone, what is on it still (`WatchState` in `native.ts`). */
export const setWatch = (page: Page, state: Record<string, unknown>) => page.evaluate((s) => window.dispatchEvent(new CustomEvent('playedwatch', { detail: s })), state);
export const CODE = 'khairan://link#exemple-1-wifi';
