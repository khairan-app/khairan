// What the phone itself does for the page, through the app's own commands (`app/mobile/src/commands.rs`).
// In a browser (tests, development), the nearest thing a browser has.
import { isTauri } from '../lib/api';
import type { DeviceSyncAi, DeviceSyncStatus, Request } from '../lib/types';
import { copyText } from '../lib/ui.svelte';

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === 'object' && e !== null && 'message' in e ? String(e.message) : String(e));
  }
}

/** Listens to what the app itself says. */
function heard<T>(event: string, then: (payload: T) => void): () => void {
  if (!isTauri) return () => {};
  let off: (() => void) | null = null;
  let over = false;
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    off = await listen<T>(event, (e) => then(e.payload));
    if (over) off();
  });
  return () => {
    over = true;
    off?.();
  };
}

export type Appearance = 'system' | 'light' | 'dark';
export type CalendarState = 'granted' | 'denied' | 'unknown';

/** The size of the system's text, 1 when the user left it alone. */
export async function textScale(): Promise<number> {
  if (isTauri) return call<number>('text_scale').catch(() => 1);
  const forced = Number(new URLSearchParams(location.search).get('scale'));
  return forced > 0 ? forced : 1;
}

/** iPhone: « Réduire la transparence » is on, which WebKit does not tell a page. In a browser: what a test gives, `window.playedLessTransparency`. */
export async function lessTransparency(): Promise<boolean> {
  if (isTauri) return call<boolean>('less_transparency').catch(() => false);
  return !!(window as { playedLessTransparency?: boolean }).playedLessTransparency;
}

export type Box = { x: number; y: number; width: number; height: number };
/** What a screen has that is not flat glass, in points of the page: the fold it bends at, and what the system keeps for its clock and its camera. */
export type Shape = { fold: (Box & { /** Half open: on a table, or held like a book. */ half: boolean }) | null; taken: Box[]; /** Up: the page does not know it once it has changed size. */ keyboard?: boolean };
/** In a browser: the shape a test gives, `window.playedShape`. `shapechange` says when it changes. */
export async function screenShape(): Promise<Shape> {
  const flat: Shape = { fold: null, taken: [] };
  if (isTauri) return call<Shape>('screen_shape').catch(() => flat);
  return (window as { playedShape?: Shape }).playedShape ?? flat;
}

/** The keyboard, for the field that has the focus: Android takes it away while the phone is folded, and does not bring it back. */
export const showKeyboard = () => (isTauri ? call<void>('show_keyboard').catch(() => {}) : Promise.resolve(window.dispatchEvent(new Event('playedkeyboard'))));

export const tellLanguage = (code: string) => (isTauri ? call<void>('system_language', { code }) : Promise.resolve());

export async function setAppearance(mode: Appearance): Promise<void> {
  if (isTauri) await call('set_appearance', { mode });
}

/** The system's share sheet, on a text. In a browser: copied. */
export async function shareText(title: string, text: string): Promise<'shared' | 'copied'> {
  if (isTauri) {
    await call('share_text', { title, text });
    return 'shared';
  }
  await copyText(text);
  return 'copied';
}

/** The share sheet on a PDF made from `html`, a whole page that loads nothing from outside. */
export async function sharePdf(title: string, html: string): Promise<void> {
  if (isTauri) await call('share_pdf', { title, html });
  else window.open(URL.createObjectURL(new Blob([html], { type: 'text/html' })), '_blank', 'noopener');
}

/** Khairan could not open: once more. Ends when it is open, or fails with why it still is not. */
export const startAgain = () => (isTauri ? call<void>('start_again') : Promise.resolve());
export const loadAgain = () => location.reload();
/** The share sheet on the app's log. In a browser: only noted, for the tests. */
export const shareLog = () => (isTauri ? call<void>('share_log') : Promise.resolve(void document.documentElement.toggleAttribute('data-log-given', true)));

/** Shows an attached file with the system's viewer. `false`: nothing opens it on this phone (a program, an archive, a web page…). */
export const openAttachedFile = (id: number) => (isTauri ? call<boolean>('open_attached_file', { id }) : Promise.resolve(true));
/** The share sheet on an attached file, whatever it is. */
export const shareAttachedFile = (id: number) => (isTauri ? call<void>('share_attached_file', { id }) : Promise.resolve());
/** Android: saves an attached file where the user says. `false`: they changed their mind. */
export const saveAttachedFile = (id: number) => (isTauri ? call<boolean>('save_attached_file', { id }) : Promise.resolve(true));

/** The clock at the top is drawn light, over a page that is dark there, and so are Android's buttons over one that is dark at the bottom.
 * In a browser: only noted, for the tests. */
