// Note attachments in the editor (`[name](steno:file/<id>)` and `![alt](steno:file/<id>)`, #1095):
// - An embedded image (`![…](steno:file/<id>)`) alone on its line renders as a block widget
//   (`StateField`, like `tablePreview.ts`), loading its URL lazily through the host.
// - In a note of a linked folder, a file embedded by its path (`![[image.png]]`,
//   `![](Images/image.png)`, #1277) is drawn the same way once it is one of the note's attachments
//   (`MemoFile.embeds`); the text stays as typed, and so does a path that means none.
// - Non-image attachments and inline references render as chips (`ViewPlugin`, like `references.ts`).
// - Owner check: ONLY ids present in `attachmentsField` (this note's `listMemoFiles`) resolve or
//   load an image URL. Unknown or other-note ids render as struck-through deleted chips and never
//   request a URL.
// - A file that is still on another of the user's devices (`listAwaitedFiles`), cited by the name it
//   has until it comes (`steno:file/~<uid>`) or by its path, is drawn in its place and says so.
// - Drag-and-drop and clipboard paste of files (including unnamed screenshots) attach via the host;
//   pasting a bare `http(s)://…` URL outside code turns into `[domain](url)` without fetching.
import { syntaxTree } from '@codemirror/language';
import {
  EditorSelection,
  Prec,
  StateEffect,
  StateField,
  type EditorState,
  type Extension,
  type Range,
  type Transaction,
} from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  keymap,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';
import { formatBytes } from '../format';
import { t } from '../i18n.svelte';
import { awaitedFileAddress, pastedUrlMarkdown, scanEmbedLine, scanFileLine, scanNamedLine, type ScannedFileRef } from '../references';
import type { AwaitedFile, MemoFile } from '../types';
import { REFERENCE_SCAN } from './linkMatch';
import { LONG_BLOCK } from './noteMarkdown';
import { icon } from './references';
import { CODE, insideNode } from './syntax';
import { inFencedCode, scanLineBlocks, updateLineBlocks } from './embedLines';

/** What the attachments editor extension asks of its host page (`MemoEditor`). */
export type AttachmentHost = {
  /** Address an `<img>` loads an attached image from (called only for files owned by this note). */
  fileUrl(id: number): Promise<string>;
  /** Opens an attached file (system app in Tauri, or opens/downloads in the browser). */
  open(file: MemoFile): void;
  /** Saves a copy of an attached file ("Save as…" in Tauri, download in the browser). Left out on a
   * phone, whose own viewer keeps and sends what it opens. */
  save?(file: MemoFile): void;
  /** A file that is not here yet was asked for. */
  awaited?(file: AwaitedFile): void;
  /** Attaches dropped or pasted files/blobs, inserting their Markdown at `at` (or the cursor). */
  attachFiles(files: { blob: Blob; name: string }[], at?: number): void;
  /** Called while files are dragged over the editor (`true` on drag over, `false` on leave/drop). */
  onDragState?(active: boolean): void;
};

/** Replaces this note's list of owned attachments in the editor state. */
export const setAttachments = StateEffect.define<readonly MemoFile[]>();
/** Replaces the list of those that are not here yet; `null` while it is not known. */
export const setAwaited = StateEffect.define<readonly AwaitedFile[] | null>();
const setFocus = StateEffect.define<boolean>();

/** What cites a file: the id of an attachment, or else a path the text embeds, or the address of a file that is not here yet. */
type FileKey = number | string;
type CitedFile = Omit<ScannedFileRef, 'fileId'> & { file: FileKey };

/** This note's own attachments, by id. Nothing outside this map is ever resolved or loaded. */
export const attachmentsField = StateField.define<ReadonlyMap<number, MemoFile>>({
  create: () => new Map(),
  update(value, tr) {
    for (const e of tr.effects) {
      if (e.is(setAttachments)) {
        const next = new Map<number, MemoFile>();
        for (const f of e.value) next.set(f.id, f);
        return next;
      }
    }
    return value;
  },
});

/** This note's attachments by the paths its text embeds them with (`![[image.png]]`, #1277). */
const embeddedField = StateField.define<ReadonlyMap<string, MemoFile>>({
  create: () => new Map(),
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setAttachments)) return new Map(e.value.flatMap((f) => f.embeds.map((path) => [path, f] as const)));
    return value;
  },
});

