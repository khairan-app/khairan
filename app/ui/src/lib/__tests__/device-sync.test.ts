// Sync between the user's own devices: what the lines of Settings › « Synchronisation » say, which
// addresses a code carries, the time it has left, and the state fed by `steno://device-sync`.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeviceSyncAddress, DeviceSyncDevice, DeviceSyncStatus } from '../types';

const env = vi.hoisted(() => ({ listeners: new Map<string, ((p: unknown) => void)[]>() }));
const mocks = vi.hoisted(() => ({ deviceSyncStatus: vi.fn(), deviceSyncNewCode: vi.fn(), deviceSyncCancelCode: vi.fn() }));
vi.mock('../api', () => ({
  api: mocks,
  onEvent: (name: string, cb: (p: unknown) => void) => {
    env.listeners.set(name, [...(env.listeners.get(name) ?? []), cb]);
    return () => env.listeners.set(name, (env.listeners.get(name) ?? []).filter((x) => x !== cb));
  },
}));

import {
  addressRows, codeWays, deviceLine, heldLabel, onlyWay, PHONE_APP, progressLabel, secondsLeft, serviceName, spaceLine, spaceOptions,
  versionLine,
} from '../deviceSync';
import { cancelCode, deviceSync, newCode, putDeviceSync, useDeviceSync } from '../deviceSync.svelte';
import { setLang } from '../i18n.svelte';

const NOW = new Date('2026-11-26T15:00:00+01:00');
const device = (patch: Partial<DeviceSyncDevice> = {}): DeviceSyncDevice => ({
  id: 'a1', name: 'Ordinateur du bureau', type: 'computer', state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T14:58:00+01:00', error: null, version: 'same', answers: true, silent: false, ai: { report: [], question: [] }, ...patch,
});
const status = (patch: Partial<DeviceSyncStatus> = {}): DeviceSyncStatus => ({
  name: 'Ordinateur du bureau', direct: { on: false, port: null, addresses: [], error: null }, space: null, devices: [], progress: null, held: null, code: null, paused: null, files: null, ...patch,
});
const WIFI: DeviceSyncAddress = { kind: 'wifi', value: '192.168.1.24' };
const TAILSCALE: DeviceSyncAddress = { kind: 'tailscale', value: '100.101.102.103' };

afterEach(() => setLang('fr'));

it('keeps the phone steps hidden: there is no phone app yet', () => {
  expect(PHONE_APP).toBe(false);
});

describe('a device’s line', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
  });
  afterEach(() => vi.useRealTimers());

  it('says by which way it is up to date', () => {
    expect(deviceLine(device())).toBe('Relié par le Wi-Fi, à jour');
    expect(deviceLine(device({ via: 'tailscale' }))).toBe('Relié par Tailscale, à jour');
    expect(deviceLine(device({ via: 'space' }))).toBe('Par votre espace en ligne, à jour');
    expect(deviceLine(device({ via: null }))).toBe('À jour');
  });

  it('says since when it is out of reach', () => {
    const away = (last_at: string | null) => deviceLine(device({ state: 'unreachable', last_at }));
    expect(away('2026-11-26T09:12:00+01:00')).toBe('Hors de portée depuis 09:12');
    expect(away('2026-11-25T22:00:00+01:00')).toBe('Hors de portée depuis hier');
    expect(away('2026-11-23T08:00:00+01:00')).toBe('Hors de portée depuis lundi');
    expect(away('2026-11-02T08:00:00+01:00')).toBe('Hors de portée depuis le 2 nov.');
    expect(away(null)).toBe('Hors de portée');
    setLang('en');
    expect(away('2026-11-25T22:00:00+01:00')).toBe('Out of reach since yesterday');
  });

  it('says when a phone was last in step: it is in touch only while Khairan is open on it', () => {
    const away = device({ type: 'phone', name: 'iPhone de Camille', state: 'unreachable', last_at: '2026-11-25T18:30:00+01:00' });
    expect(deviceLine(away)).toBe('Dernière synchronisation : hier');
    expect(deviceLine({ ...away, last_at: '2026-11-26T14:32:00+01:00' })).toBe('Dernière synchronisation : 14:32');
    expect(deviceLine({ ...away, last_at: null })).toBe('Hors de portée');
    expect(deviceLine({ ...away, error: 'Khairan est trop ancien sur cet appareil.' })).toBe('Khairan est trop ancien sur cet appareil.');
    setLang('en');
    expect(deviceLine(away)).toBe('Last sync: yesterday');
  });

  it('says an exchange under way, one that never happened, and the device’s error', () => {
    expect(deviceLine(device({ state: 'syncing' }))).toBe('Synchronisation en cours…');
    expect(deviceLine(device({ state: 'never', via: null, last_at: null }))).toBe('Jamais relié depuis son ajout');
    expect(deviceLine(device({ state: 'unreachable', error: 'Khairan est trop ancien sur cet appareil.' }))).toBe('Khairan est trop ancien sur cet appareil.');
  });

  it('says which of the two to update when their versions of Khairan differ', () => {
    expect(versionLine(device())).toBeNull();
    const [older, newer] = [device({ version: 'older' }), device({ version: 'newer' })];
    expect(versionLine(older)).toBe('Sa version de Khairan est plus ancienne. Mettez-la à jour pour qu’il reçoive tout.');
    expect(versionLine(newer)).toBe('Sa version de Khairan est plus récente. Mettez à jour Khairan sur cet ordinateur pour tout recevoir.');
    // What keeps the two apart comes first, and may be just that.
    expect(versionLine({ ...older, error: 'Khairan est trop ancien sur cet appareil.' })).toBeNull();
    setLang('en');
    expect(versionLine(older)).toBe('Its version of Khairan is older. Update it so that it receives everything.');
    expect(versionLine(newer)).toBe('Its version of Khairan is newer. Update Khairan on this computer to receive everything.');
  });
});