export async function lightClock(on: boolean, buttons: boolean): Promise<void> {
  if (isTauri) return call('light_clock', { on, buttons });
  document.documentElement.toggleAttribute('data-light-clock', on);
  document.documentElement.toggleAttribute('data-light-buttons', buttons);
}

/** What is on screen is left out of the system's list of open apps. In a browser: only noted, for the tests. */
export async function hideInSwitcher(on: boolean): Promise<void> {
  if (isTauri) await call('hide_in_switcher', { on });
  else document.documentElement.toggleAttribute('data-hidden-in-switcher', on);
}

let playedLock = false;
/** Android: « Verrouiller Khairan ». An iPhone locks its apps itself. */
export const lockOn = () => (isTauri ? call<boolean>('lock_on') : Promise.resolve(playedLock));
/** The system asks first. `no_code`: the phone has none, and cannot have the lock. In a browser: `?lock=no_code`. */
export async function setLock(on: boolean): Promise<'on' | 'off' | 'no_code'> {
  if (isTauri) return call('set_lock', { on });
  if (on && new URLSearchParams(location.search).get('lock') === 'no_code') return 'no_code';
  playedLock = on;
  return on ? 'on' : 'off';
}

/** The photo Android's camera took since `since`, when the page that asked for it was no longer there to receive it. None stays in the
 * folder it went through: with `null`, that is all this does. In a browser: what a test gives, `window.playedPhoto`. */
export async function photoLeft(since: number | null): Promise<Blob | null> {
  const played = () => Uint8Array.from(since ? atob((window as { playedPhoto?: string }).playedPhoto ?? '') : '', (c) => c.charCodeAt(0));
  const bytes = isTauri ? new Uint8Array(await call<ArrayBuffer>('photo_left', { since })) : played();
  return bytes.length ? new Blob([bytes], { type: 'image/jpeg' }) : null;
}

export const openAppSettings = () => (isTauri ? call<void>('open_app_settings') : Promise.resolve());

/** Reads the phone's calendar into the core. `ask`: on the user's tap only, the system asks once. */
export const readCalendar = (ask: boolean) =>
  isTauri ? call<CalendarState>('read_calendar', { ask }) : Promise.resolve<CalendarState>(ask ? 'granted' : 'unknown');

/** Android's back button or gesture: `handler` answers whether something was left. Otherwise, the app is (`MainActivity.kt`). */
export function onSystemBack(handler: () => boolean): () => void {
  const asked = (e: Event) => void (handler() && e.preventDefault());
  window.addEventListener('systemback', asked);
  return () => window.removeEventListener('systemback', asked);
}

export type Allowed = 'granted' | 'denied' | 'unknown' | 'none';
/** iPhone: the camera behind the page, which reads the codes itself (`phone://code`). `none`: this phone has no camera. */
export const startScan = () => call<Allowed>('start_scan');
export const stopScan = () => call<void>('stop_scan');
/** Android: the text of the code in a picture, `width` bytes of grey a line, in base64. */
export const readCode = (width: number, pixels: string) => call<string | null>('read_code', { width, pixels });
/** Whether the app may reach a computer of the same network. `ask`: on the user's tap only. `unknown`: an iPhone does not say. */
export const localNetwork = (ask: boolean) => (isTauri ? call<Allowed>('local_network', { ask }) : Promise.resolve<Allowed>('granted'));

/** Whether the app may use the microphone. `ask`: on the user's tap only, the system asks once. In a browser: `?mic=denied`. */
export const microphone = (ask: boolean) =>
  isTauri ? call<Allowed>('microphone', { ask }) : Promise.resolve<Allowed>(new URLSearchParams(location.search).get('mic') === 'denied' ? 'denied' : 'granted');

/** Whether the app may send notifications. `ask`: on the user's tap only, the system asks once. */
export const notifications = (ask: boolean) => (isTauri ? call<Allowed>('notifications', { ask }) : Promise.resolve<Allowed>('granted'));
let playedReminders = false;
/** The notification before a meeting, on this phone and on the wrist. */
export const remindersOn = () => (isTauri ? call<boolean>('reminders_on') : Promise.resolve(playedReminders));
/** The answer: whether they are on. The system may not let them be. In a browser: `?notifications=denied`. */
export const setReminders = (on: boolean) =>
  isTauri ? call<boolean>('set_reminders', { on }) : Promise.resolve((playedReminders = on && new URLSearchParams(location.search).get('notifications') !== 'denied'));

