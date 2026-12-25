<script lang="ts">
  // First launch, « Agent IA » step, when no agent is installed (#1309): what an agent is and
  // three ways forward. Nothing is downloaded or chosen without a click. Also at the top of
  // Settings › « Agent IA » (#1424), where there is nothing to continue: two ways.
  import { untrack } from 'svelte';
  import { openExternal } from '../api';
  import { resolveTierAgent } from '../agents';
  import { i18n, t } from '../i18n.svelte';
  import { downloadLabel, gb, isDownloading, useLocalModels, verdictText, type LocalModels } from '../localModels.svelte';
  import type { LocalModelStatus, Settings } from '../types';
  import Icon from './Icon.svelte';

  let {
    settings,
    detecting,
    ondetect,
    onuselocal,
    onundolocal,
    oncontinue,
    heading = 'h2',
    models,
  }: {
    settings: Settings;
    detecting: boolean;
    /** `false` when the detection failed. */
    ondetect: () => Promise<boolean>;
    /** The user picked `model` to write the summaries. */
    onuselocal: (model: string) => Promise<void>;
    /** The download that came with that choice is cancelled. */
    onundolocal: () => Promise<void>;
    oncontinue?: () => void;
    /** The level of the ways' titles, after the page's own. */
    heading?: 'h2' | 'h3';
    /** The models of the page, when it shows them elsewhere too. */
    models?: LocalModels;
  } = $props();

  const guide = $derived(
    i18n.lang === 'en'
      ? 'https://github.com/khairan-app/khairan#never-used-claude-code-or-codex'
      : 'https://github.com/khairan-app/khairan/blob/main/README.fr.md#jamais-utilisé-claude-code-ni-codex-',
  );
  let stillNone = $state(false);
  async function detectAgain() {
    stillNone = false;
    // Still shown after an answer: nothing was found.
    stillNone = await ondetect();
  }

  const local = untrack(() => models) ?? useLocalModels();
  const RANK: Record<string, number> = { best: 0, balanced: 1, fast: 2 };
  /**
   * The model being downloaded, else one already there, else the one of the settings (the
   * core's recommendation when none was picked), else that recommendation, as in Settings.
   */
  function suggest(s: LocalModelStatus) {
    const usable = s.models
      .filter((m) => m.verdict !== 'insufficient')
      .sort((a, b) => (RANK[a.size_class] ?? 3) - (RANK[b.size_class] ?? 3));
    const active = usable.find((m) => m.id === s.active);
    return (
      (isDownloading(s.download) ? s.models.find((m) => m.id === s.download?.model) : undefined) ??
      (active?.installed ? active : usable.find((m) => m.installed)) ??
      active ??
      usable.find((m) => m.id === s.recommended)
    );
  }
  const model = $derived(local.status ? suggest(local.status) : undefined);
  const download = $derived(model && local.status?.download?.model === model.id ? local.status.download : null);
  const chosen = $derived(
    resolveTierAgent(settings.agent.tiers.summary, settings.agent.provider) === 'local' &&
      (settings.agent.local_model || local.status?.active) === model?.id,
  );

  async function use() {
    if (!model) return;
    if (!model.installed && !(await local.download(model.id))) return;
    await onuselocal(model.id);
  }
  async function cancel() {
    if (model && (await local.remove(model.id))) await onundolocal();
  }
</script>

<p class="lead">{t('Khairan n’a trouvé aucun agent IA sur cet ordinateur.')}</p>
<p class="plain">{t('Un agent est un programme installé sur l’ordinateur (Claude Code, Codex…) et connecté à votre propre abonnement. Utiliser Claude ou ChatGPT dans le navigateur ne suffit pas.')}</p>

<section class="way">
  <svelte:element this={heading} class="title">{t('Installer un agent')}</svelte:element>
  <p class="small">{t('Le guide vous accompagne pas à pas. Revenez ensuite ici.')}</p>
  <div class="row acts">
    <a class="btn" href={guide} onclick={(e) => (e.preventDefault(), void openExternal(guide))}><Icon name="link" size={14} />{t('Ouvrir le guide')}</a>
    <button class="btn" onclick={detectAgain} disabled={detecting}><Icon name="refresh" size={14} />{t('Détecter à nouveau')}</button>
    <span class="small faint" role="status">{detecting ? t('Détection des agents installés…') : stillNone ? t('Toujours aucun agent.') : ''}</span>
  </div>
