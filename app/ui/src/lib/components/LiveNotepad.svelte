<script lang="ts">
  // Notepad during the meeting (#944, #1100): live-preview markdown editor (same as notes:
  // formatting bar, `/` menu, `@`/`[[` references) backed by the `notes` table (one line = one
  // timestamped note). "Mark this moment" adds a line without typing; ⌘⇧M (Ctrl+Shift+M) marks
  // the moment from anywhere on the Live screen.
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../api';
  import type { Note } from '../types';
  import { toastError } from '../ui.svelte';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import Icon from './Icon.svelte';
  import MeetingNotepad from './MeetingNotepad.svelte';

  /** `loaded`: the meeting's notes as the Live screen read them with its transcript, shown until they are read again. */
  let {
    meetingId,
    loaded,
    aside = false,
    projectId = null,
    confidential = false,
  }: {
    meetingId: string;
    loaded: Note[];
    aside?: boolean;
    projectId?: number | null;
    confidential?: boolean;
  } = $props();

  let notes = $state<Note[]>([]);
  let pad: MeetingNotepad | undefined = $state();
  let loadedFor: string | null = null;
  let seen: Note[] | null = null;

  const markKey = modKey === '⌘' ? '⌘⇧M' : 'Ctrl+Shift+M';

  /** Reads the notes again after one was added or deleted elsewhere (voice, shortcut, island). */
  async function load(id: string) {
    try {
      const d = await api.getMeeting(id);
      if (id !== meetingId) return;
      const fresh = d?.notes ?? [];
      notes = fresh;
      pad?.syncRemote(fresh);
    } catch (e) {
      toastError(e);
    }
  }

  // Only a change of meeting starts over: the Live screen's copy may be older than what was typed since.
  $effect(() => {
    const id = meetingId;
    untrack(() => {
      if (id === loadedFor) return;
      loadedFor = id;
      notes = loaded.map((n) => ({ ...n }));
      void load(id);
    });
  });

  // The Live screen read them again (the event stream came back): a newer copy than ours.
  $effect(() => {
    const list = loaded;
    untrack(() => {
      if (seen === null || list === seen) return void (seen = list);
      seen = list;
      if (meetingId === loadedFor) {
        notes = list.map((n) => ({ ...n }));
        pad?.syncRemote(notes);
      }
    });
  });

  onMount(() => {
    const offs = [
      onEvent('steno://notes', ({ meeting_id }) => {
        if (meeting_id === meetingId) void load(meetingId);
      }),
    ];
    return () => offs.forEach((off) => off());
  });

  let marking = false;
  async function mark() {
    if (marking) return;
    marking = true;
    try {
      const n = await api.markMoment(meetingId);
      if (!notes.some((x) => x.id === n.id)) notes.push(n);
      pad?.insertMark(n);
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
    {aside}
    {notes}
    label={t('Notes de la réunion')}
    placeholder={t('Noter quelque chose…')}
  />
  <p class="hint tiny faint">
    {#if aside}<Icon name="lock" size={11} />{t('Aparté : vos notes restent privées et hors du compte rendu.')}
    {:else}{t('Entrée : nouvelle ligne · / mise en forme · @ citer · {k} : marquer ce moment', { k: markKey })}{/if}
  </p>
</section>

<style>
  .pad { display: flex; flex-direction: column; gap: 6px; padding: 14px 16px 12px; border-bottom: 1px solid var(--line); min-height: 0; max-height: 48%; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .head h2 { margin: 0; }
  .markbtn { gap: 5px; }
  .hint { display: flex; align-items: center; gap: 4px; }
</style>
