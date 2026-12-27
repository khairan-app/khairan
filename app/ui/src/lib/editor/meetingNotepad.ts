// Meeting notepad extension & sync controller for CodeMirror 6 (#1100).
//
// One document line = one timestamped row in `notes` (a legacy multi-line note stays grouped as
// consecutive lines with `continuation: true`). The editor stays a single live-preview markdown
// document (headings, lists, formatting bar, `/` menu, `@`/`[[` references, ↑/↓ across lines,
// Undo/Redo via `restore_note`) while every line keeps its own `ts`, `at_s`, `kind` (`text` or
// `mark`), `private` (aside), and `source`.
import { invertedEffects } from '@codemirror/commands';
import {
  Annotation,
  ChangeSet,
  StateEffect,
  StateField,
  Transaction,
  type ChangeSpec,
  type EditorState,
  type Extension,
  type Range,
  type Text,
} from '@codemirror/state';
import {
  Decoration,
  EditorView,
  GutterMarker,
  ViewPlugin,
  WidgetType,
  gutter,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';
import { ICON_PATHS } from '../components/Icon.svelte';
import { time, timeS } from '../format';
import { t } from '../i18n.svelte';
import { byStart } from '../noteOrder';
import type { Note } from '../types';
import { minimalChange } from '../minimalChange';

export type NoteSnapshot = Pick<Note, 'ts' | 'at_s' | 'kind' | 'private' | 'source'>;

export type LineMeta = {
  /** Stable local key for this line (survives edits and in-flight creates). */
  key: number;
  /** Backend `Note.id`, or `null` for an unsaved local line. */
  id: number | null;
  ts: string | null;
  at_s: number | null;
  kind: 'text' | 'mark';
  private: boolean;
  source: Note['source'];
  /** Lines 2..k of a legacy stored note that contained `\n`. */
  continuation?: boolean;
  /** Present when Undo re-inserted a deleted stored note: triggers `restoreNote` instead of `addNote`. */
  restored?: NoteSnapshot;
  /** Last stored snapshot of a line that was emptied without removing the line break (for Undo). */
  emptiedSnapshot?: NoteSnapshot;
};

/**
 * A line written before its meeting was listened to (#1173): it has no place on the transcript and
 * is older than the start. As the core's `Note::is_before`. A planned meeting shows no time at all.
 */
export function isBeforeMeeting(line: Pick<LineMeta, 'ts' | 'at_s'>, startedAt: string | null): boolean {
  return line.at_s === null && !!line.ts && !!startedAt && Date.parse(line.ts) <= Date.parse(startedAt);
}

let nextKey = 1;
export function blankMeta(): LineMeta {
  return { key: nextKey++, id: null, ts: null, at_s: null, kind: 'text', private: false, source: 'user' };
}

export function metaFromNote(n: Note, continuation = false): LineMeta {
  return {
    key: nextKey++,
    id: n.id,
    ts: n.ts,
    at_s: n.at_s,
    kind: n.kind === 'mark' ? 'mark' : 'text',
    private: n.private,
    source: n.source,
    continuation: continuation || undefined,
  };
}

export function snapshotOf(m: LineMeta): NoteSnapshot | null {
  if (!m.ts) return null;
  return { ts: m.ts, at_s: m.at_s, kind: m.kind, private: m.private, source: m.source };
}

/** Builds initial document text and matching `LineMeta[]` from stored notes, plus a trailing blank line. */
export function buildNotepadDoc(notes: readonly Note[], trailingBlank = true): { doc: string; metas: LineMeta[] } {
  if (notes.length === 0) return { doc: '', metas: [blankMeta()] };
  const lines: string[] = [];
  const metas: LineMeta[] = [];
  for (const n of notes) {
    const parts = n.text.split('\n');
    for (let i = 0; i < parts.length; i++) {
      lines.push(parts[i]);
      metas.push(metaFromNote(n, i > 0));
    }
  }
  if (trailingBlank) {
    lines.push('');
    metas.push(blankMeta());
  }
  return { doc: lines.join('\n'), metas };
}

/** Redraws the decorations when what they show outside the document changed (#1098). */
export const redrawNotepad = StateEffect.define<null>();

/** Marks a programmatic remote sync so `sync` and `invertedEffects` ignore it. */
export const remoteSyncAnnotation = Annotation.define<boolean>();

/** Binds unsaved lines (by `key`) to the notes the core created for them, several at once after a paste. */
export const bindLineNotes = StateEffect.define<{ key: number; note: Note }[]>();
export const unbindLineNote = StateEffect.define<{ key: number; snapshot: NoteSnapshot | null }>();
export const setLineMetas = StateEffect.define<LineMeta[]>();
export const restoreLineMetas = StateEffect.define<{ lineNumber: number; snapshot: NoteSnapshot }[]>();

type LineHunk = {
  a1: number;
  a2: number;
  b1: number;
  b2: number;
  /** Insertion right at col 0 of a non-empty single line (`Enter` before its first character). */
  insertAtLineStart: boolean;
  /** Deleting an empty first line (`Delete` pulling the next line up). */
  deleteEmptyFirstLine: boolean;
  /** Changed old-document ranges of this hunk (`[fromA, toA)`), in order. */
  ranges: [number, number][];
};

/**
 * The new line numbers of a hunk that hold characters of an aside (private) line that survived
 * the change: those lines must stay private, whatever the line they end up in (#1199 review).
 * Two pointers over the hunk's lines and its changed ranges, so a paste over thousands of lines
 * stays linear.
 */
function privateSurvivors(
  h: LineHunk,
  oldMetas: readonly LineMeta[],
  oldDoc: Text,
  newDoc: Text,
  changes: ChangeSet,
): { lines: Set<number>; source: LineMeta | null } {
  const lines = new Set<number>();
  let source: LineMeta | null = null;
  let ri = 0;
  for (let ln = h.a1; ln <= h.a2; ln++) {
    const meta = oldMetas[ln - 1];
    if (!meta?.private) continue;
    const line = oldDoc.line(ln);
    if (line.length === 0) continue;
    while (ri < h.ranges.length && h.ranges[ri][1] < line.from) ri++;
    let pos = line.from;
    const keep = (from: number) => {
      lines.add(newDoc.lineAt(changes.mapPos(from, 1)).number);
      source ??= meta;
    };
    for (let j = ri; j < h.ranges.length && h.ranges[j][0] <= line.to; j++) {
      const [fromA, toA] = h.ranges[j];
      if (fromA > pos) keep(pos);
      pos = Math.max(pos, toA);
    }
    if (pos < line.to) keep(pos);
  }
  return { lines, source };
}

/**
 * The private version of a line that received text of an aside line: a stored public note is
 * replaced by a private copy (the public one is deleted, `restore_note` creates the copy with
 * its time and place), an unsaved line is created private, with the aside line's time when it
 * has none of its own.
 */
function privatized(m: LineMeta, source: LineMeta | null): LineMeta {
  if (m.private) return m;
  if (m.id !== null && m.ts) {
    const snap: NoteSnapshot = { ts: m.ts, at_s: m.at_s, kind: m.kind, private: true, source: m.source };
    return { key: m.key, id: null, ts: m.ts, at_s: m.at_s, kind: m.kind, private: true, source: m.source, restored: snap };
  }
  if (m.restored) return { ...m, id: null, private: true, restored: { ...m.restored, private: true } };
  const inherit = !m.ts && source;
  return {
    ...m,
    id: null,
    private: true,
    ts: inherit ? source.ts : m.ts,
    at_s: inherit ? source.at_s : m.at_s,
    continuation: undefined,
  };
}

/**
 * Maps `oldMetas` across `changes` from `oldDoc` to `newDoc`, returning the new `LineMeta[]` and
 * any stored lines (`id !== null` and not a continuation) removed by the change.
 *
 * A line that ends up with characters of an aside (private) line is private: splitting a private
 * line keeps both halves private, and joining it with a public line makes the joined line private
 * (its public note is replaced by a private copy), so text typed in an aside never reaches the
 * summary through Enter or Backspace.
 */
export function mapMetasAcrossChanges(
  oldMetas: readonly LineMeta[],
  oldDoc: Text,
  newDoc: Text,
  changes: ChangeSet,
): { metas: LineMeta[]; removed: { lineNumber: number; meta: LineMeta }[] } {
  const hunks: LineHunk[] = [];
  changes.iterChanges((fromA, toA, fromB, toB) => {
    const a1 = oldDoc.lineAt(fromA).number;
    const a2 = oldDoc.lineAt(toA).number;
    const b1 = newDoc.lineAt(fromB).number;
    const b2 = newDoc.lineAt(toB).number;
    const firstOld = oldDoc.line(a1);
    const insertAtLineStart = a1 === a2 && b2 > b1 && fromA === firstOld.from && toA === fromA && firstOld.length > 0;
    const deleteEmptyFirstLine =
      a2 === a1 + 1 && b1 === b2 && fromA === firstOld.from && firstOld.length === 0 && toA === oldDoc.line(a2).from;
    const prev = hunks[hunks.length - 1];
    if (prev && a1 <= prev.a2) {
      prev.a2 = Math.max(prev.a2, a2);
      prev.b2 = Math.max(prev.b2, b2);
      prev.insertAtLineStart = false;
      prev.deleteEmptyFirstLine = false;
      prev.ranges.push([fromA, toA]);
    } else {
      hunks.push({ a1, a2, b1, b2, insertAtLineStart, deleteEmptyFirstLine, ranges: [[fromA, toA]] });
    }
  });

  const out: LineMeta[] = [];
  const removed: { lineNumber: number; meta: LineMeta }[] = [];
  // A continuation line whose first line is gone becomes the first line of what is left of its note.
  const push = (m: LineMeta) => {
    out.push(m.continuation && out[out.length - 1]?.id !== m.id ? { ...m, continuation: undefined } : m);
  };
  let cursorA = 1;
  for (const h of hunks) {
    while (cursorA < h.a1) {
      push(oldMetas[cursorA - 1] ?? blankMeta());
      cursorA++;
    }
    const start = out.length;
    const oldCount = h.a2 - h.a1 + 1;
    const newCount = h.b2 - h.b1 + 1;
    if (oldCount === 1 && newCount === 1) {
      push(oldMetas[h.a1 - 1] ?? blankMeta());
    } else if (oldCount === 1 && newCount > 1) {
      const orig = oldMetas[h.a1 - 1] ?? blankMeta();
      if (h.insertAtLineStart) {
        for (let i = 0; i < newCount - 1; i++) out.push(blankMeta());
        push(orig);
      } else {
        push(orig);
        for (let i = 1; i < newCount; i++) out.push(blankMeta());
      }
    } else if (oldCount > 1 && newCount === 1) {
      if (h.deleteEmptyFirstLine) {
        const dropped = oldMetas[h.a1 - 1];
        if (dropped && dropped.id !== null && !dropped.continuation) {
          removed.push({ lineNumber: h.a1, meta: dropped });
        }
        push(oldMetas[h.a2 - 1] ?? blankMeta());
      } else {
        push(oldMetas[h.a1 - 1] ?? blankMeta());
        for (let ln = h.a1 + 1; ln <= h.a2; ln++) {
          const dropped = oldMetas[ln - 1];
          if (dropped && dropped.id !== null && !dropped.continuation) {
            removed.push({ lineNumber: ln, meta: dropped });
          }
        }
      }
    } else {
      const keep = Math.min(oldCount, newCount);
      for (let i = 0; i < keep; i++) push(oldMetas[h.a1 - 1 + i] ?? blankMeta());
      for (let i = keep; i < newCount; i++) out.push(blankMeta());
      for (let i = keep; i < oldCount; i++) {
        const ln = h.a1 + i;
        const dropped = oldMetas[ln - 1];
        if (dropped && dropped.id !== null && !dropped.continuation) {
          removed.push({ lineNumber: ln, meta: dropped });
        }
      }
    }
    if (oldCount > 1 || newCount > 1) {
      const priv = privateSurvivors(h, oldMetas, oldDoc, newDoc, changes);
      for (const ln of priv.lines) {
        const i = start + (ln - h.b1);
        if (i >= start && i < out.length) out[i] = privatized(out[i], priv.source);
      }
    }
    cursorA = h.a2 + 1;
  }
  while (cursorA <= oldMetas.length) {
    push(oldMetas[cursorA - 1]);
    cursorA++;
  }
  // Ensure length matches `newDoc.lines` even if an unexpected state arises.
  while (out.length < newDoc.lines) out.push(blankMeta());
  if (out.length > newDoc.lines) out.length = newDoc.lines;
  return { metas: out, removed };
}

export function createNotepadLinesField(initialMetas: LineMeta[]): StateField<LineMeta[]> {
  return StateField.define<LineMeta[]>({
    create: () => initialMetas,
    update(metas, tr) {
      let next: LineMeta[] = metas;
      for (const e of tr.effects) {
        if (e.is(setLineMetas)) return e.value;
      }
      if (tr.docChanged) {
        next = mapMetasAcrossChanges(next, tr.startState.doc, tr.state.doc, tr.changes).metas;
      }
      let copied = next !== metas;
      const ensureCopy = () => {
        if (!copied) {
          next = next.slice();
          copied = true;
        }
      };
      for (const e of tr.effects) {
        if (e.is(bindLineNotes)) {
          const byKey = new Map(e.value.map((b) => [b.key, b.note]));
          for (let idx = 0; idx < next.length && byKey.size > 0; idx++) {
            const n = byKey.get(next[idx].key);
            if (!n) continue;
            byKey.delete(next[idx].key);
            ensureCopy();
            next[idx] = {
              ...next[idx],
              id: n.id,
              ts: n.ts,
              at_s: n.at_s,
              kind: n.kind === 'mark' ? 'mark' : 'text',
              private: n.private,
              source: n.source,
              restored: undefined,
              emptiedSnapshot: undefined,
            };
          }
        } else if (e.is(unbindLineNote)) {
          const idx = next.findIndex((m) => m.key === e.value.key);
          if (idx >= 0) {
            ensureCopy();
            next[idx] = {
              ...next[idx],
              id: null,
              ts: null,
              at_s: null,
              kind: 'text',
              // An emptied aside line stays private: what is typed in it again stays out of the summary.
              private: e.value.snapshot?.private ?? next[idx].private,
              source: 'user',
              restored: undefined,
              emptiedSnapshot: e.value.snapshot ?? undefined,
            };
          }
        } else if (e.is(restoreLineMetas)) {
          for (const item of e.value) {
            const idx = item.lineNumber - 1;
            if (idx >= 0 && idx < next.length && next[idx].id === null) {
              ensureCopy();
              const s = item.snapshot;
              next[idx] = {
                ...next[idx],
                ts: s.ts,
                at_s: s.at_s,
                kind: s.kind,
                private: s.private,
                source: s.source,
                restored: s,
                emptiedSnapshot: undefined,
              };
            }
          }
        }
      }
      return next;
    },
  });
}

/** Records removed stored lines on CodeMirror's undo stack so Undo calls `restoreNote`. */
export function notepadUndoExtension(field: StateField<LineMeta[]>): Extension {
  return invertedEffects.of((tr) => {
    if (!tr.docChanged || tr.annotation(remoteSyncAnnotation)) return [];
    const oldMetas = tr.startState.field(field);
    const { removed } = mapMetasAcrossChanges(oldMetas, tr.startState.doc, tr.state.doc, tr.changes);
    const entries: { lineNumber: number; snapshot: NoteSnapshot }[] = [];
    for (const r of removed) {
      const snap = snapshotOf(r.meta);
      if (snap) entries.push({ lineNumber: r.lineNumber, snapshot: snap });
    }
    return entries.length ? [restoreLineMetas.of(entries)] : [];
  });
}

// ------------------------------------------------------------------ Gutter & line decorations

function svgIcon(name: string, size: number): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('width', String(size));
  svg.setAttribute('height', String(size));
  svg.setAttribute('fill', 'none');
  svg.setAttribute('stroke', 'currentColor');
  svg.setAttribute('stroke-width', '1.8');
  svg.setAttribute('stroke-linecap', 'round');
  svg.setAttribute('stroke-linejoin', 'round');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', ICON_PATHS[name] ?? '');
  svg.appendChild(path);
  return svg;
}

