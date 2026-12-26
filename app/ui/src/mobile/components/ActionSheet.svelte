<script lang="ts">
  // One action: its words, who does it and for when, and where it was said.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { ownerName, speakerName } from '../../lib/components/speakers';
  import { isoDate } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { hasSource } from '../../lib/sources';
  import type { Action } from '../../lib/types';
  import { promptDialog, selectDialog, toast, toastError } from '../../lib/ui.svelte';
  import { announceActions } from '../actionChanges';
  import { daysUntil, dueChoices, dueDay } from '../due';
  import { fit } from '../fit';
  import { push } from '../nav.svelte';
  import { sheets } from '../sheets.svelte';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let { action }: { action: Action } = $props();
  // Read once: the sheet is for one action, and what is typed here is not to be replaced.
  // svelte-ignore state_referenced_locally
  const { id, meeting_id, source } = action;
  // svelte-ignore state_referenced_locally
  const first = { text: action.text, owner: action.owner ?? '', due: action.due ?? '' };
  let text = $state(first.text);
  let owner = $state(first.owner);
  let due = $state(first.due);
  let saving = $state(false);
  let owners = $state<string[]>([]);
  let meetingName = $derived(action.meeting_title);
  let picker: HTMLInputElement | undefined = $state();
  onMount(() => {
    void api.listActions({}).then((all) => (owners = [...new Set(all.map((a) => a.owner).filter((o): o is string => !!o))].sort()), () => {});
    // The actions of a meeting's own page come without its title.
    if (!meetingName) void api.getMeeting(action.meeting_id).then((d) => (meetingName = d.meeting.title), () => {});
  });
  const ownerShown = $derived(owner === first.owner ? ownerName(action) : owner ? speakerName(owner, []) : '—');
  const close = () => (sheets.action = null);

  const OTHER = '\u0000other';
  async function chooseOwner() {
    const chosen = await selectDialog({
      title: t('Pour'),
      label: t('Pour'),
      value: owner,
      options: [...new Set(['Moi', ...(first.owner ? [first.owner] : []), ...owners])].map((o) => ({ value: o, label: o === first.owner ? ownerName(action) : speakerName(o, []) })).concat({ value: OTHER, label: t('Quelqu’un d’autre…') }),
    });
    if (chosen === OTHER) {
      const name = (await promptDialog({ title: t('Pour'), label: t('Nom'), confirm: t('Choisir') }))?.trim();
      if (name) owner = name;
    } else if (chosen !== null) owner = chosen;
  }
  function pickDate() {
    try {
      picker?.showPicker();
    } catch {
      picker?.focus();
    }
  }
  async function save() {
    const change: { text?: string; owner?: string; due?: string } = {};
    if (text.trim() && text.trim() !== first.text) change.text = text.trim();
    if (owner !== first.owner) change.owner = owner;
    if (due !== first.due) change.due = due;
    if (!Object.keys(change).length) return close();
    saving = true;
    try {
      await api.updateAction(id, change);
      close();
      announceActions(id);
      toast(t('Action corrigée.'), 'ok');
    } catch (e) {
      toastError(e);
    } finally {
      saving = false;
    }
  }
  async function remove() {
    try {
      await api.removeAction(id);
      close();
      announceActions(id);
      const undo = () => void api.restoreAction(id).then(() => announceActions(id), toastError);
      toast(t('Action supprimée.'), 'info', { duration: 10_000, action: { label: t('Annuler'), run: undo } });
    } catch (e) {
      toastError(e);
    }
  }
</script>

<Sheet title={t('Modifier l’action')} onclose={close} closeButton>
  <span class="boxed"><textarea class="inp" rows="1" bind:value={text} use:fit={text} aria-label={t('Texte de l’action')}></textarea></span>
  <div class="cd gap">
    <Row icon="users" label={t('Pour')} value={ownerShown} more onclick={() => void chooseOwner()} />
    <div class="dated">
      <Row icon="calendar" label={t('Échéance')} value={due ? dueDay(due) : t('Sans date')} more onclick={pickDate} />
      <input bind:this={picker} type="date" tabindex="-1" aria-hidden="true" value={daysUntil(due) === null ? '' : due.slice(0, 10)} min={isoDate(new Date(2020, 0, 1))} onchange={(e) => (due = e.currentTarget.value)} />
    </div>
  </div>
  <div class="cps" role="group" aria-label={t('Échéance')}>
    {#each dueChoices() as c (c.due)}
      <button type="button" class="cp f tap" class:on={due === c.due} aria-pressed={due === c.due} onclick={() => (due = c.due)}>{c.label}</button>
    {/each}
    <button type="button" class="cp f tap" class:on={!due} aria-pressed={!due} onclick={() => (due = '')}>{t('Sans date')}</button>
  </div>
  <div class="cd gap">
    <Row
      icon="meetings"
      label={meetingName || t('Réunion')}
      sub={hasSource(source) ? t('Voir le passage dans la transcription') : t('Ouvrir la réunion')}
      more
      onclick={() => {
        close();
        push({ kind: 'meeting', id: meeting_id, ...(hasSource(source) ? { segment: source.segment_ids[0] } : {}) });
      }}
    />
  </div>
  <button type="button" class="bt big pri wide" disabled={saving || !text.trim()} onclick={() => void save()}>{t('Enregistrer')}</button>
  <button type="button" class="bt big gh wide less" onclick={() => void remove()}>{t('Retirer cette action')}</button>
</Sheet>

<style>
  .inp { display: block; resize: none; line-height: 1.4; max-height: 30vh; }
  .gap { margin-top: 13px; }
  .dated { position: relative; }
  .dated input { position: absolute; right: 14px; bottom: 0; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .less { margin-top: 6px !important; }
</style>
