// The phone the page runs on: iPhone or Android, the size of the system's text, and the part of the
// screen the keyboard leaves. `html` carries them for `mobile.css`.
import { keepFocus } from './focus';
import { lessTransparency, screenShape, showKeyboard, textScale } from './native';

export type Os = 'ios' | 'android';

/** `?os=android` in a browser (development, tests). */
export function detectOs(userAgent: string, forced?: string | null): Os {
  if (forced === 'ios' || forced === 'android') return forced;
  return /Android/i.test(userAgent) ? 'android' : 'ios';
}
export const os: Os = detectOs(navigator.userAgent, new URLSearchParams(location.search).get('os'));
export const isAndroid = os === 'android';

export const screen = $state({ keyboard: false, writing: false, scale: 1 });

/** 1 to 2: smaller than the design's own size, a text would only be harder to read. */
export const boundedScale = (scale: number) => (Number.isFinite(scale) ? Math.min(2, Math.max(1, scale)) : 1);

function applyScale(scale: number) {
  screen.scale = boundedScale(scale);
  // Every size of text is in `rem`, 10 px at the usual size.
  document.documentElement.style.fontSize = `${10 * screen.scale}px`;
}

/** Less than this is the browser's own furniture, not a keyboard. */
const KEYBOARD_PX = 120;
/** The time a keyboard takes to go away. */
const CLOSING_MS = 350;
/** Android takes the keyboard away as the phone is folded, just before the page changes size. */
const FOLDING_MS = 1500;
/** The time it takes to be where it stays. */
const SETTLING_MS = 700;
const NO_TEXT = ['button', 'checkbox', 'color', 'date', 'file', 'hidden', 'image', 'radio', 'range', 'reset', 'submit'];
/** Whether a keyboard may be up for `el`. */
function takesText(el: Element | null): boolean {
  if (el instanceof HTMLInputElement) return !NO_TEXT.includes(el.type);
  return el instanceof HTMLTextAreaElement || (el instanceof HTMLElement && el.isContentEditable);
}
/** What was being written when the keyboard went, for as long as it may be the fold that took it. */
let cut: { back: () => void; at: number; waits: boolean } | null = null;
const mayBeFolding = (c: { at: number; waits: boolean }) => c.waits || performance.now() - c.at < FOLDING_MS;

/** Once the app is on the screen. */
export const inFront = () =>
  new Promise<void>((done) => {
    const seen = () => {
      if (document.visibilityState === 'hidden') return;
      document.removeEventListener('visibilitychange', seen);
      done();
    };
    document.addEventListener('visibilitychange', seen);
    seen();
  });

/** For the `blur` of a field whose words are sent once it is left: runs `done`, unless it is only the app that is left, or the
 * keyboard taken away as the phone is folded, after which the writing goes on. */
export function onceLeft(field: HTMLElement, done: () => void): void {
  if (document.activeElement === field) return;
  if (cut && mayBeFolding(cut)) setTimeout(() => onceLeft(field, done), CLOSING_MS);
  else done();
}

function followKeyboard() {
  const view = window.visualViewport;
  if (!view) return;
  const root = document.documentElement;
  /** The page without a keyboard, as last seen. */
  let tallest = 0;
  let width = 0;
  /** The height left by a keyboard that is thought to be up, after a change of width. */
  let believed: number | null = null;
  /** Until then the keyboard comes and goes with the sizes the page is given, and nothing is to be read in them. */
  let settling = 0;
  const settled = async () => {
    const my = ++settling;
    const wait = () => new Promise((r) => setTimeout(r, SETTLING_MS));
    await wait();
    let up = (await screenShape()).keyboard;
    if (!up && my === settling && believed !== null) {
      await showKeyboard();
      await wait();
      up = (await screenShape()).keyboard;
    }
    if (my !== settling) return;
    settling = 0;
    if (believed === null) return;
    believed = up ? view.height : null;
    if (!up) tallest = Math.max(window.innerHeight, view.height);
    fit();
    if (!up) cut = null;
  };
  const goOn = () => {
    const was = cut;
    cut = null;
    if (!was || !mayBeFolding(was)) return;
    was.back();
    void showKeyboard();
  };
  const fit = () => {
    const was = screen.keyboard;
    const writing = takesText(document.activeElement);
    const turned = width !== window.innerWidth;
    width = window.innerWidth;
    // A phone turned, or an app given half of the screen, is smaller for good.
    tallest = Math.max(writing && !turned ? tallest : 0, window.innerHeight, view.height);
    // Folded or turned in the middle of a word: the page is given the size left by the keyboard, so nothing here says
    // whether it is still up. It is, until the phone answers, and it is asked for again when it is not.
    if (!writing) believed = null;
    if (was && writing && turned) {
      believed = view.height;
      void settled();
    } else if (believed !== null && !settling && Math.abs(view.height - believed) > KEYBOARD_PX) {
      // It has just come back, or gone: the page is as high as it can be without it.
      tallest = Math.max(believed, window.innerHeight, view.height);
      believed = null;
    }
    screen.keyboard = writing && (believed !== null || tallest - view.height > KEYBOARD_PX);
    // Android's back button closes the keyboard and leaves the caret where it was: the writing is
    // over all the same, and the tabs come back. An app sent to the background keeps its caret, and
    // a button that has the focus since keeps it.
    if (isAndroid && was && writing && !screen.keyboard && document.visibilityState === 'visible') {
      cut = { back: keepFocus(), at: performance.now(), waits: false };
      (document.activeElement as HTMLElement | null)?.blur();
    }
    if (turned && cut && document.visibilityState === 'visible') goOn();
    root.classList.toggle('kb', screen.keyboard);
    // With nothing being written the page has the whole screen: iOS 26.0 goes on counting a part of the keyboard that is gone
    // (https://bugs.webkit.org/show_bug.cgi?id=297779).
    root.style.setProperty('--view-h', `${writing ? view.height : Math.max(window.innerHeight, view.height)}px`);
    root.style.setProperty('--view-top', `${writing ? view.offsetTop : 0}px`);
  };
  view.addEventListener('resize', fit);
  view.addEventListener('scroll', fit);
  if (isAndroid) {
    // Folded, a phone may show its lock screen first: the size changes once it is passed.
    document.addEventListener('visibilitychange', () => {
      if (cut && document.visibilityState === 'hidden') cut.waits ||= performance.now() - cut.at < FOLDING_MS;
    });
    // The user went on with something else.
    document.addEventListener('pointerdown', () => (cut = null), true);
  }
  // The size may have changed for another reason meanwhile: nothing else would say that no keyboard is left, or that one stayed up
  // from a field to the next.
  for (const moved of ['focusin', 'focusout']) document.addEventListener(moved, () => setTimeout(fit, CLOSING_MS));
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
  const read = () => {
    void textScale().then(applyScale);
    if (!isAndroid) void lessTransparency().then((less) => document.documentElement.classList.toggle('solid', less));
  };
  read();
  // Both are changed in the system's settings: read again when the app comes back.
  document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && read());
  // Or from the quick settings, over the app: the native side says so (`PhonePlugin`).
  for (const change of ['textsizechange', 'transparencychange']) window.addEventListener(change, read);
  followKeyboard();
}
