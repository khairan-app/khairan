// The sync as the core gives it, followed for the whole app: its state, what waits here, and whether a computer is being
// looked for.
import { api, onEvent } from '../lib/api';
import type { DeviceSyncStatus, DeviceSyncWaiting } from '../lib/types';
import { toast, toastError } from '../lib/ui.svelte';
import { onActions } from './actionChanges';
import { FirstExchange } from './firstExchange';
import { answererOf, awayWords, canAnswer, computerOf, inTouch, isFirst, isLinked, isOn as goes, lessSilent, mainDevice, silentNow, type Silent } from './syncWords';

/** A computer of the same network answers well before. */
const LOOKING_MS = 6000;
const NOTHING: DeviceSyncWaiting = { notes: [], meetings: [], actions: [] };

const first = new FirstExchange(typeof localStorage === 'undefined' ? null : localStorage);
let status = $state.raw<DeviceSyncStatus | null>(null);
let unread = $state(false);
let waiting = $state.raw<DeviceSyncWaiting>(NOTHING);
let looking = $state(false);
let asking = $state(false);
const isOn = $derived(goes(status));
const computer = $derived(computerOf(status));
const answerer = $derived(answererOf(status));
const away = $derived(isOn && !inTouch(status) && !looking);
const unsent = $derived(away ? { notes: new Set(waiting.notes), meetings: new Set(waiting.meetings) } : null);

export const sync = {
  /** `null` until the core has answered. */
  get status() {
    return status;
  },
  /** The core could not say. */
  get unread() {
    return unread;
  },
  get waiting() {
    return waiting;
  },
  /** The app has just opened or come back, or the user asked: nobody is « out of reach » yet. */
  get looking() {
    return looking;
  },
  /** From « Synchroniser maintenant » to its end. */
  get asking() {
    return asking;
  },
  /** Linked, and by a way that is on. */
  get isOn() {
    return isOn;
  },
  /** The computer what is written here goes to, when there is one and the sync is on. */
  get computer() {
    return computer;
  },
  /** The computer that answers the questions put here. */
  get answerer() {
    return answerer;
  },
  /** A question would wait here for that computer: it does not answer, and is not being looked for. */
  get answererAway() {
    return !!answerer && !canAnswer(answerer) && !looking;
  },
  /** Linked, the sync is on, and no device answers. */
  get away() {
    return away;
  },
  /** Whether what was last written of it waits here for a computer. */
  isUnsent: (kind: 'notes' | 'meetings', id: number | string) => !!unsent && (unsent[kind] as Set<number | string>).has(id),
};

let stop: ReturnType<typeof setTimeout> | undefined;
let found: ((answered: boolean) => void) | undefined;
function look() {
  if (!isOn) return;
  looking = true;
  clearTimeout(stop);
  stop = setTimeout(end, LOOKING_MS);
}
/** The time is over: an exchange under way has its own. */
function end() {
  if (status?.devices.some((d) => d.state === 'syncing')) look();
  else over(!!status && isNew(status));
}
function over(answered: boolean) {
  looking = false;
  clearTimeout(stop);
  found?.(answered);
  found = undefined;
}

/** When the user asked, in the whole seconds the core gives. */
let askedAt: number | null = null;
/** Whether what was looked for is there: any device in touch, or an exchange since the user asked. */
function isNew(s: DeviceSyncStatus): boolean {
  if (askedAt === null) return inTouch(s);
  return s.devices.some((d) => d.state !== 'syncing' && !!d.last_at && Date.parse(d.last_at) >= askedAt!);
}

const followers = new Set<(s: DeviceSyncStatus) => void>();
/** `f` is told of each new state as soon as it is the one shown. */
export function onSync(f: (s: DeviceSyncStatus) => void): () => void {
  followers.add(f);
  return () => void followers.delete(f);
}

let silent: Silent = new Map();
/** The state as an event or a command has just given it: the newest one wins. */
export function putSync(s: DeviceSyncStatus): DeviceSyncStatus {
  status = { ...lessSilent(s, silent), progress: first.shown(s.progress, isFirst(s)) };
  unread = false;
  for (const f of followers) f(s);
  // Taken out meanwhile: nobody is looked for any more.
  if (looking && (isNew(s) || !isLinked(s))) over(true);
  readWaiting();
  return s;
}

let reading: ReturnType<typeof setTimeout> | undefined;
/** Asked for only while a computer is away: what is written with one in touch leaves in a moment. */
function readWaiting() {
  if (reading || !isLinked(status) || inTouch(status)) return;
  reading = setTimeout(() => {
    reading = undefined;
    void api.deviceSyncWaiting().then((w) => (waiting = w ?? NOTHING), () => {});
  }, 300);
}

let asked: Promise<void> | undefined;
/** « Synchroniser maintenant », and a list pulled down. Ends once a computer answered; says so when none does. */
export function syncNow(): Promise<void> {
  return (asked ??= ask().finally(() => (asked = undefined)));
}
async function ask(): Promise<void> {
  if (!isOn) return;
  asking = true;
  askedAt = Math.floor(Date.now() / 1000) * 1000;
  look();
  const answered = new Promise<boolean>((done) => (found = done));
  try {
    await api.deviceSyncNow();
    if (await answered) return;
    if (!isOn) return;
    silent = silentNow(status!);
    status = lessSilent(status!, silent);
    readWaiting();
    const d = mainDevice(status!.devices);
    if (d) toast(d.error ?? `${awayWords(d.name)}.`);
  } catch (e) {
    over(false);
    toastError(e);
  } finally {
    askedAt = null;
    asking = false;
  }
}

/** Reads the state again. A computer that does not answer yet is looked for. */
export async function readSync(): Promise<void> {
  try {
    const s = putSync(await api.deviceSyncStatus());
    if (!inTouch(s)) look();
  } catch {
    unread = !status;
  }
}

export function startSync(): () => void {
  void readSync();
  const shown = () => document.visibilityState === 'visible' && void readSync();
  document.addEventListener('visibilitychange', shown);
  const offs = [
    onEvent('steno://device-sync', (s) => void putSync(s)),
    onEvent('steno://memos', readWaiting),
    onEvent('steno://meetings', readWaiting),
    onEvent('steno://report', readWaiting),
    onActions(readWaiting),
  ];
  return () => {
    for (const off of offs) off();
    document.removeEventListener('visibilitychange', shown);
    clearTimeout(reading);
    reading = undefined;
    clearTimeout(stop);
  };
}
