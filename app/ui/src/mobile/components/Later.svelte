<script lang="ts">
  // The place of what comes with the next versions of the app: recording.
  import { t } from '../../lib/i18n.svelte';
  import { sheets } from '../sheets.svelte';
  import Ico from './Ico.svelte';
  import Sheet from './Sheet.svelte';
  const close = () => (sheets.later = null);
</script>

<Sheet title={t('Enregistrer une réunion')} onclose={close}>
  <div class="later">
    <span><Ico name="mic" size={29} stroke={1.6} /></span>
    <p>{t('L’enregistrement arrive dans une prochaine version de l’app. Le texte sera écrit par le téléphone, et le son n’en sortira pas.')}</p>
  </div>
  <button type="button" class="bt big pri wide" onclick={close}>{t('Compris')}</button>
</Sheet>

<style>
  .later { display: grid; justify-items: center; gap: 14px; padding: 12px 34px 4px; text-align: center; font-size: 1.6rem; line-height: 1.45; color: var(--text-2); }
  .later span { display: grid; place-items: center; width: 62px; height: 62px; border-radius: 20px; background: var(--accent-soft); color: var(--accent-text); }
</style>
