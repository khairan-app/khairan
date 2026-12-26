// The user's watch, as the app follows it: what it may show, and what it recorded that is not here yet.
import { clockDuration } from '../lib/format';
import { t } from '../lib/i18n.svelte';
import { toastError } from '../lib/ui.svelte';
import { onWatch, setWatch, watchState, type OnWatch, type WatchChoice, type WatchState } from './native';

let state = $state.raw<WatchState | null>(null);

export const watch = {
  /** `null` until the app has answered. */
  get now(): WatchState | null {
    return state;
  },
  /** What is still to come of this meeting. */
  waits: (meeting: string): OnWatch | undefined => state?.waiting.find((w) => w.meeting === meeting),
  recorded: (meeting: string): boolean => !!state?.recorded.includes(meeting),
};

/** « En cours sur votre montre », « Sur votre montre, 12 min à recevoir ». */
export const onWrist = (w: OnWatch): string =>
  w.going_on ? t('En cours sur votre montre') : t('Sur votre montre, {time} à recevoir', { time: clockDuration(Math.max(60, Math.round(w.left_s / 60) * 60), false) });

export async function readWatch(): Promise<void> {
  await watchState().then((s) => void (state = s), () => {});
}

export async function chooseWatch(change: Partial<WatchChoice>): Promise<void> {
  if (!state) return;
  const { meetings, actions, mic, ready, answers } = { ...state, ...change };
  state = { ...state, ...change };
  await setWatch({ meetings, actions, mic, ready, answers }).catch(toastError);
  await readWatch();
}

export function followWatch(): () => void {
  const read = () => void readWatch();
  read();
  const off = onWatch(read);
  const shown = () => document.visibilityState === 'visible' && read();
  document.addEventListener('visibilitychange', shown);
  return () => {
    off();
    document.removeEventListener('visibilitychange', shown);
  };
}
