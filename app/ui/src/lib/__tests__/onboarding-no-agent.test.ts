// First launch without an AI agent (#1309): the « Agent IA » step says so and offers three ways
// forward, and the assistant does not end on « Khairan est prêt. » alone when no summary can be
// written.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentInfo, LocalDownload, LocalModelStatus, Settings } from '../types';
import { createMockBackend } from '../mock';
import { seedAgents } from '../mock-data';
import { router } from '../router.svelte';
import { runToastAction, toasts } from '../ui.svelte';
import Onboarding from '../../routes/Onboarding.svelte';

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  detectAgents: vi.fn(),
  listRepos: vi.fn(),
  saveSettings: vi.fn(),
  completeOnboarding: vi.fn(),
  refreshConnectors: vi.fn(),
  checkWakeWord: vi.fn(),
  localModelStatus: vi.fn(),
  downloadLocalModel: vi.fn(),
  deleteLocalModel: vi.fn(),
  openExternal: vi.fn(),
  events: new Map<string, (d: unknown) => void>(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  openExternal: mocks.openExternal,
  onEvent: (name: string, cb: (d: unknown) => void) => {
    mocks.events.set(name, cb);
    return () => mocks.events.delete(name);
  },
  onResync: () => () => {},
}));

const backend = createMockBackend();
const settings = await backend.invoke<Settings>('get_settings');
const status = await backend.invoke<LocalModelStatus>('local_model_status');

const none = () => seedAgents().map((a) => ({ ...a, installed: false, version: null, error: 'Introuvable dans le PATH' }));
const only = (id: string) => none().map((a) => (a.id === id ? { ...a, installed: true, version: '1.0', error: null } : a));
const downloading = (model: string): LocalDownload => ({ model, received: 1, total: 4, state: 'downloading', error: null });

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;
let saved: Settings[] = [];

