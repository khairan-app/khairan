<script lang="ts">
  // The menu of a note, the same from « … » on its page and from a long press on its line.
  import { attachToPlannedMeeting } from '../../lib/attachToMeeting';
  import { i18n, t } from '../../lib/i18n.svelte';
  import { duplicate, move, togglePin } from '../../lib/memoActions';
  import { memoListLabel } from '../../lib/memos';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { push } from '../nav.svelte';
  import { copyWholeNote, setNoteConfidential, settled, shareNote, trashNote } from '../noteActions';
  import { sheets, type NoteOfMenu } from '../sheets.svelte';
  import { sync } from '../sync.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let { note }: { note: NoteOfMenu } = $props();
  const project = $derived(projects.list.find((p) => p.id === note.project_id));
  const locked = $derived(!!project?.confidential);
  let confidential = $derived(note.confidential || locked);
  const close = () => (sheets.note = null);
  /** The menu goes, then what was asked is done (some of it opens another sheet). */
  const then = (run: (n: NoteOfMenu) => unknown) => () => {
    // Read before the menu goes: there is no note in the store afterwards.
    const n = note;
    close();
    void run(n);
  };
  /** Done on the note as it is typed. */
  const saved = (run: (n: NoteOfMenu) => unknown) => then(async (n) => (await settled(n.id)) && run(n));
  async function lock() {
    confidential = !confidential;
    if (!(await setNoteConfidential(note, confidential))) confidential = !confidential;
  }
</script>

{#snippet lockRow()}
  <div class="cd">
    <Row
      icon="lock"
      label={t('Confidentielle')}
      sub={locked ? t('Son projet est confidentiel') : confidential ? sync.isOn ? t('Ni synchronisée, ni envoyée à une IA. Verrouillée aussi là où elle est déjà.') : t('Elle reste sur ce téléphone : ni synchronisée, ni envoyée à une IA.') : t('Reste sur cet appareil, jamais lue par une IA')}
      checked={confidential}
      disabled={locked}
      onclick={() => void lock()}
    />
  </div>
{/snippet}

{#snippet out()}
  <div class="cd">
    <Row icon="share" label={t('Partager…')} sub={t('Texte, ou PDF avec les images')} onclick={then((n) => shareNote(n))} />
    <Row icon="copy" label={t('Copier le texte')} onclick={then((n) => copyWholeNote(n.id))} />
  </div>
{/snippet}

<Sheet title={memoListLabel(note, i18n.lang)} onclose={close}>
  <!-- What matters most of a confidential note is that it stays here: said first. -->
  {#if note.confidential}{@render lockRow()}{:else}{@render out()}{/if}
  <div class="cd">
    <Row icon="pin" label={note.pinned_at ? t('Désépingler') : t('Épingler')} onclick={then((n) => togglePin(n))} />
    <Row icon="folder" label={t('Déplacer vers…')} value={projectName(projects.list, note.project_id) ?? t('Sans projet')} more onclick={saved((n) => move(n))} />
    <Row icon="tag" label={t('Étiquettes…')} value={note.tags.join(', ')} more onclick={saved((n) => (sheets.tags = { of: 'note', id: String(n.id), tags: n.tags }))} />
    <Row icon="calendar" label={t('Associer à une réunion prévue…')} onclick={saved((n) => attachToPlannedMeeting(n))} />
    <Row icon="clock" label={t('Historique')} onclick={saved((n) => push({ kind: 'history', id: n.id }))} />
    <Row icon="copy" label={t('Dupliquer')} onclick={saved((n) => duplicate(n))} />
  </div>
  {#if note.confidential}{@render out()}{:else}{@render lockRow()}{/if}
  <div class="cd">
    <Row icon="trash" label={t('Supprimer')} sub={t('30 jours dans la corbeille')} danger onclick={then((n) => trashNote(n.id))} />
  </div>
</Sheet>
