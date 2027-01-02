<script lang="ts">
  // An action that a later meeting of the project says is done (#1664): the sentences that say it, what
  // the agent's check found when there is one, and the two answers. Nothing is ticked without the user.
  import { api, openExternal } from '../api';
  import { focusAfterAnswer } from '../actionFocus';
  import { longDate } from '../format';
  import { CHECK_LABEL } from '../group';
  import { t } from '../i18n.svelte';
  import { href } from '../router.svelte';
  import type { Action, ActionSaidDone } from '../types';
  import { toastError } from '../ui.svelte';
  import Icon from './Icon.svelte';
  import SourceLinks from './SourceLinks.svelte';

  let { action, said, here = false, tick, reload }: {
    action: Action;
    said: ActionSaidDone;
    /** On the page of the meeting that says it. */
    here?: boolean;
    /** Ticks the action, as its checkbox does. */
    tick: () => unknown;
    reload: () => unknown;
  } = $props();

  let root: HTMLElement | undefined = $state();
  let busy = $state(false);

  async function answer(write: () => unknown) {
    const focus = focusAfterAnswer(root);
    busy = true;
    try {
      await write();
      await focus();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
  const leaveOpen = () => answer(async () => {
    await api.leaveActionOpen(action.id);
    await reload();
  });
</script>

<div class="said" role="group" aria-label={t('Dite faite en réunion : {text}', { text: action.text })} bind:this={root}>
  <div class="proofs">
    <p>
      {here
        ? t('Dite faite : « {quote} »', { quote: said.quote })
        : t('Dite faite le {date} : « {quote} »', { date: longDate(said.meeting_started_at), quote: said.quote })}
    </p>
    <p class="from">
      {#if !here}<a href={href(`/meetings/${said.meeting_id}`)}><Icon name="meetings" size={12} />{said.meeting_title ?? t('Réunion sans titre')}</a>{/if}
      <SourceLinks mode={here ? 'here' : 'link'} meetingId={said.meeting_id} source={said.source} label={said.quote} />
    </p>
    {#if action.check}
      <p>
        <b>{t('Vérification de l’agent')}{t(' : ')}{t(CHECK_LABEL[action.check.status])}.</b>
        {action.check.evidence || t('Pas de preuve donnée.')}
        {#if action.check.url}<button class="btn ghost sm" type="button" onclick={() => openExternal(action.check!.url!)} title={action.check.url}><Icon name="external" size={11} />{t('Voir')}</button>{/if}
      </p>
      {#if action.check.stale}
        <p class="stale" data-check-stale>{t('Cette vérification a peut-être lu une note devenue confidentielle : elle n’est plus partagée ni envoyée aux agents.')}</p>
      {/if}
    {/if}
  </div>
  <span class="acts">
    <button class="btn sm" type="button" disabled={busy} onclick={() => answer(tick)} aria-label={t('Cocher « {text} »', { text: action.text })}><Icon name="check" size={11} />{t('Cocher')}</button>
    <button class="btn ghost sm" type="button" disabled={busy} onclick={leaveOpen} aria-label={t('Laisser ouverte « {text} »', { text: action.text })}>{t('Laisser ouverte')}</button>
  </span>
</div>

<style>
  .said { flex: 1 1 100%; margin-top: 8px; padding: 8px 10px; border-radius: 8px; background: var(--accent-soft); display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: var(--fs-meta); line-height: 1.45; text-align: left; }
  .proofs { flex: 1 1 100%; min-width: 0; overflow-wrap: anywhere; color: var(--text); }
  .proofs p { margin: 0; }
  .from { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; }
  .from a { color: var(--text-2); text-decoration: none; display: inline-flex; align-items: center; gap: 5px; }
  .from a:hover { color: var(--accent-text); }
  .from :global(.sl) { color: var(--text-2); }
  .stale { color: var(--warn-text); }
  .acts { display: inline-flex; flex-wrap: wrap; justify-content: flex-end; gap: 4px; margin-left: auto; }
</style>
