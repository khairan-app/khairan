<script lang="ts">
  // An action: the whole left part of the line ticks it, the rest opens it (and so does a long press).
  import { api } from '../../lib/api';
  import { actionChange } from '../../lib/actionUndo';
  import { initial, ownerName, speakerColor } from '../../lib/components/speakers';
  import { highlight } from '../../lib/format';
  import { isOverdue } from '../../lib/group';
  import { t } from '../../lib/i18n.svelte';
  import type { Action } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { announceActions } from '../actionChanges';
  import { today } from '../clock.svelte';
  import { dueWord } from '../due';
  import { line } from '../gestures';
  import { isBeside } from '../nav.svelte';
  import { openAction } from '../sheets.svelte';
  import Ico from './Ico.svelte';

  let {
    action,
    show = 'all',
    find = '',
    onlocal,
  }: {
    action: Action;
    /** `all`: who, when, which meeting in one line; `avatar`: who as a disc; `meeting`: without the meeting, on its own page. */
    show?: 'all' | 'avatar' | 'meeting';
    find?: string;
    /** The example's: ticked on the page only, and not opened. */
    onlocal?: (status: Action['status']) => void;
  } = $props();
  // Shown at once, and kept in place struck through until the list is read again.
  let done = $derived(action.status === 'done');
  const late = $derived(!done && isOverdue(action, today()));
  const who = $derived(ownerName(action));

  async function tick() {
    const to = !done;
    if (onlocal) return onlocal(to ? 'done' : 'open');
    done = to;
    const offerUndo = actionChange(action, to, to ? t('Action terminée') : t('Action rouverte.'));
    try {
      await api.setActionStatus(action.id, to ? 'done' : 'open');
      announceActions(action.id, to ? 'done' : 'open');
      offerUndo();
    } catch (e) {
      done = !to;
      toastError(e);
    }
  }
  const open = () => {
    if (!onlocal) openAction(action);
  };
</script>

<div class="act" class:done>
  <button type="button" class="tick" role="checkbox" aria-checked={done} aria-label={t('Fait : {text}', { text: action.text })} data-action={action.id} onclick={() => void tick()}>
    <i class="bx" class:on={done}>{#if done}<Ico name="check" size={16} stroke={2.8} />{/if}</i>
  </button>
  <button type="button" class="main" aria-current={isBeside('action', action.id)} use:line={{ onHold: open }} onclick={open}>
    <span>
      <b>{#if find}{@html highlight(action.text, find)}{:else}{action.text}{/if}</b>
      <small>
        {#if show !== 'avatar'}{who}{:else if action.meeting_title}{action.meeting_title}{/if}{#if action.due}{show !== 'avatar' || action.meeting_title ? ' · ' : ''}{#if late}<span class="sr-only">{t('En retard :')} </span><em><Ico name="warn" size={13} stroke={2.1} />{dueWord(action.due)}</em>{:else}{dueWord(action.due)}{/if}{/if}{#if show === 'all' && action.meeting_title}{' · '}{action.meeting_title}{/if}
      </small>
    </span>
    {#if show === 'avatar' && action.owner}<i class="av" style:--c={speakerColor(action.owner)} title={who}><span aria-hidden="true">{initial(who)}</span><span class="sr-only">{who}</span></i>{/if}
  </button>
</div>