describe('the addresses a code carries', () => {
  it('shows one row per way, only those the status gives', () => {
    expect(addressRows([TAILSCALE, WIFI])).toEqual([
      { kind: 'wifi', label: 'Wi-Fi', value: '192.168.1.24' },
      { kind: 'tailscale', label: 'Tailscale', value: '100.101.102.103' },
    ]);
    expect(addressRows([TAILSCALE]).map((r) => r.kind)).toEqual(['tailscale']);
    // Two networks at once (cable and Wi-Fi): the code takes both or neither.
    expect(addressRows([WIFI, { kind: 'wifi', value: '10.0.0.7' }])).toEqual([{ kind: 'wifi', label: 'Wi-Fi', value: '192.168.1.24, 10.0.0.7' }]);
    expect(addressRows([])).toEqual([]);
  });

  it('ticks them all, but those the user unticked', () => {
    expect(codeWays([WIFI, TAILSCALE], [])).toEqual({ wifi: true, tailscale: true });
    expect(codeWays([WIFI, TAILSCALE], ['wifi'])).toEqual({ wifi: false, tailscale: true });
    expect(codeWays([WIFI], [])).toEqual({ wifi: true, tailscale: false });
  });

  it('keeps at least one: the last one ticked cannot be unticked, and one that goes away gives its place', () => {
    const one = codeWays([WIFI, TAILSCALE], ['wifi']);
    expect(onlyWay(one, 'tailscale')).toBe(true);
    expect(onlyWay(one, 'wifi')).toBe(false);
    const both = codeWays([WIFI, TAILSCALE], []);
    expect(onlyWay(both, 'wifi')).toBe(false);
    // Tailscale, the only one ticked, stopped: the Wi-Fi is all that is left.
    expect(codeWays([WIFI], ['wifi'])).toEqual({ wifi: true, tailscale: false });
    expect(codeWays([], [])).toEqual({ wifi: false, tailscale: false });
  });
});

describe('a code’s time left', () => {
  it('counts whole seconds down to 0', () => {
    const now = NOW.getTime();
    expect(secondsLeft('2026-11-26T15:10:00+01:00', now)).toBe(600);
    expect(secondsLeft('2026-11-26T15:10:00+01:00', now + 400)).toBe(600);
    expect(secondsLeft('2026-11-26T15:10:00+01:00', now + 1000)).toBe(599);
    expect(secondsLeft('2026-11-26T15:10:00+01:00', now + 600_000)).toBe(0);
    expect(secondsLeft('2026-11-26T15:10:00+01:00', now + 900_000)).toBe(0);
    expect(secondsLeft('bientôt', now)).toBe(0);
  });
});

