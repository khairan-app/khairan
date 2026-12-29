// Settings › « Synchronisation »: when the code that links another device is asked for, replaced and
// cancelled, its drawing for a phone, what is said of the firewall on Windows, what the deletion guard
// holds, one by one, and what each answer sends.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeviceSyncAddress, DeviceSyncCodeState, DeviceSyncDevice, DeviceSyncHeldItem, DeviceSyncStatus } from '../types';

const mocks = vi.hoisted(() => ({
  deviceSyncStatus: vi.fn(),
  deviceSyncNewCode: vi.fn(),
  deviceSyncCancelCode: vi.fn(),
  deviceSyncAnswerDeletions: vi.fn(),
  deviceSyncHeldItems: vi.fn(),
}));
const system = vi.hoisted(() => ({ isWindows: false }));
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get isWindows() {
    return system.isWindows;
  },
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
}));

import { putDeviceSync } from '../deviceSync.svelte';
import { dialogs, toasts } from '../ui.svelte';
import SyncCode from '../../routes/settings/SyncCode.svelte';
import SyncSection from '../../routes/settings/SyncSection.svelte';

const WIFI: DeviceSyncAddress = { kind: 'wifi', value: '192.168.1.24' };
const TAILSCALE: DeviceSyncAddress = { kind: 'tailscale', value: '100.101.102.103' };
const OFFICE: DeviceSyncDevice = { id: 'bureau', name: 'Ordinateur du bureau', type: 'computer', state: 'never', via: null, last_at: null, error: null, version: 'same', answers: true, silent: false, ai: { report: [], question: [] } };

let target: HTMLElement;
let component: ReturnType<typeof mount> | null = null;
let codes = 0;
const written = vi.fn();
const onlinked = vi.fn();
const onclose = vi.fn();

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  codes = 0;
  system.isWindows = false;
  toasts.list = [];
  dialogs.current = null;
  for (const f of [...Object.values(mocks), written, onlinked, onclose]) f.mockReset();
  mocks.deviceSyncNewCode.mockImplementation(async () => made(++codes));
  mocks.deviceSyncCancelCode.mockResolvedValue(null);
  written.mockResolvedValue(undefined);
  Object.defineProperty(navigator, 'clipboard', { value: { writeText: written }, configurable: true });
});
afterEach(async () => {
  await leave();
  target.remove();
});

