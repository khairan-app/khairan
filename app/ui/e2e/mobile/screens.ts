// Every screen of the phone app, and how a finger gets there. The checks go through all of them.
import type { Page } from '@playwright/test';
import { call, CODE, longPress, setWaiting, sheet, showCode, shown, tab, type Phone } from './phone';

export type Screen = { name: string; phone?: Phone; go: (page: Page) => Promise<void> };

const note = async (page: Page) => {
  await tab(page, 'notes').tap();
  await shown(page).locator('[data-note]').filter({ hasText: 'reprise sur erreur' }).first().tap();
  await shown(page).locator('.cm-content').waitFor();
};
const writing = async (page: Page) => {
  await note(page);
  await shown(page).locator('.cm-content').tap();
  await page.locator('#strip button').first().waitFor();
};
const settings = async (page: Page) => shown(page).locator('.rbs button').last().tap();
const meeting = async (page: Page) => {
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  await shown(page).locator('[data-meeting-menu]').waitFor();
};

const sync = async (page: Page) => {
  await settings(page);
  await shown(page).locator('.rw').first().tap();
};
/** Looked for, and not found. */
const away = async (page: Page) => {
  await setWaiting(page, { notes: [4], meetings: ['daily-cygne'], actions: [1] });
  await page.clock.runFor(7000);
};

export const SCREENS: Screen[] = [
  { name: 'today', go: async () => {} },
  { name: 'first-day', phone: { empty: true }, go: async () => {} },
  { name: 'record-later', go: (p) => p.locator('nav .rec').tap() },
  { name: 'notes', go: (p) => tab(p, 'notes').tap() },
  { name: 'notes-empty', phone: { empty: true }, go: (p) => tab(p, 'notes').tap() },
  {
    name: 'folders',
    go: async (p) => {
      await tab(p, 'notes').tap();
      await shown(p).locator('.rbs button').first().tap();
    },
  },
  { name: 'note', go: note },
  { name: 'note-writing', go: writing },
  {
    name: 'note-shapes',
    go: async (p) => {
      await writing(p);
      await p.locator('#strip .strip button').nth(3).tap();
    },
  },
  {
    name: 'note-menu',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
    },
  },
  {
    name: 'note-menu-confidential',
    go: async (p) => {
      await tab(p, 'notes').tap();
      await longPress(p, shown(p).locator('[data-note]').filter({ hasText: 'Préparer mon point individuel' }));
    },
  },
  {
    name: 'tags',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
      await sheet(p).locator('.rw').nth(4).tap();
    },
  },
  {
    name: 'history',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
      await sheet(p).locator('.rw').nth(6).tap();
    },
  },
  {
    name: 'trash',
    go: async (p) => {
      const { memos } = await call<{ memos: { id: number }[] }>(p, 'list_memo_summaries', { filter: { limit: 3 } });
      await call(p, 'delete_memos', { ids: memos.map((m) => m.id) });
      await tab(p, 'notes').tap();
      await shown(p).locator('.rbs button').first().tap();
      await sheet(p).locator('.bin button').tap();
    },
  },
  { name: 'meetings', go: (p) => tab(p, 'meetings').tap() },
  { name: 'meetings-empty', phone: { empty: true }, go: (p) => tab(p, 'meetings').tap() },
  { name: 'meeting', go: meeting },
  {
    name: 'meeting-menu',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-meeting-menu]').tap();
    },
  },
  {
    name: 'transcript',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-transcript]').tap();
    },
  },
  { name: 'actions', go: (p) => tab(p, 'actions').tap() },
  { name: 'actions-empty', phone: { empty: true }, go: (p) => tab(p, 'actions').tap() },
  {
    name: 'decisions',
    go: async (p) => {
      await tab(p, 'actions').tap();
      await shown(p).getByRole('tab').nth(1).tap();
    },
  },
  {
    name: 'action',
    go: async (p) => {
      await tab(p, 'actions').tap();
      await shown(p).locator('.act .main').first().tap();
    },
  },
  {
    name: 'search',
    go: async (p) => {
      await shown(p).locator('.rbs button').first().tap();
      await p.keyboard.type('export');
      await p.clock.runFor(400);
      await shown(p).locator('mark').first().waitFor();
    },
  },
  { name: 'settings', go: settings },
  {
    name: 'colours',
    go: async (p) => {
      await settings(p);
      await shown(p).locator('.cd').nth(1).locator('.rw').nth(1).tap();
    },
  },
  {
    name: 'privacy',
    go: async (p) => {
      await settings(p);
      await shown(p).locator('.cd').nth(3).locator('.rw').first().tap();
    },
  },
  {
    name: 'about',
    go: async (p) => {
      await settings(p);
      await shown(p).locator('.cd').nth(3).locator('.rw').nth(1).tap();
    },
  },
  {
    name: 'example',
    phone: { empty: true },
    go: async (p) => {
      await shown(p).locator('.rw').last().tap();
    },
  },
  { name: 'welcome', phone: { first: true }, go: async () => {} },
  { name: 'link', phone: { first: true }, go: (p) => shown(p).locator('.first').tap() },
  {
    name: 'link-refused',
    phone: { first: true, camera: 'denied' },
    go: (p) => shown(p).locator('.first').tap(),
  },
  {
    name: 'link-wrong-code',
    phone: { first: true },
    go: async (p) => {
      await shown(p).locator('.first').tap();
      await shown(p).locator('.aim svg').waitFor();
      await showCode(p, 'khairan://link#expire');
      await shown(p).locator('.bad').waitFor();
    },
  },
  {
    name: 'linked',
    phone: { first: true },
    go: async (p) => {
      await shown(p).locator('.first').tap();
      await shown(p).locator('.aim svg').waitFor();
      await showCode(p, CODE);
      await shown(p).locator('.linked').waitFor();
    },
  },
  { name: 'sync', phone: { sync: 'linked' }, go: sync },
  { name: 'sync-alone', go: sync },
  { name: 'sync-removed', phone: { sync: 'removed' }, go: sync },
  {
    name: 'sync-away',
    phone: { sync: 'away' },
    go: async (p) => {
      await away(p);
      await sync(p);
    },
  },
  {
    name: 'sync-another',
    phone: { sync: 'linked' },
    go: async (p) => {
      await sync(p);
      await shown(p).locator('.rw.more').tap();
    },
  },
  {
    name: 'sync-device',
    phone: { sync: 'linked' },
    go: async (p) => {
      await sync(p);
      await shown(p).locator('[data-device]').last().tap();
    },
  },
  { name: 'today-away', phone: { sync: 'away' }, go: away },
  { name: 'today-deletions', phone: { sync: 'emptied' }, go: async () => {} },
  { name: 'deletions', phone: { sync: 'held' }, go: (p) => shown(p).locator('.held .see').tap() },
];
