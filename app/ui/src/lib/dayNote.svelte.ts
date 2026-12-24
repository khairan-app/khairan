// The note of the day on the home screen (#1178): which note the capture field fills, and the lines
// it sends, one after the other.
import { api } from './api';
import { restoreHomeDraft } from './homeDraft.svelte';
import { toastError } from './ui.svelte';
import type { DayNote } from './types';

/** `day`: the field adds a line to today's note. `new`: it writes a note of its own. */
export type CaptureChoice = 'day' | 'new';

const KEY = 'khairan.home.capture';

/** The last choice made on this computer, « Note du jour » at first. */
export function savedCaptureChoice(): CaptureChoice {
  try {
    return localStorage.getItem(KEY) === 'new' ? 'new' : 'day';
  } catch {
    return 'day'; // Storage unavailable.
  }
}

export function saveCaptureChoice(choice: CaptureChoice): void {
  try {
    localStorage.setItem(KEY, choice);
  } catch {
    // Storage unavailable: the choice lasts as long as the screen.
  }
}

/** The `writeId`s of the lines sent from here: the card comes with the answer, their events are not read back. */
const sent = new Set<number>();
export const isOwnLine = (writeId: number | null): boolean => writeId !== null && sent.has(writeId);

/** The line being sent, and those after it: a second one never reaches the core before the first. */
let last: Promise<unknown> = Promise.resolve();

/**
 * Adds `text` to today's note, after the lines already on their way, and gives the card that shows
 * it. A refused line goes back to the field, and gives `null`.
 */
export function sendDayLine(text: string): Promise<DayNote | null> {
  const writeId = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
  sent.add(writeId);
  if (sent.size > 16) sent.delete(sent.values().next().value as number);
  const card = last
    .then(() => api.addDayNoteLine(text, writeId))
    .catch((err: unknown) => {
      restoreHomeDraft(text);
      toastError(err);
      return null;
    });
  last = card;
  return card;
}
