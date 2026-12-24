<script lang="ts">
  // The example meeting (#1317): the real meeting page over made-up content, read only, under a
  // line that stays in sight. Nothing of it is stored: `backend.ts` answers for it while it is shown.
  import { onDestroy, onMount } from 'svelte';
  import MeetingDetail from '../../routes/MeetingDetail.svelte';
  import { servePage } from '../api';
  import { i18n, t } from '../i18n.svelte';
  import { setReadOnly } from '../readOnly';
  import { navigate } from '../router.svelte';
  import { servedByPage } from './backend';
  import { EXAMPLE_ID } from './id';

  setReadOnly();
  // Before the meeting page is created: it reads the meeting as soon as it is mounted.
  onDestroy(servePage(servedByPage));

  let notice: HTMLParagraphElement | undefined = $state();
  onMount(() => notice?.focus());
</script>

<div class="example">
  <div class="banner">
    <p bind:this={notice} tabindex="-1"><strong>{t('Exemple inventé')}</strong> {t('Rien n’est enregistré ni envoyé.')}</p>
    <button class="btn sm primary" onclick={() => navigate('/today')}>{t('Revenir à l’accueil')}</button>
  </div>
  <!-- Read again in the new language when it changes, never half of each. -->
  <div class="meeting">{#key i18n.lang}<MeetingDetail id={EXAMPLE_ID} />{/key}</div>
</div>

<style>
  .example { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .banner { flex: none; display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 6px 16px; padding: 8px 32px; background: var(--accent-soft); border-bottom: 1px solid var(--line); }
  .banner p { margin: 0; min-width: 0; }
  .meeting { flex: 1; min-height: 0; }
</style>