class NotepadGutterMarker extends GutterMarker {
  constructor(
    readonly mode: 'live' | 'meeting',
    readonly ts: string | null,
    readonly kind: 'text' | 'mark',
    readonly priv: boolean,
    readonly source: string,
    readonly before: boolean,
    readonly onOpenTranscript?: (ts: string, el: HTMLElement) => void,
  ) {
    super();
  }

  eq(other: NotepadGutterMarker): boolean {
    return (
      this.mode === other.mode &&
      this.ts === other.ts &&
      this.kind === other.kind &&
      this.priv === other.priv &&
      this.source === other.source &&
      this.before === other.before
    );
  }

  toDOM(): HTMLElement {
    const wrap = document.createElement('span');
    wrap.className = 'cm-np-gutter';
    if (this.before) {
      // Nothing was said yet: neither a time nor a way to the transcript.
      const el = document.createElement('span');
      el.className = 'cm-np-before';
      el.textContent = t('avant');
      el.title = t('Écrite avant la réunion');
      wrap.appendChild(el);
    } else if (this.ts) {
      if (this.mode === 'meeting' && this.onOpenTranscript) {
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'cm-np-ts-btn';
        const label = time(this.ts);
        btn.textContent = label;
        btn.setAttribute('aria-label', t('Voir la transcription à {time}', { time: label }));
        const tsVal = this.ts;
        const cb = this.onOpenTranscript;
        btn.addEventListener('mousedown', (e) => e.preventDefault());
        btn.addEventListener('click', (e) => {
          e.stopPropagation();
          cb(tsVal, btn);
        });
        wrap.appendChild(btn);
      } else {
        const el = document.createElement('time');
        el.className = 'cm-np-ts';
        el.dateTime = this.ts;
        el.textContent = timeS(this.ts);
        wrap.appendChild(el);
      }
    }
    if (this.source === 'voice') {
      const span = document.createElement('span');
      span.className = 'cm-np-flag';
      span.title = t('Dictée à Khairan');
      span.appendChild(svgIcon('mic', 11));
      wrap.appendChild(span);
    }
    if (this.kind === 'mark') {
      const span = document.createElement('span');
      span.className = 'cm-np-flag cm-np-flag-mark';
      span.title = t('Moment marqué');
      span.appendChild(svgIcon('clock', 12));
      wrap.appendChild(span);
    }
    if (this.priv) {
      const span = document.createElement('span');
      span.className = 'cm-np-flag';
      span.title = t('Notée pendant un aparté : exclue du compte rendu');
      span.appendChild(svgIcon('lock', 12));
      wrap.appendChild(span);
    }
    return wrap;
  }
}

class MarkPlaceholderWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: MarkPlaceholderWidget): boolean {
    return this.text === other.text;
  }
  toDOM(): HTMLElement {
    const span = document.createElement('span');
    span.className = 'cm-np-mark-ph';
    span.dataset.placeholder = this.text;
    span.setAttribute('aria-hidden', 'true');
    span.style.pointerEvents = 'none';
    return span;
  }
  ignoreEvent(): boolean {
    return false;
  }
}

class PointLabelWidget extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  eq(other: PointLabelWidget): boolean {
    return this.text === other.text;
  }
  toDOM(): HTMLElement {
    const span = document.createElement('span');
    span.className = 'cm-np-point';
    span.contentEditable = 'false';
    span.textContent = this.text;
    return span;
  }
}

class ExtractButtonWidget extends WidgetType {
  constructor(
    readonly noteId: number,
    readonly onSaveExtract: (noteId: number) => void,
  ) {
    super();
  }
  eq(other: ExtractButtonWidget): boolean {
    return this.noteId === other.noteId;
  }
  toDOM(): HTMLElement {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'cm-np-extract';
    btn.dataset.extract = '';
    btn.setAttribute('aria-label', t('Enregistrer ce moment comme extrait'));
    btn.title = t('Enregistrer comme extrait : les phrases dites 30 s avant et après');
    btn.appendChild(svgIcon('flag', 13));
    btn.addEventListener('mousedown', (e) => {
      e.preventDefault();
      e.stopPropagation();
    });
    btn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      this.onSaveExtract(this.noteId);
    });
    return btn;
  }
  ignoreEvent(): boolean {
    return true;
  }
}

