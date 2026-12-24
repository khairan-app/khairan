// References in the note editor (`[label](steno:kind/id)`, issue #1092): each one shows as a chip
// with its target's current title. The titles come from the host (`resolve_links`), asked for the
// visible references only, in batches; until one answers, the chip shows the typed label. The
// document is never changed here: chips are decorations drawn by the live preview.
import { sayIfTrashed } from '../meetingTrash';
import { syntaxTree } from '@codemirror/language';
import { Facet, Prec, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  keymap,
  type ViewUpdate,
} from '@codemirror/view';
import { ICON_PATHS } from '../components/Icon.svelte';
import { locale, t } from '../i18n.svelte';
import { toast, toastError } from '../ui.svelte';
import { refKey, scanLine, scanReferences, scanWikilinkLine, titleLabel, type ScannedReference, type ScannedWikilink } from '../references';
import { REFERENCE_SCAN } from './linkMatch';
import { LONG_BLOCK } from './noteMarkdown';
import type { Action, LinkKind, LinkRef, LinkTarget, ResolvedLink } from '../types';

/** What the editor asks of the screen that hosts it. */
export type ReferenceHost = {
  resolve(links: LinkRef[]): Promise<ResolvedLink[]>;
  /**
   * The note each `[[Name]]` means in the linked folder of the note being edited, in the order
   * given (`null`: it stays text); `null` when it cannot be told yet (the note is not created).
   * Absent where wikilinks mean nothing (a meeting's notes).
   */
  resolveWikilinks?(names: string[]): Promise<(ResolvedLink | null)[] | null>;
  /** The core's targets, in its order: at most `FIND_LIMIT`, and fewer only when there is no other match. */
  find(query: string, kinds: LinkKind[]): Promise<LinkTarget[]>;
  createNote(title: string): Promise<number | null>;
  /**
   * A note created from the menu was answered after the editor was destroyed (the page was left):
   * `body` is the editor's last text with the reference inserted, to save in its place; `created`
   * is the new note, which must not stay behind empty and uncited (#1108).
   */
  createdAfterClose?(body: string, created: number): void;
  open(r: ResolvedLink): void;
  picked(t: LinkTarget): void;
  /** The note being edited, `null` while it is not created yet: its own body saves leave the chips alone. */
  selfId?: () => number | null;
  /** Writes an action's status. Where given, the box of an item that starts with one is its status (`actionBoxes.ts`). */
  setActionStatus?: (id: number, done: boolean) => Promise<unknown>;
  /** Whether the note is confidential now. */
  confidential?: () => boolean;
  /** The actions of a meeting's summary, and every open action, for the `/` menu (`actionMenu.ts`). */
  meetingActions?: (meetingId: string) => Promise<Action[]>;
  openActions?: () => Promise<Action[]>;
};

/** The host of the editor's references. */
export const hostFacet = Facet.define<ReferenceHost, ReferenceHost | undefined>({ combine: (hosts) => hosts[0] });

/** Wait after a change before the visible references are resolved. */
const RESOLVE_AFTER_MS = 150;
/** Most references per `resolve` call (the core's bound). */
export const RESOLVE_BATCH = 500;

/** Resolutions to add to the editor's (they replace earlier ones for the same reference). */
export const setResolved = StateEffect.define<ResolvedLink[]>();
/** Makes the resolver ask again for every visible reference (`refreshReferences`). */
const resetResolved = StateEffect.define<null>();

/** The last resolution of each reference, by `refKey`. */
export const resolvedField = StateField.define<ReadonlyMap<string, ResolvedLink>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<string, ResolvedLink> | null = null;
    for (const e of tr.effects)
      if (e.is(setResolved))
        for (const r of e.value) (next ??= new Map(value)).set(refKey(r), r);
    return next ?? value;
  },
});

/** What wikilink names mean, to add to the editor's: a note, or `null` for one that stays text. */
export const setWikilinks = StateEffect.define<readonly (readonly [string, LinkRef | null])[]>();
/** Makes the resolver ask again what every visible wikilink means (`refreshWikilinks`). */
const resetWikilinks = StateEffect.define<null>();

