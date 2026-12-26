<script lang="ts">
  // What can be changed of an action: its words, who does it and for when. In its sheet, or on its page beside the list.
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
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';

  let {
    action,
    page = false,
    ondone,
    onmeeting,
  }: {
    action: Action;
    /** It stays once saved; in a sheet, it closes. */
    page?: boolean;
    /** Saved, or taken away. */
    ondone: (how: 'saved' | 'removed') => void;
    /** Shows the meeting it comes from, at the sentence where it was said if it is known. */
    onmeeting: (segment?: number) => void;
  } = $props();
  // Read once: this is for one action, and what is typed here is not to be replaced.
  // svelte-ignore state_referenced_locally
  const { id, source } = action;
  // svelte-ignore state_referenced_locally
  let first = $state({ text: action.text, owner: action.owner ?? '', due: action.due ?? '' });
  // svelte-ignore state_referenced_locally
  let text = $state(first.text);
  // svelte-ignore state_referenced_locally
  let owner = $state(first.owner);
  // svelte-ignore state_referenced_locally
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
  const ownerShown = $derived(owner === (action.owner ?? '') ? ownerName(action) : owner ? speakerName(owner, []) : '—');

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
  function changes(): { text?: string; owner?: string; due?: string } {
    const change: ReturnType<typeof changes> = {};
    if (text.trim() && text.trim() !== first.text) change.text = text.trim();
    if (owner !== first.owner) change.owner = owner;
    if (due !== first.due) change.due = due;
    return change;
  }
  /** `true`: nothing typed here is left to save. */
  export async function save(): Promise<boolean> {
    const change = changes();
    if (!Object.keys(change).length) {
      ondone('saved');
      return true;
    }
    saving = true;
    try {
      await api.updateAction(id, change);
      first = { text: text.trim() || first.text, owner, due };
      ondone('saved');
      announceActions(id);
      toast(t('Action corrigée.'), 'ok');
      return true;
    } catch (e) {
      toastError(e);
      return false;
    } finally {
      saving = false;
    }
  }
  async function remove() {
    try {
      await api.removeAction(id);
      ondone('removed');
      announceActions(id);
      const undo = () => void api.restoreAction(id).then(() => announceActions(id), toastError);
      toast(t('Action supprimée.'), 'info', { duration: 10_000, action: { label: t('Annuler'), run: undo } });
    } catch (e) {
      toastError(e);
    }
  }
</script>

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
{#if page}
  <div class="two"><button type="button" class="bt pri" disabled={saving || !text.trim() || !Object.keys(changes()).length} onclick={() => void save()}>{t('Enregistrer')}</button><button type="button" class="bt gh" onclick={() => void remove()}>{t('Retirer cette action')}</button></div>
  {#if hasSource(source)}{@const at = source.segment_ids[0]}<button type="button" class="src tap" onclick={() => onmeeting(at)}>{t('Voir le passage dans la transcription')}<Ico name="chevron" size={14} stroke={2.2} /></button>{/if}
{:else}
  <div class="cd gap">
    <Row icon="meetings" label={meetingName || t('Réunion')} sub={hasSource(source) ? t('Voir le passage dans la transcription') : t('Ouvrir la réunion')} more onclick={() => onmeeting(hasSource(source) ? source.segment_ids[0] : undefined)} />
  </div>
  <button type="button" class="bt big pri wide" disabled={saving || !text.trim()} onclick={() => void save()}>{t('Enregistrer')}</button>
  <button type="button" class="bt big gh wide less" onclick={() => void remove()}>{t('Retirer cette action')}</button>
{/if}

<style>
  .inp { display: block; resize: none; line-height: 1.4; max-height: 30vh; }
  .two { display: flex; flex-wrap: wrap; gap: 9px; margin: 14px var(--side) 0; }
  .src { display: flex !important; align-items: center; gap: 5px; min-height: var(--touch); margin: 4px var(--side) 0 !important; font-size: 1.5rem !important; font-weight: 500 !important; color: var(--accent-text) !important; }
  .gap { margin-top: 13px; }
  .dated { position: relative; }
  .dated input { position: absolute; right: 14px; bottom: 0; width: 1px; height: 1px; opacity: 0; pointer-events: none; }
  .less { margin-top: 6px !important; }
</style>