/** This note's files that are not here yet, by what cites them; `null` while they are not known. */
const awaitedField = StateField.define<ReadonlyMap<string, AwaitedFile> | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects)
      if (e.is(setAwaited)) return e.value && new Map(e.value.flatMap((f) => [awaitedFileAddress(f.uid), ...f.embeds].map((key) => [key, f] as const)));
    return value;
  },
});

/** The file `key` cites, if it is one of this note's: here, or still on another device. */
function fileOf(state: EditorState, key: FileKey): MemoFile | AwaitedFile | undefined {
  if (typeof key === 'number') return state.field(attachmentsField).get(key);
  return state.field(embeddedField).get(key) ?? state.field(awaitedField)?.get(key);
}
const isHere = (file: MemoFile | AwaitedFile): file is MemoFile => 'id' in file;

const MIME_EXT: Record<string, string> = {
  'image/png': 'png',
  'image/jpeg': 'jpg',
  'image/webp': 'webp',
  'image/gif': 'gif',
  'application/pdf': 'pdf',
  'text/plain': 'txt',
  'text/markdown': 'md',
};

const pad2 = (n: number) => String(n).padStart(2, '0');

/**
 * Picks a stable filename for a pasted file/blob. Unnamed clipboard screenshots (empty name,
 * `blob`, or generic `image.png`/`image.jpg` from browsers/OS) become `capture-YYYY-MM-DD-HHmmss.<ext>`.
 */
export function clipboardFileName(file: Blob, now = new Date()): string {
  const raw = file instanceof File ? file.name.trim() : '';
  const generic = !raw || /^(image\.(png|jpe?g|webp|gif)|blob)$/i.test(raw);
  if (!generic) return raw;
  const ext = MIME_EXT[file.type.toLowerCase()] ?? (raw.includes('.') ? raw.split('.').pop()!.toLowerCase() : 'png');
  const stamp =
    `${now.getFullYear()}-${pad2(now.getMonth() + 1)}-${pad2(now.getDate())}` +
    `-${pad2(now.getHours())}${pad2(now.getMinutes())}${pad2(now.getSeconds())}`;
  return `capture-${stamp}.${ext}`;
}

/**
 * Scans the files cited around `ranges` (`steno:file/<id>`, `steno:file/~<uid>`), outside `FencedCode`
 * nodes, matching the exact line/window rules of `referencesIn` in `references.ts`, and the files
 * embedded by their path that are this note's (the others stay text). Sorted and disjoint.
 */
