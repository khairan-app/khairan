// First launch in three steps (#1318): what only speaks to developers (code folders, connectors,
// check against the code) sits behind one optional entry after them, offered only when an agent
// that can read code may be there.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentInfo, Repo, Settings } from '../types';
import { createMockBackend } from '../mock';
import { seedAgents } from '../mock-data';
import { router } from '../router.svelte';
import Onboarding from '../../routes/Onboarding.svelte';

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  detectAgents: vi.fn(),
  listRepos: vi.fn(),
  pickFolder: vi.fn(),
  addRepo: vi.fn(),
  saveSettings: vi.fn(),
  completeOnboarding: vi.fn(),
  refreshConnectors: vi.fn(),
  checkWakeWord: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const settings = await createMockBackend().invoke<Settings>('get_settings');
const ENTRY = 'Relier Khairan à votre code et à vos outils';
const none = () => seedAgents().map((a) => ({ ...a, installed: false, version: null, error: 'Introuvable dans le PATH' }));
const folder: Repo = { id: 9, path: '/home/demo/code/atelier', label: 'atelier', use_live: true, use_correlation: true, exclude_globs: '' };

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
const subheadings = () => [...target.querySelectorAll('main h2')].map((h) => h.textContent?.trim());
const rail = () => [...target.querySelectorAll('.steps li')].map((li) => li.textContent!.replace(/\s+/g, ' ').trim());
const railEntry = () => [...target.querySelectorAll<HTMLButtonElement>('.steps button')].find((b) => b.textContent?.includes(ENTRY));
const position = () => target.querySelector('[role="progressbar"]')!;

async function click(name: string) {
  const b = button(name);
  expect(b, `button ${name}`).toBeTruthy();
  b!.click();
  await settle();
}

async function open() {
  component = mount(Onboarding, { target });
  await settle();
}