/** A language this phone can write a meeting in. `ready`: it has it already, else the system fetches it. */
export type TextLanguage = { code: string; ready: boolean };
// In a browser: an iPhone that has French and English. Android offers no choice. `?download=fail`: nothing comes.
const playedLanguages: TextLanguage[] = [{ code: 'fr', ready: true }, { code: 'en', ready: true }, { code: 'es', ready: false }, { code: 'ja', ready: false }];
/** Empty: this phone offers no choice. */
export const textLanguages = (): Promise<TextLanguage[]> => {
  if (isTauri) return call<TextLanguage[]>('text_languages');
  return Promise.resolve(new URLSearchParams(location.search).get('os') === 'android' ? [] : playedLanguages.map((l) => ({ ...l })));
};
/** On the user's tap only: it needs a connection. Done once the phone has it. */
export async function fetchTextLanguage(language: string): Promise<void> {
  if (isTauri) return call('fetch_text_language', { language });
  await new Promise((done) => setTimeout(done, 1000));
  if (new URLSearchParams(location.search).get('download') === 'fail') throw new Error('no network');
  playedLanguages.find((l) => l.code === language)!.ready = true;
}

/** A summary asked for from this phone that is not there yet. `computer`: the name of the one that writes it.
 * `waiting`: it has not heard of it, or does not have the text; `failed`: it says why on its page of the meeting. */
export type AskedReport = { meeting_id: string; computer: string; state: 'waiting' | 'writing' | 'failed' };
type Played = {
  askReport(id: string): void;
  askedReports(): AskedReport[];
  askQuestion(meeting: string, question: string): Request;
  askElsewhere(meeting: string, question: string): Request;
  askedElsewhere(meeting: string): Request[];
  fetchFiles(memo: number, uid: string | null): void;
  filesAnyNetwork(on: boolean): DeviceSyncStatus;
};
const playedCore = () => (window as { __stenoMock?: Played }).__stenoMock;
/** « Générer dès que possible »: asks a linked computer to write the summary with its own AI, once it has the text. In a
 * browser: it comes after a moment. */
export const askReport = async (meeting: string): Promise<void> => (isTauri ? call('ask_report', { meeting }) : playedCore()?.askReport(meeting));
/** Those asked for, the last one last. What becomes of them is told with the meetings. */
export const askedReports = async (): Promise<AskedReport[]> => (isTauri ? call('asked_reports') : (playedCore()?.askedReports() ?? []));

/** Puts a question about a meeting to the AI of a linked computer, on the user's action: it goes at once, or as soon as that computer
 * is within reach. What becomes of it is told by `steno://request`. */
export const askQuestion = async (meeting: string, question: string): Promise<Request> => (isTauri ? call('ask_question', { meeting, question }) : playedCore()!.askQuestion(meeting, question));
/** The same about a meeting that a computer listens to, or listened to: `meeting` is what the devices call it (`DeviceSyncElsewhere.meeting`),
 * and that computer alone answers, from what it has. */
export const askElsewhere = async (meeting: string, question: string): Promise<Request> => (isTauri ? call('ask_elsewhere', { meeting, question }) : playedCore()!.askElsewhere(meeting, question));
/** What was asked about it, the oldest first, also once it is on this phone (`Request.meeting_id`). */
export const askedElsewhere = async (meeting: string): Promise<Request[]> => (isTauri ? call('asked_elsewhere', { meeting }) : (playedCore()?.askedElsewhere(meeting) ?? []));

/** The screen shows this meeting: what the phone has told of it leaves the list of notifications. */
export const meetingSeen = async (meeting: string): Promise<void> => void (isTauri && (await call('meeting_seen', { meeting })));

/** The images the note `memo` still waits for come before all the rest, by any network; or the file `uid` of it, which was touched. In
 * a browser: only noted, for the tests. */
export const fetchFiles = async (memo: number, uid: string | null = null): Promise<void> => (isTauri ? call('fetch_files', { memo, uid }) : playedCore()?.fetchFiles(memo, uid));
/** Whether the images and files of the notes come by any network, or only by one that costs nothing. */
export const filesAnyNetwork = async (on: boolean): Promise<DeviceSyncStatus> => (isTauri ? call('files_any_network', { on }) : playedCore()!.filesAnyNetwork(on));

/** What a notification or a widget that was touched opens. `id`: a meeting or an event of the calendar, by its id or by the key
 * the core gave the widget (`khairan_core::outside`), or a note. */
