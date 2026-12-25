// Settings save themselves (#1268): a switch or a list at once, a typed field shortly after the
// last key, one save at a time. Three values are kept:
// - `draft`, what the screen shows and the sections change;
// - `core`, the settings as the core last gave them;
// - `base`, the draft as it was last sent. What differs from it was changed since, and wins over
//   `core` (`mergeEdits`).

import { getContext, setContext, untrack } from 'svelte';
import { api } from '../../lib/api';
import { setPrefs } from '../../lib/prefs.svelte';
import { normalizeSettings, withLocalizedConsent } from '../../lib/listening';
import { diffPaths, equal, getPath, mergeEdits, setPath } from '../../lib/merge';
import type { Settings } from '../../lib/types';
import { t } from '../../lib/i18n.svelte';
import { destinations, newDestinations, shortensAudio, shortensTranscripts, type Destinations } from './risks';
import { confirmAgents, confirmShorter } from './confirmations';

/** Delay after the last key before what is typed is saved. */
export const TYPING_DELAY = 800;
/** A save longer than this says « Enregistrement… ». */
const SLOW = 500;
/** How long « Enregistré » stays. */
const SHOWN = 2500;

const COMMAND = 'agent.custom_command';
const TRANSCRIPTS = 'privacy.transcript_retention_days';
const AUDIO = 'privacy.audio_retention_days';

/** Number fields the screen bounds, with their bounds. */
const BOUNDS: [string, number, number][] = [
  ['agent.max_parallel', 1, 4],
  ['agent.live_tool_budget', 1, 50],
  ['agent.live_context_seconds', 10, 900],
  ['correlation.budget', 5, 200],
];

const copy = <T>(v: T): T => JSON.parse(JSON.stringify(v)) as T;
/** A copy: what is written into the result must not reach the values it was merged from. */
const merged = (base: Settings, ours: Settings, theirs: Settings) => copy(mergeEdits(base, ours, theirs).value);
const received = (raw: Settings) => withLocalizedConsent(normalizeSettings(raw));
const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/** The field being typed in: its changes wait for a pause, and nothing rewrites it. */
type Typing = { el: Element; paths: Set<string>; settled: boolean; committed: boolean };

/** Saves and « Annuler » go one after the other, also once the screen is left. */
let queue: Promise<unknown> = Promise.resolve();
function queued<T>(job: () => Promise<T>): Promise<T> {
  const run = queue.then(job);
  queue = run.catch(() => {});
  return run;
}

let current: Autosave | null = null;

/** One more change from a toast: in the screen's draft, or saved directly once it is left. */
export async function changeSettings(change: (s: Settings) => void): Promise<void> {
  if (current?.draft) {
    change(current.draft);
    await current.commit();
    return;
  }
  await queued(async () => {
    const s = await api.getSettings();
    change(s);
    setPrefs(await api.saveSettings(s));
  });
}

export class Autosave {
  draft = $state<Settings | null>(null);
  /** Values that are not saved, by field, with why. */
  refused = $state<Record<string, { value: string; message: string }>>({});
  /** Why the last save failed; the changes stay on screen. */
  failed = $state<string | null>(null);
  status = $state<'' | 'saving' | 'saved'>('');
  /** Whether the draft holds something the core does not have. */
  unsaved = $state(false);

  private core: Settings | null = null;
  private base: Settings | null = null;
  private last: Settings | null = null;
  private lastDestinations: Destinations = {};
  private typing: Typing | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private shownTimer: ReturnType<typeof setTimeout> | undefined;
  private running: Promise<void> | null = null;
  private pending: Settings | null = null;
  /** The save in flight. */
  private sending: Settings | null = null;
  /** What could not be sent: not tried again until it changes, or the user asks. */
  private failedPayload: Settings | null = null;

  /** To call once, from the screen's script. */
  constructor() {
    current = this;
    $effect(() => {
      const now = this.draft && (JSON.parse(JSON.stringify(this.draft)) as Settings);
      untrack(() => this.changed(now));
    });
  }

  destroy() {
    void this.commit();
    clearTimeout(this.shownTimer);
    if (current === this) current = null;
  }

  async load(): Promise<void> {
    // A never-edited consent message is shown in the interface language (not a change to save).
    this.replace(await api.getSettings());
  }

