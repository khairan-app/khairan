<script lang="ts">
  // « Traduire… » (#1028): writes the current summary in another language, on request only.
  import AgentGate from '../../lib/components/AgentGate.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { languageName, SPOKEN_LANGUAGES } from '../../lib/languages';
  import { toastError } from '../../lib/ui.svelte';
  import type { ReportTranslations } from '../../lib/types';

  let { meetingId, translations, reload }: {
    meetingId: string;
    translations: ReportTranslations | undefined;
    reload: () => Promise<void>;
  } = $props();

  const writing = $derived(!!translations?.job && !translations.job.error);
  const reason = $derived(translations?.unavailable ?? (writing ? t('Une traduction est déjà en cours.') : null));

  async function translate(language: string) {
    try {
      await api.translateReport(meetingId, language);
      await reload();
    } catch (e) {
      toastError(e);
    }
  }
  const items: MenuItem[] = $derived(
    SPOKEN_LANGUAGES.filter(([code]) => code !== translations?.source_language).map(([code]) => ({
      label: languageName(code),
      key: code,
      hint: translations?.list.some((x) => x.language === code) ? t('à remplacer') : undefined,
      action: () => translate(code),
    })),
  );
</script>

{#if translations}
  {#if reason}
    <AgentGate align="end" {reason}>
      {#snippet children()}
        <button class="btn sm" disabled>{t('Traduire…')}</button>
      {/snippet}
    </AgentGate>
  {:else}
    <span class="translate"><Menu label={t('Traduire…')} {items} bordered /></span>
  {/if}
{/if}

<style>
  /* The list opens downwards: its chevron says so. */
  .translate :global(button[aria-haspopup] svg) { transform: rotate(90deg); }
</style>
