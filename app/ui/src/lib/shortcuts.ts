// Rules for the global shortcuts (`audio.shortcuts`), a port of
// `crates/khairan-core/src/settings/shortcut.rs`: `fixtures/shortcuts/rules.json` keeps the two
// identical. Two forms are accepted: one or two different modifiers with exactly one other key
// (`Ctrl+Alt+D`), or the same modifier twice (`Alt+Alt`, a double press, watched by the audio
// sidecar). An empty text is a shortcut that is off.

import { t, tk } from './i18n.svelte';
import { isLinux, isMac, isWindows } from './platform';

/**
 * The refusal text, as in the core (`ShortcutError::message`): the keys as the system names them
 * (#1121), as the settings screen's hint does; macOS symbols elsewhere.
 */
export const SHORTCUT_REFUSAL = isLinux
  ? tk('Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Super avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj')
  : isWindows
    ? tk('Un raccourci doit combiner une ou deux touches comme Ctrl, Alt, Maj ou Win avec une autre touche, ou appuyer deux fois sur une touche comme Alt ou Maj')
    : tk('Un raccourci doit combiner une ou deux touches comme ⌃ ⌥ ⇧ ⌘ avec une autre touche, ou appuyer deux fois sur une touche comme ⌥ ou ⇧');

/** The shortcuts, in the order of the settings screen (adding an id is one line here). */
export const SHORTCUT_IDS = [
  { id: 'toggle', label: tk('Démarrer / arrêter l’écoute') },
  { id: 'aside', label: tk('Aparté (maintenir)') },
  { id: 'quick_note', label: tk('Demande rapide') },
  { id: 'mark', label: tk('Marquer ce moment') },
  { id: 'dictate', label: tk('Dicter une note (maintenir)') },
  { id: 'dictate_here', label: tk('Dicter ici (maintenir)') },
  { id: 'new_note', label: tk('Nouvelle note') },
  { id: 'capture', label: tk('Capture rapide') },
] as const;

export type ShortcutId = (typeof SHORTCUT_IDS)[number]['id'];

/** Those this system offers: the Linux sidecar cannot write where the cursor is. */
export const offeredShortcuts = () => SHORTCUT_IDS.filter((s) => s.id !== 'dictate_here' || isMac || isWindows);
export type ShortcutKind = 'off' | 'keys' | 'double';
export type ShortcutCheck = { kind: ShortcutKind; canonical: string } | { error: true };

/** Canonical order of the modifiers. */
const TOKENS = ['Ctrl', 'Alt', 'Shift', 'Cmd', 'Fn'] as const;
type Modifier = (typeof TOKENS)[number];

function parseModifier(part: string): Modifier | null {
  switch (part.toLowerCase()) {
    case 'ctrl': case 'control': case '⌃': return 'Ctrl';
    case 'alt': case 'option': case 'opt': case '⌥': return 'Alt';
    case 'shift': case '⇧': return 'Shift';
    case 'cmd': case 'command': case 'meta': case 'super': case '⌘': return 'Cmd';
    case 'fn': return 'Fn';
    default: return null;
  }
}

/** A single character is uppercased; a name keeps its letters with the first one uppercased. */
function normalizeKey(key: string): string {
  const [first, ...rest] = [...key];
  return first === undefined ? '' : first.toUpperCase() + rest.join('');
}

export function checkShortcut(text: string): ShortcutCheck {
  const trimmed = text.trim();
  if (trimmed === '') return { kind: 'off', canonical: '' };
  const parts = trimmed.split('+').map((p) => p.trim());
  if (parts.some((p) => p === '')) return { error: true };
  const parsed = parts.map((p) => ({ mod: parseModifier(p), part: p }));
  if (parsed.length === 2 && parsed[0].mod && parsed[0].mod === parsed[1].mod) {
    return { kind: 'double', canonical: `${parsed[0].mod}+${parsed[0].mod}` };
  }
  const mods = parsed.flatMap((p) => (p.mod ? [p.mod] : [])).sort((a, b) => TOKENS.indexOf(a) - TOKENS.indexOf(b));
  const others = parsed.filter((p) => !p.mod).map((p) => p.part);
  if (others.length !== 1) return { error: true };
  const distinct = mods.every((m, i) => i === 0 || m !== mods[i - 1]);
  if (mods.length === 0 || mods.length > 2 || !distinct || mods.includes('Fn')) return { error: true };
  return { kind: 'keys', canonical: [...mods, normalizeKey(others[0])].join('+') };
}

/** True for a double press: watched by the audio sidecar, not by the global shortcut plugin. */
export function onSidecar(text: string): boolean {
  const c = checkShortcut(text);
  return 'kind' in c && c.kind === 'double';
}

/**
 * Why this system cannot use `text` for the shortcut, or null. On Windows, Alt pressed alone gives the keyboard to the
 * menu of the app in front, and Win opens the Start menu: what « Dicter ici » types would go there and not where the cursor is.
 */
export function unusableHere(id: ShortcutId, text: string): string | null {
  const c = checkShortcut(text);
  if (!isWindows || id !== 'dictate_here' || !('kind' in c)) return null;
  if (c.canonical === 'Alt+Alt') return t('Sous Windows, un appui seul sur Alt donne le clavier au menu de l’app : votre texte n’irait pas là où est le curseur. Choisissez par exemple Ctrl deux fois.');
  if (c.canonical === 'Cmd+Cmd') return t('Sous Windows, un appui seul sur la touche Windows ouvre le menu Démarrer : votre texte n’irait pas là où est le curseur. Choisissez par exemple Ctrl deux fois.');
  return null;
}