const made = (n: number) => ({ code: `khairan://link#${n}`, qr: { size: 21, path: 'M0 0h7v1h-7z' }, expires_at: new Date(Date.now() + 600_000).toISOString() });
async function settle() {
  for (let i = 0; i < 4; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function leave() {
  if (component) await unmount(component);
  component = null;
  await settle();
}
/** The panel, with its props as the page gives them: a status announced replaces the lists. */
async function open(addresses: DeviceSyncAddress[] = [WIFI, TAILSCALE], { space = false, told = null as DeviceSyncCodeState | null } = {}) {
  const props = $state({ addresses, space, told, devices: [] as DeviceSyncDevice[], onlinked, onclose });
  component = mount(SyncCode, { target, props });
  await settle();
  return props;
}
/** What the core says became of the code. */
async function tell(props: { told: DeviceSyncCodeState | null }, told: DeviceSyncCodeState | null) {
  props.told = told;
  await settle();
}
const button = (name: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)!;
const boxes = () => [...target.querySelectorAll<HTMLInputElement>('fieldset input')];
const asked = () => mocks.deviceSyncNewCode.mock.calls.map(([ways]) => ways);

describe('the code that links another device', () => {
  it('carries every address at first, and is cancelled when it goes away', async () => {
    await open();
    expect(asked()).toEqual([{ wifi: true, tailscale: true }]);
    button('Copier le code').click();
    await settle();
    expect(written).toHaveBeenCalledExactlyOnceWith('khairan://link#1');
    expect(mocks.deviceSyncCancelCode).not.toHaveBeenCalled();
    await leave();
    expect(mocks.deviceSyncCancelCode).toHaveBeenCalledTimes(1);
  });

  it('is written in full above its button, until it is over', async () => {
    const props = await open();
    const written = () => target.querySelector('[data-code]')?.textContent;
    expect(written()).toBe('khairan://link#1');
    // Another address: the code shown is the one that works.
    boxes()[0].click();
    await settle();
    expect(written()).toBe('khairan://link#2');
    await tell(props, { state: 'shown' });
    await tell(props, { state: 'over' });
    expect(written()).toBe('');
    button('Nouveau code').click();
    await settle();
    expect(written()).toBe('khairan://link#3');
  });

  it('is asked for again when a box changes, and says so when the one copied is replaced', async () => {
    await open();
    boxes()[0].click();
    await settle();
    expect(asked()).toEqual([{ wifi: true, tailscale: true }, { wifi: false, tailscale: true }]);
    // The only one left stays ticked.
    expect(boxes().map((b) => [b.checked, b.disabled])).toEqual([[false, false], [true, true]]);
    expect(target.textContent).not.toContain('Le code a changé');

    button('Copier le code').click();
    await settle();
    boxes()[0].click();
    await settle();
    expect(asked()).toHaveLength(3);
    expect(target.querySelector('[role="status"]')?.textContent).toBe('Le code a changé : copiez-le à nouveau.');
    button('Copier le code').click();
    await settle();
    expect(written).toHaveBeenLastCalledWith('khairan://link#3');
    expect(target.textContent).not.toContain('Le code a changé');
  });

  it('follows the computer’s addresses, and is left alone by a status that gives the same', async () => {
    const props = await open();
    props.addresses = [{ ...WIFI }, { ...TAILSCALE }];
    await settle();
    expect(asked()).toHaveLength(1);
    // Tailscale stopped.
    props.addresses = [WIFI];
    await settle();
    expect(asked().at(-1)).toEqual({ wifi: true, tailscale: false });
    // Another network.
    props.addresses = [{ kind: 'wifi', value: '10.0.0.7' }];
    await settle();
    expect(asked()).toHaveLength(3);
    props.addresses = [];
    await settle();
    expect(asked()).toHaveLength(3);
    expect(target.textContent).toContain('Cet ordinateur n’est relié à aucun réseau.');
    expect(button('Copier le code')).toBeUndefined();
  });

  it('is the last one asked for, whatever the time each one takes', async () => {
    let answer = () => {};
    mocks.deviceSyncNewCode.mockImplementationOnce(() => new Promise((r) => (answer = () => r(made(++codes)))));
    await open();
    // Nothing to copy yet.
    button('Copier le code').click();
    expect(button('Copier le code').getAttribute('aria-disabled')).toBe('true');
    boxes()[1].click();
    await settle();
    answer();
    await settle();
    button('Copier le code').click();
    await settle();
    expect(written).toHaveBeenCalledExactlyOnceWith('khairan://link#2');
  });

  it('says why none could be made, and tries again with the same button', async () => {
    mocks.deviceSyncNewCode.mockRejectedValueOnce('Aucune adresse à donner.');
    await open();
    expect(target.querySelector('[role="alert"]')?.textContent).toBe('Aucune adresse à donner.');
    const main = button('Réessayer');
    main.focus();
    main.click();
    await settle();
    expect(target.querySelector('[role="alert"]')).toBeNull();
    expect(main.textContent?.trim()).toBe('Copier le code');
    expect(document.activeElement).toBe(main);
  });

  it('is used once the state says so, with the device it linked', async () => {
    const props = await open();
    await tell(props, { state: 'shown' });
    // Another device of the group was heard of meanwhile: not by this code.
    props.devices = [{ ...OFFICE, id: 'autre' }];
    await settle();
    expect(onlinked).not.toHaveBeenCalled();
    props.devices = [...props.devices, OFFICE];
    await tell(props, { state: 'used', device: OFFICE.id });
    expect(onlinked).toHaveBeenCalledExactlyOnceWith(OFFICE);
    // Its state changes, nothing more to say.
    props.devices = [{ ...OFFICE, state: 'syncing' }];
    await settle();
    expect(onlinked).toHaveBeenCalledTimes(1);
  });

  it('is over before its time when the state says so, until another one is made', async () => {
    const props = await open();
    const over = () => target.textContent!.includes('Ce code n’est plus valable.');
    for (const gone of [{ state: 'over' } as const, null]) {
      await tell(props, { state: 'shown' });
      expect(over()).toBe(false);
      await tell(props, gone);
      expect(over()).toBe(true);
      button('Nouveau code').click();
      await settle();
      // The state is still about the one before.
      expect(over()).toBe(false);
    }
    expect(asked()).toHaveLength(3);
    expect(onlinked).not.toHaveBeenCalled();
  });

  it('is not taken for the one before, whose end the state still tells', async () => {
    const props = await open([WIFI], { told: { state: 'used', device: OFFICE.id } });
    expect(onlinked).not.toHaveBeenCalled();
    expect(button('Copier le code')).toBeDefined();
    await tell(props, { state: 'shown' });
    await tell(props, { state: 'used', device: 'inconnu' });
    // The devices were not told yet: linked all the same.
    expect(onlinked).toHaveBeenCalledExactlyOnceWith(undefined);
  });

  it('has no address through the online space alone, and says what to do there', async () => {
    const props = await open([], { space: true });
    expect(asked()).toEqual([{ wifi: false, tailscale: false }]);
    expect(boxes()).toHaveLength(0);
    expect(target.textContent).toContain('Dans « Par votre espace en ligne », choisissez le même dossier.');
    expect(target.textContent).not.toContain('En direct entre vos appareils');
    expect(button('Copier le code')).toBeDefined();
    // The direct way comes back: a code with its address.
    props.addresses = [WIFI];
    await settle();
    expect(asked().at(-1)).toEqual({ wifi: true, tailscale: false });
    expect(target.textContent).toContain('Jamais sur le même réseau ?');
  });
});

describe('the phone’s part', () => {
  it('shows its steps and the QR code, with the margin a reader needs', async () => {
    await open();
    // The phone may have been used alone for a while: the button is not on its first page any more.
    expect(target.textContent).toContain('Ouvrez Khairan, puis touchez « Relier à un ordinateur ». Ce bouton est aussi dans Réglages › Synchronisation.');
    // A phone whose camera does not read it: the code itself is next to the drawing.
    expect(target.textContent).toContain('S’il n’est pas lu, envoyez-vous le code et touchez « Coller un code ».');
    expect(target.querySelector('[data-code]')?.textContent).toBe('khairan://link#1');
    const qr = target.querySelector('svg[role="img"]')!;
    expect(qr.getAttribute('aria-label')).toBe('QR code à scanner avec le téléphone');
    expect(qr.getAttribute('viewBox')).toBe('-4 -4 29 29');
    expect(qr.querySelector('path')?.getAttribute('d')).toBe('M0 0h7v1h-7z');
  });

  it('goes with the last address: a phone does not read the online space', async () => {
    const props = await open([WIFI], { space: true });
    expect(target.querySelector('h3')?.textContent).toBe('Relier un autre appareil');
    props.addresses = [];
    await settle();
    expect(target.querySelector('h3')?.textContent).toBe('Relier un autre ordinateur');
    expect(target.querySelector('svg[role="img"]')).toBeNull();
    expect(target.textContent).not.toMatch(/téléphone/);
  });
});

// Windows closes a computer to the others until the user lets Khairan through: they call it, a phone is never called.
describe('the firewall of Windows', () => {
  const said = 'Si Windows demande s’il faut autoriser Khairan sur le réseau, acceptez';

  it('is told of with the code that a device comes back with', async () => {
    system.isWindows = true;
    await open();
    expect(target.textContent).toContain(said);
    expect(target.textContent).toContain('Sécurité Windows › Pare-feu et protection du réseau › Autoriser une application via le pare-feu');
  });

  it('is not when nobody comes by the network', async () => {
    system.isWindows = true;
    const props = await open([], { space: true });
    expect(target.textContent).not.toContain('pare-feu');
    props.space = false;
    await settle();
    expect(target.textContent).toContain('Cet ordinateur n’est relié à aucun réseau.');
    expect(target.textContent).not.toContain('pare-feu');
  });

  it('is not on another system', async () => {
    await open();
    expect(target.textContent).not.toContain('Windows');
  });
});

const status = (held: DeviceSyncStatus['held']): DeviceSyncStatus => ({
  name: 'MacBook de Camille', direct: { on: true, port: 47810, addresses: [WIFI], error: null }, space: null, devices: [OFFICE], progress: null, held, code: null, paused: null, files: null, elsewhere: [],
});

it('does not call a computer a device it has not heard of yet: it may be a phone', async () => {
  mocks.deviceSyncStatus.mockResolvedValue(status(null));
  component = mount(SyncSection, { target });
  await settle();
  button('Relier un autre appareil').click();
  await settle();
  for (const code of [{ state: 'shown' }, { state: 'used', device: 'inconnu' }] as const) {
    putDeviceSync({ ...status(null), code });
    await settle();
  }
  expect(toasts.list.map((x) => x.text)).toEqual(['L’autre appareil est relié.']);
});

describe('the deletions made on another device', () => {
  /** Mounts the page with deletions waiting, and clicks `label` twice in a row. */
  async function choose(label: string) {
    mocks.deviceSyncStatus.mockResolvedValue(status({ notes: 25, meetings: 3, projects: 1, folders: 4 }));
    mocks.deviceSyncAnswerDeletions.mockResolvedValue(status(null));
    component = mount(SyncSection, { target });
    await settle();
    const choice = button(label);
    choice.click();
    choice.click();
    await settle();
  }
  /** What the confirmation shown answers. */
  async function confirm(answer: boolean) {
    const asked = dialogs.current!;
    dialogs.current = null;
    asked.resolve(answer);
    await settle();
  }
  const question = () => target.querySelector('[data-sync-notice="held"]');

  it('are read when their list is opened, and again when others come', async () => {
    const item = (kind: DeviceSyncHeldItem['kind'], id: string, title: string, confidential = false): DeviceSyncHeldItem => ({
      kind, id, title, at: kind === 'note' || kind === 'meeting' ? '2026-11-24T14:32:00+01:00' : null, confidential,
    });
    const items = [
      item('note', '7', 'Plan des quais'), item('meeting', '2026-11-24_1432_cygne', 'Cadrage CYGNE'), item('note', '8', '', true), item('note', '9', ''),
      item('meeting', 'm2', ''), item('folder', '3', 'Ateliers'), item('project', '1', 'CYGNE'),
    ];
    mocks.deviceSyncHeldItems.mockResolvedValue(items);
    mocks.deviceSyncStatus.mockResolvedValue(status({ notes: 3, meetings: 2, projects: 1, folders: 1 }));
    component = mount(SyncSection, { target });
    await settle();
    expect(mocks.deviceSyncHeldItems).not.toHaveBeenCalled();
    const toggle = button('Voir la liste');
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    toggle.click();
    await settle();
    const rows = () => [...target.querySelectorAll('#sync-held-list li')].map((li) => [li.querySelector('.name')!.textContent, li.querySelector('a')?.getAttribute('href') ?? null]);
    expect(rows()).toEqual([
      ['Plan des quais', '#/notes/7'],
      ['Cadrage CYGNE', '#/meetings/2026-11-24_1432_cygne'],
      ['Note confidentielle', '#/notes/8'],
      ['Sans titre', '#/notes/9'],
      ['Réunion sans titre', '#/meetings/m2'],
      ['Ateliers', null],
      ['CYGNE', null],
    ]);
    // The same count again: not read again. Another one: what came since is there.
    putDeviceSync(status({ notes: 3, meetings: 2, projects: 1, folders: 1 }));
    await settle();
    expect(mocks.deviceSyncHeldItems).toHaveBeenCalledTimes(1);
    mocks.deviceSyncHeldItems.mockResolvedValue([item('note', '10', 'Budget'), ...items]);
    putDeviceSync(status({ notes: 4, meetings: 2, projects: 1, folders: 1 }));
    await settle();
    expect(rows()[0]).toEqual(['Budget', '#/notes/10']);
    button('Masquer la liste').click();
    await settle();
    expect(target.querySelector<HTMLElement>('#sync-held-list')!.hidden).toBe(true);
  });

  it('are drawn a hundred at a time', async () => {
    mocks.deviceSyncHeldItems.mockResolvedValue(Array.from({ length: 230 }, (_, i) => ({ kind: 'note', id: String(i), title: `Note ${i}`, at: null, confidential: false })));
    mocks.deviceSyncStatus.mockResolvedValue(status({ notes: 230, meetings: 0, projects: 0, folders: 0 }));
    component = mount(SyncSection, { target });
    await settle();
    button('Voir la liste').click();
    await settle();
    const drawn = () => target.querySelectorAll('#sync-held-list li').length;
    expect(drawn()).toBe(100);
    button('Afficher plus').click();
    await settle();
    button('Afficher plus').click();
    await settle();
    expect(drawn()).toBe(230);
    expect(target.textContent).not.toContain('Afficher plus');
  });

  it('are all kept in one click, sent once whatever the clicks', async () => {
    await choose('Tout garder');
    expect(dialogs.current).toBeNull();
    expect(mocks.deviceSyncAnswerDeletions).toHaveBeenCalledExactlyOnceWith(false);
    expect(question()).toBeNull();
    expect(toasts.list.map((x) => x.text)).toEqual(['Tout est gardé, et reviendra sur vos autres appareils.']);
  });

  it('are done here only once the user has confirmed', async () => {
    await choose('Supprimer ici aussi');
    expect(dialogs.current).toMatchObject({ title: 'Supprimer ici aussi ?', danger: true });
    expect(mocks.deviceSyncAnswerDeletions).not.toHaveBeenCalled();
    await confirm(false);
    expect(mocks.deviceSyncAnswerDeletions).not.toHaveBeenCalled();
    expect(question()).not.toBeNull();
    expect(toasts.list).toEqual([]);

    // Changing one's mind leaves both answers open.
    button('Supprimer ici aussi').click();
    await settle();
    await confirm(true);
    expect(mocks.deviceSyncAnswerDeletions).toHaveBeenCalledExactlyOnceWith(true);
    expect(question()).toBeNull();
    expect(toasts.list.map((x) => x.text)).toEqual(['Supprimé ici aussi.']);
  });
});