  /** Settings that replace everything on screen (first load, import). */
  replace(raw: Settings) {
    const s = received(raw);
    this.core = s;
    this.base = copy(s);
    this.last = copy(s);
    this.draft = copy(s);
    this.refused = {};
    this.failed = null;
    this.unsaved = false;
    this.remember();
  }

  /** Settings announced by the core: this screen's own save, or a change made elsewhere. */
  external(raw: Settings) {
    if (this.running) {
      this.pending = raw;
      return;
    }
    const s = received(raw);
    if (!this.core || equal(s, this.core)) return;
    this.core = s;
    this.remember();
    this.adopt();
    this.check();
  }

  // ------------------------------------------------------------ what the user does

  /** A key in a text or number field (or a slider moved). */
  typed(el: Element) {
    if (this.typing?.el !== el) this.typing = { el, paths: new Set(), settled: false, committed: false };
    this.typing.settled = false;
    this.typing.committed = false;
    this.emptied(el);
  }

  /**
   * A number field emptied stands for the value saved (or being saved): nothing changes. While it
   * is still being typed in, « forever » is not given back, as that would take the field away.
   */
  emptied(el: Element, leaving = false) {
    if (this.typing?.el !== el || !(el instanceof HTMLInputElement) || el.dataset.empty !== 'saved' || el.value !== '') return;
    const saved = this.sending ?? this.core;
    for (const p of this.typing.paths) {
      const value = getPath(saved, p);
      if (value === null && !leaving) continue;
      // Not `base`: while that save is in flight, the core still holds the value before it.
      setPath(this.draft!, p, value);
      setPath(this.last!, p, value);
    }
    this.check();
  }

  /** A value just put in a field that the user is meant to check: it counts as typed there. */
  hold(el: Element, path: string) {
    this.typing = { el, paths: new Set([path]), settled: true, committed: false };
  }

  /** A click or a choice made on another control. */
  elsewhere(el: EventTarget | null) {
    // Its own label gives it the focus: it was not left.
    const label = el instanceof Element ? el.closest('label') : null;
    if (this.typing && this.typing.el !== el && label?.control !== this.typing.el) this.typing = null;
  }

  /** Whether a value under `path` is refused, or still only on screen after a save that failed. */
  notSaved(path: string): boolean {
    if (Object.keys(this.refused).some((p) => p === path || p.startsWith(`${path}.`))) return true;
    return !!this.failed && !equal(getPath(this.draft, path), getPath(this.core, path));
  }

  /** Nothing to send or in flight: the screen can be left without waiting. */
  get idle(): boolean {
    return !this.running && !this.unsaved;
  }

  /** Enter in the field: saved at once. */
  async commit(): Promise<void> {
    clearTimeout(this.timer);
    if (this.typing) {
      this.emptied(this.typing.el, true);
      this.typing.settled = true;
      this.typing.committed = true;
    }
    await this.pump();
  }

  /** The field is left: everything it holds can be saved and shown as the core has it. */
  left() {
    this.typing = null;
    // After the field's own blur handler (a word added to a list).
    setTimeout(() => {
      this.adopt();
      void this.commit();
    }, 0);
  }

  /** The window lost the focus or is hidden: what was typed is saved, the custom command is not. */
  async flush(): Promise<void> {
    clearTimeout(this.timer);
    if (this.typing) this.typing.settled = true;
    await this.pump();
  }

  /** Escape in a field saved only when left: the saved value comes back. */
  restore() {
    if (!this.typing || !this.draft || !this.core) return;
    for (const p of this.typing.paths) this.putBack(p);
    this.typing = null;
    this.check();
  }

  /** « Réessayer » and ⌘S. */
  async retry(): Promise<void> {
    this.failedPayload = null;
    await this.commit();
    if (!this.unsaved) this.saved();
  }

  /** Throws away what could not be saved. */
  drop() {
    if (!this.draft || !this.core) return;
    for (const p of diffPaths(this.core, this.draft)) this.putBack(p);
    this.refused = {};
    this.failed = null;
    this.failedPayload = null;
    this.typing = null;
    this.check();
  }

  // ------------------------------------------------------------ saving

