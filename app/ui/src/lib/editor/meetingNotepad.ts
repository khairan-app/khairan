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
import type { Note } from '../types';
import { minimalChange } from './noteEditor';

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

/** Marks a programmatic remote sync so `sync` and `invertedEffects` ignore it. */
export const remoteSyncAnnotation = Annotation.define<boolean>();

export const bindLineNote = StateEffect.define<{ key: number; note: Note }>();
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
};

/**
 * Maps `oldMetas` across `changes` from `oldDoc` to `newDoc`, returning the new `LineMeta[]` and
 * any stored lines (`id !== null` and not a continuation) removed by the change.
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
    } else {
      hunks.push({ a1, a2, b1, b2, insertAtLineStart, deleteEmptyFirstLine });
    }
  });

  const out: LineMeta[] = [];
  const removed: { lineNumber: number; meta: LineMeta }[] = [];
  let cursorA = 1;
  for (const h of hunks) {
    while (cursorA < h.a1) {
      out.push(oldMetas[cursorA - 1] ?? blankMeta());
      cursorA++;
    }
    const oldCount = h.a2 - h.a1 + 1;
    const newCount = h.b2 - h.b1 + 1;
    if (oldCount === 1 && newCount === 1) {
      out.push(oldMetas[h.a1 - 1] ?? blankMeta());
    } else if (oldCount === 1 && newCount > 1) {
      const orig = oldMetas[h.a1 - 1] ?? blankMeta();
      if (h.insertAtLineStart) {
        for (let i = 0; i < newCount - 1; i++) out.push(blankMeta());
        out.push(orig);
      } else {
        out.push(orig);
        for (let i = 1; i < newCount; i++) out.push(blankMeta());
      }
    } else if (oldCount > 1 && newCount === 1) {
      if (h.deleteEmptyFirstLine) {
        const dropped = oldMetas[h.a1 - 1];
        if (dropped && dropped.id !== null && !dropped.continuation) {
          removed.push({ lineNumber: h.a1, meta: dropped });
        }
        out.push(oldMetas[h.a2 - 1] ?? blankMeta());
      } else {
        out.push(oldMetas[h.a1 - 1] ?? blankMeta());
        for (let ln = h.a1 + 1; ln <= h.a2; ln++) {
          const dropped = oldMetas[ln - 1];
          if (dropped && dropped.id !== null && !dropped.continuation) {
            removed.push({ lineNumber: ln, meta: dropped });
          }
        }
      }
    } else {
      const keep = Math.min(oldCount, newCount);
      for (let i = 0; i < keep; i++) out.push(oldMetas[h.a1 - 1 + i] ?? blankMeta());
      for (let i = keep; i < newCount; i++) out.push(blankMeta());
      for (let i = keep; i < oldCount; i++) {
        const ln = h.a1 + i;
        const dropped = oldMetas[ln - 1];
        if (dropped && dropped.id !== null && !dropped.continuation) {
          removed.push({ lineNumber: ln, meta: dropped });
        }
      }
    }
    cursorA = h.a2 + 1;
  }
  while (cursorA <= oldMetas.length) {
    out.push(oldMetas[cursorA - 1]);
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
        if (e.is(bindLineNote)) {
          const idx = next.findIndex((m) => m.key === e.value.key);
          if (idx >= 0) {
            ensureCopy();
            const n = e.value.note;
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
              private: false,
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
      this.source === other.source
    );
  }

  toDOM(): HTMLElement {
    const wrap = document.createElement('span');
    wrap.className = 'cm-np-gutter';
    if (this.ts) {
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
  field: StateField<LineMeta[]>;
  placeholder: string;
  isConfidential: () => boolean;
  onOpenTranscript?: (ts: string, el: HTMLElement) => void;
  onSaveExtract?: (noteId: number) => void;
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
      return new NotepadGutterMarker(opts.mode, meta.ts, meta.kind, meta.private, meta.source, opts.onOpenTranscript);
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
        if (u.docChanged || u.startState.field(opts.field) !== u.state.field(opts.field)) {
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
    lineGutter,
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
  addNote(meetingId: string, text: string): Promise<Note>;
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
  saveDelayMs?: number;
};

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

export class NotepadSync {
  private readonly delay: number;
  private readonly savedText = new Map<number, string>();
  private readonly timers = new Map<number, ReturnType<typeof setTimeout>>();
  private readonly dirtyIds = new Set<number>();
  private readonly inFlightKeys = new Set<number>();
  private readonly pendingDeletes = new Set<number>();
  private destroyed = false;

  constructor(
    private readonly view: EditorView,
    initialNotes: readonly Note[],
    private readonly opts: NotepadSyncOptions,
  ) {
    this.delay = opts.saveDelayMs ?? 400;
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

    // 1. Deleted lines: any stored id present before the update and gone now is deleted immediately.
    const removedIds = new Set<number>();
    for (const m of oldMetas) {
      if (m.id !== null && !presentIds.has(m.id) && !removedIds.has(m.id)) {
        removedIds.add(m.id);
        this.deleteStored(m.id);
      }
    }

    // 2. New or Undo-restored lines (`id === null`): create/restore immediately to capture timestamp.
    const isUndo = u.transactions.some((tr) => tr.isUserEvent('undo'));
    for (let ln = 1; ln <= u.state.doc.lines; ln++) {
      const m = newMetas[ln - 1];
      if (!m || m.id !== null || this.inFlightKeys.has(m.key)) continue;
      const text = u.state.doc.line(ln).text;
      if (m.restored) {
        if (m.restored.kind === 'mark' || text.trim() !== '') {
          void this.restoreLine(meetingId, m.key, text, m.restored);
        }
        continue;
      }
      if (isUndo && m.emptiedSnapshot && text.trim() !== '') {
        void this.restoreLine(meetingId, m.key, text, m.emptiedSnapshot);
        continue;
      }
      if (hasCreatableText(text)) {
        void this.createLine(meetingId, m.key, text);
      }
    }

    // 3. Edited stored lines: debounce `updateNote` (or debounced delete if a text line was emptied).
    const texts = currentTextsById(u.state, this.opts.field);
    for (const [id, entry] of texts) {
      const prev = this.savedText.get(id);
      if (entry.text === prev) {
        // Reverted back to saved text before timer fired.
        if (this.timers.has(id)) {
          clearTimeout(this.timers.get(id));
          this.timers.delete(id);
          this.dirtyIds.delete(id);
        }
        continue;
      }
      this.dirtyIds.add(id);
      clearTimeout(this.timers.get(id));
      this.timers.set(
        id,
        setTimeout(() => void this.saveOne(id), this.delay),
      );
    }
  }

  private async createLine(meetingId: string, key: number, text: string): Promise<void> {
    this.inFlightKeys.add(key);
    try {
      const created = await this.opts.api.addNote(meetingId, text);
      this.inFlightKeys.delete(key);
      if (this.destroyed || this.opts.meetingId() !== meetingId) return;
      this.finishCreate(key, created);
    } catch (err) {
      this.inFlightKeys.delete(key);
      this.opts.onError(err);
    }
  }

  private async restoreLine(meetingId: string, key: number, text: string, snap: NoteSnapshot): Promise<void> {
    this.inFlightKeys.add(key);
    try {
      const created = await this.opts.api.restoreNote(meetingId, { text, ...snap });
      this.inFlightKeys.delete(key);
      if (this.destroyed || this.opts.meetingId() !== meetingId) return;
      this.finishCreate(key, created);
    } catch (err) {
      this.inFlightKeys.delete(key);
      this.opts.onError(err);
    }
  }

  private finishCreate(key: number, created: Note): void {
    const metas = this.view.state.field(this.opts.field);
    const idx = metas.findIndex((m) => m.key === key);
    if (idx < 0) {
      // Line was deleted while the create was in flight: clean up the orphan in the core.
      this.deleteStored(created.id);
      return;
    }
    this.savedText.set(created.id, created.text);
    this.view.dispatch({
      effects: bindLineNote.of({ key, note: created }),
      annotations: [Transaction.addToHistory.of(false), remoteSyncAnnotation.of(true)],
    });
    const currentText = this.view.state.doc.line(idx + 1).text;
    if (created.kind !== 'mark' && currentText.trim() === '') {
      // Emptied while creating: remove immediately.
      this.unbindAndDelete(key, created.id, snapshotOf(metaFromNote(created)));
    } else if (currentText !== created.text) {
      this.dirtyIds.add(created.id);
      clearTimeout(this.timers.get(created.id));
      this.timers.set(
        created.id,
        setTimeout(() => void this.saveOne(created.id), this.delay),
      );
    }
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
    }
  }

  private unbindAndDelete(key: number, id: number, snapshot: NoteSnapshot | null): void {
    this.dirtyIds.delete(id);
    clearTimeout(this.timers.get(id));
    this.timers.delete(id);
    if (!this.destroyed) {
      this.view.dispatch({
        effects: unbindLineNote.of({ key, snapshot }),
        annotations: [Transaction.addToHistory.of(false), remoteSyncAnnotation.of(true)],
      });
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
    void this.opts.api
      .deleteNote(id)
      .catch((err) => this.opts.onError(err))
      .finally(() => {
        this.pendingDeletes.delete(id);
        this.notifySnapshot();
      });
  }

  /** Flushes all pending edits and empty-line removals (blur, leaving the page, switching meeting). */
  flush(): void {
    const ids = [...this.timers.keys()];
    for (const id of ids) void this.saveOne(id);
  }

  /** Stops timers; caller should call `flush()` right before `destroy()`. */
  destroy(): void {
    this.flush();
    this.destroyed = true;
    for (const t of this.timers.values()) clearTimeout(t);
    this.timers.clear();
  }

  /** Inserts a newly created marked moment right away (before `steno://notes` reloads) and focuses it. */
  insertMark(note: Note, focus = false): void {
    if (this.destroyed) return;
    const metas = this.view.state.field(this.opts.field);
    if (metas.some((m) => m.id === note.id)) return;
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
      // Empty editor: turn line 1 into the marked moment and add a blank line below? Keep line 1 as mark.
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
    this.view.dispatch({
      changes,
      effects: setLineMetas.of(nextMetas),
      annotations: [Transaction.addToHistory.of(false), remoteSyncAnnotation.of(true)],
    });
    if (focus) {
      const targetLine = this.view.state.doc.line(markLineNum);
      this.view.dispatch({ selection: { anchor: targetLine.to }, scrollIntoView: true });
      this.view.focus();
    }
    this.notifySnapshot();
  }

  /**
   * Merges notes loaded from the core (`steno://notes` or prop refresh) into the open editor
   * without clobbering locally dirty lines, in-flight lines, or the user's cursor.
   */
  syncRemote(remoteNotes: readonly Note[]): void {
    if (this.destroyed) return;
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
        // Keep the user's in-progress text, but refresh metadata if needed.
        this.savedText.set(m.id, remote.text);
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
    // before any trailing blank local line.
    const added = filtered.filter((n) => !seen.has(n.id));
    if (added.length > 0) {
      changed = true;
      for (const n of added) {
        this.savedText.set(n.id, n.text);
        const parts = n.text.split('\n');
        const metasToInsert = parts.map((_, i) => metaFromNote(n, i > 0));
        // Find insertion point by (ts, id), staying before trailing blank local line.
        let insertAt = newMetas.length;
        const last = newMetas[newMetas.length - 1];
        if (last && last.id === null && !this.inFlightKeys.has(last.key) && newLines[newLines.length - 1] === '') {
          insertAt = newMetas.length - 1;
        }
        for (let i = 0; i < insertAt; i++) {
          const cur = newMetas[i];
          if (cur.id !== null && cur.ts && (cur.ts > n.ts || (cur.ts === n.ts && cur.id > n.id))) {
            insertAt = i;
            break;
          }
        }
        newLines.splice(insertAt, 0, ...parts);
        newMetas.splice(insertAt, 0, ...metasToInsert);
      }
    }

    if (!changed) return;

    if (newLines.length === 0) {
      newLines.push('');
      newMetas.push(blankMeta());
    }

    const nextText = newLines.join('\n');
    const change = minimalChange(oldDoc.toString(), nextText);
    this.view.dispatch({
      changes: change ?? undefined,
      effects: setLineMetas.of(newMetas),
      annotations: [Transaction.addToHistory.of(false), remoteSyncAnnotation.of(true)],
    });
    if (orphaned) this.opts.onOrphaned?.();
  }

  /** Builds a `Note[]` snapshot of the current stored lines so parent state (`detail.notes`) stays current. */
  private notifySnapshot(): void {
    if (!this.opts.onNotesMutated || this.destroyed) return;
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