export function fileReferencesIn(state: EditorState, ranges: readonly { from: number; to: number }[]): CitedFile[] {
  const doc = state.doc;
  const tree = syntaxTree(state);
  const byPath = !!state.field(embeddedField, false)?.size || !!state.field(awaitedField, false)?.size;
  const out: CitedFile[] = [];
  let pending: { line: number; from: number; to: number; whole: boolean } | null = null;
  const flush = () => {
    if (!pending) return;
    const text = state.sliceDoc(pending.from, pending.to);
    const found: CitedFile[] = [];
    if (text.includes('steno:file/')) {
      for (const { fileId, ...ref } of scanFileLine(text, pending.from, pending.whole)) found.push({ ...ref, file: fileId });
      for (const { url, ...ref } of scanNamedLine(text, pending.from, pending.whole))
        if (url.startsWith('steno:file/')) found.push({ ...ref, file: url });
    }
    if (byPath) {
      for (const e of scanEmbedLine(text, pending.from, pending.whole))
        if (fileOf(state, e.target)) found.push({ from: e.from, to: e.to, labelFrom: e.from, labelTo: e.from, label: e.label, file: e.target, embed: true });
    }
    out.push(...found.sort((a, b) => a.from - b.from));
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
      const whole = line.length <= LONG_BLOCK || r.from - REFERENCE_SCAN - line.from < LONG_BLOCK;
      const from = whole ? line.from : r.from - REFERENCE_SCAN;
      const to = line.length <= LONG_BLOCK ? line.to : Math.min(line.to, r.to + REFERENCE_SCAN);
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

type ImageBlock = {
  /** Line start and end in the document. */
  from: number;
  to: number;
  label: string;
  file: MemoFile | AwaitedFile;
};

/** A line holding a lone embedded file, whoever owns it: `![alt](steno:file/<id>)`, or a path. */
type ImageCandidate = { from: number; to: number; label: string; file: FileKey };

const FILE_NEEDLE = '![';

/** A line holding a lone embedded file reference (fenced code not checked here), or null. */
function readImageLine(text: string, from: number, to: number): ImageCandidate | null {
  const refs = [
    ...scanFileLine(text, from, true).map((r) => ({ ...r, file: r.fileId as FileKey })),
    ...scanNamedLine(text, from, true).map((r) => ({ ...r, file: r.url as FileKey })),
  ];
  const found = refs.length ? refs : scanEmbedLine(text, from, true).map((e) => ({ ...e, file: e.target as FileKey, embed: true }));
  if (found.length !== 1 || !found[0].embed) return null;
  const [ref] = found;
  // Must be alone on the line (surrounding whitespace only).
  if (text.slice(0, ref.from - from).trim() !== '' || text.slice(ref.to - from).trim() !== '') return null;
  return { from, to, label: ref.label, file: ref.file };
}

/** The candidates outside fenced code whose file is one of this note's and an inline image. */
function imageBlocks(state: EditorState, candidates: readonly ImageCandidate[]): ImageBlock[] {
  if (candidates.length === 0) return [];
  const tree = syntaxTree(state);
  const out: ImageBlock[] = [];
  for (const c of candidates) {
    const file = fileOf(state, c.file);
    if (!file || !file.inline || inFencedCode(tree, c.from)) continue;
    out.push({ from: c.from, to: c.to, label: c.label, file });
  }
  return out;
}

/** Whether `a` and `b` are the same file, drawn the same way. */
function sameFile(a: MemoFile | AwaitedFile | undefined, b: MemoFile | AwaitedFile | undefined): boolean {
  if (!a || !b) return a === b;
  const same = isHere(a) ? isHere(b) && a.id === b.id : !isHere(b) && a.uid === b.uid;
  return same && a.name === b.name && a.size === b.size && a.inline === b.inline;
}

function sameBlocks(a: ImageBlock[], b: ImageBlock[]): boolean {
  return (
    a.length === b.length &&
    a.every((x, i) => x.from === b[i].from && x.to === b[i].to && x.label === b[i].label && sameFile(x.file, b[i].file))
  );
}

class ImageBlockWidget extends WidgetType {
  constructor(
    readonly file: MemoFile | AwaitedFile,
    readonly label: string,
    readonly host: AttachmentHost,
    readonly resolveUrl: (id: number) => Promise<string>,
  ) {
    super();
  }

  eq(other: ImageBlockWidget): boolean {
    return sameFile(other.file, this.file) && other.label === this.label;
  }

  /** The image, loaded lazily (only reached for files owned by this note). */
  private image(file: MemoFile): HTMLElement[] {
    const img = document.createElement('img');
    img.className = 'cm-file-img';
    img.alt = this.label || file.name;
    img.loading = 'lazy';
    img.draggable = false;

    const fallback = document.createElement('span');
    fallback.className = 'cm-file-fallback';
    fallback.hidden = true;
    fallback.textContent = t('Image indisponible');

    const failed = () => {
      img.hidden = true;
      fallback.hidden = false;
    };
    img.addEventListener('error', failed);
    void this.resolveUrl(file.id)
      .then((url) => {
        if (url) img.src = url;
      })
      .catch(failed);
    return [img, fallback];
  }

  /** What stands for an image that is still on another device. */
  private absence(): HTMLElement[] {
    const none = document.createElement('span');
    none.className = 'cm-file-none';
    const says = document.createElement('span');
    says.textContent = t('Image pas encore arrivée');
    none.append(icon('image', 'cm-file-none-icon'), says);
    return [none];
  }

  toDOM(view: EditorView): HTMLElement {
    const { file, label, host } = this;
    const figure = document.createElement('figure');
    figure.className = `cm-file-block${isHere(file) ? '' : ' cm-file-awaited'}`;
    if (isHere(file)) figure.dataset.fileId = String(file.id);
    else figure.dataset.fileUid = file.uid;

    const wrap = document.createElement('div');
    wrap.className = 'cm-file-img-wrap';

    const editRaw = () => {
      const start = view.posAtDOM(figure);
      const pos = Math.min(start + 1, view.state.doc.length);
      view.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
      view.focus();
    };

    wrap.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      if (e.metaKey || e.ctrlKey) editRaw();
      else if (isHere(file)) host.open(file);
      else host.awaited?.(file);
    });

    wrap.append(...(isHere(file) ? this.image(file) : this.absence()));
    figure.append(wrap);

    const caption = document.createElement('figcaption');
    caption.className = 'cm-file-caption';

    const meta = document.createElement('span');
    meta.className = 'cm-file-meta';
    const nameEl = document.createElement('span');
    nameEl.className = 'cm-file-name';
    nameEl.textContent = label || file.name;
    const sizeEl = document.createElement('span');
    sizeEl.className = 'cm-file-size';
    sizeEl.textContent = `· ${formatBytes(file.size)}`;
    meta.append(nameEl, document.createTextNode(' '), sizeEl);

    const actions = document.createElement('span');
    actions.className = 'cm-file-actions';

    const makeBtn = (iconName: string, text: string, onClick: () => void) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'cm-file-btn';
      btn.setAttribute('aria-label', `${text} (${file.name})`);
      btn.title = text;
      btn.append(icon(iconName, 'cm-file-btn-icon'));
      btn.addEventListener('mousedown', (e) => {
        e.preventDefault();
        e.stopPropagation();
      });
      btn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        onClick();
      });
      return btn;
    };

    if (isHere(file)) {
      actions.append(makeBtn('external', t('Ouvrir'), () => host.open(file)));
      if (host.save) actions.append(makeBtn('download', t('Enregistrer sous…'), () => host.save?.(file)));
    }
    actions.append(makeBtn('pencil', t('Modifier'), editRaw));
    caption.append(meta, actions);
    figure.append(caption);
    return figure;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

