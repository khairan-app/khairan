<script lang="ts">
  // Meeting notepad editor (#1100): the notes live-preview markdown editor (CodeMirror 6,
  // formatting bar, `/` menu, `@`/`[[` references) backed by the `notes` table (one line = one
  // timestamped note). Used both while listening (`LiveNotepad`) and on the meeting page (`NotesTab`).
  import { onDestroy, onMount, untrack } from 'svelte';
  import { Prec } from '@codemirror/state';
  import { EditorView, keymap } from '@codemirror/view';
  import { api, onEvent, openExternal } from '../api';
  import type { Note } from '../types';
  import { navigate } from '../router.svelte';
  import { toast, toastError } from '../ui.svelte';
  import { t } from '../i18n.svelte';
  import FormatBar from './FormatBar.svelte';
  import { createNoteEditor } from '../editor/noteEditor';
  import { notepadMarkdown } from '../editor/noteMarkdown';
  import { formatKeymap } from '../editor/format';
  import { noteAutocomplete } from '../editor/completion';
  import { refreshReferences, references } from '../editor/references';
  import { meetingHost } from '../editor/meetingHost';
  import {
    NotepadSync,
    buildNotepadDoc,
    createNotepadLinesField,
    notepadDecorations,
    redrawNotepad,
    notepadUndoExtension,
  } from '../editor/meetingNotepad';

  let {
    meetingId,
    projectId = null,
    confidential = false,
    aside = false,
    mode,
    planned = false,
    startedAt = null,
    notes,
    reloadOnMount = false,
    pointLabels,
    label,
    placeholder,
    onOpenTranscript,
    onSaveExtract,
    onNotesMutated,
  }: {
    meetingId: string;
    projectId?: number | null;
    confidential?: boolean;
    aside?: boolean;
    mode: 'live' | 'meeting';
    /** The meeting is planned (#1173): its lines show no time and keep the place they are typed at. */
    planned?: boolean;
    /** The meeting's start: the lines written before it say so instead of a time. */
    startedAt?: string | null;
    /** The notes the editor starts from (when shown, or for another meeting). Later changes of this prop are not read: the editor reads the core again on `steno://notes` (or `reload()`). */
    notes: Note[];
    /** Reads the notes again right after showing them (the copy given may be older than the core's). */
    reloadOnMount?: boolean;
    /** What to show next to a line that is a planned point (#1098), by note id. */
    pointLabels?: ReadonlyMap<number, string>;
    label: string;
    placeholder: string;
    onOpenTranscript?: (ts: string, el: HTMLElement) => void;
    onSaveExtract?: (noteId: number) => void;
    onNotesMutated?: (notes: Note[]) => void;
  } = $props();

  let host: HTMLDivElement;
  let view = $state<EditorView | null>(null);
  let sync: NotepadSync | null = null;
  let mountedFor: string | null = null;

  function mountEditor(id: string, initialNotes: readonly Note[]) {
    destroyEditor();
    mountedFor = id;
    const { doc, metas } = buildNotepadDoc(initialNotes, initialNotes.length > 0);
    const linesField = createNotepadLinesField(metas);
    const refs = meetingHost({
      meetingId: () => meetingId,
      projectId: () => projectId,
      isConfidentialOrAside: () => {
        if (confidential || aside) return true;
        if (!view) return false;
        const ln = view.state.doc.lineAt(view.state.selection.main.head).number;
        return view.state.field(linesField)[ln - 1]?.private ?? false;
      },
      navigate: (route) => navigate(route),
    });

    const compactTheme = EditorView.theme(
      mode === 'live'
        ? {
            '&': { fontSize: 'var(--fs-ui)', backgroundColor: 'var(--surface)' },
            '.cm-scroller': { lineHeight: '1.5' },
            '.cm-content': { padding: '6px 8px 10px' },
          }
        : {
            '&': { fontSize: 'var(--fs-body)', backgroundColor: 'transparent' },
            '.cm-scroller': { lineHeight: '1.6' },
            '.cm-content': { padding: '8px 4px 16px' },
          },
    );

    const v = createNoteEditor(host, {
      doc,
      label: untrack(() => label),
      // Handled by `notepadDecorations` so an empty marked moment does not show two placeholders.
      placeholder: '',
      language: notepadMarkdown,
      contentAttributes: { 'data-notepad-body': '' },
      onChange: () => {},
      onUpdate: (u) => sync?.onUpdate(u),
      onBlur: () => sync?.flush(),
      openLink: (url) => void openExternal(url),
      extensions: [
        linesField,
        notepadUndoExtension(linesField),
        notepadDecorations({
          mode,
          planned: untrack(() => planned),
          startedAt: () => startedAt,
          field: linesField,
          placeholder: untrack(() => placeholder),
          isConfidential: () => confidential,
          onOpenTranscript,
          onSaveExtract,
          pointLabel: (id) => pointLabels?.get(id),
        }),
        compactTheme,
        Prec.high(keymap.of(formatKeymap)),
        noteAutocomplete(refs),
        references(refs),
      ],
    });
    v.scrollDOM.classList.add('scroll');
    view = v;
    sync = new NotepadSync(v, initialNotes, {
      meetingId: () => meetingId,
      field: linesField,
      api: {
        addNote: (...args) => api.addNote(...args),
        updateNote: (nId, text) => api.updateNote(nId, text),
        deleteNote: (nId) => api.deleteNote(nId),
        restoreNote: (mId, n) => api.restoreNote(mId, n),
      },
      planned: () => planned,
      loadNotes: async (mId) => (await api.getMeeting(mId))?.notes ?? null,
      onError: toastError,
      onOrphaned: () => toast(t('La note que vous modifiiez a été supprimée ailleurs. Votre texte a été conservé dans l’éditeur.')),
      onNotesMutated: (list) => onNotesMutated?.(list),
    });
    if (untrack(() => reloadOnMount)) sync.requestReload(true);
  }

  function destroyEditor() {
    sync?.destroy();
    sync = null;
    view?.destroy();
    view = null;
  }

  onMount(() => {
    mountEditor(untrack(() => meetingId), untrack(() => notes));
    const offs = [
      // A note added or deleted elsewhere (voice, shortcut, island, another window) or by this
      // editor: coalesced, so a paste of many lines does not read the meeting once per line.
      onEvent('steno://notes', ({ meeting_id }) => {
        if (meeting_id === mountedFor) sync?.requestReload();
      }),
      onEvent('steno://memos', () => view && refreshReferences(view)),
      onEvent('steno://meetings', () => view && refreshReferences(view)),
    ];
    return () => {
      for (const off of offs) off();
      destroyEditor();
    };
  });

  // Switching to a different meeting remounts a clean editor with its own history.
  $effect(() => {
    const id = meetingId;
    untrack(() => {
      if (!host || id === mountedFor) return;
      mountEditor(id, notes);
    });
  });

  $effect(() => {
    void pointLabels;
    untrack(() => view?.dispatch({ effects: redrawNotepad.of(null) }));
  });

  onDestroy(() => {
    sync?.flush();
  });

  /**
   * Merges a copy of the notes the page read from the core itself (never the editor's own
   * `onNotesMutated` snapshot: it would mark unsaved text as saved).
   */
  export function mergeFromCore(list: readonly Note[]): void {
    sync?.syncRemote(list);
  }

  /** Reads the notes again from the core (coalesced with other requests). */
  export function reload(): void {
    sync?.requestReload();
  }

  export function insertMark(note: Note, focus = false): void {
    sync?.insertMark(note, focus);
  }

  export function focus(): void {
    view?.focus();
  }

  export function focusEnd(): void {
    if (!view) return;
    view.dispatch({ selection: { anchor: view.state.doc.length }, scrollIntoView: true });
    view.focus();
  }

  export function flush(): void {
    sync?.flush();
  }
</script>

<div class="np-wrap" class:live={mode === 'live'} class:meeting={mode === 'meeting'}>
  <FormatBar {view} compact={mode === 'live'} />
  <div class="np-editor" bind:this={host}></div>
</div>

<style>
  .np-wrap {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .np-wrap.live {
    flex: 1;
    border: 1px solid var(--line);
    border-radius: 9px;
    background: var(--surface);
    overflow: hidden;
  }
  .np-wrap.meeting {
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
    overflow: hidden;
  }
  .np-wrap.meeting :global(.fbar) {
    padding: 5px 12px;
  }
  .np-editor {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .np-wrap.meeting .np-editor {
    min-height: 112px;
  }
  .np-editor :global(.cm-editor) {
    flex: 1;
    min-height: 0;
  }
  .np-wrap:focus-within {
    border-color: var(--focus);
    box-shadow: var(--ring);
  }
</style>
