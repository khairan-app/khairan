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

export const openAttachedFile = (id: number) => (isTauri ? call<void>('open_attached_file', { id }) : Promise.resolve());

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