export type NotepadDecorationOptions = {
  mode: 'live' | 'meeting';
  /** The meeting is planned: no line has a time to show yet. */
  planned?: boolean;
  /** When the meeting started: a line older than that says « avant ». */
  startedAt?: () => string | null;
  field: StateField<LineMeta[]>;
  placeholder: string;
  isConfidential: () => boolean;
  onOpenTranscript?: (ts: string, el: HTMLElement) => void;
  onSaveExtract?: (noteId: number) => void;
  /** What a line that is a planned point shows after its text (#1098). */
  pointLabel?: (noteId: number) => string | undefined;
};

const markLineDeco = Decoration.line({ class: 'cm-np-mark' });
const privateLineDeco = Decoration.line({ class: 'cm-np-private' });

export function notepadDecorations(opts: NotepadDecorationOptions): Extension {
  const lineGutter = gutter({
    class: 'cm-np-gutters',
    lineMarker(view, line) {
      const metas = view.state.field(opts.field);
      const ln = view.state.doc.lineAt(line.from).number;
      const meta = metas[ln - 1];
      if (!meta || meta.continuation) return null;
      if (!meta.ts && meta.kind !== 'mark' && !meta.private) return null;
      const before = isBeforeMeeting(meta, opts.startedAt?.() ?? null);
      return new NotepadGutterMarker(opts.mode, meta.ts, meta.kind, meta.private, meta.source, before, opts.onOpenTranscript);
    },
    lineMarkerChange: (u) => u.docChanged || u.startState.field(opts.field) !== u.state.field(opts.field),
  });

  const build = (state: EditorState): DecorationSet => {
    const metas = state.field(opts.field);
    const out: Range<Decoration>[] = [];
    const conf = opts.isConfidential();
    const phText = t('Moment marqué — ajouter un libellé');
    if (state.doc.length === 0 && metas.length === 1 && metas[0].kind !== 'mark' && opts.placeholder) {
      out.push(Decoration.widget({ widget: new MarkPlaceholderWidget(opts.placeholder), side: 1 }).range(0));
    }
    for (let ln = 1; ln <= state.doc.lines; ln++) {
      const meta = metas[ln - 1];
      if (!meta) continue;
      const line = state.doc.line(ln);
      if (meta.kind === 'mark') out.push(markLineDeco.range(line.from));
      if (meta.private) out.push(privateLineDeco.range(line.from));
      if (meta.kind === 'mark' && !meta.continuation && line.length === 0) {
        out.push(Decoration.widget({ widget: new MarkPlaceholderWidget(phText), side: 1 }).range(line.from));
      }
      const point = meta.id !== null && !meta.continuation ? opts.pointLabel?.(meta.id) : undefined;
      if (point) out.push(Decoration.widget({ widget: new PointLabelWidget(point), side: 1 }).range(line.to));
      if (
        opts.mode === 'meeting' &&
        opts.onSaveExtract &&
        meta.kind === 'mark' &&
        !meta.continuation &&
        !meta.private &&
        meta.at_s !== null &&
        !conf &&
        meta.id !== null
      ) {
        out.push(Decoration.widget({ widget: new ExtractButtonWidget(meta.id, opts.onSaveExtract), side: 1 }).range(line.to));
      }
    }
    return Decoration.set(out, true);
  };

  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(readonly view: EditorView) {
        this.decorations = build(view.state);
        if (opts.mode === 'meeting') view.dom.querySelector('.cm-gutters')?.removeAttribute('aria-hidden');
      }
      update(u: ViewUpdate) {
        if (opts.mode === 'meeting') u.view.dom.querySelector('.cm-gutters')?.removeAttribute('aria-hidden');
        const redraw = u.transactions.some((tr) => tr.effects.some((e) => e.is(redrawNotepad)));
        if (redraw || u.docChanged || u.startState.field(opts.field) !== u.state.field(opts.field)) {
          this.decorations = build(u.state);
        }
      }
    },
    { decorations: (v) => v.decorations },
  );

  const theme = EditorView.theme({
    '& .cm-gutters': {
      backgroundColor: 'transparent',
      borderRight: 'none',
      color: 'var(--text-3)',
      userSelect: 'none',
    },
    '.cm-np-gutters .cm-gutterElement': {
      display: 'flex',
      alignItems: 'center',
      padding: opts.mode === 'live' ? '0 6px 0 2px' : '0 10px 0 0',
      minWidth: opts.mode === 'live' ? '58px' : '54px',
    },
    '.cm-np-gutter': {
      display: 'inline-flex',
      alignItems: 'center',
      gap: '4px',
      fontSize: opts.mode === 'live' ? 'var(--fs-micro)' : 'var(--fs-meta)',
      fontVariantNumeric: 'tabular-nums',
      color: 'var(--text-3)',
    },
    '.cm-np-ts-btn': {
      all: 'unset',
      color: 'inherit',
      cursor: 'pointer',
      borderRadius: '4px',
      padding: '0 2px',
      margin: '0 -2px',
    },
    '.cm-np-ts-btn:hover': { color: 'var(--text)', textDecoration: 'underline' },
    '.cm-np-ts-btn:focus-visible': { outline: '2px solid var(--accent)', outlineOffset: '1px' },
    '.cm-np-flag': { display: 'inline-grid', placeItems: 'center', color: 'var(--text-3)' },
    '.cm-np-flag-mark': { color: 'var(--accent-text)' },
    '.cm-line.cm-np-mark': { color: 'var(--accent-text)' },
    '.cm-line.cm-np-private': { color: 'var(--text-2)', fontStyle: 'italic' },
    '.cm-np-point': { marginLeft: '8px', fontSize: 'var(--fs-micro)', color: 'var(--text-2)', fontStyle: 'normal', userSelect: 'none' },
    '.cm-np-mark-ph': { color: 'var(--text-3)' },
    '.cm-np-mark-ph::before': { content: 'attr(data-placeholder)' },
    '.cm-np-extract': {
      display: 'inline-flex',
      alignItems: 'center',
      justifyContent: 'center',
      verticalAlign: 'middle',
      marginLeft: '8px',
      width: '24px',
      height: '24px',
      border: '0',
      borderRadius: '6px',
      background: 'transparent',
      color: 'var(--text-3)',
      cursor: 'pointer',
    },
    '.cm-np-extract:hover': { backgroundColor: 'var(--hover)', color: 'var(--text)' },
    '.cm-np-extract:focus-visible': { outline: '2px solid var(--accent)', outlineOffset: '1px' },
  });

  return [
    ...(opts.planned ? [] : [lineGutter]),
    plugin,
    theme,
    ...(opts.placeholder ? [EditorView.contentAttributes.of({ 'aria-placeholder': opts.placeholder })] : []),
  ];
}