</section>

<section class="way">
  <svelte:element this={heading} class="title">{t('Utiliser l’IA locale')}</svelte:element>
  <p class="small">{t('Elle rédige les comptes rendus sur cet ordinateur, sans abonnement. Elle ne répond à aucune question et ne compare pas les comptes rendus avec votre code ou vos outils.')}</p>
  {#if !local.status}
    <p class="faint small">{t('Vérification…')}</p>
  {:else if !local.status.helper}
    <p class="small warnline">{t('Programme khairan-llm introuvable : réinstallez Khairan pour utiliser l’IA locale.')}</p>
  {:else if !model}
    <p class="small warnline">
      {t('Aucun modèle ne peut tourner sur cet ordinateur.')}
      {local.status.machine.cpu_supported
        ? t('Il faut au moins {n} Go de mémoire.', { n: Math.min(...local.status.models.map((m) => m.min_ram_gb)) })
        : t('Ce processeur ne peut pas le faire tourner (AVX2 nécessaire).')}
    </p>
  {:else}
    <p class="small model">
      <strong>{model.name}</strong>
      <span class="faint">{model.installed ? t('Téléchargé') : t('{size} Go à télécharger', { size: gb(model.size) })} · {t('{n} Go de mémoire', { n: model.min_ram_gb })}</span>
      <span class="faint">{verdictText(model, local.status)}</span>
    </p>
    {#if download && isDownloading(download)}
      <div class="row acts">
        <progress max={download.total} value={download.received} aria-label={t('Téléchargement de {name}', { name: model.name })}></progress>
        <span class="small tnum">{downloadLabel(download)}</span>
        <button class="btn sm ghost" onclick={cancel} disabled={download.state === 'verifying'}>{t('Annuler')}</button>
      </div>
    {:else if !(model.installed && chosen)}
      {#if download?.state === 'failed'}<p class="small warnline" role="alert">{download.error}</p>{/if}
      <div class="row acts">
        <button class="btn" onclick={use} disabled={local.busy === model.id}>
          {#if model.installed}{t('Utiliser pour les comptes rendus')}{:else}<Icon name="download" size={14} />{t('Télécharger et utiliser pour les comptes rendus')}{/if}
        </button>
      </div>
    {/if}
    <!-- Always there, so that what arrives in it is announced (issue #299). -->
    <div class="small" role="status">
      {#if download && isDownloading(download)}
        <p class="faint">{t('Le téléchargement continue si vous quittez cet écran. Suivez-le dans Réglages → Agent IA → IA locale.')}</p>
      {:else if model.installed && chosen}
        <p class="ok"><Icon name="check" size={13} stroke={2} />{t('L’IA locale rédigera vos comptes rendus.')}</p>
      {/if}
    </div>
  {/if}
</section>

{#if oncontinue}
  <section class="way">
    <svelte:element this={heading} class="title">{t('Continuer sans IA')}</svelte:element>
    <p class="small">{t('Les notes et la transcription fonctionnent. Vous pourrez configurer les comptes rendus plus tard dans Réglages → Agent IA.')}</p>
    <div class="row acts"><button class="btn" onclick={oncontinue}>{t('Continuer sans IA')}</button></div>
  </section>
{/if}

<style>
  .lead { color: var(--text); font-size: 14.5px; font-weight: 600; line-height: 1.6; }
  .plain { color: var(--text-2); line-height: 1.6; }
  .way { display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
  .way .title { margin: 0; font-size: 14.5px; }
  .way p { margin: 0; line-height: 1.5; }
  .acts { gap: 8px; flex-wrap: wrap; align-items: center; }
  a.btn { text-decoration: none; }
  .model { display: flex; flex-direction: column; gap: 2px; }
  .warnline { color: var(--warn); }
  .ok { display: flex; align-items: center; gap: 6px; color: var(--ok); }
</style>
