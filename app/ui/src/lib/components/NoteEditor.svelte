<script lang="ts" module>
  import type { SelectionRange } from '@codemirror/state';
  import type { Place } from '../editor/filePlace';

  /** Where a file goes once it is stored, and where the caret was when it was given. */
  export type FilePlace = { place: Place; caret: SelectionRange };
</script>

<script lang="ts">
  // The body of a note: the live-preview markdown editor (`lib/editor/`), with the formatting
  // shortcuts and the `/` menu. `value` is read once: later values come through `setValue`, so a
  // reload never moves the cursor of someone typing (the caller decides when to replace).
  // `onchange` carries no text: the caller reads it with `getValue()` when it needs it (a save),
  // never at every key, which would copy a large note each time.
  import { onMount, untrack } from 'svelte';
  import { isolateHistory } from '@codemirror/commands';
  import { EditorSelection, Prec, type Extension, type Text } from '@codemirror/state';
  import { EditorView, keymap } from '@codemirror/view';
  import { onEvent, openExternal } from '../api';
  import { attachments, setAttachments, setAwaited, type AttachmentHost } from '../editor/attachments';
  import { fileChange, onItsOwnLine, Places } from '../editor/filePlace';
  import { extractEmbeds, refreshEmbeddedExtracts, type ExtractEmbedHost } from '../editor/extractEmbeds';
  import { createNoteEditor, replaceDoc } from '../editor/noteEditor';
  import { noteFindExtension, setFindHighlights, type MatchRange } from '../editor/noteTools';
  import { dictationInsertion } from '../dictation';
  import { richCopy } from '../editor/richCopy';
  import { formatKeymap } from '../editor/format';
  import { noteAutocomplete } from '../editor/completion';
  import { refreshReferences, refreshWikilinks, references, updateTitles as updateTitlesIn, type ReferenceHost } from '../editor/references';
  import type { AwaitedFile, MemoFile } from '../types';

  let {
    value,
    label,
    placeholder,
    onchange,
    onblur,
    onview,
    onselection,
    references: referenceHost,
    attachments: attachmentHost,
    extracts: extractHost,
    files = [],
    awaited = null,
    onAttachFile,
    onInsertTemplate,
    extensions = [],
  }: {
    value: string;
    label: string;
    placeholder: string;
    onchange: () => void;
    onblur: () => void;
    onview?: (view: EditorView | null) => void;
    /** Called when the editor selection changes (empty string when collapsed). */
    onselection?: (selected: string) => void;
    /** What references need from the page (read once); without it, no chips and no `[[` menu. */
    references?: ReferenceHost;
    /** What attachments need from the page (read once); without it, no image blocks or file chips. */
    attachments?: AttachmentHost;
    /** What embedded meeting extracts need from the page (read once); without it, no extract cards. */
    extracts?: ExtractEmbedHost;
    /** Files attached to this note (kept in sync with the editor state). */
    files?: readonly MemoFile[];
    /** Those that are still on another device; `null` while they are not known. */
    awaited?: readonly AwaitedFile[] | null;
    /** When given, the `/` menu offers « Joindre un fichier… ». */
    onAttachFile?: () => void;
    /** When given, the `/` menu offers « Modèle… » (#1172). */
    onInsertTemplate?: () => void;
    /** What the page itself adds to the editor (read once): the phone's margins around the caret. */
    extensions?: Extension[];
  } = $props();

  let host: HTMLDivElement;
  let view: EditorView | null = null;
  /** The document once the editor is gone: a note left is saved after its editor is destroyed. */
  let lastDoc: Text | null = null;
  const places = new Places();

  onMount(() => {
    const refs = untrack(() => referenceHost);
    const att = untrack(() => attachmentHost);
    const ext = untrack(() => extractHost);
    const attachAction = untrack(() => onAttachFile);
    const autoOpts = { attachFile: attachAction, embedExtract: Boolean(refs && ext), insertTemplate: untrack(() => onInsertTemplate) };
    view = createNoteEditor(host, {
      doc: untrack(() => value),
      label: untrack(() => label),
      placeholder: untrack(() => placeholder),
      onChange: () => onchange(),
      onBlur: () => onblur(),
      // The live preview only hands over web addresses (http and https), as `openExternal` does.
      openLink: (url) => void openExternal(url),
      // Above the default keymap, which binds Mod-i to "select parent syntax".
      extensions: [
        Prec.high(keymap.of(formatKeymap)),
        noteFindExtension(),
        richCopy,
        places.extension,
        EditorView.updateListener.of((u) => {
          if (u.selectionSet && onselection) {
            const { from, to } = u.state.selection.main;
            onselection(from < to ? u.state.sliceDoc(from, to) : '');
          }
        }),
        noteAutocomplete(refs, autoOpts),
        ...(refs ? [references(refs)] : []),
        ...(att ? [attachments(att)] : []),
        ...(ext ? [extractEmbeds(ext)] : []),
        ...untrack(() => extensions),
      ],
    });
    // The app's discreet scrollbars, as the textarea had.
    view.scrollDOM.classList.add('scroll');
    onview?.(view);
    // A title changed (a note or a meeting was renamed, deleted…): the chips ask again. Not for
    // this note's own body save, which changes no title its chips show.
    const offs = [
      ...(refs
        ? [
            onEvent('steno://memos', (ev) => {
              if (ev.change === 'body' && ev.id !== null && ev.id === refs.selfId?.()) return;
              if (view) refreshReferences(view);
            }),
            onEvent('steno://meetings', () => {
              if (!view) return;
              refreshReferences(view);
              if (ext) refreshEmbeddedExtracts(view);
            }),
            // A linked folder's files name the notes its wikilinks mean.
            ...(refs.resolveWikilinks ? [onEvent('steno://memo-sync', () => view && refreshWikilinks(view))] : []),
          ]
        : ext
          ? [onEvent('steno://meetings', () => view && refreshEmbeddedExtracts(view))]
          : []),
    ];
    return () => {
      for (const off of offs) off();
      onview?.(null);
      lastDoc = view?.state.doc ?? null;
      view?.destroy();
      view = null;
    };
  });

  $effect(() => {
    const effects = [setAttachments.of(files), setAwaited.of(awaited)];
    if (view && untrack(() => attachmentHost)) view.dispatch({ effects });
  });

  export function focus(): void {
    view?.focus();
  }

  /** Focuses the body with the caret at the end of the document. */
  export function focusEnd(): void {
    if (!view) return;
    view.dispatch({ selection: { anchor: view.state.doc.length }, scrollIntoView: true });
    view.focus();
  }

  /** A character is being composed (an accent, an input method): the text must not change under it. */
  export function composing(): boolean {
    return view?.compositionStarted ?? false;
  }

  /** Writes the current title of each reference as its label; returns how many changed (`null`: the text moved meanwhile). */
  export async function updateTitles(): Promise<number | null> {
    const refs = untrack(() => referenceHost);
    return view && refs ? updateTitlesIn(view, refs.resolve) : 0;
  }

  /** The document, before the editor exists (`value`), while it does, and after it is destroyed. */
  function doc(): Text | string {
    return view?.state.doc ?? lastDoc ?? untrack(() => value);
  }

  /** The text now. Copies the whole document: call it when the text is needed, not at every change. */
  export function getValue(): string {
    return doc().toString();
  }

  /** Currently selected text in the editor, or empty when there is no selection. */
  export function getSelection(): string {
    if (!view) return '';
    const { from, to } = view.state.selection.main;
    return from < to ? view.state.sliceDoc(from, to) : '';
  }

  /** Where the current selection starts (an offset in [`getValue`]'s text), or `null` without a selection. */
  export function getSelectionStart(): number | null {
    if (!view) return null;
    const { from, to } = view.state.selection.main;
    return from < to ? from : null;
  }

  /** The length of the text now, in characters, without copying it. */
  export function length(): number {
    return doc().length;
  }

  /**
   * Shows a text saved elsewhere, without reporting it as typed and without an undo step of its own:
   * only what differs changes, and the user's earlier edits can still be undone (`replaceDoc`).
   */
  export function setValue(text: string): void {
    if (view) replaceDoc(view, text);
  }

  /**
   * Inserts `text` at `at` (or the current cursor/selection when omitted), places the caret after
   * it and focuses the editor. For block Markdown (standalone images), puts it on its own line.
   */
  export function insertText(text: string, options: { at?: number; block?: boolean; alone?: boolean } = {}): void {
    if (!view) return;
    const doc = view.state.doc;
    const from = options.at !== undefined ? Math.max(0, Math.min(options.at, doc.length)) : view.state.selection.main.from;
    const to = options.at !== undefined ? from : view.state.selection.main.to;
    const { insert } = options.block ? onItsOwnLine(doc, from, to, text) : { insert: text };
    view.dispatch({
      changes: { from, to, insert },
      selection: EditorSelection.cursor(from + insert.length),
      scrollIntoView: true,
      // `alone`: one undo takes this text back, and nothing typed around it.
      annotations: options.alone ? isolateHistory.of('full') : [],
    });
    view.focus();
  }

  /** The caret goes to the text at this point of the page, if there is some there. */
  export function caretAt(point: { x: number; y: number }): void {
    const r = view?.scrollDOM.getBoundingClientRect();
    if (!view || !r || point.x < r.left || point.x > r.right || point.y < r.top || point.y > r.bottom) return;
    view.dispatch({ selection: { anchor: view.posAtCoords(point, false) } });
    view.focus();
  }

  /**
   * The place `at` (the caret when omitted) for a file that takes a while to store: it follows what
   * is written meanwhile, until [`insertFile`] or [`forgetPlace`]. `null` without an editor.
   */
  export function takePlace(at?: number): FilePlace | null {
    if (!view) return null;
    const { main } = view.state.selection;
    return { place: places.follow(view.state.doc, at ?? main.from), caret: main };
  }
  export function forgetPlace(taken: FilePlace): void {
    places.forget(taken.place);
  }

  /** [`insertFile`] in `text`, the note's once this editor is gone. */
  export function withFile(text: string, markdown: string, taken: FilePlace, block: boolean): string {
    return places.write(text, taken.place, markdown, block);
  }

  /**
   * Writes `markdown` (`block`: an image) at the place taken for it. The caret goes after it, unless
   * the user went on, here or in another field: it then stays where they write.
   */
  export function insertFile(markdown: string, { place, caret }: FilePlace, block: boolean): void {
    if (!view) return;
    const change = fileChange(view.state.doc, place, markdown, block);
    const end = change.from + change.insert.length;
    const field = document.activeElement;
    const elsewhere = !view.hasFocus && field instanceof HTMLElement && field.matches('input:not([type=file]), textarea, select, [contenteditable=true]');
    const waited = place.still && view.state.selection.main.eq(caret) && !elsewhere;
    view.dispatch({ changes: change, ...(waited ? { selection: EditorSelection.cursor(end), scrollIntoView: true } : {}) });
    places.filled(place, end);
    if (waited) view.focus();
  }

  /**
   * Inserts dictated text at the live cursor/selection (after any edits made while transcribing),
   * adding spaces around adjacent words when needed, placing the caret after it and focusing.
   */
  export function insertDictation(text: string): void {
    if (!view) return;
    const { from, to } = view.state.selection.main;
    const insert = dictationInsertion(view.state.doc.toString(), from, to, text);
    if (!insert) return;
    view.dispatch({
      changes: { from, to, insert },
      selection: EditorSelection.cursor(from + insert.length),
      scrollIntoView: true,
    });
    view.focus();
  }
  /**
   * Replaces the whole body as a single user edit (kept on CodeMirror's undo stack so Cmd/Ctrl+Z
   * reverts the rewrite in one step, unlike `setValue`/`replaceDoc`, #1084).
   */
  export function applyRewrite(text: string): void {
    if (!view) return;
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: text },
      selection: EditorSelection.cursor(text.length),
      scrollIntoView: true,
      userEvent: 'input',
    });
    view.focus();
  }

  /** Updates the visible find-match highlights without moving the cursor (#1174). */
  export function setHighlights(matches: readonly MatchRange[], active: number): void {
    if (!view) return;
    view.dispatch({ effects: setFindHighlights.of({ matches, active }) });
  }

  /** Moves the cursor/selection to `[from, to]` and scrolls it into view (#1174). */
  export function jumpTo(from: number, to = from, focusEditor = true): void {
    if (!view) return;
    const len = view.state.doc.length;
    const a = Math.max(0, Math.min(from, len));
    const b = Math.max(a, Math.min(to, len));
    view.dispatch({
      selection: EditorSelection.range(a, b),
      scrollIntoView: true,
    });
    if (focusEditor) view.focus();
  }
</script>

<div class="note-editor" bind:this={host}></div>

<style>
  .note-editor { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .note-editor :global(.cm-editor) { flex: 1; min-height: 0; }
  /* CodeMirror drops the browser's focus outline: the area shows the app's focus colour instead. */
  .note-editor:focus-within { outline: 2px solid var(--focus); outline-offset: -2px; }
</style>