// ------------------------------------------------------------------ Sync controller

/** Bare auto-inserted markdown block prefix (e.g. `- ` right after Enter): wait for real text before creating a note. */
const BARE_PREFIX = /^\s*(?:#{1,6}|[-*+] \[[ xX]\]|[-*+]|\d+[.)]|>)\s*$/;

export function hasCreatableText(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed) return false;
  return !BARE_PREFIX.test(text);
}

export type NotepadApi = {
  /** `before`: the stored line the new one goes right above, in a planned meeting's notepad. */
  addNote(meetingId: string, text: string, before?: number): Promise<Note>;
  updateNote(id: number, text: string): Promise<null>;
  deleteNote(id: number): Promise<null>;
  restoreNote(meetingId: string, n: Pick<Note, 'text' | 'ts' | 'at_s' | 'kind' | 'private' | 'source'>): Promise<Note>;
};

export type NotepadSyncOptions = {
  meetingId: () => string;
  field: StateField<LineMeta[]>;
  api: NotepadApi;
  onError: (err: unknown) => void;
  onOrphaned?: () => void;
  onNotesMutated?: (notes: Note[]) => void;
  /**
   * The meeting is planned (#1173): a line typed between two others keeps its place there. While
   * listening and after, a line's place is its time.
   */
  planned?: () => boolean;
  /** Reads the meeting's notes from the core; needed by `requestReload` (`steno://notes`). */
  loadNotes?: (meetingId: string) => Promise<Note[] | null>;
  saveDelayMs?: number;
  /** Quiet time that gathers a burst of `steno://notes` events into a single read. */
  reloadDelayMs?: number;
};

/** Longest wait before notes created during a paste are bound to their lines (one transaction). */
const BIND_BATCH_MS = 100;

/** Groups lines of the current document by stored `Note.id` (joining legacy continuation lines with `\n`). */
function currentTextsById(state: EditorState, field: StateField<LineMeta[]>): Map<number, { text: string; kind: 'text' | 'mark'; meta: LineMeta }> {
  const metas = state.field(field);
  const out = new Map<number, { parts: string[]; kind: 'text' | 'mark'; meta: LineMeta }>();
  for (let ln = 1; ln <= state.doc.lines; ln++) {
    const m = metas[ln - 1];
    if (!m || m.id === null) continue;
    const lineText = state.doc.line(ln).text;
    const existing = out.get(m.id);
    if (existing) existing.parts.push(lineText);
    else out.set(m.id, { parts: [lineText], kind: m.kind, meta: m });
  }
  const result = new Map<number, { text: string; kind: 'text' | 'mark'; meta: LineMeta }>();
  for (const [id, v] of out) result.set(id, { text: v.parts.join('\n'), kind: v.kind, meta: v.meta });
  return result;
}

const remoteSync = [Transaction.addToHistory.of(false), remoteSyncAnnotation.of(true)];

export class NotepadSync {
  private readonly delay: number;
  private readonly reloadDelay: number;
  /** The text of each note as the core has it: set only from the core's answers, never from the editor's own lines. */
  private readonly savedText = new Map<number, string>();
  private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
  private readonly dirtyIds = new Set<number>();
  private readonly inFlightKeys = new Set<number>();
  private readonly pendingDeletes = new Set<number>();
  /** Creates, restores and deletes go to the core one at a time, in document order. */
  private writeChain: Promise<void> = Promise.resolve();
  private queuedWrites = 0;
  /** Notes the core created, bound to their lines together (one transaction for a whole paste). */
  private pendingBinds: { meetingId: string; key: number; note: Note }[] = [];
  private bindTimer: ReturnType<typeof setTimeout> | null = null;
  /** Counts the writes to the core that finished; `touched` keeps, per note, the count after its last one. */
  private writeSeq = 0;
  private readonly touched = new Map<number, number>();
  private reloadWanted = false;
  private reloadTimer: ReturnType<typeof setTimeout> | null = null;
  private reading = false;
  private notifyWanted = false;
  private destroyed = false;

  constructor(
    private readonly view: EditorView,
    initialNotes: readonly Note[],
    private readonly opts: NotepadSyncOptions,
  ) {
    this.delay = opts.saveDelayMs ?? 400;
    this.reloadDelay = opts.reloadDelayMs ?? 150;
    for (const n of initialNotes) this.savedText.set(n.id, n.text);
  }

  /** Called from CodeMirror's `updateListener` on every non-silent update. */
  onUpdate(u: ViewUpdate): void {
    if (this.destroyed || !u.docChanged) return;
    if (u.transactions.every((tr) => tr.annotation(remoteSyncAnnotation))) return;

    const meetingId = this.opts.meetingId();
    const oldMetas = u.startState.field(this.opts.field);
    const newMetas = u.state.field(this.opts.field);
    const presentIds = new Set<number>();
    for (const m of newMetas) if (m.id !== null) presentIds.add(m.id);

    // 1. Deleted lines: any stored id present before the update and gone now is deleted (in order, after earlier creates).
    const removedIds = new Set<number>();
    for (const m of oldMetas) {
      if (m.id !== null && !presentIds.has(m.id) && !removedIds.has(m.id)) {
        removedIds.add(m.id);
        this.deleteStored(m.id);
      }
    }

    // 2. New, Undo-restored or private lines (`id === null`): queue their creation to capture the timestamp.
    const isUndo = u.transactions.some((tr) => tr.isUserEvent('undo'));
    for (let ln = 1; ln <= u.state.doc.lines; ln++) {
      const m = newMetas[ln - 1];
      if (!m || m.id !== null || this.inFlightKeys.has(m.key)) continue;
      const text = u.state.doc.line(ln).text;
      if (m.restored) {
        if (m.restored.kind === 'mark' || text.trim() !== '') this.queueCreate(meetingId, m.key);
        continue;
      }
      if (isUndo && m.emptiedSnapshot && text.trim() !== '') {
        this.queueCreate(meetingId, m.key, m.emptiedSnapshot);
        continue;
      }
      if (hasCreatableText(text)) this.queueCreate(meetingId, m.key);
    }

    // 3. Edited stored lines: debounce `updateNote` (or debounced delete if a text line was emptied).
    const texts = currentTextsById(u.state, this.opts.field);
    for (const [id, entry] of texts) {
      if (entry.text === this.savedText.get(id)) {
        // Reverted back to saved text before timer fired.
        if (this.timers.has(id)) {
          clearTimeout(this.timers.get(id));
          this.timers.delete(id);
          this.dirtyIds.delete(id);
        }
        continue;
      }
      this.scheduleSave(id);
    }
  }

