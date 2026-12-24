// The phone app in a browser of a phone's size, on the fake backend: opening it, and the fingers.
import { expect, type CDPSession, type Locator, type Page } from '@playwright/test';

export type Mock = {
  invokeNow: (cmd: string, args?: Record<string, unknown>) => unknown;
  permission: (kind: 'calendar', value: 'unknown' | 'granted') => void;
};
export type Os = 'ios' | 'android';

export type Phone = { os?: Os; scale?: number; lang?: 'fr' | 'en' | 'auto'; at?: string; dark?: boolean; empty?: boolean };

export async function openPhone(page: Page, o: Phone = {}): Promise<void> {
  const os = o.os ?? 'ios';
  if (os === 'android') await page.setViewportSize({ width: 412, height: 915 });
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
  await page.goto(`/mobile.html?os=${os}${o.scale ? `&scale=${o.scale}` : ''}`);
  await expect(page.getByRole('navigation')).toBeVisible();
  // The frame is drawn before the fake backend has been loaded.
  await page.waitForFunction(() => '__stenoMock' in window);
  if (o.lang) await call(page, 'save_settings', { settings: await withLanguage(page, o.lang) });
  if (o.empty) await emptyPhone(page);
}

export const call = <T = unknown>(page: Page, cmd: string, args?: Record<string, unknown>) =>
  page.evaluate(([c, a]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.invokeNow(c as string, a as Record<string, unknown>), [cmd, args ?? {}] as const) as Promise<T>;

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

/** The page the user sees: the last of the pile of the tab shown. */
export const shown = (page: Page) => page.locator('.pane:not(.off) > [data-page]:not([inert]):not([data-left])');
export const tab = (page: Page, name: 'today' | 'notes' | 'meetings' | 'actions') => page.locator(`[data-go="${name}"]`);
export const sheet = (page: Page) => page.getByRole('dialog').last();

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