/** The note each wikilink name means, by the name as typed; a name that stays text is absent. */
export const wikilinksField = StateField.define<ReadonlyMap<string, LinkRef>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<string, LinkRef> | null = null;
    for (const e of tr.effects)
      if (e.is(setWikilinks))
        for (const [name, ref] of e.value) {
          if (ref) (next ??= new Map(value)).set(name, ref);
          else if ((next ?? value).has(name)) (next ??= new Map(value)).delete(name);
        }
    return next ?? value;
  },
});

/** Whether the update brought resolutions, so chips must be drawn again. */
export function referencesChanged(u: ViewUpdate): boolean {
  return u.transactions.some((tr) => tr.effects.some((e) => e.is(setResolved) || e.is(setWikilinks)));
}

/**
 * The references around `ranges`, in document order, outside fenced code (read from the syntax
 * tree). Each line goes through the same scanner as the core's, so a chip shows exactly where the
 * core counts a reference. A line of up to `LONG_BLOCK` units is read whole. A longer one is read
 * within `REFERENCE_SCAN` of the ranges only, so a 1 MiB line stays cheap: a reference is shorter
 * than that, so one with any part inside a range is found. Within its first `LONG_BLOCK` units the
 * reading starts at the line's start, with code spans; past them its backticks read as plain text,
 * as the live preview shows that tail (`LongBlockTail`), since a code span may open before.
 */
export function referencesIn(state: EditorState, ranges: readonly { from: number; to: number }[]): ScannedReference[] {
  return scanAround(state, ranges, scanLine);
}

/** The wikilinks around `ranges`, read as [`referencesIn`] reads the references. */
function wikilinksIn(state: EditorState, ranges: readonly { from: number; to: number }[]): ScannedWikilink[] {
  return scanAround(state, ranges, scanWikilinkLine);
}

/** What shows as a chip: a reference, or a wikilink that means a note (`typed`: the text it shows). */
export type Chip = ScannedReference & { typed?: string };

/** The chips around `ranges`, in document order: the references, and the wikilinks that mean a note. */
export function chipsIn(state: EditorState, ranges: readonly { from: number; to: number }[]): Chip[] {
  const refs: Chip[] = referencesIn(state, ranges);
  const known = state.field(wikilinksField, false);
  // Most notes have none: their lines are not read twice.
  if (!known?.size) return refs;
  const wikis = wikilinksIn(state, ranges).flatMap((w): Chip[] => {
    const ref = known.get(w.name);
    return ref ? [{ from: w.from, to: w.to, labelFrom: w.from + 2, labelTo: w.to - 2, label: w.text, ref, embed: false, typed: w.text }] : [];
  });
  return wikis.length ? [...refs, ...wikis].sort((a, b) => a.from - b.from) : refs;
}

function scanAround<T>(
  state: EditorState,
  ranges: readonly { from: number; to: number }[],
  scan: (text: string, start: number, codeSpans: boolean) => T[],
): T[] {
  const doc = state.doc;
  const tree = syntaxTree(state);
  const out: T[] = [];
  // The part of a line still to read: windows of the same line that meet are read once.
  let pending: { line: number; from: number; to: number; whole: boolean } | null = null;
  const flush = () => {
    if (!pending) return;
    for (const found of scan(state.sliceDoc(pending.from, pending.to), pending.from, pending.whole)) out.push(found);
    pending = null;
  };
  for (const r of ranges) {
    const fences: { from: number; to: number }[] = [];
    tree.iterate({
      from: r.from,
      to: r.to,
      enter: (n) => {
        if (n.name !== 'FencedCode') return;
        fences.push({ from: n.from, to: n.to });
        return false;
      },
    });
    for (let pos = r.from; pos <= r.to; ) {
      const line = doc.lineAt(pos);
      pos = line.to + 1;
      if (fences.some((f) => f.from <= line.from && line.from <= f.to)) continue;
      // Read from the line's start, with code spans, wherever the live preview shows its markup.
      const whole = line.length <= LONG_BLOCK || r.from - REFERENCE_SCAN - line.from < LONG_BLOCK;
      const from = whole ? line.from : r.from - REFERENCE_SCAN;
      const to = line.length <= LONG_BLOCK ? line.to : Math.min(line.to, r.to + REFERENCE_SCAN);
      // Ranges are sorted: a line shared by two of them comes back right after.
      if (pending && pending.line === line.number && from <= pending.to) {
        pending.to = Math.max(pending.to, to);
        continue;
      }
      flush();
      pending = { line: line.number, from, to, whole };
    }
  }
  flush();
  return out;
}

