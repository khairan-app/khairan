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
    notepadUndoExtension,
  } from '../editor/meetingNotepad';

  let {
    meetingId,
    projectId = null,
    confidential = false,
    aside = false,
    mode,
    notes,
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
    notes: Note[];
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
          field: linesField,
          placeholder: untrack(() => placeholder),
          isConfidential: () => confidential,
          onOpenTranscript,
          onSaveExtract,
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
        addNote: (mId, text) => api.addNote(mId, text),
        updateNote: (nId, text) => api.updateNote(nId, text),
        deleteNote: (nId) => api.deleteNote(nId),
        restoreNote: (mId, n) => api.restoreNote(mId, n),
      },
      onError: toastError,
      onOrphaned: () => toast(t('La note que vous modifiiez a été supprimée ailleurs. Votre texte a été conservé dans l’éditeur.')),
      onNotesMutated,
    });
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

  // Same meeting, updated notes prop: merge silently without disturbing typing.
  $effect(() => {
    const list = notes;
    untrack(() => {
      if (meetingId === mountedFor) sync?.syncRemote(list);
    });
  });

  onDestroy(() => {
    sync?.flush();
  });

  export function syncRemote(list: readonly Note[]): void {
    sync?.syncRemote(list);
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
