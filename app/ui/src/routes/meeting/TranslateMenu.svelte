<script lang="ts">
  // « Traduire… » (#1028): writes the current summary, or the transcript, in another language, on
  // request only. A transcript says first how much it sends.
  import AgentGate from '../../lib/components/AgentGate.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';
  import { api } from '../../lib/api';
  import { agentName } from '../../lib/agents';
  import { t, tn } from '../../lib/i18n.svelte';
  import { languageName, SPOKEN_LANGUAGES } from '../../lib/languages';
  import { confirmDialog, toastError } from '../../lib/ui.svelte';
  import type { ReportTranslations, TranscriptTranslations } from '../../lib/types';

  let { meetingId, translations, transcript, reload, onshow }: {
    meetingId: string;
    translations?: ReportTranslations;
    /** The transcript's translations: the menu then translates the transcript. */
    transcript?: TranscriptTranslations;
    reload: () => Promise<void>;
    /** Shows a transcript already translated whole. */
    onshow?: (language: string) => void;
  } = $props();

  const state = $derived(transcript ?? translations);
  const writing = $derived(!!state?.job && !state.job.error);
  const reason = $derived(state?.unavailable ?? (writing ? t('Une traduction est déjà en cours.') : null));

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
      await reload();
    } catch (e) {
      toastError(e);
    }
  }
  const translate = (language: string) => run(() => api.translateReport(meetingId, language));

  async function translateTranscript(language: string) {
    try {
      const plan = await api.transcriptTranslationPlan(meetingId, language);
      const local = plan.agent === 'local';
      const agent = agentName(plan.agent);
      const message = [
        tn(plan.sentences, '{n} phrase à traduire.', '{n} phrases à traduire.'),
        local
          ? tn(plan.requests, '{n} demande à l’IA locale. Le texte reste sur cet ordinateur, et cela peut être long.', '{n} demandes à l’IA locale. Le texte reste sur cet ordinateur, et cela peut être long.')
          : tn(plan.requests, '{n} demande envoyée à {agent}. Elle compte dans votre abonnement.', '{n} demandes envoyées à {agent}. Elles comptent dans votre abonnement.', { agent }),
        t('Les apartés ne sont pas envoyés.'),
      ].join(' ');
      const title = t('Traduire la transcription : {language}', { language: languageName(language) });
      if (!(await confirmDialog({ title, message, confirm: t('Traduire') }))) return;
      await run(() => api.translateTranscript(meetingId, language));
    } catch (e) {
      toastError(e);
    }
  }

  function transcriptItem(code: string, x: TranscriptTranslations): MenuItem {
    const done = x.list.find((l) => l.language === code)?.done ?? 0;
    const whole = done >= x.total;
    return {
      label: languageName(code),
      key: code,
      hint: whole ? t('déjà traduite') : done ? t('{done} sur {total}', { done, total: x.total }) : undefined,
      action: () => (whole ? onshow?.(code) : translateTranscript(code)),
    };
  }
  const items: MenuItem[] = $derived(
    transcript
      ? SPOKEN_LANGUAGES.map(([code]) => transcriptItem(code, transcript))
      : SPOKEN_LANGUAGES.filter(([code]) => code !== translations?.source_language).map(([code]) => ({
          label: languageName(code),
          key: code,
          hint: translations?.list.some((x) => x.language === code) ? t('à remplacer') : undefined,
          action: () => translate(code),
        })),
  );
</script>

{#if state}
  {#if reason}
    <span class="refused" class:transcript>
      <AgentGate align={transcript ? 'start' : 'end'} {reason}>
        {#snippet children()}
          <button class="btn sm" disabled>{t('Traduire…')}</button>
        {/snippet}
      </AgentGate>
    </span>
  {:else}
    <span class="translate"><Menu label={t('Traduire…')} {items} bordered /></span>
  {/if}
{/if}

<style>
  .refused { display: contents; }
  /* The transcript's panel is narrow and the button sits anywhere in its toolbar: the reason goes
     under the toolbar, from its left edge, or the panel would cut it. */
  .transcript :global(.gate) { position: static; }
  .transcript :global(.tip) { left: 0; right: auto; top: 100%; bottom: auto; max-width: min(300px, 100%); }
  /* The list opens downwards: its chevron says so. */
  .translate :global(button[aria-haspopup] svg) { transform: rotate(90deg); }
</style>