/** The distinct references inside `ranges`. */
export function visibleReferences(state: EditorState, ranges: readonly { from: number; to: number }[]): LinkRef[] {
  const seen = new Map<string, LinkRef>();
  for (const r of referencesIn(state, ranges)) if (!seen.has(refKey(r.ref))) seen.set(refKey(r.ref), r.ref);
  return [...seen.values()];
}

/** The reference at `pos` (inside or at an edge); the one starting there when two touch. */
function referenceAt(state: EditorState, pos: number): Chip | null {
  const refs = chipsIn(state, [{ from: pos, to: pos }]).filter((r) => r.from <= pos && pos <= r.to);
  return refs.find((r) => r.from === pos) ?? refs[0] ?? null;
}

/** The icon of each kind of target (`Icon.svelte`'s names). */
export const ICONS: Record<LinkKind, string> = {
  note: 'note',
  meeting: 'calendar',
  extract: 'paperclip',
  person: 'user',
  project: 'project',
  action: 'actions',
  decision: 'flag',
};

export function kindLabel(kind: LinkKind): string {
  switch (kind) {
    case 'note':
      return t('Note');
    case 'meeting':
      return t('Réunion');
    case 'extract':
      return t('Extrait');
    case 'person':
      return t('Personne');
    case 'project':
      return t('Projet');
    case 'action':
      return t('Action');
    case 'decision':
      return t('Décision');
  }
}

/** « 12 mars »; `''` for a value that is not a date. */
export function dayMonth(iso: string): string {
  const d = new Date(iso);
  return Number.isFinite(d.getTime()) ? new Intl.DateTimeFormat(locale(), { day: 'numeric', month: 'long' }).format(d) : '';
}

/**
 * An `Icon.svelte` icon as a DOM node, for widgets and menus drawn outside Svelte. Decorative
 * (hidden from assistive technology) unless `label` says what it means.
 */
export function icon(name: string, cls: string, label?: string): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  for (const [k, v] of Object.entries({
    class: cls,
    width: '13',
    height: '13',
    viewBox: '0 0 24 24',
    fill: 'none',
    stroke: 'currentColor',
    'stroke-width': '1.8',
    'stroke-linecap': 'round',
    'stroke-linejoin': 'round',
  }))
    svg.setAttribute(k, v);
  if (label) {
    svg.setAttribute('role', 'img');
    svg.setAttribute('aria-label', label);
  } else svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', ICON_PATHS[name] ?? '');
  svg.appendChild(path);
  return svg;
}

const sameResolution = (a: ResolvedLink | undefined, b: ResolvedLink | undefined) =>
  a === b ||
  (!!a &&
    !!b &&
    a.status === b.status &&
    a.title === b.title &&
    a.date === b.date &&
    a.confidential === b.confidential &&
    a.done === b.done);

class ChipWidget extends WidgetType {
  constructor(
    readonly ref: LinkRef,
    readonly label: string,
    readonly resolved: ResolvedLink | undefined,
    /** A wikilink's own text, shown whatever the title: it names a file, and is never rewritten. */
    readonly typed?: string,
  ) {
    super();
  }

  eq(other: ChipWidget): boolean {
    return (
      other.ref.kind === this.ref.kind &&
      other.ref.target === this.ref.target &&
      other.label === this.label &&
      other.typed === this.typed &&
      sameResolution(other.resolved, this.resolved)
    );
  }

