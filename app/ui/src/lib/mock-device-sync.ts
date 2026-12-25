// The fake backend's sync between the user's own devices (`mock.ts` answers its commands from here):
// everything off at first, then a group that can be made by a code, used and left. Every name and address
// is made up. A page opens on a given state with `?deviceSync=<scene>`, a test sets any other
// with `mockApi.setDeviceSync`. Kept out of `mock.ts`, which is long enough.
import type { DeviceSyncAddress, DeviceSyncCode, DeviceSyncDevice, DeviceSyncStatus } from './types';

const HOUR = 3_600_000;
const ago = (ms: number) => new Date(Date.now() - ms).toISOString();
/** « hier », at any hour of today. */
const yesterday = () => {
  const d = new Date();
  d.setDate(d.getDate() - 1);
  d.setHours(18, 30, 0, 0);
  return d.toISOString();
};

const ADDRESSES: DeviceSyncAddress[] = [
  { kind: 'wifi', value: '192.168.1.24' },
  { kind: 'tailscale', value: '100.101.102.103' },
];
/** Notes and meetings of the first exchange. */
const FIRST = 1200;

const off = (): DeviceSyncStatus => ({
  name: 'MacBook de Camille',
  direct: { on: false, port: null, addresses: [], error: null },
  devices: [],
  progress: null,
  held: null,
  code: null,
  paused: null,
});
const DIRECT = { on: true, port: 47810, addresses: ADDRESSES, error: null };
const phone = (): DeviceSyncDevice => ({ id: 'telephone', name: 'iPhone de Camille', type: 'phone', state: 'up_to_date', via: 'wifi', last_at: ago(HOUR / 60), error: null });
const office = (): DeviceSyncDevice => ({ id: 'bureau', name: 'Ordinateur du bureau', type: 'computer', state: 'unreachable', via: 'tailscale', last_at: yesterday(), error: null });

const linked = (): DeviceSyncStatus => ({ ...off(), direct: DIRECT, devices: [phone(), office()] });
const SCENES: Record<string, () => DeviceSyncStatus> = {
  /** On, with nothing linked yet. */
  on: () => ({ ...off(), direct: DIRECT }),
  linked,
  /** The first exchange, stopped at 340 out of 1,200. */
  first: () => ({ ...off(), direct: DIRECT, devices: [{ ...office(), state: 'syncing', via: 'wifi', last_at: null }], progress: { done: 340, total: FIRST } }),
  held: () => ({ ...linked(), held: { notes: 25, meetings: 3, projects: 1, folders: 4 } }),
  copied: () => ({ ...off(), paused: 'copied' }),
  removed: () => ({ ...off(), paused: 'removed' }),
};

/** Three corner squares and a made-up filling: looks like a QR code, reads as nothing. */
function drawnQr(seed: number): DeviceSyncCode['qr'] {
  const size = 29;
  let path = '';
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const cx = x < 8 ? 3 : x > size - 9 ? size - 4 : 0;
      const cy = y < 8 ? 3 : y > size - 9 && x < 8 ? size - 4 : 0;
      const ring = cx && cy ? Math.max(Math.abs(x - cx), Math.abs(y - cy)) : -1;
      if (ring >= 0 ? ring !== 2 && ring < 4 : (x * 7 + y * 13 + ((x * y * (seed + 3)) % 11)) % 3 === 0) path += `M${x} ${y}h1v1h-1z`;
    }
  }
  return { size, path };
}

/** The state and its commands, with the core's checks; `emit` sends `steno://device-sync`. */
export function mockDeviceSync(emit: (s: DeviceSyncStatus) => void) {
  const scene = typeof location !== 'undefined' ? new URLSearchParams(location.search).get('deviceSync') : null;
  let status = (SCENES[scene ?? ''] ?? off)();
  let codes = 0;
  /** The exchange being played. */
  let playing: ReturnType<typeof setTimeout> | undefined;

  const change = (patch: Partial<DeviceSyncStatus>): DeviceSyncStatus => {
    status = { ...status, ...patch };
    emit(structuredClone(status));
    return structuredClone(status);
  };
  const devices = (f: (d: DeviceSyncDevice) => Partial<DeviceSyncDevice>) => status.devices.map((d) => ({ ...d, ...f(d) }));
  const reached = (d: DeviceSyncDevice, direct: boolean): Partial<DeviceSyncDevice> =>
    direct ? { state: 'up_to_date', via: 'wifi' } : { state: d.last_at ? 'unreachable' : 'never' };

  function playFirst(done: number) {
    playing = setTimeout(() => {
      if (done < FIRST) {
        change({ progress: { done, total: FIRST } });
        playFirst(done + 172);
      } else change({ progress: null, devices: devices(() => ({ state: 'up_to_date', via: 'wifi', last_at: ago(0) })) });
    }, 250);
  }

  return {
    status: () => structuredClone(status),
    setDirect(on: boolean) {
      clearTimeout(playing);
      const direct = on ? DIRECT : off().direct;
      return change({ direct, progress: null, code: null, devices: devices((d) => reached(d, on)) });
    },
    newCode(ways: { wifi: boolean; tailscale: boolean }): DeviceSyncCode {
      if (!status.direct.on) throw 'Activez d’abord « En direct entre vos appareils ».';
      if (!ways.wifi && !ways.tailscale) throw 'Choisissez au moins une adresse.';
      codes++;
      const carried = [ways.wifi && 'wifi', ways.tailscale && 'tailscale'].filter(Boolean).join('-');
      change({ code: { state: 'shown' } });
      return { code: `khairan://link#exemple-${codes}-${carried}`, qr: drawnQr(codes), expires_at: ago(-HOUR / 6) };
    },
    cancelCode() {
      if (status.code) change({ code: null });
    },
    /** `khairan://link#expire…`: a code that is over. Any other one of that shape links « Ordinateur du bureau ». */
    join(code: string) {
      if (!/^khairan:\/\/link#\S+$/.test(code)) throw 'Ce n’est pas un code de Khairan. Copiez-le à nouveau sur l’autre ordinateur.';
      if (code.startsWith('khairan://link#expire')) throw 'Ce code n’est plus valable. Faites-en un nouveau sur l’autre ordinateur.';
      clearTimeout(playing);
      const first: DeviceSyncDevice = { ...office(), state: 'syncing', via: 'wifi', last_at: null };
      const answer = change({ direct: DIRECT, paused: null, held: null, code: null, progress: { done: 0, total: FIRST }, devices: [first] });
      playFirst(172);
      return answer;
    },
    removeDevice(id: string) {
      if (!status.devices.some((d) => d.id === id)) throw 'Appareil introuvable.';
      return change({ devices: status.devices.filter((d) => d.id !== id) });
    },
    now() {
      if (!status.devices.length) throw 'Aucun appareil relié.';
      change({ devices: devices((d) => (d.state === 'up_to_date' ? { state: 'syncing' } : {})) });
      playing = setTimeout(() => {
        change({ devices: devices((d) => (d.state === 'syncing' ? { state: 'up_to_date', last_at: ago(0) } : {})) });
      }, 600);
    },
    answerDeletions(remove: unknown) {
      if (typeof remove !== 'boolean') throw 'delete : vrai ou faux attendu.';
      if (!status.held) throw 'Aucune suppression n’attend votre réponse.';
      return change({ held: null });
    },
    leave() {
      clearTimeout(playing);
      return change(off());
    },
    /** Test helper: a state as the core could announce it. */
    set(patch: Partial<DeviceSyncStatus>) {
      clearTimeout(playing);
      change(patch);
    },
  };
}
