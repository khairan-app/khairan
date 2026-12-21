<script lang="ts">
  // « Mes notes » on the meeting page (#1100): the same live-preview markdown editor as during the
  // meeting (`MeetingNotepad`), with clickable timestamps (open the transcript at that moment),
  // marked moments (with "Save as an extract") and aside locks. The editor reads the core again on
  // `steno://notes` itself; `onNotesChange` gets its current lines so the page (the summary's
  // copy of the notes) stays up to date. Those lines never come back into the editor: it only
  // merges `detail.notes` when the page replaces `detail` with a new read from the core.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api';
  import type { MeetingDetail, Note } from '../../lib/types';
  import { toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import MeetingNotepad from '../../lib/components/MeetingNotepad.svelte';
  import { t } from '../../lib/i18n.svelte';
  import { extractLabel, extractRoute } from '../../lib/extracts';
  import { goToTranscript, openTranscript } from '../../lib/openTranscript.svelte';

  let { detail, onNotesChange }: { detail: MeetingDetail; onNotesChange?: (notes: Note[]) => void } = $props();
  const m = $derived(detail.meeting);
  let pad: MeetingNotepad | undefined = $state();

  // Tracks `detail` itself, not `detail.notes`: `onNotesChange` only sets the latter.
  let shown = untrack(() => detail);
  $effect(() => {
    const d = detail;
    untrack(() => {
      if (d === shown) return;
      shown = d;
      if (d.meeting.id === m.id) pad?.mergeFromCore(d.notes);
    });
  });

  async function saveExtract(noteId: number) {
    try {
      const e = await api.createExtract(m.id, { noteId });
      toast(t('Extrait enregistré : {name}', { name: extractLabel(e) }), 'info', {
        action: { label: t('Voir'), run: () => goToTranscript(extractRoute(e)) },
      });
    } catch (err) {
      toastError(err);
    }
  }
</script>

<div class="wrap">
  <p class="faint small intro"><Icon name="info" size={13} />{t('Vos notes orientent le compte rendu : il suit leurs titres et les reprend dans « Mes notes », avec le passage de la transcription auquel elles se rapportent. Les notes prises pendant un aparté n’y figurent pas. Chaque modification est enregistrée.')}</p>
  <MeetingNotepad
    bind:this={pad}
    mode="meeting"
    meetingId={m.id}
    projectId={m.project_id}
    confidential={m.confidential}
    notes={detail.notes}
    label={t('Notes de la réunion')}
    placeholder={t('Ajouter une note…')}
    onOpenTranscript={(ts, el) => openTranscript({ at: ts }, el)}
    onSaveExtract={(noteId) => void saveExtract(noteId)}
    onNotesMutated={(next) => onNotesChange?.(next)}
  />
</div>

<style>
  .wrap { padding: 18px 32px 48px; max-width: calc(72ch + 64px); }
  .intro { margin-bottom: 14px; display: flex; gap: 6px; align-items: flex-start; line-height: 1.5; }
  .intro :global(.icon) { margin-top: 2px; flex: none; }
</style>