  toDOM(): HTMLElement {
    const { ref, label, resolved } = this;
    const state = !resolved ? 'pending' : resolved.status === 'deleted' ? 'deleted' : resolved.status === 'not_in_report' ? 'moved' : null;
    const span = document.createElement('span');
    span.className = `cm-ref cm-ref-${ref.kind}${state ? ` cm-ref-${state}` : ''}`;
    span.setAttribute('role', 'link');
    span.setAttribute('data-ref', refKey(ref));
    span.appendChild(icon(ICONS[ref.kind], 'cm-ref-icon'));

    const title = document.createElement('span');
    title.className = 'cm-ref-title';
    title.textContent = this.typed ?? (resolved?.status === 'found' ? (resolved.title ?? label) : label);
    if (/^\S{24}/.test(title.textContent)) title.classList.add('cm-ref-title-unbroken');
    span.appendChild(title);
    const parts = [title.textContent];
    const after = (cls: string, text: string) => {
      // A space, so the visible text reads as the accessible name does (axe: label-content-name-mismatch).
      span.appendChild(document.createTextNode(' '));
      const s = document.createElement('span');
      s.className = cls;
      s.textContent = text;
      span.appendChild(s);
      parts.push(text);
    };
    if (resolved?.status === 'found' && ref.kind === 'meeting' && resolved.date) {
      const day = dayMonth(resolved.date);
      if (day) after('cm-ref-date', `· ${day}`);
    }
    if (state === 'deleted') after('cm-ref-status', t('Supprimé'));
    if (state === 'moved') after('cm-ref-status', t('Plus dans le compte rendu'));
    if (resolved?.confidential) {
      span.appendChild(icon('lock', 'cm-ref-lock'));
      parts.push(t('Confidentiel'));
    }
    span.setAttribute('aria-label', t('{kind} : {title}', { kind: kindLabel(ref.kind), title: parts.join(' ') }));
    return span;
  }

  // Presses reach the editor's handlers (`references`), which open the chip or edit it.
  ignoreEvent(): boolean {
    return false;
  }
}

/** A chip in place of a reference: its target's current title, or `label` until it is known; a wikilink's own text. */
export function referenceChip(state: EditorState, { ref, label, typed }: Pick<Chip, 'ref' | 'label' | 'typed'>): Decoration {
  const resolved = state.field(resolvedField, false)?.get(refKey(ref));
  return Decoration.replace({ widget: new ChipWidget(ref, label, resolved, typed) });
}

/** The chips' look, in the app's colors. */
export const chipTheme = EditorView.baseTheme({
  // Inline, so that a long title wraps in the note's width: as one box it would push every line
  // out of the pane. The kind's icon sits in the left padding, so no line break parts it from the title.
  '.cm-ref': {
    position: 'relative',
    padding: '0 6px 0 21px',
    border: '1px solid var(--line)',
    borderRadius: '6px',
    backgroundColor: 'var(--accent-soft-2)',
    color: 'var(--text)',
    cursor: 'pointer',
    lineHeight: '1.45',
  },
  '.cm-ref svg': { display: 'inline-block', verticalAlign: '-2px', color: 'var(--text-2)' },
  '.cm-ref .cm-ref-icon': { position: 'absolute', left: '5px', top: '0.22em' },
  '.cm-ref .cm-ref-lock': { marginLeft: '4px' },
  // A title that opens with a long address starts after the box, not on the line below.
  '.cm-ref-title-unbroken': { wordBreak: 'break-all' },
  '.cm-ref-date, .cm-ref-status': { color: 'var(--text-2)', whiteSpace: 'nowrap' },
  '.cm-ref-pending': { backgroundColor: 'transparent', color: 'var(--text-2)' },
  '.cm-ref-deleted': { backgroundColor: 'transparent' },
  '.cm-ref-deleted .cm-ref-title': { textDecoration: 'line-through', color: 'var(--text-2)' },
});

/**
 * A press or Mod-Enter on a reference: opens a target that exists (`not_in_report` too: its
 * meeting's summary). With Mod, or for a target gone or not known yet, the cursor moves into the
 * reference so its text shows for editing; nothing opens.
 */
