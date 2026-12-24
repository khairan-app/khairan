// Every screen of the phone app, and how a finger gets there. The checks go through all of them.
import type { Page } from '@playwright/test';
import { call, longPress, sheet, shown, tab, type Phone } from './phone';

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
];
