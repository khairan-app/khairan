// The phone the page runs on: iPhone or Android, the size of the system's text, and the part of the
// screen the keyboard leaves. `html` carries them for `mobile.css`.
import { textScale } from './native';

export type Os = 'ios' | 'android';

/** `?os=android` in a browser (development, tests). */
export function detectOs(userAgent: string, forced?: string | null): Os {
  if (forced === 'ios' || forced === 'android') return forced;
  return /Android/i.test(userAgent) ? 'android' : 'ios';
}
export const os: Os = detectOs(navigator.userAgent, new URLSearchParams(location.search).get('os'));
export const isAndroid = os === 'android';

/** Above it, the lines of the lists are stacked rather than cut. */
const LARGE = 1.3;
export const screen = $state({ large: false, keyboard: false, writing: false });

/** 1 to 2: smaller than the design's own size, a text would only be harder to read. */
export const boundedScale = (scale: number) => (Number.isFinite(scale) ? Math.min(2, Math.max(1, scale)) : 1);

function applyScale(scale: number) {
  const s = boundedScale(scale);
  screen.large = s >= LARGE;
  const root = document.documentElement;
  // Every size of text is in `rem`, 10 px at the usual size.
  root.style.fontSize = `${10 * s}px`;
  root.classList.toggle('xl', screen.large);
}

/** Less than this is the browser's own furniture, not a keyboard. */
const KEYBOARD_PX = 120;
function followKeyboard() {
  const view = window.visualViewport;
  if (!view) return;
  const root = document.documentElement;
  let tallest = 0;
  const fit = () => {
    tallest = Math.max(tallest, window.innerHeight, view.height);
    const was = screen.keyboard;
    screen.keyboard = tallest - view.height > KEYBOARD_PX;
    // Android's back button closes the keyboard and leaves the caret where it was: the writing is
    // over all the same, and the tabs come back. An app sent to the background keeps its caret.
    if (isAndroid && was && !screen.keyboard && document.visibilityState === 'visible') (document.activeElement as HTMLElement | null)?.blur();
    root.classList.toggle('kb', screen.keyboard);
    root.style.setProperty('--view-h', `${view.height}px`);
    root.style.setProperty('--view-top', `${view.offsetTop}px`);
  };
  view.addEventListener('resize', fit);
  view.addEventListener('scroll', fit);
  fit();
}

/** A note is being written: its bar takes the place of the tabs, even when no keyboard shows (one that is plugged in). */
export function setWriting(on: boolean): void {
  screen.writing = on;
  document.documentElement.classList.toggle('wr', on);
}

export function startSystem(): void {
  document.documentElement.classList.add(os);
  applyScale(1);
  const read = () => void textScale().then(applyScale);
  read();
  // The size is changed in the system's settings: read again when the app comes back.
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && read());
  // Or from the quick settings, over the app: the native side says so (`PhonePlugin`).
  window.addEventListener('textsizechange', read);
  followKeyboard();
}