function activate(view: EditorView, host: ReferenceHost, r: ScannedReference, mod: boolean): void {
  const resolved = view.state.field(resolvedField, false)?.get(refKey(r.ref));
  if (!mod && resolved && (resolved.status === 'found' || resolved.status === 'not_in_report')) {
    host.open(resolved);
    return;
  }
  // A meeting that is gone may only be in the trash (#1258): said, while the text shows for editing.
  if (!mod && resolved?.status === 'deleted' && r.ref.kind === 'meeting') void sayIfTrashed(r.ref.target);
  view.dispatch({ selection: { anchor: r.from + 1 }, scrollIntoView: true });
  view.focus();
}

/** The references extension: resolutions, the resolver, opening by press and by Mod-Enter. */
export function references(host: ReferenceHost): Extension {
  const resolver = ViewPlugin.fromClass(
    class {
      timer: ReturnType<typeof setTimeout> | null = null;
      /** Asked for, answered or given by `setResolved`: not asked again until a refresh. */
      requested = new Set<string>();
      generation = 0;
      /** The same for wikilink names, asked apart. */
      requestedNames = new Set<string>();
      namesGeneration = 0;
      destroyed = false;

      constructor(readonly view: EditorView) {
        this.schedule();
      }

      update(u: ViewUpdate) {
        let reset = false;
        for (const tr of u.transactions)
          for (const e of tr.effects) {
            if (e.is(setResolved)) for (const r of e.value) this.requested.add(refKey(r));
            if (e.is(resetResolved)) {
              this.requested.clear();
              this.generation++;
            }
            if (e.is(resetResolved) || e.is(resetWikilinks)) {
              this.requestedNames.clear();
              this.namesGeneration++;
              reset = true;
            }
          }
        if (reset || u.docChanged || u.viewportChanged || u.focusChanged) this.schedule();
      }

      schedule() {
        if (this.timer === null)
          this.timer = setTimeout(() => {
            this.timer = null;
            this.collect();
          }, RESOLVE_AFTER_MS);
      }

      collect() {
        if (this.destroyed) return;
        this.collectWikilinks();
        const todo = visibleReferences(this.view.state, this.view.visibleRanges).filter((r) => !this.requested.has(refKey(r)));
        const generation = this.generation;
        for (let i = 0; i < todo.length; i += RESOLVE_BATCH) {
          const batch = todo.slice(i, i + RESOLVE_BATCH);
          for (const r of batch) this.requested.add(refKey(r));
          host.resolve(batch).then(
            (links) => {
              if (!this.destroyed && generation === this.generation && links.length)
                this.view.dispatch({ effects: setResolved.of(links) });
            },
            () => {
              // Asked again at the next change.
              if (generation === this.generation) for (const r of batch) this.requested.delete(refKey(r));
            },
          );
        }
      }

      collectWikilinks() {
        const ask = host.resolveWikilinks;
        if (!ask) return;
        const names = new Set(wikilinksIn(this.view.state, this.view.visibleRanges).map((w) => w.name));
        const todo = [...names].filter((n) => !this.requestedNames.has(n));
        const generation = this.namesGeneration;
        for (let i = 0; i < todo.length; i += RESOLVE_BATCH) {
          const batch = todo.slice(i, i + RESOLVE_BATCH);
          for (const n of batch) this.requestedNames.add(n);
          // Asked again at the next change.
          const forget = () => {
            if (generation === this.namesGeneration) for (const n of batch) this.requestedNames.delete(n);
          };
          ask(batch).then((found) => {
            if (this.destroyed || generation !== this.namesGeneration) return;
            if (!found) return forget();
            const links = found.filter((r): r is ResolvedLink => r !== null);
            const known = this.view.state.field(wikilinksField);
            // Names that stay text and were text change nothing: no redraw.
            const meant = batch.flatMap((n, k): [string, LinkRef | null][] => {
              const r = found[k];
              return r ? [[n, { kind: r.kind, target: r.target }]] : known.has(n) ? [[n, null]] : [];
            });
            if (meant.length) this.view.dispatch({ effects: [setResolved.of(links), setWikilinks.of(meant)] });
          }, forget);
        }
      }

      destroy() {
        this.destroyed = true;
        if (this.timer !== null) clearTimeout(this.timer);
      }
    },
  );

  const openAtCursor = (view: EditorView): boolean => {
    const r = referenceAt(view.state, view.state.selection.main.head);
    if (!r) return false;
    activate(view, host, r, false);
    return true;
  };

  return [
    hostFacet.of(host),
    resolvedField,
    wikilinksField,
    resolver,
    // Chips are not tab stops (the editor's content is the only one): this is the keyboard path.
    Prec.high(keymap.of([{ key: 'Mod-Enter', run: openAtCursor }])),
    EditorView.domEventHandlers({
      mousedown(e, view) {
        if (e.button !== 0 || !(e.target instanceof Element)) return false;
        const chip = e.target.closest('.cm-ref');
        if (!chip || !view.contentDOM.contains(chip)) return false;
        const r = referenceAt(view.state, view.posAtDOM(chip));
        if (!r) return false;
        e.preventDefault();
        // ⌘ on macOS, Ctrl elsewhere; both are accepted, as by the app's other handlers.
        activate(view, host, r, e.metaKey || e.ctrlKey);
        return true;
      },
    }),
  ];
}