  private scheduleSave(id: number): void {
    this.dirtyIds.add(id);
    clearTimeout(this.timers.get(id));
    this.timers.set(
      id,
      setTimeout(() => void this.saveOne(id), this.delay),
    );
  }

  /**
   * Runs a create, restore or delete after the ones queued before it. One at a time keeps the
   * core's timestamps in document order and a paste of many lines from flooding it; the reload
   * and the parent's snapshot wait until the queue is empty.
   */
  private enqueueWrite(task: () => Promise<void>): void {
    this.queuedWrites++;
    this.writeChain = this.writeChain
      .then(task)
      .catch((err) => this.opts.onError(err))
      .finally(() => {
        this.queuedWrites--;
        if (this.queuedWrites === 0) this.drained();
      });
  }

  private drained(): void {
    this.flushBinds();
    if (this.notifyWanted) this.notifySnapshot();
    this.scheduleReload();
  }

  /**
   * Creates the note of an unsaved line. What to send is decided when its turn comes, from the
   * line as it is then (it may have been edited, emptied, removed or made private meanwhile):
   * `restoreNote` for a line put back by Undo or a private line (`add_note` only makes a note
   * private while an aside is on), `addNote` otherwise.
   */
  private queueCreate(meetingId: string, key: number, hint?: NoteSnapshot): void {
    this.inFlightKeys.add(key);
    this.enqueueWrite(async () => {
      const metas = this.view.state.field(this.opts.field);
      const idx = metas.findIndex((m) => m.key === key);
      const meta = idx < 0 ? null : metas[idx];
      if (!meta || meta.id !== null) {
        this.inFlightKeys.delete(key);
        return;
      }
      const text = this.view.state.doc.line(idx + 1).text;
      const given = meta.restored ?? hint ?? null;
      const snap: NoteSnapshot | null =
        given ??
        (meta.private
          ? { ts: meta.ts ?? new Date().toISOString(), at_s: meta.at_s, kind: meta.kind, private: true, source: meta.source }
          : null);
      const creatable = given ? given.kind === 'mark' || text.trim() !== '' : hasCreatableText(text);
      if (!creatable) {
        this.inFlightKeys.delete(key);
        return;
      }
      try {
        const created = snap
          ? await this.opts.api.restoreNote(meetingId, { text, ...snap, private: snap.private || meta.private })
          : await this.addLine(meetingId, text, metas, idx);
        this.touched.set(created.id, ++this.writeSeq);
        if (this.destroyed || this.opts.meetingId() !== meetingId) {
          this.inFlightKeys.delete(key);
          return;
        }
        this.pendingBinds.push({ meetingId, key, note: created });
        this.bindTimer ??= setTimeout(() => this.flushBinds(), BIND_BATCH_MS);
      } catch (err) {
        this.inFlightKeys.delete(key);
        this.opts.onError(err);
      }
    });
  }

  /** `add_note`, above the next stored line when the meeting is planned (see `planned`). */
  private addLine(meetingId: string, text: string, metas: readonly LineMeta[], idx: number): Promise<Note> {
    const next = this.opts.planned?.() ? metas.slice(idx + 1).find((m) => m.id !== null && !this.pendingDeletes.has(m.id)) : undefined;
    return next?.id == null ? this.opts.api.addNote(meetingId, text) : this.opts.api.addNote(meetingId, text, next.id);
  }

  /** Binds the notes the core created to their lines, in one transaction. */
  private flushBinds(): void {
    if (this.bindTimer !== null) {
      clearTimeout(this.bindTimer);
      this.bindTimer = null;
    }
    if (this.pendingBinds.length === 0) return;
    const batch = this.pendingBinds;
    this.pendingBinds = [];
    for (const b of batch) this.inFlightKeys.delete(b.key);
    if (this.destroyed) return;
    const metas = this.view.state.field(this.opts.field);
    const indexByKey = new Map<number, number>();
    metas.forEach((m, i) => indexByKey.set(m.key, i));
    const binds: { key: number; note: Note; idx: number }[] = [];
    const retry: { meetingId: string; key: number }[] = [];
    for (const b of batch) {
      const idx = indexByKey.get(b.key);
      const meta = idx === undefined ? null : metas[idx];
      if (idx === undefined || !meta || meta.id !== null) {
        // Line deleted while the create was in flight: clean up the orphan in the core.
        this.deleteStored(b.note.id);
        continue;
      }
      if (meta.private && !b.note.private) {
        // The line took text of an aside line while it was being created public: replace the
        // public note by a private one.
        this.deleteStored(b.note.id);
        retry.push(b);
        continue;
      }
      this.savedText.set(b.note.id, b.note.text);
      binds.push({ key: b.key, note: b.note, idx });
    }
    if (binds.length > 0) {
      this.view.dispatch({
        effects: bindLineNotes.of(binds.map(({ key, note }) => ({ key, note }))),
        annotations: remoteSync,
      });
    }
    for (const { key, note, idx } of binds) {
      const currentText = this.view.state.doc.line(idx + 1).text;
      if (note.kind !== 'mark' && currentText.trim() === '') {
        // Emptied while creating: remove immediately.
        this.unbindAndDelete(key, note.id, snapshotOf(metaFromNote(note)));
      } else if (currentText !== note.text) {
        this.scheduleSave(note.id);
      }
    }
    for (const r of retry) this.queueCreate(r.meetingId, r.key);
    this.notifySnapshot();
  }