export type Opened = {
  open: 'meeting' | 'before' | 'start' | 'recording' | 'new' | 'list' | 'photo' | 'note' | 'notes' | 'actions' | 'today' | 'calendar';
  id: string | null;
};
let playedTouch = isTauri ? null : (new URLSearchParams(location.search).get('open') as Opened['open'] | null);
/** The last one touched, given once. In a browser: `?open=list`. */
export function takeOpened(): Promise<Opened | null> {
  if (isTauri) return call<Opened | null>('take_opened');
  const open = playedTouch;
  playedTouch = null;
  return Promise.resolve(open ? { open, id: null } : null);
}
/** Does `what` as if the user had just touched the page: the camera and the keyboard come for a touch only, also when that was on a
 * widget. */
export async function asTouched(what: () => void): Promise<void> {
  if (!isTauri) return what();
  const heard = new AbortController();
  const once = () => {
    heard.abort();
    what();
  };
  // What counts as a touch: on iPhone a word of the app to the page, on Android a key only.
  window.addEventListener('astouched', once, heard);
  window.addEventListener('keydown', (e) => e.key === 'F12' && once(), heard);
  await call('as_touched');
}
export const onOpened = (then: () => void) => heard('phone://opened', then);

/** Seconds of sound this phone has room for, when it says. In a browser: `?room=600`. */
export const recordingRoom = (): Promise<number | null> => {
  if (isTauri) return call<number | null>('recording_room');
  const played = new URLSearchParams(location.search).get('room');
  return Promise.resolve(played === null ? null : Number(played));
};

/** The screen does not turn off by itself. In a browser: only noted, for the tests. */
export async function keepScreenOn(on: boolean): Promise<void> {
  if (isTauri) await call('keep_screen_on', { on });
  else document.documentElement.toggleAttribute('data-screen-on', on);
}

/** A light vibration. In a browser: counted, for the tests. */
export function feel(): void {
  if (isTauri) void call('feel').catch(() => {});
  else document.documentElement.dataset.felt = String(Number(document.documentElement.dataset.felt ?? 0) + 1);
}

/** What writes the text of the meetings (`app/mobile/src/speech.rs`). `total`: bytes still to come when it started, all files together. */
export type SpeechState = {
  state: 'unsupported' | 'missing' | 'fetching' | 'waiting' | 'retrying' | 'installing' | 'failed' | 'ready';
  done: number;
  total: number;
  any_network: boolean;
  why: 'network' | 'space' | 'damaged' | null;
  /** The text is written all the same, without telling the voices apart: only what does that is missing. */
  writes: boolean;
};

// In a browser: `?speech=missing`, and so on. Only the state asked for by the page changes it.
const played: SpeechState = { state: 'ready', done: 0, total: 528_237_616, any_network: false, why: null, writes: false };
const playing = new Set<(s: SpeechState) => void>();
function play(change: Partial<SpeechState> = {}): Promise<SpeechState> {
  if (!playedOnce) {
    playedOnce = true;
    const query = new URLSearchParams(location.search);
    const asked = query.get('speech') as SpeechState['state'] | null;
    const writes = query.has('writes');
    if (asked) Object.assign(played, { state: asked, done: asked === 'missing' || asked === 'failed' ? 0 : writes ? 17_000_000 : 214_000_000, ...(writes && { total: 39_593_762 }), why: asked === 'failed' ? (query.get('why') ?? 'network') : null, writes });
  }
  Object.assign(played, change);
  playing.forEach((then) => then({ ...played }));
  return Promise.resolve({ ...played });
}
let playedOnce = false;

export const speechState = () => (isTauri ? call<SpeechState>('speech_state') : play());
/** Downloads what is missing: on the user's tap only. Goes on with the app closed. */
export const fetchSpeech = async () => void (await (isTauri ? call('speech_fetch') : play({ state: 'fetching', why: null })));
export const cancelSpeech = async () => void (await (isTauri ? call('speech_cancel') : play({ state: 'missing', done: 0 })));
export const speechOverAnyNetwork = async (on: boolean) => void (await (isTauri ? call('speech_any_network', { on }) : play({ any_network: on })));

/** Follows [`speechState`]. */
export function onSpeech(then: (s: SpeechState) => void): () => void {
  if (!isTauri) {
    playing.add(then);
    return () => playing.delete(then);
  }
  return heard('phone://speech', then);
}

/** A meeting whose sound is not all on this phone. `going_on`: the watch still records. */
export type OnWatch = { meeting: string; left_s: number; going_on: boolean };
/** What the user wants on their wrist, and to be told of here and there: `ready`, a report they asked for; `answers`, the answer to a question. */
export type WatchChoice = { meetings: boolean; actions: boolean; mic: boolean; ready: boolean; answers: boolean };
/** The watch paired with this phone (`app/mobile/src/wrist.rs`). `name`: when the system gives one. `notes`: said to the watch, without
 * their text yet. `full`: this phone has no room for the rest. `recorded`: the meetings it recorded lately. */