class FileChipWidget extends WidgetType {
  /** `known`: whether a file missing from the note's is known to be gone. */
  constructor(
    readonly cited: FileKey,
    readonly label: string,
    readonly file: MemoFile | AwaitedFile | undefined,
    readonly known: boolean,
  ) {
    super();
  }

  eq(other: FileChipWidget): boolean {
    return other.cited === this.cited && other.label === this.label && other.known === this.known && sameFile(other.file, this.file);
  }

  toDOM(): HTMLElement {
    const { cited, label, file, known } = this;
    const span = document.createElement('span');
    const status = file && !isHere(file) ? `· ${t('pas encore arrivé')}` : !file && known ? t('Supprimé') : null;
    span.className = `cm-file-chip${status ? ' cm-file-absent' : ''}${!file && known ? ' cm-file-deleted' : ''}`;
    span.setAttribute('role', 'link');
    if (file && !isHere(file)) span.dataset.fileUid = file.uid;
    else span.dataset.fileId = String(file?.id ?? cited);
    span.appendChild(icon(file?.inline ? 'image' : 'paperclip', 'cm-file-chip-icon'));

    const title = document.createElement('span');
    title.className = 'cm-file-chip-title';
    title.textContent = label || file?.name || (typeof cited === 'number' ? String(cited) : t('Fichier'));
    span.appendChild(title);

    const parts = [title.textContent];
    const meta = status ?? (file ? `· ${formatBytes(file.size)}` : null);
    if (meta) {
      const el = document.createElement('span');
      el.className = status ? 'cm-file-chip-status' : 'cm-file-chip-size';
      el.textContent = meta;
      // The dot never starts a line of its own.
      span.append(status ? '\u00a0' : ' ', el);
      parts.push(meta);
    }

    span.setAttribute('aria-label', t('Pièce jointe : {title}', { title: parts.join(' ') }));
    return span;
  }

  // Clicks reach the plugin's mousedown handler, which opens the file or moves the cursor inside.
  ignoreEvent(): boolean {
    return false;
  }
}

