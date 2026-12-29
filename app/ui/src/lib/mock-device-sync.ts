// The fake backend's sync between the user's own devices (`mock.ts` answers its commands from here):
// everything off at first, then a group that can be made by a code, used and left. Every name, address
// and folder is made up. A page opens on a given state with `?deviceSync=<scene>`, a test sets any other
// with `mockApi.setDeviceSync`. Kept out of `mock.ts`, which is long enough. In the phone app, this device
// is « iPhone de Camille », whose computer is « MacBook de Camille ».
import type { DeviceSyncAddress, DeviceSyncCode, DeviceSyncDevice, DeviceSyncElsewhere, DeviceSyncSpaceChoice, DeviceSyncStatus, DeviceSyncWaiting } from './types';

/** The phone app's page. Read here and not in `api.ts`, which many tests replace by one of their own. */
const isPhone = typeof document !== 'undefined' && document.documentElement.dataset.app === 'phone';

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
const SPACES: DeviceSyncSpaceChoice[] = [
  { service: 'icloud', dir: '/home/demo/iCloud Drive' },
  { service: 'google_drive', dir: '/home/demo/Google Drive' },
  { service: 'dropbox', dir: '/home/demo/Dropbox' },
];
/** The user's other computers use it already: this one is let in with the code of one of them. */
const TAKEN = SPACES[2].dir;
/** Notes and meetings of the first exchange. */
const FIRST = 1200;

const LAPTOP = 'MacBook de Camille';
const PHONE = 'iPhone de Camille';
const off = (): DeviceSyncStatus => ({
  name: isPhone ? PHONE : LAPTOP,
  direct: { on: false, port: null, addresses: [], error: null },
  space: null,
  devices: [],
  progress: null,
  held: null,
  code: null,
  paused: null,
  files: null,
  elsewhere: [],
});
const DIRECT = { on: true, port: 47810, addresses: ADDRESSES, error: null };
const CLAUDE = { name: 'Claude Code', company: 'Anthropic' };
const AI = { report: [CLAUDE], question: [CLAUDE] };
const phone = (): DeviceSyncDevice => ({ id: 'telephone', name: PHONE, type: 'phone', state: 'up_to_date', via: 'wifi', last_at: ago(HOUR / 60), error: null, version: 'same', answers: false, silent: false, ai: { report: [], question: [] } });
const office = (): DeviceSyncDevice => ({ id: 'bureau', name: 'Ordinateur du bureau', type: 'computer', state: 'unreachable', via: 'tailscale', last_at: yesterday(), error: null, version: 'same', answers: true, silent: true, ai: AI });
const laptop = (): DeviceSyncDevice => ({ ...phone(), id: 'portable', name: LAPTOP, type: 'computer', answers: true, ai: AI });

/** A call that the computer of the phone listens to. */
const call = (): DeviceSyncElsewhere => ({ meeting: 'point-hublot', device: 'portable', title: 'Point client Hublot', project_id: null, call_app: 'teams', started_at: ago(12 * 60_000 + 4000), state: 'listening', heard_at: null, asked: 0, here: null });

/** The online space in the folder `dir`. */
const spaceIn = (dir: string, last_at: string | null = null): NonNullable<DeviceSyncStatus['space']> => ({
  service: SPACES.find((c) => c.dir === dir)?.service ?? 'folder', dir, state: 'active', last_at, error: null,
});

