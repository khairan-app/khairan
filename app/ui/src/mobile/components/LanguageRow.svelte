<script lang="ts">
  // The line « Langue » of a meeting to record, or being recorded: nothing on a phone that offers no choice.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { languageName } from '../../lib/languages';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import { fetchTextLanguage } from '../native';
  import { readTextLanguages, written } from '../textLanguage.svelte';
  import Row from './Row.svelte';

  let { value, started = false, onchoose }: { value: string; /** The meeting is being recorded. */ started?: boolean; onchoose: (code: string) => void } = $props();
  const here = $derived(written.languages.find((l) => l.code === value));
  let fetching = $state<string | null>(null);
  onMount(() => void readTextLanguages());
  async function choose() {
    const codes = written.languages.map((l) => l.code);
    if (!codes.includes(value)) codes.push(value);
    const options = codes.map((c) => ({ value: c, label: languageName(c) })).sort((a, b) => a.label.localeCompare(b.label));
    const v = await selectDialog({ title: t('Langue de la réunion'), label: t('Langue'), value, options });
    if (v !== null) onchoose(v);
  }
  async function fetchIt(code: string) {
    fetching = code;
    try {
      await fetchTextLanguage(code);
      await readTextLanguages();
    } catch {
      toastError(t('La langue n’est pas arrivée. Vérifiez la connexion.'));
    } finally {
      fetching = null;
    }
  }
</script>

{#if written.choosable}
  <Row icon="globe" label={t('Langue')} value={languageName(value)} more onclick={() => void choose()} />
  {#if !here}
    <p class="note">{t('Ce téléphone ne sait pas écrire cette langue. Choisissez-en une autre.')}</p>
  {:else if !here.ready}
    <div class="note">
      <p>{t('Ce téléphone n’a pas encore cette langue. La télécharger demande une connexion.')}</p>
      <button type="button" class="bt sm tap" disabled={fetching !== null} onclick={() => void fetchIt(value)}>{fetching === value ? t('Téléchargement…') : t('Télécharger la langue')}</button>
    </div>
  {/if}
  {#if started}<p class="note">{t('Après un changement, tout le texte est réécrit à la fin de la réunion.')}</p>{/if}
{/if}

<style>
  .note { padding: 2px 15px 12px; font-size: 1.45rem; line-height: 1.42; color: var(--text-2); }
  .note p { margin-bottom: 9px; }
</style>
