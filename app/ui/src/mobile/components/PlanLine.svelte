<script lang="ts">
  // A meeting to come, planned in Khairan or read in the calendar: recorded here when it takes place
  // around the phone, listened to on the computer when it is a call.
  import { t } from '../../lib/i18n.svelte';
  import type { Meeting, UpcomingEvent } from '../../lib/types';
  import { callAppName, callName } from '../calls';
  import { comingDay, dayName } from '../days';
  import { line } from '../gestures';
  import { meetingTitle } from '../meetingActions';
  import { push } from '../nav.svelte';
  import { time } from '../numbers';
  import { rec } from '../recording.svelte';
  import { sheets } from '../sheets.svelte';
  import Ico from './Ico.svelte';

  let { meeting, event, allDay = false }: { meeting?: Meeting; event?: UpcomingEvent; allDay?: boolean } = $props();
  const at = $derived(meeting?.started_at ?? event?.start ?? '');
  const title = $derived(meeting ? meetingTitle(meeting) : event?.title || t('Sans titre'));
  const call = $derived(callAppName(meeting?.call_app) ?? callName(event?.url));
  const where = $derived(call ? t('{app}, à écouter sur l’ordinateur', { app: call }) : event?.location || event?.calendar || (meeting ? t('Prévue') : t('Agenda')));
  const today = $derived(dayName(at) === t('Aujourd’hui'));
</script>

{#snippet what()}
  {#if !allDay}<time datetime={at}>{#if !today}<span class="d">{comingDay(at)}</span>{/if}{time(at)}</time>{/if}
  <span><b>{title}</b><small><Ico name={call ? 'laptop' : 'calendar'} size={16} /><span>{allDay ? t('Toute la journée') : where}</span></small></span>
{/snippet}

<div class="ev plan" class:all={allDay}>
  {#if meeting}
    {@const m = meeting}
    <button type="button" class="main" use:line={{ onHold: () => (sheets.meeting = m) }} data-meeting={m.id} onclick={() => push({ kind: 'meeting', id: m.id })}>{@render what()}</button>
  {:else}
    <div class="main">{@render what()}</div>
  {/if}
  {#if !call && !allDay}
    <button type="button" class="go tap" aria-label={t('Enregistrer « {title} »', { title })} disabled={!!rec.meeting} onclick={() => (sheets.record = { meeting, event })}><Ico name="mic" size={23} /></button>
  {/if}
</div>

<style>
  .d { display: block; white-space: normal; font-size: 1.25rem; }
  .all .main { grid-template-columns: minmax(0, 1fr) !important; min-height: 50px !important; }
</style>