  private async saveOne(id: number): Promise<void> {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    if (this.pendingDeletes.has(id)) return;
    const entry = currentTextsById(this.view.state, this.opts.field).get(id);
    if (!entry) {
      this.dirtyIds.delete(id);
      return;
    }
    if (entry.kind !== 'mark' && entry.text.trim() === '') {
      this.unbindAndDelete(entry.meta.key, id, snapshotOf(entry.meta));
      return;
    }
    if (entry.text === this.savedText.get(id)) {
      this.dirtyIds.delete(id);
      return;
    }
    const text = entry.text;
    try {
      await this.opts.api.updateNote(id, text);
      this.savedText.set(id, text);
      const after = currentTextsById(this.view.state, this.opts.field).get(id);
      if (!after || after.text === text) this.dirtyIds.delete(id);
      this.notifySnapshot();
    } catch (err) {
      this.opts.onError(err);
    } finally {
      this.touched.set(id, ++this.writeSeq);
    }
  }

  private unbindAndDelete(key: number, id: number, snapshot: NoteSnapshot | null): void {
    this.dirtyIds.delete(id);
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    if (!this.destroyed) {
      this.view.dispatch({ effects: unbindLineNote.of({ key, snapshot }), annotations: remoteSync });
    }
    this.deleteStored(id);
  }

  private deleteStored(id: number): void {
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    this.dirtyIds.delete(id);
    this.savedText.delete(id);
    if (this.pendingDeletes.has(id)) return;
    this.pendingDeletes.add(id);
    this.enqueueWrite(async () => {
      try {
        await this.opts.api.deleteNote(id);
      } catch (err) {
        this.opts.onError(err);
      } finally {
        this.pendingDeletes.delete(id);
        this.touched.set(id, ++this.writeSeq);
        this.notifySnapshot();
      }
    });
  }

  /** Flushes all pending edits and empty-line removals (blur, leaving the page, switching meeting). */
  flush(): void {
    this.flushBinds();
    const ids = [...this.timers.keys()];
    for (const id of ids) void this.saveOne(id);
  }

  /** Stops timers; caller should call `flush()` right before `destroy()`. */
  destroy(): void {
    this.flush();
    this.destroyed = true;
    for (const t of this.timers.values()) clearTimeout(t);
    this.timers.clear();
    if (this.reloadTimer !== null) clearTimeout(this.reloadTimer);
    this.reloadTimer = null;
  }

  /**
   * Asks for the meeting's notes to be read again (`steno://notes`, or a newer copy elsewhere).
   * Requests are coalesced: one read at a time, after `reloadDelayMs` of quiet and once the
   * queued writes are done, and a burst of events during a read gives a single read after it.
   */
  requestReload(immediate = false): void {
    if (this.destroyed || !this.opts.loadNotes) return;
    this.reloadWanted = true;
    this.scheduleReload(immediate ? 0 : this.reloadDelay);
  }

  private scheduleReload(delay = this.reloadDelay): void {
    if (!this.reloadWanted || this.destroyed || this.reading || this.queuedWrites > 0 || this.reloadTimer !== null) return;
    this.reloadTimer = setTimeout(() => {
      this.reloadTimer = null;
      void this.readRemote();
    }, delay);
  }

  private async readRemote(): Promise<void> {
    const load = this.opts.loadNotes;
    if (!load || !this.reloadWanted || this.destroyed || this.reading || this.queuedWrites > 0) return;
    this.reloadWanted = false;
    this.reading = true;
    const meetingId = this.opts.meetingId();
    // Writes that finish after this point may be missing from the answer: `syncRemote` keeps those lines as they are.
    const token = this.writeSeq;
    try {
      const notes = await load(meetingId);
      if (notes && !this.destroyed && this.opts.meetingId() === meetingId) {
        this.syncRemote(notes, token);
        // Later reads start after `token`: what was written before it is in every one of them.
        for (const [id, seq] of this.touched) if (seq <= token) this.touched.delete(id);
      }
    } catch (err) {
      if (!this.destroyed) this.opts.onError(err);
    } finally {
      this.reading = false;
      this.scheduleReload();
    }
  }

  /** Inserts a newly created marked moment right away (before `steno://notes` reloads); `focus` puts the cursor on it. */
  insertMark(note: Note, focus = false): void {
    if (this.destroyed) return;
    this.touched.set(note.id, ++this.writeSeq);
    const metas = this.view.state.field(this.opts.field);
    const read = metas.findIndex((m) => m.id === note.id);
    if (read >= 0) {
      // `steno://notes` was read back first.
      if (focus) this.focusLine(read + 1);
      return;
    }
    this.savedText.set(note.id, note.text);
    const { doc } = this.view.state;
    // Insert right before a trailing empty local line, or at the end of the document.
    const lastIdx = metas.length - 1;
    const lastIsBlankLocal =
      lastIdx >= 0 && metas[lastIdx].id === null && !this.inFlightKeys.has(metas[lastIdx].key) && doc.line(lastIdx + 1).length === 0;
    const nextMetas = metas.slice();
    let changes: ChangeSpec;
    let markLineNum: number;
    if (lastIsBlankLocal && metas.length === 1) {
      // Empty editor: line 1 becomes the marked moment.
      nextMetas[0] = metaFromNote(note);
      changes = note.text ? { from: 0, to: 0, insert: note.text } : [];
      markLineNum = 1;
    } else if (lastIsBlankLocal) {
      const blankLine = doc.line(lastIdx + 1);
      nextMetas.splice(lastIdx, 0, metaFromNote(note));
      changes = { from: blankLine.from, to: blankLine.from, insert: `${note.text}\n` };
      markLineNum = lastIdx + 1;
    } else {
      nextMetas.push(metaFromNote(note));
      changes = { from: doc.length, to: doc.length, insert: `\n${note.text}` };
      markLineNum = metas.length + 1;
    }
    this.view.dispatch({ changes, effects: setLineMetas.of(nextMetas), annotations: remoteSync });
    if (focus) this.focusLine(markLineNum);
    this.notifySnapshot();
  }

  private focusLine(number: number): void {
    this.view.dispatch({ selection: { anchor: this.view.state.doc.line(number).to }, scrollIntoView: true });
    this.view.focus();
  }