async function toWakeWord() {
  await click('Suivant');
  await click('Suivant');
  expect(heading()).toBe('Mot d’appel');
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  location.hash = '#/onboarding';
  router.route = { path: '/onboarding', parts: ['onboarding'], query: {} };
  stored = structuredClone(settings);
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.getSettings.mockImplementation(async () => structuredClone(stored));
  mocks.saveSettings.mockImplementation(async (s: Settings) => {
    stored = structuredClone(s);
    return s;
  });
  mocks.detectAgents.mockImplementation(async () => seedAgents());
  mocks.listRepos.mockResolvedValue([]);
  mocks.pickFolder.mockResolvedValue(folder.path);
  mocks.addRepo.mockResolvedValue({ ...folder });
  mocks.refreshConnectors.mockResolvedValue([]);
  mocks.checkWakeWord.mockResolvedValue({ errors: [], warnings: [] });
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('first launch in three steps (#1318)', () => {
  it('« Terminer » is on the third step, and the entry stays optional', async () => {
    await open();
    expect(position().getAttribute('aria-valuemax')).toBe('3');
    expect(target.querySelector('main .label')?.textContent).toBe('Étape 1 sur 3');
    expect(rail()).toHaveLength(4);
    expect(rail()[3]).toContain(ENTRY);
    expect(rail()[3]).toContain('Facultatif');
    expect(rail()[3]).not.toMatch(/\d/);
    await toWakeWord();
    expect(button('Suivant')).toBeUndefined();
    expect(button(ENTRY)).toBeTruthy();
    expect(button('Terminer')!.classList).toContain('primary');
    await click('Terminer');
    expect(mocks.completeOnboarding).toHaveBeenCalledTimes(1);
    // Never opened: today's defaults, and the agent's command was not run for the connectors.
    expect(stored.correlation.mode).toBe(settings.correlation.mode);
    expect(mocks.addRepo).not.toHaveBeenCalled();
    expect(mocks.refreshConnectors).not.toHaveBeenCalled();
  });

  it('the entry opens one page with the three parts, and « Terminer » finishes', async () => {
    await open();
    await toWakeWord();
    expect(mocks.refreshConnectors).not.toHaveBeenCalled();
    await click(ENTRY);
    expect(heading()).toBe(ENTRY);
    expect(document.activeElement).toBe(target.querySelector('main h1'));
    expect(subheadings()).toEqual(['Dépôts lisibles', 'Connecteurs', 'Vérification avec le code et les outils']);
    expect(target.querySelector('main .label')?.textContent).toBe('Facultatif');
    expect(position().getAttribute('aria-valuenow')).toBe('3');
    expect(railEntry()!.getAttribute('aria-current')).toBe('step');
    expect(mocks.refreshConnectors).toHaveBeenCalledTimes(1);
    expect(target.querySelector('main')!.textContent).toContain('Aucun connecteur activable.');
    await click('Ajouter un dossier…');
    target.querySelector<HTMLInputElement>('input[name="ob-corr"][value="auto"]')!.click();
    await click('Terminer');
    expect(mocks.addRepo).toHaveBeenCalledWith(folder.path);
    expect(stored.correlation.mode).toBe('auto');
    expect(mocks.completeOnboarding).toHaveBeenCalledTimes(1);
  });

  it('keeps the choices through « Précédent » and « Passer l’assistant »', async () => {
    await open();
    await toWakeWord();
    await click(ENTRY);
    await click('Ajouter un dossier…');
    target.querySelector<HTMLInputElement>('input[name="ob-corr"][value="off"]')!.click();
    await click('Précédent');
    expect(heading()).toBe('Mot d’appel');
    await click(ENTRY);
    expect(target.querySelector('.repos')?.textContent).toContain('atelier');
    expect(target.querySelector<HTMLInputElement>('input[name="ob-corr"]:checked')!.value).toBe('off');
    expect(mocks.refreshConnectors).toHaveBeenCalledTimes(1);
    await click('Passer l’assistant');
    expect(stored.correlation.mode).toBe('off');
  });

  it('the rail opens it from the last step, not before', async () => {
    await open();
    expect(railEntry()!.disabled).toBe(true);
    await toWakeWord();
    expect(railEntry()!.disabled).toBe(false);
    railEntry()!.click();
    await settle();
    expect(heading()).toBe(ENTRY);
  });

  it('is not shown without any agent, and comes back once one is detected', async () => {
    mocks.detectAgents.mockImplementation(async () => none());
    await open();
    expect(rail()).toHaveLength(3);
    await click('Suivant');
    await click('Continuer sans IA');
    expect(heading()).toBe('Mot d’appel');
    expect(button(ENTRY)).toBeUndefined();
    expect(button('Terminer')).toBeTruthy();
    await click('Précédent');
    mocks.detectAgents.mockImplementation(async () => seedAgents());
    await click('Détecter à nouveau');
    expect(rail()).toHaveLength(4);
    await click('Suivant');
    expect(button(ENTRY)).toBeTruthy();
    expect(mocks.refreshConnectors).not.toHaveBeenCalled();
  });

  it('is not shown with the local AI alone for everything, and follows a change of agent', async () => {
    mocks.detectAgents.mockImplementation(async () =>
      seedAgents().map((a) => (a.id === 'local' ? { ...a, installed: true, error: null } : a)),
    );
    await open();
    await click('Suivant');
    const pick = async (id: string) => {
      target.querySelector<HTMLInputElement>(`input[name="ob-agent"][value="${id}"]`)!.click();
      await settle();
    };
    await pick('local');
    expect(rail()).toHaveLength(3);
    await click('Suivant');
    expect(button(ENTRY)).toBeUndefined();
    await click('Précédent');
    await pick('claude-code');
    expect(rail()).toHaveLength(4);
  });

  it('is shown when the local AI only writes the summaries', async () => {
    stored.agent.tiers.summary = { agent: 'local', model: '', effort: '' };
    await open();
    expect(rail()).toHaveLength(4);
  });

  it.each([
    ['still runs', () => new Promise<AgentInfo[]>(() => {})],
    ['has failed', () => Promise.reject(new Error('détection impossible'))],
  ])('is shown while the detection %s', async (_, detection) => {
    mocks.detectAgents.mockImplementation(detection);
    await open();
    await toWakeWord();
    expect(button(ENTRY)).toBeTruthy();
    expect(rail()).toHaveLength(4);
  });

  it('a page already open stays when the detection then finds no agent', async () => {
    let answer: (a: AgentInfo[]) => void = () => {};
    mocks.detectAgents.mockImplementation(() => new Promise<AgentInfo[]>((r) => (answer = r)));
    await open();
    await toWakeWord();
    await click(ENTRY);
    answer(none());
    await settle();
    expect(heading()).toBe(ENTRY);
    // The connectors part says why it has nothing to set (#1309).
    expect(target.querySelector('main')!.textContent).toContain('Les connecteurs viennent de votre agent IA.');
    expect(railEntry()!.getAttribute('aria-current')).toBe('step');
    await click('Précédent');
    expect(button(ENTRY)).toBeUndefined();
    expect(rail()).toHaveLength(3);
  });
});
