<script lang="ts">
  // An action beside its list, above the meeting it comes from.
  import { onMount, tick, untrack } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import ActionForm from '../components/ActionForm.svelte';
  import { guardLeave, pop, type Entry, type Page } from '../nav.svelte';
  import MeetingPage from './MeetingPage.svelte';

  let { entry, page }: { entry: Entry; page: Extract<Page, { kind: 'action' }> } = $props();
  const key = untrack(() => entry.key);
  let form: ActionForm | undefined = $state();
  let segment = $state<number>();
  async function passage(at?: number) {
    // The same passage twice opens it twice.
    segment = undefined;
    await tick();
    segment = at;
  }
  // What was typed is kept, as in a note.
  onMount(() => guardLeave(key, () => (gone ? true : (form?.save() ?? true))));
  let gone = false;
  function done(how: 'saved' | 'removed') {
    if (how !== 'removed') return;
    gone = true;
    void pop({ key, force: true });
  }
</script>

<MeetingPage {entry} page={{ kind: 'meeting', id: page.action.meeting_id, segment }}>
  <h1 class="head">{t('Action')}</h1>
  <ActionForm bind:this={form} action={page.action} page ondone={done} onmeeting={(at) => void passage(at)} />
</MeetingPage>

<style>
  .head { padding: calc(var(--safe-t) + 14px) var(--side) 10px; font-size: 1.5rem; font-weight: 600; color: var(--text-2); }
</style>