  private changed(now: Settings | null) {
    if (!now || !this.last) return;
    const paths = diffPaths(this.last, now);
    this.last = now;
    if (!paths.length) return;
    for (const [path, r] of Object.entries(this.refused)) {
      if (JSON.stringify(getPath(now, path)) !== r.value) delete this.refused[path];
    }
    this.check();
    const typing = this.typing;
    if (typing && typing.el === document.activeElement) {
      for (const p of paths) typing.paths.add(p);
      clearTimeout(this.timer);
      this.timer = setTimeout(() => {
        typing.settled = true;
        void this.pump();
      }, TYPING_DELAY);
    } else {
      void this.pump();
    }
  }

  private pump(): Promise<void> {
    this.running ??= queued(async () => {
      try {
        while (await this.step());
      } finally {
        this.running = null;
        const p = this.pending;
        this.pending = null;
        if (p) this.external(p);
        this.check();
      }
    });
    return this.running;
  }

  /** One save; `false` when there is nothing to send. */
  private async step(): Promise<boolean> {
    let plan = this.plan();
    if (!plan) return false;
    if (!(await this.confirmed(plan.payload))) return true;
    // Changed elsewhere while a question was open: merged again, so that it is not overwritten.
    if (this.pending) {
      this.core = received(this.pending);
      this.pending = null;
      plan = this.plan();
      if (!plan) return false;
    }
    const { payload, base } = plan;

    const slow = setTimeout(() => (this.status = 'saving'), SLOW);
    try {
      this.sending = payload;
      const response = await api.saveSettings(payload);
      this.failed = null;
      this.failedPayload = null;
      this.base = base;
      this.accept(response);
      this.saved();
      return true;
    } catch (e) {
      return await this.isolate(payload, base, e);
    } finally {
      this.sending = null;
      clearTimeout(slow);
      if (this.status === 'saving') this.status = '';
    }
  }

  private accept(response: Settings) {
    setPrefs(response);
    this.core = received(response);
    this.remember();
    this.adopt();
  }

  /**
   * A save failed. If the saved settings can still be written, the fault is in a value: the
   * changed fields go one by one, and those the core refuses stay on screen with its reason.
   */
  private async isolate(payload: Settings, base: Settings, error: unknown): Promise<boolean> {
    const before = this.core!;
    try {
      this.accept(await api.saveSettings(copy(before)));
    } catch (e) {
      this.failed = message(e);
      this.failedPayload = payload;
      this.status = '';
      return false;
    }
    let saved = false;
    for (const path of diffPaths(before, payload)) {
      const trial = copy(this.core!);
      setPath(trial, path, getPath(payload, path));
      try {
        const response = await api.saveSettings(trial);
        setPath(this.base!, path, getPath(base, path));
        this.accept(response);
        saved = true;
      } catch (e) {
        this.refused[path] = { value: JSON.stringify(getPath(this.draft, path)), message: message(e) };
      }
    }
    if (saved) this.saved();
    else this.status = '';
    // Nothing to blame: the failure was not a value's after all.
    if (!saved && !Object.keys(this.refused).length) {
      this.failed = message(error);
      this.failedPayload = payload;
      return false;
    }
    return true;
  }

  /** What to send, and what the draft will have been sent as; `null` when nothing is due. */
  private plan(): { payload: Settings; base: Settings } | null {
    if (!this.draft || !this.core || !this.base) return null;
    const core = this.core;
    const draft = copy(this.draft);
    this.validate(draft);
    const payload = merged(this.base, draft, core);
    const base = copy(draft);
    const typing = this.typing;
    const waiting = new Set(typing && !typing.settled ? typing.paths : []);
    if (!typing?.committed) {
      if (typing?.paths.has(COMMAND)) waiting.add(COMMAND);
      if (typing?.paths.has(TRANSCRIPTS) && shortensTranscripts(core, payload)) waiting.add(TRANSCRIPTS);
      if (typing?.paths.has(AUDIO) && shortensAudio(core, payload)) waiting.add(AUDIO);
    }
    for (const p of waiting) {
      setPath(payload, p, getPath(core, p));
      setPath(base, p, getPath(this.base, p));
    }
    for (const p of Object.keys(this.refused)) {
      setPath(payload, p, getPath(core, p));
      setPath(base, p, getPath(core, p));
    }
    payload.report.templates = namedTemplates(payload, core);
    base.report.templates = namedTemplates(base, core);
    if (equal(payload, core)) return null;
    if (this.failedPayload && equal(payload, this.failedPayload)) return null;
    return { payload, base };
  }