/** The id of another shortcut that holds the same value as `text`, or null. */
export function shortcutTakenBy(text: string, id: ShortcutId, all: Record<ShortcutId, string>): ShortcutId | null {
  const c = checkShortcut(text);
  if (!('kind' in c) || c.kind === 'off') return null;
  for (const other of SHORTCUT_IDS) {
    if (other.id === id) continue;
    const o = checkShortcut(all[other.id] ?? '');
    if ('kind' in o && o.canonical === c.canonical) return other.id;
  }
  return null;
}

export type RecordingResult = { text: string } | { error: string } | { cancelled: true };
type KeyEvent = { key: string; code: string; timeStamp: number };

/** `KeyboardEvent.key` of the modifiers. WebKitGTK may name the Super key `Super`, `OS` or `Hyper`. */
const MODIFIER_KEYS: Record<string, Modifier> = {
  Control: 'Ctrl', Alt: 'Alt', Shift: 'Shift', Meta: 'Cmd', Super: 'Cmd', OS: 'Cmd', Hyper: 'Cmd', Fn: 'Fn',
};
/** Two presses count when the second comes within this delay of the first. */
export const DOUBLE_PRESS_MS = 400;

/**
 * The name of a non-modifier key, as the global shortcut plugin writes it. On macOS the plugin
 * registers key positions, so the position (`code`) is named. On Windows and Linux it looks the
 * letter up in the user's layout: a letter a–z typed (`key`, A on the Q position of an AZERTY
 * keyboard) is named as typed; anything else (AltGr characters such as €, digits, named keys)
 * keeps the position.
 */
export function keyName(code: string, key: string, mac: boolean): string {
  if (!mac && /^[a-z]$/i.test(key)) return key.toUpperCase();
  let m: RegExpMatchArray | null;
  if ((m = code.match(/^Key([A-Z])$/))) return m[1];
  if ((m = code.match(/^Digit(\d)$/))) return m[1];
  if ((m = code.match(/^Arrow(Up|Down|Left|Right)$/))) return m[1];
  if (code) return code;
  return key.length === 1 ? key.toUpperCase() : key;
}

/**
 * Records one shortcut from key events. Pure: it never runs a global action. A result ends the
 * recording; `null` means it goes on. After a lone modifier tap, the caller calls `expire` once
 * `DOUBLE_PRESS_MS` have passed since `pendingSince`.
 */
export class ShortcutRecording {
  /** Modifiers held now, and every one pressed since the last key was up. */
  private down = new Set<Modifier>();
  private peak = new Set<Modifier>();
  private pending: Modifier | null = null;
  private firstPress = 0;
  /** A result was given while modifiers are held: ignore the keys until they are released. */
  private settled = false;

  constructor(private readonly mac: boolean) {}

  /** Time (event clock) of the first press of a possible double press, or null. */
  get pendingSince(): number | null {
    return this.pending ? this.firstPress : null;
  }

  private token(m: Modifier): string {
    return m === 'Cmd' && !this.mac ? 'Super' : m;
  }

  private settle(r: RecordingResult): RecordingResult {
    this.settled = this.down.size > 0;
    this.pending = null;
    this.peak.clear();
    return r;
  }

  private refuse(): RecordingResult {
    return this.settle({ error: SHORTCUT_REFUSAL });
  }

  private validated(mods: Modifier[], key: string | null): RecordingResult {
    const text = [...mods.map((m) => this.token(m)), ...(key ? [key] : [])].join('+');
    return 'error' in checkShortcut(text) ? this.refuse() : this.settle({ text });
  }

  keydown(e: KeyEvent): RecordingResult | null {
    const mod = MODIFIER_KEYS[e.key];
    if (this.settled) {
      if (mod) this.down.add(mod);
      return null;
    }
    if (mod) {
      if (this.down.has(mod)) return null; // auto-repeat
      if (this.pending && e.timeStamp - this.firstPress > DOUBLE_PRESS_MS) this.pending = null;
      if (this.pending === mod && this.down.size === 0) {
        this.down.add(mod);
        return this.validated([mod, mod], null);
      }
      if (this.pending) this.pending = null;
      if (this.down.size === 0) this.firstPress = e.timeStamp;
      this.down.add(mod);
      this.peak.add(mod);
      return null;
    }
    if (e.key === 'Escape' && this.down.size === 0) return this.settle({ cancelled: true });
    const mods = TOKENS.filter((m) => this.down.has(m));
    if (mods.length === 0) return this.refuse();
    return this.validated(mods, keyName(e.code, e.key, this.mac));
  }

  keyup(e: KeyEvent): RecordingResult | null {
    const mod = MODIFIER_KEYS[e.key];
    // The second: pressed before the recording, in another window.
    if (!mod || !this.down.delete(mod)) return null;
    if (this.down.size > 0) return null;
    if (this.settled) {
      this.settled = false;
      this.peak.clear();
      return null;
    }
    if (this.peak.size === 1) {
      this.pending = [...this.peak][0];
      this.peak.clear();
      return null;
    }
    return this.refuse();
  }

  /** Called when the window of a double press is over. */
  expire(now: number): RecordingResult | null {
    if (!this.pending || now - this.firstPress <= DOUBLE_PRESS_MS) return null;
    this.pending = null;
    return { error: SHORTCUT_REFUSAL };
  }
}