const theme = EditorView.baseTheme({
  '.cm-file-block': {
    margin: '6px 0',
    padding: '8px',
    border: '1px solid var(--line)',
    borderRadius: '8px',
    backgroundColor: 'var(--surface-2)',
    maxWidth: '100%',
    // As wide as the note, whatever the length of the file's name.
    contain: 'inline-size',
  },
  '.cm-file-img-wrap': {
    display: 'flex',
    justifyContent: 'center',
    cursor: 'pointer',
  },
  '.cm-file-img': {
    display: 'block',
    maxWidth: '100%',
    maxHeight: '420px',
    borderRadius: '4px',
    objectFit: 'contain',
  },
  '.cm-file-fallback': {
    padding: '18px 12px',
    color: 'var(--text-2)',
    fontSize: '12.5px',
  },
  '.cm-file-none': {
    display: 'flex',
    flexDirection: 'column',
    alignItems: 'center',
    gap: '6px',
    padding: '26px 12px 18px',
    color: 'var(--text-2)',
    fontSize: '12.5px',
    textAlign: 'center',
  },
  '.cm-file-none-icon': { width: '26px', height: '26px' },
  '.cm-file-caption': {
    display: 'flex',
    alignItems: 'center',
    justifyContent: 'space-between',
    gap: '8px',
    marginTop: '6px',
    fontSize: '12px',
    color: 'var(--text-2)',
  },
  '.cm-file-meta': {
    display: 'flex',
    alignItems: 'baseline',
    gap: '4px',
    minWidth: '0',
    overflow: 'hidden',
  },
  '.cm-file-name': {
    color: 'var(--text)',
    fontWeight: '500',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  },
  '.cm-file-size': {
    color: 'var(--text-2)',
    whiteSpace: 'nowrap',
    flex: 'none',
  },
  '.cm-file-actions': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '2px',
    flex: 'none',
  },
  '.cm-file-btn': {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: '24px',
    height: '24px',
    padding: '0',
    border: '1px solid transparent',
    borderRadius: '5px',
    backgroundColor: 'transparent',
    color: 'var(--text-2)',
    cursor: 'pointer',
  },
  '.cm-file-btn:hover': {
    backgroundColor: 'var(--surface)',
    borderColor: 'var(--line)',
    color: 'var(--text)',
  },
  '.cm-file-chip': {
    display: 'inline-flex',
    alignItems: 'baseline',
    gap: '4px',
    maxWidth: '100%',
    padding: '0 6px',
    border: '1px solid var(--line)',
    borderRadius: '6px',
    backgroundColor: 'var(--surface-2)',
    color: 'var(--text)',
    cursor: 'pointer',
    lineHeight: '1.45',
  },
  '.cm-file-chip svg': { flex: 'none', alignSelf: 'center', color: 'var(--text-2)' },
  '.cm-file-chip-title': { overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' },
  '.cm-file-chip-size, .cm-file-chip-status': { color: 'var(--text-2)' },
  '.cm-file-chip-size': { whiteSpace: 'nowrap' },
  // The name of a file that is not here is all there is to read of it: it takes a second line rather than being cut.
  '.cm-file-absent': { display: 'inline-block', whiteSpace: 'normal', overflowWrap: 'anywhere' },
  '.cm-file-absent svg': { marginRight: '4px', verticalAlign: '-2px' },
  '.cm-file-absent .cm-file-chip-title': { whiteSpace: 'normal' },
  '.cm-file-deleted': { backgroundColor: 'transparent' },
  '.cm-file-deleted .cm-file-chip-title': { textDecoration: 'line-through', color: 'var(--text-2)' },
});

/** Collects files from a `DataTransfer` (clipboard paste or browser drop). */
function extractFiles(dt: DataTransfer, clipboard: boolean): { blob: Blob; name: string }[] {
  const out: { blob: Blob; name: string }[] = [];
  if (dt.items && dt.items.length > 0) {
    for (const item of Array.from(dt.items)) {
      if (item.kind !== 'file') continue;
      const f = item.getAsFile();
      if (f) out.push({ blob: f, name: clipboard ? clipboardFileName(f) : f.name || clipboardFileName(f) });
    }
  }
  if (out.length === 0 && dt.files && dt.files.length > 0) {
    for (const f of Array.from(dt.files)) {
      out.push({ blob: f, name: clipboard ? clipboardFileName(f) : f.name || clipboardFileName(f) });
    }
  }
  return out;
}

/**
 * Note attachments extension:
 * - block widgets for standalone inline images (`StateField`)
 * - inline chips for non-image files and missing/foreign ids (`ViewPlugin`)
 * - paste handling (files/screenshots + bare `http(s)://…` URL → `[domain](url)`)
 * - browser drag-and-drop handling
 */