/**
 * Forgets every resolution and resolves the visible references again (a title changed). Chips
 * keep showing what they showed until the new answer comes, so they do not flicker.
 */
export function refreshReferences(view: EditorView): void {
  view.dispatch({ effects: resetResolved.of(null) });
}

/** Asks again what the visible wikilinks mean: a file of the linked folder was written, renamed or removed. */
export function refreshWikilinks(view: EditorView): void {
  view.dispatch({ effects: resetWikilinks.of(null) });
}

/**
 * Writes each reference's current title as its label (« Mettre à jour les titres »), in one
 * undoable change that autosave sees as typing. The whole document is read, not only what is
 * visible. People are skipped: a person's name comes from people data, which must not end up in
 * the text of a public note, and from there in MCP. Returns the number of labels changed, or `null`
 * when the text moved while the titles were asked for (nothing is written). A failing `resolve`
 * rejects.
 */
export async function updateTitles(view: EditorView, resolve: ReferenceHost['resolve']): Promise<number | null> {
  const doc = view.state.doc.toString();
  const refs = scanReferences(doc).filter((r) => r.ref.kind !== 'person');
  const distinct = new Map<string, LinkRef>();
  for (const r of refs) distinct.set(refKey(r.ref), r.ref);
  const wanted = [...distinct.values()];
  const titles = new Map<string, string>();
  for (let i = 0; i < wanted.length; i += RESOLVE_BATCH)
    for (const r of (await resolve(wanted.slice(i, i + RESOLVE_BATCH))) ?? [])
      if (r.status === 'found' && r.title !== null && r.title.trim() !== '') titles.set(refKey(r), r.title);
  // The text moved while the titles were asked for: nothing is written over it.
  if (view.state.doc.toString() !== doc) return null;
  const changes: { from: number; to: number; insert: string }[] = [];
  for (const r of refs) {
    const title = titles.get(refKey(r.ref));
    if (title === undefined) continue;
    const next = titleLabel(title);
    if (next !== doc.slice(r.labelFrom, r.labelTo)) changes.push({ from: r.labelFrom, to: r.labelTo, insert: next });
  }
  if (changes.length) view.dispatch({ changes, userEvent: 'input.retitle' });
  return changes.length;
}

/**
 * Runs « Mettre à jour les titres » and tells the user what it did. A failure is shown as an
 * error; when the text moved while the titles were asked for (`null`), nothing was written and
 * nothing is said: the user is typing, and can ask again.
 */
export async function retitle(update: () => Promise<number | null>): Promise<void> {
  try {
    const n = await update();
    if (n === null) return;
    toast(n === 0 ? t('Aucun titre à mettre à jour.') : t('Titres mis à jour : {n}', { n }));
  } catch (e) {
    toastError(e);
  }
}

/** « Confidentielle : cite … »: the first three labels, then `…` when there are more. */
export function citationNotice(labels: readonly string[]): string {
  if (!labels.length) return '';
  const shown = labels.slice(0, 3).map((label) => t('« {label} »', { label }));
  if (labels.length > 3) shown.push('…');
  return t('Confidentielle : cite {refs}', { refs: shown.join(', ') });
}
