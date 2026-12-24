import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Settings } from '../types';
import { defaultSettings } from '../mock-data';
import { navigate, router } from '../router.svelte';
import { dialogs, toasts } from '../ui.svelte';
import SettingsScreen from '../../routes/Settings.svelte';
import Dialogs from '../components/Dialogs.svelte';

// Leaving the Settings screen saves what is pending; only what cannot be saved is asked about,
// so that nothing typed is ever lost (#470, #1268).

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  saveSettings: vi.fn(),
  setUnsavedChanges: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing (lists are empty): the screen stays mounted here once the
  // route has left Settings, and shows its first section.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(list|detect)/.test(k) ? [] : null)) }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: () => {},
}));

let components: ReturnType<typeof mount>[] = [];
let target: HTMLElement;
let screen: ReturnType<typeof mount> | null = null;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 2));
    flushSync();
  }
  await tick();
}

const input = (id: string) => target.querySelector<HTMLInputElement>(`#${id}`)!;
async function type(id: string, value: string) {
  input(id).focus();
  input(id).value = value;
  input(id).dispatchEvent(new Event('input', { bubbles: true }));
  await settle();
}
const dialog = () => target.querySelector<HTMLDialogElement>('dialog[open]');
const dialogButton = (label: string) => [...(dialog()?.querySelectorAll('button') ?? [])].find((b) => b.textContent?.trim() === label);
async function answer(label: string) {
  dialogButton(label)!.click();
  await settle();
}

let stored: Settings;

beforeEach(async () => {
  target = document.createElement('div');
  document.body.appendChild(target);
  // jsdom has no modal dialogs.
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  navigate('/settings?section=profile', { replace: true });
  stored = defaultSettings();
  mocks.getSettings.mockReset().mockImplementation(async () => structuredClone(stored));
  mocks.saveSettings.mockReset().mockImplementation(async (s: Settings) => {
    stored = structuredClone(s);
    return structuredClone(stored);
  });
  mocks.setUnsavedChanges.mockReset().mockResolvedValue(null);
  toasts.list = [];
  dialogs.current = null;
  components.push(mount(Dialogs, { target }));
  screen = mount(SettingsScreen, { target });
  await settle();
});

afterEach(async () => {
  if (screen) await unmount(screen);
  screen = null;
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
});

describe('leaving the Settings screen', () => {
  const role = 'Développeuse front-end';
  const failing = () => mocks.saveSettings.mockRejectedValue(new Error('Disque plein'));

  it('leaves without asking when nothing was changed', async () => {
    navigate('/meetings');
    await settle();
    expect(router.route.path).toBe('/meetings');
    expect(dialog()).toBeNull();
    expect(mocks.saveSettings).not.toHaveBeenCalled();
  });

  it('moves between Settings sections without asking, saving on the way', async () => {
    await type('p-role', role);
    navigate('/settings?section=privacy');
    await settle();
    expect(router.route.query.section).toBe('privacy');
    expect(dialog()).toBeNull();
    expect(stored.profile.role).toBe(role);
  });

  it('saves what is being typed, then leaves without asking', async () => {
    await type('p-role', role);
    navigate('/meetings/abc');
    await settle();
    expect(dialog()).toBeNull();
    expect(router.route.path).toBe('/meetings/abc');
    expect(stored.profile.role).toBe(role);
  });

  it('waits for the save in flight instead of asking', async () => {
    let answerSave = () => {};
    mocks.saveSettings.mockImplementation(
      (s: Settings) => new Promise<Settings>((resolve) => (answerSave = () => resolve(structuredClone((stored = structuredClone(s)))))),
    );
    await type('p-role', role);
    navigate('/meetings');
    await settle();
    expect(router.route.path).toBe('/settings');
    answerSave();
    await settle();
    expect(dialog()).toBeNull();
    expect(router.route.path).toBe('/meetings');
    expect(stored.profile.role).toBe(role);
  });

  it('stays on the screen when saving fails and the user goes back to the value', async () => {
    failing();
    await type('p-role', role);
    navigate('/meetings');
    await settle();
    expect(dialog()?.textContent).toContain('Cette valeur n’est pas enregistrée');
    expect(dialog()?.textContent).toContain('Disque plein');
    await answer('Annuler');
    expect(router.route.path).toBe('/settings');
    expect(location.hash).toBe('#/settings?section=profile');
    expect(input('p-role').value).toBe(role);
  });

  it('asks on a link or Back too (hash change), showing Settings in the address meanwhile', async () => {
    failing();
    await type('p-role', role);
    location.hash = '#/actions';
    await settle();
    expect(dialog()?.textContent).toContain('Cette valeur n’est pas enregistrée');
    expect(router.route.path).toBe('/settings');
    expect(location.hash).toBe('#/settings?section=profile');

    await answer('Abandonner la valeur');
    expect(router.route.path).toBe('/actions');
    expect(location.hash).toBe('#/actions');
  });

  it('goes where the latest navigation asked while the question was open', async () => {
    failing();
    await type('p-role', role);
    navigate('/meetings');
    await settle();
    navigate('/projects');
    await settle();
    await answer('Abandonner la valeur');
    expect(router.route.path).toBe('/projects');
  });

  it('asks the browser to confirm closing the page only while something is not saved', async () => {
    const close = () => {
      const e = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(close()).toBe(false);
    failing();
    await type('p-role', role);
    expect(close()).toBe(true);
  });

  it('no longer guards navigation once the screen is gone', async () => {
    failing();
    await type('p-role', role);
    await unmount(screen!);
    screen = null;
    navigate('/meetings');
    await settle();
    expect(router.route.path).toBe('/meetings');
    expect(dialog()).toBeNull();
  });
});

// Closing the window only hides it: the app keeps a hidden window with unsaved changes (#889).
describe('telling the app about unsaved changes', () => {
  const told = () => mocks.setUnsavedChanges.mock.calls.map(([on]) => on);

  it('says nothing while nothing was changed', () => {
    expect(told()).toEqual([]);
  });

  it('on the first key, then off once saved', async () => {
    await type('p-role', 'Développeuse');
    await type('p-role', 'Développeuse front-end');
    expect(told()).toEqual([true]);
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', metaKey: true }));
    await settle();
    expect(told()).toEqual([true, false]);
  });

  it('off when the value that could not be saved is dropped', async () => {
    mocks.saveSettings.mockRejectedValue(new Error('Disque plein'));
    await type('p-role', 'Développeuse');
    navigate('/meetings');
    await settle();
    await answer('Abandonner la valeur');
    await unmount(screen!);
    screen = null;
    expect(told()).toEqual([true, false]);
  });
});
