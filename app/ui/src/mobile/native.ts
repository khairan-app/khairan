// What the phone itself does for the page, through the app's own commands (`app/mobile/src/commands.rs`).
// In a browser (tests, development), the nearest thing a browser has.
import { isTauri } from '../lib/api';
import { copyText } from '../lib/ui.svelte';

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  try {
    return await invoke<T>(cmd, args);
  } catch (e) {
    throw new Error(typeof e === 'object' && e !== null && 'message' in e ? String(e.message) : String(e));
  }
}

export type Appearance = 'system' | 'light' | 'dark';
export type CalendarState = 'granted' | 'denied' | 'unknown';

/** The size of the system's text, 1 when the user left it alone. */
export async function textScale(): Promise<number> {
  if (isTauri) return call<number>('text_scale').catch(() => 1);
  const forced = Number(new URLSearchParams(location.search).get('scale'));
  return forced > 0 ? forced : 1;
}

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

/** Shows an attached file with the system's viewer. `false`: nothing opens it on this phone (a program, an archive, a web page…). */
export const openAttachedFile = (id: number) => (isTauri ? call<boolean>('open_attached_file', { id }) : Promise.resolve(true));
/** The share sheet on an attached file, whatever it is. */
export const shareAttachedFile = (id: number) => (isTauri ? call<void>('share_attached_file', { id }) : Promise.resolve());
/** Android: saves an attached file where the user says. `false`: they changed their mind. */
export const saveAttachedFile = (id: number) => (isTauri ? call<boolean>('save_attached_file', { id }) : Promise.resolve(true));

/** The clock at the top is drawn light, over a page that is dark there. In a browser: only noted, for the tests. */
export async function lightClock(on: boolean): Promise<void> {
  if (isTauri) await call('light_clock', { on });
  else document.documentElement.toggleAttribute('data-light-clock', on);
}

/** What is on screen is left out of the system's list of open apps. In a browser: only noted, for the tests. */
export async function hideInSwitcher(on: boolean): Promise<void> {
  if (isTauri) await call('hide_in_switcher', { on });
  else document.documentElement.toggleAttribute('data-hidden-in-switcher', on);
}

export const openAppSettings = () => (isTauri ? call<void>('open_app_settings') : Promise.resolve());

/** Reads the phone's calendar into the core. `ask`: on the user's tap only, the system asks once. */
export const readCalendar = (ask: boolean) =>
  isTauri ? call<CalendarState>('read_calendar', { ask }) : Promise.resolve<CalendarState>(ask ? 'granted' : 'unknown');

/** Android's back button or gesture: `handler` answers whether something was left. */
export async function onSystemBack(handler: () => boolean): Promise<void> {
  if (!isTauri) return;
  const { onBackButtonPress } = await import('@tauri-apps/api/app');
  await onBackButtonPress(() => {
    if (!handler()) void call('leave_app').catch(() => {});
  });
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

/** The screen does not turn off by itself. In a browser: only noted, for the tests. */
export async function keepScreenOn(on: boolean): Promise<void> {
  if (isTauri) await call('keep_screen_on', { on });
  else document.documentElement.toggleAttribute('data-screen-on', on);
}

/** What writes the text of the meetings (`app/mobile/src/speech.rs`). `total`: bytes, all files together. */
export type SpeechState = {
  state: 'unsupported' | 'missing' | 'fetching' | 'waiting' | 'installing' | 'failed' | 'ready';
  done: number;
  total: number;
  any_network: boolean;
  why: 'network' | 'space' | 'damaged' | null;
};

// In a browser: `?speech=missing`, and so on. Only the state asked for by the page changes it.
const played: SpeechState = { state: 'ready', done: 0, total: 529_000_000, any_network: false, why: null };
const playing = new Set<(s: SpeechState) => void>();
function play(change: Partial<SpeechState> = {}): Promise<SpeechState> {
  if (!playedOnce) {
    playedOnce = true;
    const query = new URLSearchParams(location.search);
    const asked = query.get('speech') as SpeechState['state'] | null;
    if (asked) Object.assign(played, { state: asked, done: asked === 'missing' || asked === 'failed' ? 0 : 214_000_000, why: asked === 'failed' ? (query.get('why') ?? 'network') : null });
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
  let off: (() => void) | null = null;
  let over = false;
  void import('@tauri-apps/api/event').then(async ({ listen }) => {
    off = await listen<SpeechState>('phone://speech', (e) => then(e.payload));
    if (over) off();
  });
  return () => {
    over = true;
    off?.();
  };
}
