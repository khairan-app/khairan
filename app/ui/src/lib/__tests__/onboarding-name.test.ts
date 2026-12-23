// First launch asks the user's name (#1319): one optional field in the « Agent IA » step, saved
// with the other choices of the assistant.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Settings } from '../types';
import { createMockBackend } from '../mock';
import { seedAgents } from '../mock-data';
import { router } from '../router.svelte';
import { toasts } from '../ui.svelte';
import Onboarding from '../../routes/Onboarding.svelte';

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  detectAgents: vi.fn(),
  saveSettings: vi.fn(),
  completeOnboarding: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (k === 'listRepos' || k === 'refreshConnectors' ? [] : null)) }),
  openExternal: vi.fn(),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const settings = await createMockBackend().invoke<Settings>('get_settings');

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;
let stored: Settings;

async function settle() {
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const button = (name: string) => [...target.querySelectorAll<HTMLButtonElement>('main button')].find((b) => b.textContent?.trim() === name);
const heading = () => target.querySelector<HTMLElement>('main h1')?.textContent?.trim();
const field = () =>
  [...target.querySelectorAll<HTMLInputElement>('main input')].find((i) => [...(i.labels ?? [])].some((l) => l.textContent?.trim().startsWith('Votre nom')));

async function click(name: string) {
  const b = button(name);
  expect(b, `button ${name}`).toBeTruthy();
  b!.click();
  await settle();
}

async function type(value: string) {
  const input = field()!;
  input.value = value;
  input.dispatchEvent(new Event('input', { bubbles: true }));
  await settle();
}

async function open(name = '') {
  stored = structuredClone(settings);
  stored.profile.name = name;
  component = mount(Onboarding, { target });
  await settle();
  await click('Suivant');
  expect(heading()).toBe('Agent IA');
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  location.hash = '#/onboarding';
  router.route = { path: '/onboarding', parts: ['onboarding'], query: {} };
  toasts.list = [];
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.getSettings.mockImplementation(async () => structuredClone(stored));
  mocks.saveSettings.mockImplementation(async (s: Settings) => {
    stored = structuredClone(s);
    return s;
  });
  mocks.detectAgents.mockImplementation(async () => seedAgents());
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('the name in the first-launch assistant (#1319)', () => {
  it('asks for it once, optional, with the reason attached to the field', async () => {
    await open();
    const input = field()!;
    expect(input, 'the field « Votre nom »').toBeTruthy();
    expect(input.value).toBe('');
    expect(input.required).toBe(false);
    // Nothing is guessed from the computer's account, by the browser either.
    expect(input.getAttribute('autocomplete')).toBe('off');
    const hint = document.getElementById(input.getAttribute('aria-describedby')!)!;
    expect(hint.textContent).toBe('Facultatif. Votre agent IA le reçoit pour savoir qui vous êtes, et les fichiers .khairan que vous partagez le portent.');
  });

  it('left empty, goes on without an error or a warning', async () => {
    await open();
    await click('Suivant');
    expect(heading()).toBe('Dépôts lisibles');
    expect(stored.profile.name).toBe('');
    expect(toasts.list).toEqual([]);
  });

  it('saves what was typed, and keeps it when going back', async () => {
    await open();
    await type('Camille Durand');
    await click('Précédent');
    await click('Suivant');
    expect(field()!.value).toBe('Camille Durand');
    await click('Suivant');
    expect(stored.profile.name).toBe('Camille Durand');
    await click('Précédent');
    expect(field()!.value).toBe('Camille Durand');
  });

  it('keeps what was typed when the assistant is left', async () => {
    await open();
    await type('Camille Durand');
    await click('Passer l’assistant');
    expect(stored.profile.name).toBe('Camille Durand');
  });

  it('shows a name already saved', async () => {
    await open('Camille Durand');
    expect(field()!.value).toBe('Camille Durand');
  });

  it('asks for it without any agent too', async () => {
    mocks.detectAgents.mockImplementation(async () => seedAgents().map((a) => ({ ...a, installed: false })));
    await open('Camille Durand');
    expect(field()!.value).toBe('Camille Durand');
  });
});