  /**
   * Merges notes read from the core into the open editor without clobbering locally dirty lines,
   * in-flight lines, or the user's cursor. `token` is the write count when the read started
   * (`requestReload`): a note written since is kept as the editor has it, the answer may predate
   * that write. Without a token (a copy read elsewhere, of unknown age), every note written since
   * this editor's last read is kept as the editor has it. Returns whether the editor changed.
   *
   * Only data read from the core may come here: the editor's own snapshot (`onNotesMutated`)
   * would mark unsaved text as saved.
   */
  syncRemote(remoteNotes: readonly Note[], token?: number): boolean {
    if (this.destroyed) return false;
    const stale = (id: number) => {
      const seq = this.touched.get(id);
      return seq !== undefined && (token === undefined || seq > token);
    };
    const filtered = remoteNotes.filter((n) => !this.pendingDeletes.has(n.id));
    const byId = new Map<number, Note>();
    for (const n of filtered) byId.set(n.id, n);

    const state = this.view.state;
    const oldMetas = state.field(this.opts.field);
    const oldDoc = state.doc;

    // Track which remote IDs are already represented in the editor.
    const seen = new Set<number>();
    const newLines: string[] = [];
    const newMetas: LineMeta[] = [];
    let changed = false;
    let orphaned = false;

    for (let ln = 1; ln <= oldDoc.lines; ln++) {
      const m = oldMetas[ln - 1];
      const text = oldDoc.line(ln).text;
      if (!m || m.id === null) {
        newLines.push(text);
        newMetas.push(m ?? blankMeta());
        continue;
      }
      if (m.continuation) {
        // Handled with its first line below.
        continue;
      }
      // Collect any continuation lines of this note.
      const contTexts: string[] = [text];
      const contMetas: LineMeta[] = [m];
      while (ln < oldDoc.lines && oldMetas[ln]?.id === m.id && oldMetas[ln]?.continuation) {
        ln++;
        contTexts.push(oldDoc.line(ln).text);
        contMetas.push(oldMetas[ln - 1]);
      }
      if (stale(m.id)) {
        // Written since the read started: the answer may not know it yet.
        seen.add(m.id);
        newLines.push(...contTexts);
        newMetas.push(...contMetas);
        continue;
      }
      const remote = byId.get(m.id);
      if (!remote) {
        changed = true;
        this.savedText.delete(m.id);
        if (this.dirtyIds.has(m.id)) {
          // User was actively editing a note deleted elsewhere: keep their text as an unsaved line!
          orphaned = true;
          this.dirtyIds.delete(m.id);
          clearTimeout(this.timers.get(m.id));
          this.timers.delete(m.id);
          for (const tLine of contTexts) {
            newLines.push(tLine);
            newMetas.push(blankMeta());
          }
        }
        // Otherwise drop the remotely deleted note cleanly.
        continue;
      }
      seen.add(m.id);
      const localFull = contTexts.join('\n');
      if (this.dirtyIds.has(m.id)) {
        // Keep the user's in-progress text (and leave `savedText` alone: the pending save must
        // still go out), but refresh metadata if needed.
        for (let i = 0; i < contTexts.length; i++) {
          const updated: LineMeta = {
            ...contMetas[i],
            ts: remote.ts,
            at_s: remote.at_s,
            kind: remote.kind === 'mark' ? 'mark' : 'text',
            private: remote.private,
            source: remote.source,
          };
          if (
            updated.ts !== contMetas[i].ts ||
            updated.at_s !== contMetas[i].at_s ||
            updated.kind !== contMetas[i].kind ||
            updated.private !== contMetas[i].private ||
            updated.source !== contMetas[i].source
          ) {
            changed = true;
          }
          newLines.push(contTexts[i]);
          newMetas.push(updated);
        }
      } else {
        this.savedText.set(m.id, remote.text);
        const remoteParts = remote.text.split('\n');
        if (
          localFull !== remote.text ||
          m.ts !== remote.ts ||
          m.at_s !== remote.at_s ||
          m.kind !== (remote.kind === 'mark' ? 'mark' : 'text') ||
          m.private !== remote.private ||
          m.source !== remote.source
        ) {
          changed = true;
        }
        for (let i = 0; i < remoteParts.length; i++) {
          newLines.push(remoteParts[i]);
          newMetas.push({
            ...(contMetas[i] ?? metaFromNote(remote, i > 0)),
            id: remote.id,
            ts: remote.ts,
            at_s: remote.at_s,
            kind: remote.kind === 'mark' ? 'mark' : 'text',
            private: remote.private,
            source: remote.source,
            continuation: i > 0 ? true : undefined,
          });
        }
      }
    }

    // Insert any newly arrived remote notes (voice, shortcut, island, another window) in order,
    // before any trailing blank local line. Not while lines of this editor are being created:
    // the answer may already hold their notes, which would then show twice; read again after.
    const added = filtered.filter((n) => !seen.has(n.id) && !stale(n.id));
    if (added.length > 0 && (this.inFlightKeys.size > 0 || this.queuedWrites > 0)) {
      this.reloadWanted = true;
    } else if (added.length > 0) {
      changed = true;
      for (const n of added) {
        this.savedText.set(n.id, n.text);
        const parts = n.text.split('\n');
        const metasToInsert = parts.map((_, i) => metaFromNote(n, i > 0));
        // Find insertion point by time, staying before trailing blank local line.
        let insertAt = newMetas.length;
        const last = newMetas[newMetas.length - 1];
        if (last && last.id === null && !this.inFlightKeys.has(last.key) && newLines[newLines.length - 1] === '') {
          insertAt = newMetas.length - 1;
        }
        for (let i = 0; i < insertAt; i++) {
          const cur = newMetas[i];
          if (cur.id !== null && cur.ts && byStart({ ts: cur.ts, id: cur.id }, n) > 0) {
            insertAt = i;
            break;
          }
        }
        newLines.splice(insertAt, 0, ...parts);
        newMetas.splice(insertAt, 0, ...metasToInsert);
      }
    }

    if (!changed) return false;

    if (newLines.length === 0) {
      newLines.push('');
      newMetas.push(blankMeta());
    }

    const nextText = newLines.join('\n');
    const change = minimalChange(oldDoc.toString(), nextText);
    this.view.dispatch({
      changes: change ?? undefined,
      effects: setLineMetas.of(newMetas),
      annotations: remoteSync,
    });
    if (orphaned) this.opts.onOrphaned?.();
    this.notifySnapshot();
    return true;
  }

  /**
   * Builds a `Note[]` snapshot of the current stored lines so parent state (`detail.notes`)
   * stays current. Waits while creates or deletes are queued (one snapshot for a whole paste).
   * The snapshot is for the parent only: it must never come back as `syncRemote` data.
   */
  private notifySnapshot(): void {
    if (!this.opts.onNotesMutated || this.destroyed) return;
    if (this.queuedWrites > 0) {
      this.notifyWanted = true;
      return;
    }
    this.notifyWanted = false;
    const meetingId = this.opts.meetingId();
    const texts = currentTextsById(this.view.state, this.opts.field);
    const out: Note[] = [];
    for (const [id, entry] of texts) {
      out.push({
        id,
        meeting_id: meetingId,
        ts: entry.meta.ts ?? new Date().toISOString(),
        text: entry.text,
        source: entry.meta.source,
        at_s: entry.meta.at_s,
        kind: entry.kind,
        private: entry.meta.private,
      });
    }
    this.opts.onNotesMutated(out);
  }
}