/** What a phone still waits for: nothing. */
const FILES = isPhone ? { left: 0, bytes: 0, waits: null, any_network: false } : null;
const linked = (): DeviceSyncStatus => ({ ...off(), direct: DIRECT, devices: [isPhone ? laptop() : phone(), office()], files: FILES });
const SCENES: Record<string, () => DeviceSyncStatus> = {
  /** On, with nothing linked yet. */
  on: () => ({ ...off(), direct: DIRECT }),
  linked,
  /** The first exchange, stopped at 340 out of 1,200. */
  first: () => ({ ...off(), direct: DIRECT, devices: [{ ...office(), state: 'syncing', via: 'wifi', last_at: null }], progress: { done: 340, total: FIRST } }),
  /** Through the online space alone. */
  space: () => ({
    ...off(),
    space: spaceIn(SPACES[0].dir, ago(HOUR / 12)),
    devices: [{ ...office(), state: 'up_to_date', via: 'space', last_at: ago(HOUR / 12) }],
  }),
  /** What `device_sync_held_items` finds in the made-up data. */
  held: () => ({ ...linked(), held: { notes: 4, meetings: 3, projects: 1, folders: 0 } }),
  /** The phone's own. */
  away: () => ({ ...linked(), devices: [{ ...laptop(), state: 'unreachable', last_at: ago(3 * HOUR) }, office()] }),
  listening: () => ({ ...linked(), elsewhere: [call()] }),
  emptied: () => ({ ...linked(), devices: [laptop()], held: { notes: 42, meetings: 0, projects: 0, folders: 0 } }),
  copied: () => ({ ...off(), paused: 'copied' }),
  removed: () => ({ ...off(), paused: 'removed' }),
  /** On mobile data, then with less than 1 GB left. */
  mobile: () => ({ ...linked(), files: { left: 12, bytes: 34_200_000, waits: 'network', any_network: false } }),
  full: () => ({ ...linked(), files: { left: 48, bytes: 163_000_000, waits: 'room', any_network: false } }),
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
  /** What the other devices were not told of: a test sets it. */
  let waiting: DeviceSyncWaiting = { notes: [], meetings: [], actions: [] };
  let silent = false;
  /** The exchange being played. */
  let playing: ReturnType<typeof setTimeout> | undefined;

  const change = (patch: Partial<DeviceSyncStatus>): DeviceSyncStatus => {
    status = { ...status, ...patch };
    emit(structuredClone(status));
    return structuredClone(status);
  };
  const devices = (f: (d: DeviceSyncDevice) => Partial<DeviceSyncDevice>) => status.devices.map((d) => ({ ...d, ...f(d) }));
  /** A device is reached directly when that is on, else through the online space, else not at all. */
  const reached = (d: DeviceSyncDevice, direct: boolean, space: boolean): Partial<DeviceSyncDevice> =>
    direct ? { state: 'up_to_date', via: 'wifi' } : space ? { state: 'up_to_date', via: 'space' } : { state: d.last_at ? 'unreachable' : 'never' };

  function playFirst(done: number) {
    playing = setTimeout(() => {
      if (done < FIRST) {
        change({ progress: { done, total: FIRST } });
        playFirst(done + 172);
      } else {
        change({
          progress: null,
          devices: devices((d) => ({ state: 'up_to_date', via: d.via, last_at: ago(0) })),
          space: status.space && { ...status.space, last_at: ago(0) },
        });
      }
    }, 250);
  }

  return {
    status: () => structuredClone(status),
    setDirect(on: boolean) {
      clearTimeout(playing);
      const direct = on ? DIRECT : off().direct;
      return change({ direct, progress: null, code: null, devices: devices((d) => reached(d, on, !!status.space)) });
    },
    newCode(ways: { wifi: boolean; tailscale: boolean }): DeviceSyncCode {
      const given = status.direct.on ? [ways.wifi && 'wifi', ways.tailscale && 'tailscale'].filter(Boolean) : [];
      if (!status.direct.on && !status.space) throw 'Activez d’abord « En direct entre vos appareils », ou choisissez votre espace en ligne.';
      if (!given.length && !status.space) throw 'Choisissez au moins une adresse.';
      codes++;
      // With an online space, the other computer can also be let in there.
      const carried = [...given, status.space && 'espace'].filter(Boolean).join('-');
      change({ code: { state: 'shown' } });
      return { code: `khairan://link#exemple-${codes}-${carried}`, qr: drawnQr(codes), expires_at: ago(-HOUR / 6) };
    },
    cancelCode() {
      if (status.code) change({ code: null });
    },
    /**
     * `khairan://link#expire…`: a code that is over; `khairan://link#espace…`: one that only goes through the online space
     * `dir`. Any other one of that shape links « Ordinateur du bureau » directly.
     */
    join(code: string, dir: string | null) {
      if (!/^khairan:\/\/link#\S+$/.test(code)) throw isPhone ? 'Ce n’est pas un code de Khairan. Copiez-le à nouveau sur l’ordinateur.' : 'Ce n’est pas un code de Khairan. Copiez-le à nouveau sur l’autre ordinateur.';
      if (code.startsWith('khairan://link#expire')) throw isPhone ? 'Ce code n’est plus valable. Faites-en un nouveau sur l’ordinateur.' : 'Ce code n’est plus valable. Faites-en un nouveau sur l’autre ordinateur.';
      const direct = !code.startsWith('khairan://link#espace');
      if (!direct && dir === null) throw 'Ce code passe par l’espace en ligne de l’autre ordinateur. Choisissez d’abord le même dossier ici.';
      clearTimeout(playing);
      const first: DeviceSyncDevice = { ...(isPhone ? laptop() : office()), state: 'syncing', via: direct ? 'wifi' : 'space', last_at: null };
      const ways = { direct: direct ? DIRECT : status.direct, space: dir === null ? null : spaceIn(dir) };
      const answer = change({ ...ways, paused: null, held: null, code: null, progress: { done: 0, total: FIRST }, devices: [first], files: status.files ?? FILES });
      playFirst(172);
      return answer;
    },
    removeDevice(id: string) {
      if (!status.devices.some((d) => d.id === id)) throw 'Appareil introuvable.';
      return change({ devices: status.devices.filter((d) => d.id !== id) });
    },
    spaces: () => structuredClone(SPACES),
    setSpace(dir: string | null) {
      if (dir === TAKEN && status.space?.dir !== dir)
        throw { message: 'Ce dossier sert déjà à la synchronisation d’autres ordinateurs. Reliez plutôt cet ordinateur à l’un d’eux.', code: 'space_of_others' };
      const space = dir === null ? null : spaceIn(dir);
      return change({ space, code: null, devices: devices((d) => (d.state === 'unreachable' || d.via === 'space' ? reached(d, false, !!space) : {})) });
    },
    now() {
      if (!status.space && !(status.direct.on && status.devices.length)) throw 'Aucun appareil relié.';
      if (silent) return;
      change({ devices: devices((d) => (d.state === 'up_to_date' ? { state: 'syncing' } : {})) });
      playing = setTimeout(() => {
        change({
          devices: devices((d) => (d.state === 'syncing' ? { state: 'up_to_date', last_at: ago(0) } : {})),
          space: status.space && { ...status.space, last_at: ago(0) },
        });
      }, 600);
    },
    setAnyNetwork(on: boolean) {
      const { files } = status;
      if (!files) throw 'Aucun appareil relié.';
      return change({ files: { ...files, any_network: on, waits: on && files.waits === 'network' ? null : files.waits } });
    },
    /** Nobody answers from now on. */
    silence: () => (silent = true),
    waiting: () => structuredClone(waiting),
    setWaiting(w: DeviceSyncWaiting) {
      waiting = w;
      change({});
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
    /** Phone: what becomes of a meeting that a computer listens to. `null`: it will not come. */
    elsewhere(meeting: string, patch: Partial<DeviceSyncElsewhere> | null) {
      change({ elsewhere: status.elsewhere.flatMap((m) => (m.meeting !== meeting ? [m] : patch ? [{ ...m, ...patch }] : [])) });
    },
    /** Test helper: a state as the core could announce it. */
    set(patch: Partial<DeviceSyncStatus>) {
      clearTimeout(playing);
      change(patch);
    },
  };
}
