<script lang="ts">
  // A meeting already held, in a list. A long press opens its menu; slid to the left it goes to the trash.
  import { t } from '../../lib/i18n.svelte';
  import { deleteMeeting } from '../../lib/meetingActions.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import type { MeetingSummary } from '../../lib/types';
  import { line } from '../gestures';
  import { meetingTitle } from '../meetingActions';
  import { isBeside, push } from '../nav.svelte';
  import { duration, time, tn } from '../numbers';
  import { sheets } from '../sheets.svelte';
  import { onWrist, watch } from '../watch.svelte';
  import Ico from './Ico.svelte';

  let { meeting }: { meeting: MeetingSummary } = $props();
  const waits = $derived(watch.waits(meeting.id));
  const project = $derived(projectName(projects.list, meeting.project_id));
</script>

<li class="ln" use:line={{ onHold: () => (sheets.meeting = meeting), onLeft: () => void deleteMeeting(meeting) }}>
  <span class="under del" aria-hidden="true">{t('Supprimer')}<Ico name="trash" size={20} /></span>
  <button type="button" data-slide data-meeting={meeting.id} aria-current={isBeside('meeting', meeting.id)} onclick={() => push({ kind: 'meeting', id: meeting.id })}>
    <span class="it">
      <b>{meetingTitle(meeting)}</b>
      <time datetime={meeting.started_at}>{time(meeting.started_at)}</time>
      <span class="tgs">
        {#if waits}<span class="cp acc"><Ico name="watch" size={14} stroke={1.8} /><span>{onWrist(waits)}</span></span>{:else if meeting.ended_at}{duration(meeting.started_at, meeting.ended_at)}{/if}
        {#if meeting.confidential}<span class="cp"><Ico name="lock" size={14} stroke={1.8} />{t('Confidentielle')}</span>{/if}
        {#if project}<span class="cp"><Ico name="project" size={14} stroke={1.8} /><span>{project}</span></span>{/if}
        {#each meeting.tags ?? [] as tag (tag)}<span class="cp"><Ico name="tag" size={14} stroke={1.8} /><span>{tag}</span></span>{/each}
        {#if meeting.open_actions}<span class="cp acc"><Ico name="actions" size={14} stroke={1.8} />{tn(meeting.open_actions, '{n} action', '{n} actions')}</span>{/if}
      </span>
      {#if meeting.snippet && !meeting.confidential}<p class="wide">{meeting.snippet}</p>{/if}
    </span>
  </button>
</li>
