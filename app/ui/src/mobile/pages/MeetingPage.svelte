<script lang="ts">
  // A meeting: its summary, read from the core and followed.
  import { onMount, untrack, type Snippet } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { findTrashed } from '../../lib/meetingTrash';
  import type { MeetingDetail } from '../../lib/types';
  import { onActions } from '../actionChanges';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import MeetingBody from '../components/MeetingBody.svelte';
  import NavBar from '../components/NavBar.svelte';
  import { reportText, shareReport } from '../meetingActions';
  import { push, type Entry, type Page } from '../nav.svelte';
  import { readMeeting } from '../questions.svelte';
  import { isSecretProject, secretPage } from '../secret.svelte';
  import { sheets } from '../sheets.svelte';

  let { entry, page, children }: { entry: Entry; page: Extract<Page, { kind: 'meeting' }>; /** Above the meeting, whose buttons go with its name then. */ children?: Snippet } = $props();
  const id = $derived(page.id);
  let detail = $state.raw<MeetingDetail | null>(null);
  let failed = $state<string | null>(null);
  let binned = $state(false);

  secretPage(untrack(() => entry.key), () => !!detail && (detail.meeting.confidential || isSecretProject(detail.meeting.project_id)));

  let seq = 0;
  async function load() {
    const my = ++seq;
    try {
      const d = await readMeeting(id);
      if (my === seq) [detail, failed, binned] = [d, null, false];
    } catch (e) {
      const trashed = !!(await findTrashed(id));
      if (my !== seq) return;
      detail = null;
      binned = trashed;
      failed = e instanceof Error ? e.message : String(e);
    }
  }
  onMount(() => {
    void load();
    const offs = [
      onEvent('steno://meetings', () => void load()),
      onEvent('steno://report', () => void load()),
      onEvent('steno://notes', (e) => void (e.meeting_id === id && load())),
      onActions((action, how) => {
        if (detail && how !== 'changed') detail = { ...detail, actions: detail.actions.map((a) => (a.id === action ? { ...a, status: how } : a)) };
        else void load();
      }),
    ];
    return () => offs.forEach((off) => off());
  });
</script>

{@render children?.()}
<NavBar {entry}>
  {#if detail}
    {@const d = detail}
    {#if reportText(d)}<button type="button" class="rb tap" aria-label={t('Partager le compte rendu')} onclick={() => void shareReport(d)}><Ico name="share" size={21} stroke={1.8} /></button>{/if}
    <button type="button" class="rb tap" aria-label={t('Actions de la réunion')} data-meeting-menu onclick={() => (sheets.meeting = { ...d.meeting, tags: d.tags })}><Ico name="dots" size={21} stroke={1.8} /></button>
  {/if}
</NavBar>
{#if detail}
  <MeetingBody {detail} segments={() => api.getTranscript(id, false)} chapters={() => api.listChapters(id)} openAt={page.segment} readAt={page.read} question={page.question} onnamed={() => void load()} />
{:else if binned}
  <Empty icon="trash" title={t('Cette réunion est dans la corbeille.')}><button type="button" class="bt" onclick={() => push({ kind: 'trash', of: 'meetings' })}>{t('Ouvrir la corbeille')}</button></Empty>
{:else if failed !== null}
  <Empty icon="meetings" title={t('La réunion n’a pas pu être ouverte')} text={failed}><button type="button" class="bt" onclick={() => void load()}>{t('Réessayer')}</button></Empty>
{:else}
  <Late />
{/if}
