<script lang="ts">
  // The menu of a meeting, the same from « … » on its page and from a long press on its line.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { changeMeetingsProject, deleteMeeting, renameMeeting } from '../../lib/meetingActions.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import type { MeetingDetail } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { copyReport, meetingTitle, reportText, setMeetingConfidential, shareReport } from '../meetingActions';
  import { sheets, type MeetingOfMenu } from '../sheets.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let { meeting }: { meeting: MeetingOfMenu } = $props();
  // A line of a list does not say whether there is a summary.
  let detail = $state.raw<MeetingDetail | null>(null);
  $effect(() => {
    api.getMeeting(meeting.id).then((d) => (detail = d), toastError);
  });
  let confidential = $derived(meeting.confidential);
  const held = $derived(meeting.status !== 'planned');
  const hasReport = $derived(!!detail && !!reportText(detail));
  const close = () => (sheets.meeting = null);
  const then = (run: (m: MeetingOfMenu) => unknown) => () => {
    // Read before the menu goes: there is no meeting in the store afterwards.
    const m = meeting;
    close();
    void run(m);
  };
  async function lock() {
    const on = !confidential;
    const m = meeting;
    // Its question is a sheet of its own, and closing the menu before it reads as one thing.
    close();
    await setMeetingConfidential(m, on);
  }
</script>

<Sheet title={meetingTitle(meeting)} onclose={close}>
  {#if held}
    <div class="cd">
      <Row icon="share" label={t('Partager le compte rendu')} sub={detail && !hasReport ? t('Pas encore de compte rendu') : t('Texte ou PDF, sans la transcription')} disabled={!hasReport} onclick={then(() => shareReport(detail!))} />
      <Row icon="copy" label={t('Copier')} disabled={!hasReport} onclick={then(() => copyReport(detail!))} />
    </div>
  {/if}
  <div class="cd">
    <Row icon="pencil" label={t('Renommer')} onclick={then((m) => renameMeeting(m))} />
    <Row icon="project" label={t('Projet')} value={projectName(projects.list, meeting.project_id) ?? t('Sans projet')} more onclick={then((m) => changeMeetingsProject([m]))} />
    <Row icon="tag" label={t('Étiquettes…')} value={(detail?.tags ?? meeting.tags ?? []).join(', ')} disabled={!detail} onclick={then((m) => (sheets.tags = { of: 'meeting', id: m.id, tags: detail?.tags ?? [] }))} />
  </div>
  <div class="cd">
    <Row icon="lock" label={t('Confidentielle')} sub={t('Verrouillée aussi sur vos autres appareils : plus jamais lue par une IA, ni synchronisée.')} checked={confidential} onclick={() => void lock()} />
  </div>
  <div class="cd">
    <Row icon="trash" label={t('Supprimer')} sub={t('30 jours dans la corbeille, sur tous vos appareils')} danger onclick={then((m) => deleteMeeting(m))} />
  </div>
</Sheet>
