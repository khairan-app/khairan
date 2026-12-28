// The meeting this phone records, as the core gives it, followed for the whole app. The core and the system's own code
// record: a page only shows it and asks, and closing it changes nothing.
import { api, onEvent } from '../lib/api';
import { t } from '../lib/i18n.svelte';
import type { LiveState, Meeting, UpcomingEvent } from '../lib/types';
import { toast, toastError } from '../lib/ui.svelte';
import { push } from './nav.svelte';
import { feel, microphone, notifications } from './native';

/** The bars of the wave, four a second. */
export const BARS = 72;
const SILENT_DB = -60;
const LOUD_DB = -12;
/** A level in dBFS as the height of a bar, 0 to 1. */
export const barOf = (db: number): number => Math.min(1, Math.max(0, (db - SILENT_DB) / (LOUD_DB - SILENT_DB)));

export type Part = 'notes' | 'text' | 'ask';
/** What the page of the recording shows: `one` part when there is room for one only, else what is said with `beside` next to it. The
 * page comes and goes, and shows the same again. */
export const parts = $state<{ one: Part; beside: Exclude<Part, 'text'> }>({ one: 'notes', beside: 'notes' });
export function showPart(part: Part): void {
  parts.one = part;
  if (part !== 'text') parts.beside = part;
}

/** The page of the recording, as it was when the phone closed the app's page (`comeBack.svelte.ts`). The meeting went on without it. */
export type RecordingPage = { meeting: string } & typeof parts;
let again: RecordingPage | null = null;
export const shownPage = (): RecordingPage | undefined => (rec.open && meeting ? { meeting: meeting.id, ...parts } : undefined);
/** Shows it once the core has answered, if that meeting still goes on. */
export function showPage(page: RecordingPage): void {
  again = page;
}

let state = $state.raw<LiveState | null>(null);
let bars = $state.raw<number[]>([]);
let open = $state(false);
let asking = $state(false);
const meeting = $derived(state && state.state !== 'idle' ? state.meeting : null);

export const rec = {
  /** `null` until the core has answered. */
  get state() {
    return state;
  },
  /** The meeting being recorded, paused or being closed. */
  get meeting(): Meeting | null {
    return meeting;
  },
  get seconds(): number {
    return state?.recorded_s ?? 0;
  },
  get paused(): boolean {
    return state?.state === 'paused';
  },
  /** « Arrêter » was asked: the last of the sound is being put away. */
  get closing(): boolean {
    return state?.state === 'processing';
  },
  /** What was heard last, one bar a quarter of a second. */
  get bars(): readonly number[] {
    return bars;
  },
  /** The page of the recording is shown. */
  get open(): boolean {
    return open && !!meeting;
  },
  set open(on: boolean) {
    open = on;
    again = null;
  },
  /** Something was asked, and is not done yet. */
  get asking(): boolean {
    return asking;
  },
};

function follow(s: LiveState): void {
  if (state && s.meeting?.id !== state.meeting?.id) showPart('notes');
  if (s.meeting?.id !== state?.meeting?.id) bars = [];
  else if (s.state === 'listening' && s.recorded_s != null && s.recorded_s !== state?.recorded_s) bars = [...bars, barOf(s.levels.me)].slice(-BARS);
  state = s;
  if (again && again.meeting === meeting?.id) {
    Object.assign(parts, { one: again.one, beside: again.beside });
    open = true;
  }
  again = null;
}

export function followRecording(): () => void {
  void api.liveState().then(follow, () => {});
  const off = onEvent('steno://live', follow);
  // The page slept: what it was told meanwhile is lost.
  const shown = () => document.visibilityState === 'visible' && void api.liveState().then(follow, () => {});
  document.addEventListener('visibilitychange', shown);
  return () => {
    off();
    document.removeEventListener('visibilitychange', shown);
  };
}

/** One thing at a time: a second tap on « Arrêter » or « Pause » does nothing. */
async function ask(what: () => Promise<unknown>): Promise<boolean> {
  if (asking) return false;
  asking = true;
  try {
    await what();
    return true;
  } catch (e) {
    toastError(e);
    return false;
  } finally {
    asking = false;
  }
}

export type ToRecord = {
  /** Planned in Khairan, or read in the calendar; neither: another meeting. */
  meeting?: Meeting;
  event?: UpcomingEvent;
  title: string;
  project: number | null;
  confidential: boolean;
  /** `null` or left out: the project's, else the settings'. */
  language?: string | null;
};

/** `denied`: the user does not let the app use the microphone, and nothing was started. */
export async function startRecording(o: ToRecord): Promise<'started' | 'denied' | 'failed'> {
  let denied = false;
  const started = await ask(async () => {
    denied = (await microphone(true)) !== 'granted';
    if (denied) return;
    // Said before the first second: a meeting is never open, even for a moment, when it was asked not to be.
    await api.setLiveConfidential(o.confidential);
    await api.setLiveLanguage(o.language ?? null);
    const planned = o.meeting ?? (o.event && (await api.planMeeting(o.title, o.event.start, o.event.id)));
    if (planned) {
      if (o.project !== planned.project_id) await api.setMeetingsProject([planned.id], o.project);
      await api.startPlanned(planned.id, true);
    } else await api.startMeeting(o.title.trim() || undefined, true, o.project);
    follow(await api.liveState());
    open = true;
  });
  if (denied) return 'denied';
  if (!started) return 'failed';
  feel();
  // Once, and after the first second: how it goes is told outside the app, an interruption on the wrist too.
  void notifications(true).catch(() => {});
  return 'started';
}

export async function pauseRecording(): Promise<void> {
  if (await ask(() => api.pauseMeeting())) feel();
}

export async function goOnRecording(): Promise<void> {
  if ((await microphone(true)) !== 'granted') return toastError(t('Khairan n’a pas accès au micro. Autorisez-le dans les réglages du téléphone.'));
  if (await ask(() => api.resumeMeeting())) feel();
}

export async function stopRecording(): Promise<void> {
  const id = meeting?.id;
  if (!id || !(await ask(() => api.stopMeeting()))) return;
  feel();
  open = false;
  push({ kind: 'meeting', id });
}

/** The same meeting goes on, on the user's tap, as long as the core allows it. */
export async function resumeStopped(id: string): Promise<void> {
  if ((await microphone(true)) !== 'granted') return toastError(t('Khairan n’a pas accès au micro. Autorisez-le dans les réglages du téléphone.'));
  const done = await ask(async () => {
    await api.resumeStoppedMeeting(id);
    follow(await api.liveState());
  });
  if (!done) return;
  feel();
  open = true;
}

export async function markMoment(): Promise<void> {
  if (!(await ask(() => api.markMoment(meeting?.id)))) return;
  feel();
  toast(t('Moment marqué.'), 'ok');
}
