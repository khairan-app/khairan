<script lang="ts">
  // Notepad during the meeting (#944, #1100): live-preview markdown editor (same as notes:
  // formatting bar, `/` menu, `@`/`[[` references) backed by the `notes` table (one line = one
  // timestamped note). "Mark this moment" adds a line without typing; ⌘⇧M (Ctrl+Shift+M) marks
  // the moment from anywhere on the Live screen.
  import { untrack } from 'svelte';
  import { api } from '../api';
  import type { Note } from '../types';
  import { toastError } from '../ui.svelte';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import Icon from './Icon.svelte';
  import MeetingNotepad from './MeetingNotepad.svelte';

  /**
   * `loaded`: the meeting's notes as the Live screen read them with its transcript. The editor
   * starts from them and reads the core again right away (they may be older than what was typed
   * since), then on every `steno://notes` (coalesced).
   */
  let {
    meetingId,
    loaded,
    aside = false,
    projectId = null,
    confidential = false,
    startedAt = null,
  }: {
    meetingId: string;
    loaded: Note[];
    aside?: boolean;
    projectId?: number | null;
    confidential?: boolean;
    /** The meeting's start: the lines prepared before it say so. */
    startedAt?: string | null;
  } = $props();

  let pad: MeetingNotepad | undefined = $state();
  let seen: Note[] = untrack(() => loaded);

  const markKey = modKey === '⌘' ? '⌘⇧M' : 'Ctrl+Shift+M';

  // The Live screen read them again (the event stream came back): read the core again too,
  // rather than taking that copy, which may predate what is being saved.
  $effect(() => {
    const list = loaded;
    untrack(() => {
      if (list === seen) return;
      seen = list;
      pad?.reload();
    });
  });

  /** A dialog is open, or the user types in a field that is not the notepad: the focus stays. */
  function typingElsewhere(): boolean {
    if (document.querySelector('dialog[open]')) return true;
    const el = document.activeElement;
    if (!el || el.closest('[data-notepad-body]')) return false;
    return el.matches('input:not([type="checkbox"], [type="radio"]), textarea, select, [contenteditable]:not([contenteditable="false"])');
  }

  let marking = false;
  async function mark() {
    if (marking) return;
    marking = true;
    try {
      const n = await api.markMoment(meetingId);
      // The cursor goes to the mark, ready for its label (#1313).
      pad?.insertMark(n, !typingElsewhere());
    } catch (e) {
      toastError(e);
    } finally {
      marking = false;
    }
  }

  function windowKeys(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.shiftKey && !e.altKey && e.key.toLowerCase() === 'm') {
      e.preventDefault();
      void mark();
    }
  }
</script>

<svelte:window onkeydown={windowKeys} />

<section class="pad" aria-label={t('Notes de la réunion')}>
  <div class="head">
    <h2 class="label">{t('Notes')}</h2>
    <button class="btn sm ghost markbtn" onclick={mark} title={t('Ajoute une ligne à l’heure actuelle de la transcription ({k})', { k: markKey })}>
      <Icon name="clock" size={13} />{t('Marquer ce moment')}
    </button>
  </div>
  <MeetingNotepad
    bind:this={pad}
    mode="live"
    {meetingId}
    {projectId}
    {confidential}
    {startedAt}
    {aside}
    notes={loaded}
    reloadOnMount
    label={t('Notes de la réunion')}
    placeholder={t('Noter quelque chose…')}
  />
  <p class="hint tiny faint">
    {#if aside}<Icon name="lock" size={11} />{t('Aparté : vos notes restent privées et hors du compte rendu.')}
    {:else}{t('Entrée : nouvelle ligne · / mise en forme · @ citer · {k} : marquer ce moment', { k: markKey })}{/if}
  </p>
</section>

<style>
  /* The free height of the column, and never less than six lines of text under the toolbar (#1316). */
  .pad { display: flex; flex-direction: column; gap: 6px; padding: 12px 16px 10px; flex: 1 1 0; min-height: 280px; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .head h2 { margin: 0; }
  .markbtn { gap: 5px; }
  .hint { display: flex; align-items: center; gap: 4px; }
</style>
