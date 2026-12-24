<script lang="ts">
  // Under the report's toolbar (#1028): the choice between the original and its translations, and
  // what is happening to them.
  import Icon from '../../lib/components/Icon.svelte';
  import { api } from '../../lib/api';
  import { agentName } from '../../lib/agents';
  import { cap, shortDate, time } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { languageName } from '../../lib/languages';
  import { confirmDialog, toastError } from '../../lib/ui.svelte';
  import type { Translation } from '../../lib/translation.svelte';
  import type { ReportTranslations } from '../../lib/types';

  let { meetingId, translation, translations, readOnly, reload }: {
    meetingId: string;
    translation: Translation;
    translations: ReportTranslations | undefined;
    readOnly: boolean;
    reload: () => Promise<void>;
  } = $props();

  const list = $derived(translations?.list ?? []);
  const shown = $derived(list.find((x) => x.language === translation.shown));
  const job = $derived(translations?.job);

  async function run(action: () => Promise<unknown>) {
    try {
      await action();
      await reload();
    } catch (e) {
      toastError(e);
    }
  }
  async function remove(language: string) {
    if (!(await confirmDialog({
      title: t('Supprimer la traduction ?'),
      message: t('La traduction ({language}) est supprimée. Le compte rendu ne change pas.', { language: languageName(language) }),
      confirm: t('Supprimer'),
      danger: true,
    }))) return;
    await run(() => api.deleteReportTranslation(meetingId, language));
  }
  const waiting = $derived.by(() => {
    if (!job || job.error !== undefined) return '';
    const language = languageName(job.language);
    if (job.waiting_local) return t('Traduction en attente : {language}. L’IA locale reprend après la réunion.', { language });
    if (job.quota_agent && job.quota_until) {
      return t('Quota de {agent} épuisé : la traduction ({language}) reprendra le {date} à {time}.', {
        agent: job.quota_agent, language, date: shortDate(job.quota_until), time: time(job.quota_until),
      });
    }
    return t('Traduction en cours : {language}.', { language });
  });
</script>

{#if list.length}
  <div class="choice">
    <div class="seg-ctl" role="group" aria-label={t('Langue du compte rendu')}>
      <button type="button" aria-pressed={!translation.picked} onclick={() => translation.show(null)}>{t('Original')}</button>
      {#each list as x (x.language)}
        <button type="button" aria-pressed={translation.picked === x.language} onclick={() => translation.show(x.language)}>{languageName(x.language)}</button>
      {/each}
    </div>
    {#if shown}
      <p class="faint small grow">{t('Traduction par {agent}, le {date} à {time}.', { agent: agentName(shown.agent), date: shortDate(shown.created_at), time: time(shown.created_at) })}</p>
      {#if !readOnly}
        <button class="btn sm ghost" onclick={() => remove(shown.language)}><Icon name="trash" size={14} />{t('Supprimer la traduction')}</button>
      {/if}
    {/if}
  </div>
{/if}

{#if shown?.outdated}
  <div class="line warn">
    <Icon name="warn" size={15} />
    <p class="grow small">{t('Traduction d’une version précédente')}</p>
    {#if !readOnly && !translations?.unavailable && (!job || job.error !== undefined)}
      <button class="btn sm" onclick={() => run(() => api.translateReport(meetingId, shown.language))}>{t('Traduire à nouveau')}</button>
    {/if}
  </div>
{/if}

<!-- In the page as long as there is a summary, so that its text is announced. -->
<div role={translations ? 'status' : undefined}>
  {#if waiting}
    <div class="line busy">
      <span class="spin" aria-hidden="true"></span>
      <p class="grow small">{waiting} {t('Le compte rendu reste lisible en attendant.')}</p>
      {#if !readOnly}<button class="btn sm" onclick={() => run(() => api.cancelReportTranslation(meetingId))}>{t('Annuler')}</button>{/if}
    </div>
  {/if}
</div>

{#if job?.error !== undefined}
  <div class="line failed" role="alert">
    <Icon name="warn" size={15} />
    <div class="grow">
      <p class="small"><strong>{t('La traduction a échoué : {language}.', { language: languageName(job.language) })}</strong></p>
      <!-- The core's reasons start with a small letter. -->
      {#if job.error}<p class="small why">{cap(job.error)}</p>{/if}
    </div>
    {#if !readOnly}
      {#if !translations?.unavailable}
        <button class="btn sm" onclick={() => run(() => api.translateReport(meetingId, job.language))}>{t('Réessayer')}</button>
      {/if}
      <button class="btn sm icon ghost" onclick={() => run(() => api.cancelReportTranslation(meetingId))} title={t('Fermer')} aria-label={t('Fermer')}><Icon name="x" size={14} /></button>
    {/if}
  </div>
{/if}

<style>
  .choice { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 10px; margin: -10px 0 18px; }
  .choice .seg-ctl { flex-wrap: wrap; }
  .choice p { margin: 0; min-width: 12em; }
  .line { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 10px 12px; margin: -6px 0 18px; border-radius: var(--radius); }
  .line p { margin: 0; color: var(--text); }
  .line .grow { min-width: 0; flex: 1 1 8em; }
  .warn { background: var(--warn-soft); color: var(--warn-text); }
  .busy { background: var(--accent-soft); color: var(--text); }
  .failed { background: var(--err-soft); color: var(--err-text); align-items: flex-start; }
  .why { white-space: pre-wrap; overflow-wrap: anywhere; }
  .spin { width: 12px; height: 12px; border: 1.5px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