export type WatchState = WatchChoice & { watch: { name: string | null; app: boolean; near: boolean } | null; waiting: OnWatch[]; notes: number; full: boolean; recorded: string[] };

// In a browser: none, or `?watch=near`, `far`, `bare` (without Khairan on it). An event of the page changes it, for the tests.
const playedWatch: WatchState = { watch: null, meetings: true, actions: true, mic: true, ready: true, answers: true, waiting: [], notes: 0, full: false, recorded: [] };
const watching = new Set<() => void>();
function playWatch(change: Partial<WatchState>): Promise<void> {
  Object.assign(playedWatch, change);
  watching.forEach((then) => then());
  return Promise.resolve();
}
if (!isTauri) {
  const asked = new URLSearchParams(location.search).get('watch');
  if (asked) playedWatch.watch = { name: null, app: asked !== 'bare', near: asked === 'near' };
  window.addEventListener('playedwatch', (e) => void playWatch((e as CustomEvent<Partial<WatchState>>).detail));
}
export const watchState = (): Promise<WatchState> => (isTauri ? call('watch') : Promise.resolve({ ...playedWatch }));
export const setWatch = (choice: WatchChoice) => (isTauri ? call<void>('set_watch', { choice }) : playWatch(choice));
/** The AIs the user lets read what they ask: a watch may ask them too. None any more: what was asked and is not done is given up. */
export const agreeToAi = (ais: readonly DeviceSyncAi[]) => (isTauri ? call<void>('agree_to_ai', { ais }) : Promise.resolve());
/** The text is written from what came, and the rest is erased from the watch. */
export const withoutWatch = (meeting: string) =>
  isTauri ? call<void>('without_watch', { meeting }) : playWatch({ waiting: playedWatch.waiting.filter((w) => w.meeting !== meeting) });
export function onWatch(then: () => void): () => void {
  if (isTauri) return heard('phone://watch', then);
  watching.add(then);
  return () => watching.delete(then);
}

/** What « Exporter mes notes » would write, and what it leaves out unless asked. In a browser: made-up numbers, `?export=none` for none. */
export type ExportCounts = { notes: number; meetings: number; confidential_notes: number; confidential_meetings: number };
export type Exported = { files: number; notes: number; meetings: number };
const exportPlay = () => new URLSearchParams(location.search).get('export');
let playedExport: { cancelled: boolean; tell?: (p: { done: number; total: number }) => void } = { cancelled: false };
export const exportCounts = () =>
  isTauri
    ? call<ExportCounts>('export_counts')
    : Promise.resolve<ExportCounts>(exportPlay() === 'none' ? { notes: 0, meetings: 0, confidential_notes: 0, confidential_meetings: 0 } : { notes: 12, meetings: 8, confidential_notes: 3, confidential_meetings: 1 });
/** Writes the file. `null`: cancelled. In a browser: `?export=slow` stays half way, `?export=parts` makes three files. */
export async function writeExport(confidential: boolean): Promise<Exported | null> {
  if (isTauri) return call<Exported | null>('export_write', { confidential });
  const run = (playedExport = { cancelled: false, tell: playedExport.tell });
  const [notes, meetings] = confidential ? [15, 9] : [12, 8];
  run.tell?.({ done: Math.floor((notes + meetings) / 2), total: notes + meetings });
  while (exportPlay() === 'slow' && !run.cancelled) await new Promise((r) => setTimeout(r, 50));
  return run.cancelled ? null : { files: exportPlay() === 'parts' ? 3 : 1, notes, meetings };
}
export const onExportProgress = (then: (p: { done: number; total: number }) => void) => {
  if (isTauri) return heard('phone://export', then);
  playedExport.tell = then;
  return () => {};
};
export const cancelExport = () => (isTauri ? call<void>('export_cancel') : Promise.resolve(void (playedExport.cancelled = true)));
/** The share sheet on the file just written. In a browser: only noted, for the tests. */
export async function shareExport(): Promise<void> {
  if (isTauri) await call('export_share');
  else document.documentElement.dataset.shared = 'export';
}
/** Android: saves it where the user says. `false`: they changed their mind. */
export const saveExport = () => (isTauri ? call<boolean>('export_save') : playSave());
/** In a browser: counted, and `?export=save-slow` waits for the test to answer. */
async function playSave(): Promise<boolean> {
  const page = document.documentElement.dataset;
  page.saves = String(Number(page.saves ?? 0) + 1);
  while (exportPlay() === 'save-slow' && !page.saved) await new Promise((r) => setTimeout(r, 50));
  return true;
}