export function attachments(host: AttachmentHost): Extension {
  const urlCache = new Map<number, Promise<string>>();
  const resolveUrl = (id: number): Promise<string> => {
    let p = urlCache.get(id);
    if (!p) {
      p = host.fileUrl(id).catch((err) => {
        urlCache.delete(id);
        throw err;
      });
      urlCache.set(id, p);
    }
    return p;
  };

  /**
   * `candidates`: lines holding a lone embedded file, kept up to date incrementally
   * (`embedLines.ts`, a change reads again only the lines it touched); `blocks`: those drawn.
   */
  type BlocksState = { candidates: readonly ImageCandidate[]; blocks: ImageBlock[]; focused: boolean; decorations: DecorationSet };

  const decorateBlocks = (state: EditorState, blocks: ImageBlock[], focused: boolean): DecorationSet => {
    if (!blocks.length) return Decoration.none;
    const ranges = focused ? state.selection.ranges : [];
    const out: Range<Decoration>[] = [];
    for (const b of blocks) {
      if (ranges.some((r) => r.from <= b.to && r.to >= b.from)) continue;
      out.push(
        Decoration.replace({ widget: new ImageBlockWidget(b.file, b.label, host, resolveUrl), block: true }).range(
          b.from,
          b.to,
        ),
      );
    }
    return Decoration.set(out);
  };

  const blocksField = StateField.define<BlocksState>({
    create(state) {
      const candidates = scanLineBlocks(state.doc, FILE_NEEDLE, readImageLine);
      const blocks = imageBlocks(state, candidates);
      return { candidates, blocks, focused: false, decorations: decorateBlocks(state, blocks, false) };
    },
    update(value, tr: Transaction) {
      let focused = value.focused;
      let filesChanged = false;
      for (const e of tr.effects) {
        if (e.is(setFocus)) focused = e.value;
        if (e.is(setAttachments) || e.is(setAwaited)) filesChanged = true;
      }
      const candidates = updateLineBlocks(value.candidates, tr, FILE_NEEDLE, readImageLine);
      let blocks = value.blocks;
      if (
        candidates !== value.candidates ||
        filesChanged ||
        (candidates.length > 0 && syntaxTree(tr.startState) !== syntaxTree(tr.state))
      ) {
        const found = imageBlocks(tr.state, candidates);
        if (!sameBlocks(found, value.blocks)) blocks = found;
      }
      if (
        candidates === value.candidates &&
        blocks === value.blocks &&
        focused === value.focused &&
        ((!tr.selection && !tr.docChanged && !filesChanged) || blocks.length === 0)
      )
        return value;
      return { candidates, blocks, focused, decorations: decorateBlocks(tr.state, blocks, focused) };
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
  });

  const chipDecorations = (view: EditorView): DecorationSet => {
    const state = view.state;
    const awaitedKnown = state.field(awaitedField) !== null;
    const blocks = state.field(blocksField).blocks;
    const focused = view.hasFocus;
    const selected = focused ? state.selection.ranges : [];
    const refs = fileReferencesIn(state, view.visibleRanges);
    const out: Range<Decoration>[] = [];
    for (const r of refs) {
      // Skip if this line is currently rendered as a block image widget.
      const line = state.doc.lineAt(r.from);
      const isActiveBlock =
        blocks.some((b) => b.from === line.from && b.to === line.to) &&
        !selected.some((s) => s.from <= line.to && s.to >= line.from);
      if (isActiveBlock) continue;
      if (selected.some((s) => s.from < r.to && s.to > r.from)) continue;
      const widget = new FileChipWidget(r.file, r.label, fileOf(state, r.file), typeof r.file === 'number' || awaitedKnown);
      out.push(Decoration.replace({ widget }).range(r.from, r.to));
    }
    return Decoration.set(out, true);
  };

  /** Opens the file `ref` cites, or says that it is not here yet; false when the note has no such file. */
  const openCited = (view: EditorView, ref: CitedFile): boolean => {
    const file = fileOf(view.state, ref.file);
    if (!file) return false;
    if (isHere(file)) host.open(file);
    else host.awaited?.(file);
    return true;
  };

  const activateChip = (view: EditorView, ref: CitedFile, mod: boolean) => {
    if (!mod && openCited(view, ref)) return;
    view.dispatch({ selection: { anchor: ref.from + 1 }, scrollIntoView: true });
    view.focus();
  };

  const chipAt = (state: EditorState, pos: number): CitedFile | null => {
    const refs = fileReferencesIn(state, [{ from: pos, to: pos }]).filter((r) => r.from <= pos && pos <= r.to);
    return refs.find((r) => r.from === pos) ?? refs[0] ?? null;
  };

  const chipsPlugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      constructor(view: EditorView) {
        this.decorations = chipDecorations(view);
      }
      update(u: ViewUpdate) {
        const filesChanged = u.transactions.some((tr) => tr.effects.some((e) => e.is(setAttachments) || e.is(setAwaited)));
        if (
          u.docChanged ||
          u.selectionSet ||
          u.viewportChanged ||
          u.focusChanged ||
          filesChanged ||
          syntaxTree(u.startState) !== syntaxTree(u.state)
        ) {
          this.decorations = chipDecorations(u.view);
        }
      }
    },
    {
      decorations: (p) => p.decorations,
      eventHandlers: {
        mousedown(e, view) {
          if (e.button !== 0 || !(e.target instanceof Element)) return false;
          const chip = e.target.closest('.cm-file-chip');
          if (!chip) return false;
          const pos = view.posAtDOM(chip);
          const ref = chipAt(view.state, pos);
          if (!ref) return false;
          e.preventDefault();
          activateChip(view, ref, e.metaKey || e.ctrlKey);
          return true;
        },
        paste(e, view) {
          const dt = e.clipboardData;
          if (!dt) return false;
          const files = extractFiles(dt, true);
          if (files.length > 0) {
            e.preventDefault();
            host.attachFiles(files, view.state.selection.main.from);
            return true;
          }
          // Bare external URL paste (empty selection, outside code, not inside `](…)`).
          const sel = view.state.selection;
          if (sel.ranges.length !== 1 || !sel.main.empty) return false;
          const pos = sel.main.from;
          if (insideNode(view.state, pos, CODE)) return false;
          const line = view.state.doc.lineAt(pos);
          const before = line.text.slice(0, pos - line.from);
          const after = line.text.slice(pos - line.from);
          if (/\]\(<?$/.test(before) || (before.endsWith('`') && after.startsWith('`'))) return false;
          const plain = dt.getData('text/plain');
          const md = pastedUrlMarkdown(plain);
          if (!md) return false;
          e.preventDefault();
          view.dispatch({
            changes: { from: pos, to: pos, insert: md },
            selection: EditorSelection.cursor(pos + md.length),
            scrollIntoView: true,
          });
          return true;
        },
        dragover(e) {
          if (!e.dataTransfer?.types.includes('Files')) return false;
          e.preventDefault();
          if (e.dataTransfer) e.dataTransfer.dropEffect = 'copy';
          host.onDragState?.(true);
          return true;
        },
        dragleave(e, view) {
          const rel = e.relatedTarget as Node | null;
          if (!rel || !view.dom.contains(rel)) host.onDragState?.(false);
          return false;
        },
        drop(e, view) {
          if (!e.dataTransfer?.types.includes('Files')) return false;
          e.preventDefault();
          host.onDragState?.(false);
          const files = extractFiles(e.dataTransfer, false);
          if (files.length === 0) return true;
          const at = view.posAtCoords({ x: e.clientX, y: e.clientY }) ?? view.state.selection.main.from;
          // As with a text dropped: the caret goes there, and after the file once it is stored.
          view.dispatch({ selection: { anchor: at } });
          view.focus();
          host.attachFiles(files, at);
          return true;
        },
      },
    },
  );

  const enterBlock = (forward: boolean) => (view: EditorView): boolean => {
    const main = view.state.selection.main;
    if (!main.empty) return false;
    const { blocks } = view.state.field(blocksField);
    if (!blocks.length) return false;
    const moved = view.moveVertically(main, forward).head;
    const head = main.head;
    const crossed = blocks.find((b) => (forward ? b.from > head && b.from <= moved : b.to < head && b.to >= moved));
    if (!crossed) return false;
    const doc = view.state.doc;
    const column = head - doc.lineAt(head).from;
    const line = doc.lineAt(crossed.from);
    view.dispatch({ selection: EditorSelection.cursor(line.from + Math.min(column, line.length)), scrollIntoView: true });
    return true;
  };

  return [
    attachmentsField,
    embeddedField,
    awaitedField,
    blocksField,
    chipsPlugin,
    EditorView.focusChangeEffect.of((_state, focusing) => setFocus.of(focusing)),
    Prec.high(
      keymap.of([
        { key: 'ArrowUp', run: enterBlock(false) },
        { key: 'ArrowDown', run: enterBlock(true) },
        {
          key: 'Mod-Enter',
          run: (view) => {
            const ref = chipAt(view.state, view.state.selection.main.head);
            return ref !== null && openCited(view, ref);
          },
        },
      ]),
    ),
    theme,
  ];
}
