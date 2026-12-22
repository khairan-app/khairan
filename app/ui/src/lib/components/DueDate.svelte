<script lang="ts">
  // The due date of an action, as a pill; an overdue one is told by more than its colour
  // (WCAG 1.4.1): an icon, and words a screen reader reads before the date.
  import { isOverdue } from '../group';
  import { shortDate } from '../format';
  import { t } from '../i18n.svelte';
  import type { Action } from '../types';
  import Icon from './Icon.svelte';

  let { action }: { action: Pick<Action, 'status' | 'due'> } = $props();
  const late = $derived(isOverdue(action));
</script>

<span class="due" class:late class:none={!action.due}>{#if late}<Icon name="warn" size={11} /><span class="sr-only">{t('En retard :')}</span>{/if}{action.due ? shortDate(action.due) : ''}</span>

<style>
  .due { min-width: 64px; height: 22px; display: inline-grid; place-items: center; padding: 0 8px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text-2); font-size: var(--fs-meta); font-variant-numeric: tabular-nums; }
  .due.none { background: transparent; }
  .due.late { display: inline-flex; align-items: center; justify-content: center; gap: 3px; background: var(--warn-soft); color: var(--warn-text); font-weight: 600; }
</style>