  /** Values the screen itself refuses, before the core is asked. */
  private validate(draft: Settings) {
    const refuse = (path: string, message: string) => (this.refused[path] = { value: JSON.stringify(getPath(draft, path)), message });
    for (const [path, min, max] of BOUNDS) {
      const v = getPath(draft, path);
      if (v === getPath(this.core, path)) continue;
      if (typeof v !== 'number' || !Number.isInteger(v) || v < min || v > max) refuse(path, t('Entrez un nombre entier de {min} à {max}.', { min, max }));
    }
    if (!draft.voice.wake_word.trim()) refuse('voice.wake_word', t('Le mot d’appel ne peut pas être vide.'));
  }

  /** Asks for what cannot be taken back; `false` when refused (the controls are put back). */
  private async confirmed(payload: Settings): Promise<boolean> {
    const core = this.core!;
    const agents = newDestinations(this.lastDestinations, payload);
    if (agents.length && !(await confirmAgents(agents))) {
      for (const p of diffPaths(core, payload)) if (/^agent\.(provider|quota_backup|custom_command|tiers\.)/.test(p)) this.putBack(p);
      this.check();
      return false;
    }
    const transcripts = shortensTranscripts(core, payload);
    const audio = shortensAudio(core, payload);
    if ((transcripts || audio) && !(await confirmShorter(core, payload))) {
      if (transcripts) this.putBack(TRANSCRIPTS);
      if (audio) this.putBack(AUDIO);
      this.check();
      return false;
    }
    return true;
  }

  private putBack(path: string) {
    const value = getPath(this.core, path);
    setPath(this.draft!, path, value);
    setPath(this.base!, path, value);
    setPath(this.last!, path, value);
  }

  private remember() {
    for (const [use, to] of Object.entries(destinations(this.core!))) if (to) this.lastDestinations[use] = to;
  }

  /** Shows what the core has in every field not changed since it was sent, and not being typed. */
  private adopt() {
    const { core, draft } = this;
    if (!core || !draft || !this.base) return;
    const now = copy(draft);
    const next = merged(this.base, now, core);
    const base = copy(core);
    const held = this.typing && this.typing.el === document.activeElement ? this.typing.paths : [];
    for (const p of held) {
      setPath(next, p, getPath(now, p));
      setPath(base, p, getPath(this.base, p));
    }
    for (const p of Object.keys(this.refused)) {
      setPath(next, p, getPath(now, p));
      setPath(base, p, getPath(core, p));
    }
    // A new format takes the id the core gave it, even while it is being typed.
    const taken = new Set(next.report.templates.map((x) => x.id));
    for (const template of next.report.templates) {
      if (template.id) continue;
      const mine = core.report.templates.find((x) => !taken.has(x.id) && x.name === template.name.trim());
      if (!mine) continue;
      template.id = mine.id;
      taken.add(mine.id);
    }
    this.base = base;
    for (const p of diffPaths(now, next)) {
      setPath(draft, p, getPath(next, p));
      setPath(this.last!, p, getPath(next, p));
    }
  }

  /** Updates `unsaved`. */
  private check() {
    const { core, draft, base } = this;
    if (!core || !draft || !base) return;
    const now = copy(draft);
    const next = merged(base, now, core);
    // A row just added and still blank holds nothing to lose.
    next.report.templates = next.report.templates.filter((x) => x.id || x.name.trim() || x.instructions.trim());
    this.unsaved = !equal(next, core);
    if (!this.unsaved) this.failed = null;
  }

  private saved() {
    this.status = 'saved';
    clearTimeout(this.shownTimer);
    this.shownTimer = setTimeout(() => (this.status = ''), SHOWN);
  }
}

/** The formats as they can be saved: an unnamed one waits, and a saved one keeps its name meanwhile. */
function namedTemplates(s: Settings, core: Settings): Settings['report']['templates'] {
  return s.report.templates.flatMap((template) => {
    if (template.name.trim()) return [template];
    const saved = template.id && core.report.templates.find((x) => x.id === template.id);
    return saved ? [{ ...template, name: saved.name }] : [];
  });
}

const KEY = Symbol('autosave');
export const provideAutosave = (autosave: Autosave) => setContext(KEY, autosave);
export const useAutosave = () => getContext<Autosave | undefined>(KEY);