describe('the other sentences', () => {
  it('writes the progress with the numbers of the language', () => {
    expect(progressLabel({ done: 340, total: 1200 }).replace(/\s/g, ' ')).toBe('340 sur 1 200');
    setLang('en');
    expect(progressLabel({ done: 340, total: 1200 })).toBe('340 of 1,200');
  });

  it('counts what was deleted on another device', () => {
    const none = { notes: 0, meetings: 0, projects: 0, folders: 0 };
    expect(heldLabel({ ...none, notes: 25, meetings: 3 })).toBe('25 notes et 3 réunions ont été supprimées sur un autre appareil.');
    expect(heldLabel({ ...none, notes: 1, meetings: 1 })).toBe('1 note et 1 réunion ont été supprimées sur un autre appareil.');
    expect(heldLabel({ ...none, notes: 25 })).toBe('25 notes ont été supprimées sur un autre appareil.');
    expect(heldLabel({ ...none, meetings: 1 })).toBe('1 réunion a été supprimée sur un autre appareil.');
    expect(heldLabel({ ...none, folders: 1 })).toBe('1 dossier a été supprimé sur un autre appareil.');
    expect(heldLabel({ notes: 25, meetings: 3, projects: 1, folders: 4 })).toBe('25 notes, 3 réunions, 1 projet et 4 dossiers ont été supprimés sur un autre appareil.');
    setLang('en');
    expect(heldLabel({ ...none, notes: 25, meetings: 3 })).toBe('25 notes and 3 meetings were deleted on another device.');
    expect(heldLabel({ ...none, notes: 1 })).toBe('1 note was deleted on another device.');
    expect(heldLabel({ notes: 25, meetings: 3, projects: 1, folders: 4 })).toBe('25 notes, 3 meetings, 1 project, and 4 folders were deleted on another device.');
  });

  it('names the online spaces, with their folder when a service is there twice', () => {
    expect(serviceName('google_drive')).toBe('Google Drive');
    expect(serviceName('folder')).toBe('Dossier');
    const spaces = [
      { service: 'icloud', dir: '/home/demo/iCloud' },
      { service: 'onedrive', dir: '/home/demo/OneDrive' },
      { service: 'onedrive', dir: '/home/demo/OneDrive - CYGNE' },
    ] as const;
    expect(spaceOptions([...spaces])).toEqual([
      { value: '/home/demo/iCloud', label: 'iCloud' },
      { value: '/home/demo/OneDrive', label: 'OneDrive (/home/demo/OneDrive)' },
      { value: '/home/demo/OneDrive - CYGNE', label: 'OneDrive (/home/demo/OneDrive - CYGNE)' },
    ]);
  });

  it('says how the online space goes', () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    const space = { service: 'icloud', dir: '/home/demo/iCloud', state: 'active', last_at: '2026-11-26T14:32:00+01:00', error: null } as const;
    expect(spaceLine(space)).toBe('Dernière synchronisation : Aujourd\'hui · 14:32');
    expect(spaceLine({ ...space, last_at: null })).toBe('Pas encore synchronisé');
    expect(spaceLine({ ...space, state: 'missing' })).toBe('Dossier introuvable. La synchronisation reprend quand il revient.');
    expect(spaceLine({ ...space, state: 'error' })).toBe('Khairan n’arrive pas à utiliser ce dossier.');
    expect(spaceLine({ ...space, state: 'error', error: 'Espace plein.' })).toBe('Espace plein.');
    vi.useRealTimers();
  });
});

describe('the state', () => {
  const emit = (s: DeviceSyncStatus) => env.listeners.get('steno://device-sync')?.forEach((cb) => cb(s));
  const settle = () => new Promise((r) => setTimeout(r, 0));
  let stop = () => {};
  beforeEach(() => {
    for (const m of Object.values(mocks)) m.mockReset();
    deviceSync.status = null;
    deviceSync.loaded = false;
  });
  afterEach(() => stop());

  it('is read once, then follows the events until the page is left', async () => {
    mocks.deviceSyncStatus.mockResolvedValue(status({ name: 'Lu' }));
    stop = useDeviceSync();
    await settle();
    expect(deviceSync).toMatchObject({ loaded: true, status: { name: 'Lu' } });
    emit(status({ name: 'Annoncé' }));
    expect(deviceSync.status!.name).toBe('Annoncé');
    stop();
    emit(status({ name: 'Trop tard' }));
    expect(deviceSync.status!.name).toBe('Annoncé');
    expect(mocks.deviceSyncStatus).toHaveBeenCalledTimes(1);
  });

  it('keeps the newest status received: an event is not undone by a read asked before it', async () => {
    let answer = (_: DeviceSyncStatus) => {};
    mocks.deviceSyncStatus.mockReturnValue(new Promise((r) => (answer = r)));
    stop = useDeviceSync();
    emit(status({ name: 'Annoncé' }));
    answer(status({ name: 'Lu avant' }));
    await settle();
    expect(deviceSync.status!.name).toBe('Annoncé');
    // A command's answer received after an event replaces it, and the other way round.
    putDeviceSync(status({ name: 'Répondu' }));
    expect(deviceSync.status!.name).toBe('Répondu');
    emit(status({ name: 'Annoncé ensuite' }));
    expect(deviceSync.status!.name).toBe('Annoncé ensuite');
  });

  it('says when it could not be read, and keeps what was shown', async () => {
    mocks.deviceSyncStatus.mockRejectedValue('Commande inconnue.');
    stop = useDeviceSync();
    await settle();
    expect(deviceSync).toMatchObject({ loaded: true, status: null });
  });

  it('runs the commands of the code one at a time: a code answered late is still cancelled', async () => {
    const calls: string[] = [];
    let answer = () => {};
    mocks.deviceSyncNewCode.mockImplementation(({ wifi }: { wifi: boolean }) => {
      calls.push(`new ${wifi}`);
      return new Promise((r) => (answer = () => r({ code: 'x' })));
    });
    mocks.deviceSyncCancelCode.mockImplementation(async () => void calls.push('cancel'));
    const first = newCode({ wifi: true, tailscale: true });
    cancelCode();
    await settle();
    expect(calls).toEqual(['new true']);
    answer();
    await first;
    await settle();
    expect(calls).toEqual(['new true', 'cancel']);
    // A failure does not block the ones that follow.
    mocks.deviceSyncNewCode.mockRejectedValueOnce('Aucun réseau.');
    await expect(newCode({ wifi: false, tailscale: true })).rejects.toBe('Aucun réseau.');
    cancelCode();
    await settle();
    expect(calls).toEqual(['new true', 'cancel', 'cancel']);
  });
});
