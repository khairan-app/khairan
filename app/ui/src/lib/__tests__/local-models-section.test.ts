// Settings → AI agent → Local AI (#1321): the model recommended for this computer comes first,
// the others follow, and the measured score is said in plain words.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { LocalModelStatus, Settings } from '../types';
import { createMockBackend } from '../mock';
import LocalModelsSection from '../../routes/settings/LocalModelsSection.svelte';

const mocks = vi.hoisted(() => ({ localModelStatus: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const backend = createMockBackend();
const settings = await backend.invoke<Settings>('get_settings');
const status = await backend.invoke<LocalModelStatus>('local_model_status');

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function open(change: Partial<LocalModelStatus> = {}, chosen = '') {
  mocks.localModelStatus.mockImplementation(async () => ({ ...structuredClone(status), ...change }));
  const s = structuredClone(settings);
  s.agent.local_model = chosen;
  component = mount(LocalModelsSection, { target, props: { settings: s } });
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const text = (el: Element | null) => (el?.textContent ?? '').replace(/\s+/g, ' ').trim();
const card = (id: string) => target.querySelector(`[data-model="${id}"]`);
/** Cards and headings, in the order shown. */
const layout = () =>
  [...target.querySelectorAll('[role="radiogroup"] :is([data-model], h3, h4)')].map((e) => e.getAttribute('data-model') ?? `# ${text(e)}`);

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('Local AI: which model to take (#1321)', () => {
  it('shows the recommended model first, the others under « Autres modèles » by family', async () => {
    await open();
    expect(layout()).toEqual(['petit-3b', '# Autres modèles', '# Famille A', 'moyen-8b', 'grand-14b', '# Famille B', 'autre-4b']);
    expect(text(card('petit-3b'))).toContain('Conseillé pour cet ordinateur');
    expect(text(card('petit-3b'))).toContain('Testé par Khairan, et la mémoire suffit : il lui faut 8 Go, cet ordinateur en a 16.');
    expect(target.textContent!.match(/Conseillé pour cet ordinateur/g)).toHaveLength(1);
  });

  it('follows the core’s recommendation, without moving the user’s choice', async () => {
    await open({ recommended: 'moyen-8b' }, 'autre-4b');
    expect(layout()[0]).toBe('moyen-8b');
    expect(layout().filter((x) => x === '# Famille A')).toHaveLength(1);
    expect(target.querySelector<HTMLInputElement>('input[name="local-model"]:checked')!.value).toBe('autre-4b');
  });

  it('does not say a model is tested when it is not, or did not pass', async () => {
    await open({ recommended: 'moyen-8b' });
    expect(text(card('moyen-8b'))).toContain('Il lui faut 12 Go de mémoire, cet ordinateur en a 16.');
    expect(text(card('moyen-8b'))).not.toContain('Testé par Khairan');
    await unmount(component!);
    const quality = { score: 40, passed: false, minutes: null, measured_on: 'exemple' };
    await open({ recommended: 'moyen-8b', models: status.models.map((m) => (m.id === 'moyen-8b' ? { ...m, quality } : m)) });
    expect(text(card('moyen-8b'))).not.toContain('Testé par Khairan');
  });

  it('does not claim a memory size it does not know', async () => {
    const machine = { ...status.machine, ram_gb: null };
    await open({ machine });
    expect(text(card('petit-3b'))).toContain('Testé par Khairan. Mémoire de cet ordinateur inconnue.');
    await unmount(component!);
    await open({ machine, recommended: 'moyen-8b' });
    expect(text(card('moyen-8b'))).toContain('Mémoire de cet ordinateur inconnue : c’est le modèle par défaut du catalogue.');
  });

  it('recommends nothing when no model can run', async () => {
    await open({ recommended: null });
    expect(target.textContent).not.toContain('Conseillé pour cet ordinateur');
    expect(target.textContent).not.toContain('Autres modèles');
    expect(layout()).toEqual(['# Famille A', 'petit-3b', 'moyen-8b', 'grand-14b', '# Famille B', 'autre-4b']);
  });

  it('says what was measured, on what, and that the others are not tested yet', async () => {
    const quality = { score: 79.2, passed: true, minutes: 0.8, measured_on: 'Machine d’essai' };
    await open({ models: status.models.map((m) => ({ ...m, quality: m.id === 'moyen-8b' ? quality : null })) });
    expect(text(card('moyen-8b'))).toContain('Note à l’essai : 79,2/100 (compte rendu d’une réunion fictive de 45 min, en français, comparé au résultat attendu).');
    expect(text(card('moyen-8b'))).toContain('Mesure : Machine d’essai, compte rendu écrit en 0,8 min.');
    expect(text(card('petit-3b'))).toContain('Khairan n’a pas encore testé ce modèle.');
    expect(target.textContent).not.toContain('Qualité non mesurée');
  });
});
