// What a computer wrote with a later version of Khairan (`laterWords.ts`): every page of the phone opens on it, and leaves
// out what it does not know. A store may hold the phone's update back for days.
import { flushSync, mount, tick, unmount, type Component } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { api } from '../../lib/api';
import { later, said, textOf } from '../../lib/__tests__/laterWords';
import { loadProjects } from '../../lib/projects.svelte';
import { toasts } from '../../lib/ui.svelte';
import PageOf from '../components/PageOf.svelte';
import { nav, resetNavigation, type Page } from '../nav.svelte';
import ActionsPage from '../pages/ActionsPage.svelte';
import MeetingsPage from '../pages/MeetingsPage.svelte';
import NotesPage from '../pages/NotesPage.svelte';
import TodayPage from '../pages/TodayPage.svelte';

vi.hoisted(() => {
  // The phone app's page.
  document.documentElement.dataset.app = 'phone';
  history.replaceState(null, '', '/mobile.html');
  // What jsdom lacks and a phone has.
  globalThis.IntersectionObserver ??= class {
    observe() {}
    disconnect() {}
  } as unknown as typeof IntersectionObserver;
  window.matchMedia ??= () => ({ matches: false, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList;
  Element.prototype.scrollIntoView ??= () => {};
  Element.prototype.animate ??= () => ({ cancel() {}, finished: Promise.resolve() }) as unknown as Animation;
});
vi.mock('../../lib/mock', async (original) => (await import('../../lib/__tests__/laterWords')).laterBackend(await original()));

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
async function close() {
  if (component) await unmount(component);
  component = undefined;
  resetNavigation();
}
beforeEach(async () => {
  target = document.body.appendChild(document.createElement('div'));
  await loadProjects();
});
afterEach(async () => {
  await close();
  target.remove();
});

/** Shows `screen` until it says all of `texts`: nothing it says is empty of what it does not know, nor a word the user cannot read. */
async function shows(screen: Component<any>, texts: string[], props: Record<string, unknown> = {}) {
  component = mount(screen, { target, props });
  await vi.waitFor(() => {
    flushSync();
    for (const text of texts) expect(textOf(target)).toContain(text);
  }, { timeout: 4000, interval: 5 });
  await tick();
  expect(textOf(target).split('\n').filter((s) => /undefined|\[object|NaN|\bnull\b/.test(s) || s.includes(later('').slice(0, -2)))).toEqual([]);
}
/** One of the four lists. */
async function list(screen: Component<any>, texts: string[]) {
  await close();
  await shows(screen, texts);
}
/** A page opened above them. */
async function opens(page: Page, texts: string[]) {
  await close();
  const entry = { key: 1, page };
  nav.piles.today = [entry];
  await shows(PageOf, texts, { entry });
}

it('opens a meeting, and what was said in it', async () => {
  const id = (await api.listMeetings({})).find((m) => m.title === 'Daily CYGNE')!.id;
  await opens({ kind: 'meeting', id }, ['Daily CYGNE', 'Décisions', 'Transcription']);
  const segment = (await api.getTranscript(id, false))[0].id;
  await opens({ kind: 'meeting', id, segment }, ['Bonjour à tous, on commence le daily.']);
});

it('opens a note and every list', async () => {
  await opens({ kind: 'note', id: 2 }, ['Un atelier court pour présenter la nouvelle page d’accueil à l’équipe.']);
  await opens({ kind: 'search', query: 'APP-1251' }, ['Daily CYGNE']);
  await list(NotesPage, ['Atelier du jeudi']);
  await list(MeetingsPage, ['Daily CYGNE']);
  await list(ActionsPage, ["Rédiger l'ADR export Brindille"]);
  await list(TodayPage, ['Aujourd’hui']);
});

it('has met every such word that a phone reads, and no error', () => {
  const words = ['call app', 'channel', 'language', 'line', 'note', 'origin', 'reference', 'summary provider', 'title source'];
  expect([...said].sort()).toEqual(expect.arrayContaining(words));
  expect(toasts.list).toEqual([]);
});
