// The quick capture window's state (#1179): one draft under its own key, the home screen's choice
// between a line of the note of the day and a new note, and the live meeting's project and
// confidentiality. A text typed as confidential stays confidential until the user says otherwise,
// whatever becomes of the meeting.
import { api } from './api';
import { savedCaptureChoice, saveCaptureChoice, type CaptureChoice } from './dayNote.svelte';
import { CAPTURE_DRAFT_KEY as KEY, DRAFT_MAX_CHARS, capped, keptDraft, readDraft } from './draft';

/** Shorter than the home screen's: the app may quit with this window in front. */
export const CAPTURE_SAVE_AFTER_MS = 200;
/** How long « Rétablir » is offered after « Effacer ». */
const UNDO_MS = 8000;

/** What matters here of the meeting being listened to (live or paused). */
export type CaptureMeeting = { confidential: boolean; project_id?: number | null };

type Stored = { text: string; confidential: boolean; projectId: number | null };

function stored(): Stored {
  const empty = { text: '', confidential: false, projectId: null };
  try {
    const d = JSON.parse(readDraft(KEY) ?? 'null') as Partial<Stored> | null;
    if (!d || typeof d.text !== 'string') return empty;
    return { text: d.text, confidential: d.confidential === true, projectId: typeof d.projectId === 'number' ? d.projectId : null };
  } catch {
    return empty;
  }
}

const first = stored();

export const capture = $state({
  text: first.text,
  mode: 'day' as CaptureChoice,
  projectId: null as number | null,
  confidential: false,
  /** The text shown at this opening was typed before: « Effacer » is offered. */
  restored: false,
  /** What « Effacer » removed, while it can be brought back. */
  erased: null as { text: string; confidential: boolean } | null,
  saving: false,
  error: '',
});

/** The draft was typed for a confidential note. */
let confidentialText = $state(first.confidential);
/** The project of the draft, chosen by hand. */
let chosenProject = first.projectId;
/** What the user chose since the window was shown: a meeting no longer changes it. */
let byHand = { mode: false, confidential: false };
let meeting = $state<CaptureMeeting | null>(null);
/** Closed, a meeting changes nothing: the next showing takes it into account. */
let onScreen = false;

const kept = keptDraft(KEY, CAPTURE_SAVE_AFTER_MS, () =>
  capture.text.trim() ? JSON.stringify({ text: capped(capture.text), confidential: confidentialText, projectId: chosenProject }) : null,
);

/** Writes the draft now (closing, losing the focus). */
export const flushCapture = kept.flush;

export const captureTooLong = () => capture.text.length > DRAFT_MAX_CHARS;

/** Why the note starts confidential, for the line that says so. */
export function captureReason(): 'meeting' | 'draft' | null {
  if (capture.mode !== 'new' || !capture.confidential) return null;
  if (meeting?.confidential) return 'meeting';
  return confidentialText ? 'draft' : null;
}

function mark(): void {
  if (capture.text.trim() && capture.mode === 'new' && capture.confidential) confidentialText = true;
}

/** The live meeting, at the start and at each change. */
export function meetingChanged(m: CaptureMeeting | null): void {
  meeting = m;
  if (!m || !onScreen) return;
  if (chosenProject === null) capture.projectId = m.project_id ?? null;
  if (m.confidential && !byHand.confidential) {
    capture.confidential = true;
    if (!byHand.mode) capture.mode = 'new';
  }
  mark();
}

/** The window is shown: the choice is read again, the draft comes back. */
export function captureShown(m: CaptureMeeting | null): void {
  if (!capture.text.trim()) {
    confidentialText = false;
    chosenProject = null;
  }
  onScreen = true;
  byHand = { mode: false, confidential: false };
  capture.mode = confidentialText ? 'new' : savedCaptureChoice();
  capture.confidential = confidentialText;
  capture.projectId = chosenProject;
  capture.restored = !!capture.text.trim();
  capture.erased = null;
  capture.error = '';
  meetingChanged(m);
}

export function captureClosed(): void {
  onScreen = false;
  flushCapture();
}

export function captureTyped(): void {
  capture.error = '';
  mark();
  kept.typed();
}

export function chooseMode(mode: CaptureChoice): void {
  byHand.mode = true;
  capture.mode = mode;
  saveCaptureChoice(mode);
  mark();
  kept.typed();
}

export function chooseConfidential(on: boolean): void {
  byHand.confidential = true;
  capture.confidential = on;
  if (on) mark();
  else confidentialText = false;
  kept.typed();
}

export function chooseProject(id: number | null): void {
  chosenProject = id;
  capture.projectId = id;
  kept.typed();
}

/** The draft is gone: saved, or erased. */
function empty(): void {
  capture.text = '';
  capture.restored = false;
  confidentialText = false;
  chosenProject = null;
  kept.write();
}

let undoTimer: ReturnType<typeof setTimeout> | undefined;

export function eraseCapture(): void {
  clearTimeout(undoTimer);
  capture.erased = capture.text.trim() ? { text: capture.text, confidential: confidentialText } : null;
  empty();
  undoTimer = setTimeout(() => (capture.erased = null), UNDO_MS);
}

/** « Tout supprimer » ran: nothing of the draft is left, the text « Rétablir » offers included. */
export function forgetCapture(): void {
  clearTimeout(undoTimer);
  capture.erased = null;
  capture.error = '';
  capture.projectId = null;
  capture.confidential = false;
  empty();
}

/** Puts back what « Effacer » removed, before what was typed since. */
export function restoreCapture(): void {
  const was = capture.erased;
  if (!was) return;
  clearTimeout(undoTimer);
  capture.erased = null;
  capture.text = capture.text.trim() ? `${was.text} ${capture.text}` : was.text;
  capture.restored = true;
  if (was.confidential) {
    confidentialText = true;
    chooseMode('new');
    capture.confidential = true;
  }
  mark();
  kept.write();
}

/** Saves the text once, however many times it is asked while on its way. `true`: saved, close. */
export async function saveCapture(): Promise<boolean> {
  const body = capture.text.trim();
  if (capture.saving || !body) return false;
  capture.saving = true;
  capture.error = '';
  try {
    if (capture.mode === 'day') await api.addDayNoteLine(body);
    else await api.createMemo({ body, projectId: capture.projectId, confidential: capture.confidential });
    empty();
    capture.erased = null;
    return true;
  } catch (e) {
    capture.error = e instanceof Error ? e.message : String(e);
    return false;
  } finally {
    capture.saving = false;
  }
}
