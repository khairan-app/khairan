<script lang="ts">
  // « Rattacher des réunions… » on a project page (#1293): the meetings without a project, all read
  // when the window opens, searched by title or date, and several checked at once.
  import { onMount } from 'svelte';
  import { api } from '../api';
  import { shortDate } from '../format';
  import { t, tn } from '../i18n.svelte';
  import { moveMeetings } from '../meetingActions.svelte';
  import { createSelection } from '../selection.svelte';
  import type { MeetingSummary } from '../types';
  import { toastError } from '../ui.svelte';
  import { fold } from '../wake';

  let { projectId, onclose, ondone }: { projectId: number; onclose: () => void; ondone: () => void } = $props();

  let el: HTMLDialogElement | undefined = $state();
  let free = $state.raw<MeetingSummary[] | null>(null);
  let query = $state('');
  let saving = $state(false);
  const selection = createSelection<string>();

  const title = (m: MeetingSummary) => m.title ?? t('Réunion sans titre');
  const searched = $derived((free ?? []).map((m) => ({ m, text: fold(`${title(m)} ${shortDate(m.started_at)}`) })));
  const found = $derived(searched.filter((x) => x.text.includes(fold(query.trim()))).map((x) => x.m));

  onMount(() => {
    el?.showModal();
    void read();
  });
  async function read() {
    try {
      // The most the core lists at once. The meeting being listened to is not offered.
      free = (await api.listMeetings({ noProject: true, limit: 5000 })).filter((m) => m.status !== 'live');
    } catch (e) {
      toastError(e);
      onclose();
    }
  }

  async function add(e: SubmitEvent) {
    e.preventDefault();
    const chosen = (free ?? []).filter((m) => selection.has(m.id));
    if (!chosen.length || saving) return;
    saving = true;
    // A refused confirmation leaves the window and its checked rows.
    const moved = await moveMeetings(chosen, projectId);
    saving = false;
    if (!moved) return;
    ondone();
    onclose();
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); onclose(); }} aria-labelledby="attach-title">
  <form onsubmit={add}>
    <h2 id="attach-title">{t('Rattacher des réunions sans projet')}</h2>
    <!-- svelte-ignore a11y_autofocus (initial focus of a modal dialog, as the WAI-ARIA dialog pattern asks) -->
    <input class="input" type="search" bind:value={query} placeholder={t('Rechercher par titre')} aria-label={t('Rechercher par titre')} autofocus />
    <div class="choices scroll">
      {#each found as m (m.id)}
        <label class="check">
          <input type="checkbox" checked={selection.has(m.id)} onchange={(e) => selection.toggle(m.id, e.currentTarget.checked)} />
          <span class="grow ellipsis">{title(m)}</span>
          <span class="faint small">{shortDate(m.started_at)}</span>
        </label>
      {:else}
        {#if free}<p class="faint small">{t('Aucune réunion ne correspond.')}</p>{/if}
      {/each}
    </div>
    <div class="row actions">
      <button type="button" class="btn" onclick={onclose}>{t('Annuler')}</button>
      <button type="submit" class="btn primary" disabled={!selection.size || saving}>{selection.size ? tn(selection.size, 'Rattacher {n} réunion', 'Rattacher {n} réunions') : t('Rattacher')}</button>
    </div>
  </form>
</dialog>

<style>
  dialog { width: min(480px, calc(100vw - 32px)); padding: 22px 22px 18px; border: 1px solid var(--line); border-radius: 16px; background: var(--surface); color: var(--text); box-shadow: var(--shadow); }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  form { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: var(--fs-h3); }
  /* A fixed height: the buttons do not move while searching. */
  .choices { height: min(320px, 45vh); display: flex; flex-direction: column; border: 1px solid var(--line); border-radius: 10px; padding: 4px; }
  .choices .check { flex: none; display: flex; align-items: center; gap: 8px; min-height: 28px; padding: 2px 8px; border-radius: 8px; }
  .choices .check:hover { background: var(--hover); }
  .choices p { padding: 8px; }
  .actions { justify-content: flex-end; gap: 8px; }
</style>
