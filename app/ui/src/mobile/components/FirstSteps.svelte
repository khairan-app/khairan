<script lang="ts">
  // The first day: nothing written and nothing recorded yet.
  import { t } from '../../lib/i18n.svelte';
  import { example } from '../example.svelte';
  import { push } from '../nav.svelte';
  import { writeNote } from '../noteActions';
  import { calendarRead, showCalendar } from '../phoneCalendar.svelte';
  import { sheets } from '../sheets.svelte';
  import { sync } from '../sync.svelte';
  import { isLinked } from '../syncWords';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';

  /** `day`: the calendar already fills the day, shown below. */
  let { day }: { day: boolean } = $props();
</script>

{#if calendarRead.state !== 'granted' && !day}
  <h2 class="st">{t('La journée')}</h2>
  <div class="cd ask">
    <b>{t('Vos réunions du jour, ici')}</b>
    <p>{t('Khairan peut lire l’agenda de ce téléphone, pour les afficher et proposer de les enregistrer.')}</p>
    <button type="button" class="bt sm tap" onclick={() => void showCalendar()}><Ico name="calendar" size={18} />{calendarRead.state === 'denied' ? t('Ouvrir les réglages') : t('Afficher mon agenda')}</button>
  </div>
{/if}
<h2 class="st">{t('Pour commencer')}</h2>
<div class="cd">
  <Row icon="notes" label={t('Écrire une première note')} sub={t('Même sans réseau')} onclick={() => writeNote()} />
  <Row icon="mic" label={t('Enregistrer une réunion')} sub={t('Le texte est écrit par le téléphone')} onclick={() => (sheets.later = 'record')} />
  {#if sync.status && !isLinked(sync.status)}<Row icon="qr" label={t('Relier un ordinateur')} sub={t('Pour retrouver vos notes et vos réunions')} onclick={() => push({ kind: 'link' })} />{/if}
  {#if example.offered}<Row icon="meetings" label={t('Voir une réunion d’exemple')} sub={t('Inventée, à effacer quand vous voulez')} onclick={() => push({ kind: 'example' })} />{/if}
</div>

<style>
  .ask { padding: 14px 16px 15px; }
  .ask > * { border: 0; }
  .ask b { display: block; font-size: 1.65rem; line-height: 1.3; font-weight: 600; }
  .ask p { margin: 4px 0 12px; border: 0; font-size: 1.5rem; line-height: 1.42; color: var(--text-2); }
  .ask .bt { border: 1px solid var(--line-strong) !important; }
</style>
