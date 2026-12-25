// State of the sync between the user's own devices, for Settings › « Synchronisation »: read when the page
// opens, then replaced whole by each `steno://device-sync` and each command's answer. Also the code
// that links another computer, whose commands run one after the other.
import { api, onEvent } from './api';
import type { CodeWays } from './deviceSync';
import type { DeviceSyncCode, DeviceSyncStatus } from './types';
import { toastError } from './ui.svelte';

export const deviceSync = $state<{ status: DeviceSyncStatus | null; loaded: boolean }>({ status: null, loaded: false });

let seq = 0;
export async function loadDeviceSync(): Promise<void> {
  const my = ++seq;
  try {
    const status = await api.deviceSyncStatus();
    // A backend without it (an older `khairan serve`, a test double) answers nothing usable.
    if (my === seq && status?.direct) deviceSync.status = status;
  } catch {
    // Unavailable (backend stopped): what is shown stays.
  } finally {
    if (my === seq) deviceSync.loaded = true;
  }
}

/** Shows a status just received (an event, a command's answer): the newest one received wins. */
export function putDeviceSync(status: DeviceSyncStatus): void {
  // A read under way would bring back an older one.
  seq++;
  deviceSync.status = status;
  deviceSync.loaded = true;
}

/** Runs a command that answers with the new state and shows it; false once its failure is told. */
export async function applySync(run: () => Promise<DeviceSyncStatus>): Promise<boolean> {
  try {
    putDeviceSync(await run());
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** Keeps the state read while the page shows it; the returned function stops. */
export function useDeviceSync(): () => void {
  void loadDeviceSync();
  return onEvent('steno://device-sync', putDeviceSync);
}

// One at a time, in the order asked: a code still being made when its panel closes is cancelled after.
let turn: Promise<unknown> = Promise.resolve();
function inTurn<T>(run: () => Promise<T>): Promise<T> {
  const done = turn.then(run);
  turn = done.catch(() => {});
  return done;
}

/** A new code to link another computer, joined by the ways ticked; the former one no longer works. */
export function newCode(ways: CodeWays): Promise<DeviceSyncCode> {
  return inTurn(() => api.deviceSyncNewCode(ways));
}

/** The code shown no longer works. Should this fail, it still ends by itself after 10 minutes. */
export function cancelCode(): void {
  void inTurn(() => api.deviceSyncCancelCode()).catch(() => {});
}