async function settle() {
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const button = (name: string | RegExp) =>
  [...target.querySelectorAll<HTMLButtonElement>('main button')].find((b) =>
    typeof name === 'string' ? b.textContent?.trim() === name : name.test(b.textContent ?? ''),
  );
const text = () => target.querySelector('main')!.textContent!.replace(/\s+/g, ' ');
const heading = () => target.querySelector<HTMLElement>('main h1')?.textContent?.trim();

async function click(name: string | RegExp) {
  const b = button(name);
  expect(b, `button ${name}`).toBeTruthy();
  b!.click();
  await settle();
}

async function open() {
  component = mount(Onboarding, { target });
  await settle();
  await click('Suivant');
  expect(heading()).toBe('Agent IA');
}

async function finish() {
  for (let i = 0; i < 8 && !button('Terminer'); i++) await click('Suivant');
  await click('Terminer');
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  location.hash = '#/onboarding';
  router.route = { path: '/onboarding', parts: ['onboarding'], query: {} };
  toasts.list = [];
  saved = [];
  mocks.events.clear();
  for (const m of Object.values(mocks)) if (typeof m === 'function') m.mockReset();
  mocks.getSettings.mockImplementation(async () => structuredClone(settings));
  mocks.saveSettings.mockImplementation(async (s: Settings) => {
    saved.push(structuredClone(s));
    return s;
  });
  mocks.detectAgents.mockImplementation(async () => none());
  mocks.listRepos.mockResolvedValue([]);
  mocks.refreshConnectors.mockResolvedValue([]);
  mocks.checkWakeWord.mockResolvedValue({ errors: [], warnings: [] });
  mocks.localModelStatus.mockImplementation(async () => structuredClone(status));
  mocks.downloadLocalModel.mockImplementation(async (id: string) => ({ ...structuredClone(status), download: downloading(id) }));
  mocks.deleteLocalModel.mockImplementation(async () => structuredClone(status));
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('first launch without an agent (#1309)', () => {
  it('says so in plain words, offers three ways forward and no agent test', async () => {
    await open();
    expect(text()).toContain('aucun agent IA sur cet ordinateur');
    expect(text()).toContain('Claude ou ChatGPT dans le navigateur ne suffit pas');
    const titles = [...target.querySelectorAll('main h2')].map((h) => h.textContent?.trim());
    expect(titles).toEqual(['Installer un agent', 'Utiliser l’IA locale', 'Continuer sans IA']);
    expect(button('Tester l’agent')).toBeUndefined();
    expect(target.querySelector('main [role="radiogroup"]')).toBeNull();
    // Nothing is downloaded or chosen without a click.
    expect(mocks.downloadLocalModel).not.toHaveBeenCalled();
    expect(saved.at(-1)!.agent).toEqual(settings.agent);
  });

  it('opens the guide in the browser', async () => {
    await open();
    target.querySelector<HTMLAnchorElement>('main a[href*="khairan-app/khairan"]')!.click();
    expect(mocks.openExternal).toHaveBeenCalledWith(
      'https://github.com/khairan-app/khairan/blob/main/README.fr.md#jamais-utilisé-claude-code-ni-codex-',
    );
  });

  it('with one agent, the step is as before', async () => {
    mocks.detectAgents.mockImplementation(async () => only('codex'));
    await open();
    expect(target.querySelector('main [role="radiogroup"]')).not.toBeNull();
    expect(button('Tester l’agent')).toBeTruthy();
    expect(text()).not.toContain('Installer un agent');
  });

  it('waits for a slow detection instead of saying there is no agent', async () => {
    let answer: (a: AgentInfo[]) => void = () => {};
    mocks.detectAgents.mockImplementation(() => new Promise<AgentInfo[]>((r) => (answer = r)));
    await open();
    expect(text()).toContain('Détection des agents installés…');
    expect(text()).not.toContain('aucun agent IA');
    expect(button('Tester l’agent')).toBeUndefined();
    answer(only('claude-code'));
    await settle();
    expect(text()).not.toContain('Détection des agents installés…');
    expect(button('Tester l’agent')).toBeTruthy();
  });

  it('a failed detection is reported as an error, not as « no agent »', async () => {
    mocks.detectAgents.mockRejectedValue(new Error('détection impossible'));
    await open();
    expect(toasts.list.map((x) => [x.kind, x.text])).toContainEqual(['err', 'détection impossible']);
    expect(text()).not.toContain('aucun agent IA');
    expect(button('Tester l’agent')).toBeTruthy();
  });

  it('« Détecter à nouveau » shows the list once an agent is installed', async () => {
    await open();
    await click('Détecter à nouveau');
    expect(text()).toContain('Toujours aucun agent');
    mocks.detectAgents.mockImplementation(async () => only('claude-code'));
    await click('Détecter à nouveau');
    expect(target.querySelector('main [role="radiogroup"]')?.textContent).toContain('Claude Code');
    expect(button('Tester l’agent')).toBeTruthy();
    expect(document.activeElement?.tagName).toBe('H1');
  });

  it('a detection that fails again does not say « still none »', async () => {
    await open();
    mocks.detectAgents.mockRejectedValue(new Error('détection impossible'));
    await click('Détecter à nouveau');
    expect(text()).not.toContain('Toujours aucun agent');
    expect(toasts.list.at(-1)!.text).toBe('détection impossible');
  });

  it('does not offer again what is already chosen', async () => {
    mocks.getSettings.mockImplementation(async () => ({ ...structuredClone(settings), agent: { ...structuredClone(settings.agent), provider: 'local' } }));
    mocks.localModelStatus.mockImplementation(async () => ({ ...structuredClone(status), active: 'moyen-8b', models: status.models.map((m) => ({ ...m, installed: m.id === 'moyen-8b' })) }));
    await open();
    expect(text()).toContain('Modèle équilibré 8B');
    expect(text()).toContain('L’IA locale rédigera vos comptes rendus.');
    expect(button(/Utiliser pour les comptes rendus/)).toBeUndefined();
  });

  it('suggests the tested model, as Settings does, with its size, memory need and time', async () => {
    await open();
    expect(text()).toContain('Petit modèle 3B');
    expect(text()).toContain('2,1 Go à télécharger');
    expect(text()).toContain('8 Go de mémoire');
    expect(text()).toContain('Environ 2 min par réunion de 45 min.');
    expect(text()).not.toContain('Modèle équilibré 8B');
  });

  it('suggests the best model this computer can run when it cannot run the default one', async () => {
    mocks.localModelStatus.mockImplementation(async () => ({
      ...structuredClone(status),
      recommended: 'petit-3b',
      models: status.models.map((m) => (m.size_class === 'fast' ? m : { ...m, verdict: 'insufficient' as const })),
    }));
    await open();
    expect(text()).toContain('Petit modèle 3B');
    expect(text()).not.toContain('Modèle équilibré 8B');
  });

  it('suggests the model the core recommends, as Settings does', async () => {
    mocks.localModelStatus.mockImplementation(async () => ({ ...structuredClone(status), active: 'autre-4b', recommended: 'autre-4b' }));
    await open();
    expect(text()).toContain('Autre modèle 4B');
  });

  it('with no usable choice, takes the recommended model rather than ranking them itself', async () => {
    // Nothing chosen and the default does not fit: it stays `active` only while downloaded.
    mocks.localModelStatus.mockImplementation(async () => ({
      ...structuredClone(status),
      recommended: 'autre-4b',
      models: status.models.map((m) => (m.id === status.active ? { ...m, verdict: 'insufficient' as const } : m)),
    }));
    await open();
    expect(text()).toContain('Autre modèle 4B');
  });

  it('offers no download when this computer can run no model', async () => {
    mocks.localModelStatus.mockImplementation(async () => ({
      ...structuredClone(status),
      recommended: null,
      models: status.models.map((m) => ({ ...m, verdict: 'insufficient' as const })),
    }));
    await open();
    expect(text()).toContain('Aucun modèle ne peut tourner sur cet ordinateur');
    expect(button(/Télécharger/)).toBeUndefined();
  });

  it('downloads on a click only, shows progress, and « Annuler » puts the settings back', async () => {
    await open();
    await click(/Télécharger et utiliser/);
    expect(mocks.downloadLocalModel).toHaveBeenCalledWith('petit-3b');
    expect(saved.at(-1)!.agent.local_model).toBe('petit-3b');
    expect(saved.at(-1)!.agent.tiers.summary.agent).toBe('local');
    // The default agent stays: the local AI only writes summaries.
    expect(saved.at(-1)!.agent.provider).toBe(settings.agent.provider);

    mocks.events.get('steno://local-model')!({ ...downloading('petit-3b'), received: 2 });
    await settle();
    expect(target.querySelector('main progress')).not.toBeNull();
    expect(text()).toContain('50 %');
    expect(text()).toContain('Réglages → Agent IA → IA locale');

    await click('Annuler');
    expect(mocks.deleteLocalModel).toHaveBeenCalledWith('petit-3b');
    expect(saved.at(-1)!.agent).toEqual(settings.agent);
    expect(button(/Télécharger et utiliser/)).toBeTruthy();
  });

  it('a download that goes on is still there when the step is shown again, and is not stopped', async () => {
    mocks.localModelStatus.mockImplementation(async () => ({ ...structuredClone(status), download: downloading('moyen-8b') }));
    await open();
    await click('Précédent');
    await click('Suivant');
    expect(target.querySelector('main progress')).not.toBeNull();
    await finish();
    expect(mocks.deleteLocalModel).not.toHaveBeenCalled();
  });

  it('« Continuer sans IA » goes on to the next step without changing the choice', async () => {
    await open();
    await click('Continuer sans IA');
    expect(heading()).toBe('Dépôts lisibles');
    expect(saved.at(-1)!.agent).toEqual(settings.agent);
  });
});

describe('« Connecteurs » without an agent (#1309)', () => {
  const sentence = 'Les connecteurs viennent de votre agent IA. Sans agent, il n’y a rien à régler ici.';

  it('asks for no connector and offers no refresh', async () => {
    await open();
    await click('Suivant');
    await click('Suivant');
    expect(heading()).toBe('Connecteurs');
    expect(mocks.refreshConnectors).not.toHaveBeenCalled();
    expect(text()).toContain(sentence);
    expect(text()).not.toContain('Aucun connecteur activable.');
    expect(button('Rafraîchir')).toBeUndefined();
    expect(toasts.list).toEqual([]);
  });

  it('asks once when an agent was found since', async () => {
    await open();
    await click('Suivant');
    await click('Suivant');
    await click('Précédent');
    await click('Précédent');
    mocks.detectAgents.mockImplementation(async () => only('claude-code'));
    await click('Détecter à nouveau');
    await click('Suivant');
    await click('Suivant');
    expect(heading()).toBe('Connecteurs');
    expect(text()).not.toContain(sentence);
    await click('Précédent');
    await click('Suivant');
    expect(mocks.refreshConnectors).toHaveBeenCalledTimes(1);
  });

  it.each([
    ['still runs', () => new Promise<AgentInfo[]>(() => {})],
    ['has failed', () => Promise.reject(new Error('détection impossible'))],
  ])('asks as before while the detection %s', async (_, detection) => {
    mocks.detectAgents.mockImplementation(detection);
    await open();
    await click('Suivant');
    await click('Suivant');
    expect(mocks.refreshConnectors).toHaveBeenCalledTimes(1);
    expect(text()).not.toContain(sentence);
  });
});

describe('end of the assistant (#1309)', () => {
  it('says that summaries need an agent or the local AI, with the way to Settings', async () => {
    await open();
    await finish();
    expect(toasts.list).toHaveLength(1);
    expect(toasts.list[0].text).toContain('agent IA ou l’IA locale');
    expect(toasts.list[0].action?.label).toBe('Ouvrir les Réglages');
    runToastAction(toasts.list[0].id);
    expect(location.hash).toBe('#/settings?section=agent');
  });

  it('only says « Khairan est prêt. » when the summary’s agent is installed', async () => {
    mocks.detectAgents.mockImplementation(async () => only('claude-code'));
    await open();
    await finish();
    expect(toasts.list.map((x) => x.text)).toEqual(['Khairan est prêt.']);
  });

  it('says the local AI will write them once its model is downloaded', async () => {
    await open();
    await click(/Télécharger et utiliser/);
    mocks.localModelStatus.mockImplementation(async () => ({ ...structuredClone(status), download: downloading('petit-3b') }));
    await finish();
    expect(toasts.list[0].text).toContain('une fois le modèle téléchargé');
  });
});
