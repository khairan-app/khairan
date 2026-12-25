<script lang="ts">
  // Settings → AI agent → Local AI: the catalogue of local models (`agent/local-models.json`),
  // which ones this machine can run, download on demand (size shown first, progress, cancel,
  // checksum checked by the core), delete, and the one used for the summaries.
  import type { LocalModelEntry, Settings } from '../../lib/types';
  import Icon from '../../lib/components/Icon.svelte';
  import { locale, t, tk } from '../../lib/i18n.svelte';
  import { downloadLabel, gb, isDownloading, useLocalModels, verdictText, type LocalModels } from '../../lib/localModels.svelte';
  import { untrack } from 'svelte';

  // `models`: the ones of the page, when something else on it offers a model too (#1424).
  let { settings = $bindable(), models }: { settings: Settings; models?: LocalModels } = $props();
  const local = untrack(() => models) ?? useLocalModels();
  const status = $derived(local.status);
  const busy = $derived(local.busy);

  const CLASS: Record<string, string> = { fast: tk('Rapide'), balanced: tk('Équilibré'), best: tk('Meilleure qualité') };
  const active = $derived(settings.agent.local_model || status?.active || '');
  /** The model the core advises for this computer, shown first. */
  const advised = $derived(status?.models.find((m) => m.id === status.recommended));
  const others = $derived((status?.models ?? []).filter((m) => m !== advised));
  /** Families of the other models, in the catalogue's order: each one is shown, the user picks. */
  const families = $derived([...new Set(others.map((m) => m.family))]);
  /** Why this one: tested by Khairan when it is, and the memory is enough. */
  function why(e: LocalModelEntry) {
    const has = status?.machine.ram_gb;
    const memory = { n: e.min_ram_gb, m: has ?? 0 };
    if (e.quality?.passed)
      return has
        ? t('Testé par Khairan, et la mémoire suffit : il lui faut {n} Go, cet ordinateur en a {m}.', memory)
        : t('Testé par Khairan. Mémoire de cet ordinateur inconnue.');
    return has
      ? t('Il lui faut {n} Go de mémoire, cet ordinateur en a {m}.', memory)
      : t('Mémoire de cet ordinateur inconnue : c’est le modèle par défaut du catalogue.');
  }
  const decimal = (n: number) => n.toLocaleString(locale(), { maximumFractionDigits: 1 });
  const dl = $derived(status?.download ?? null);
  const downloading = (id: string) => dl?.model === id && isDownloading(dl);
  const machine = $derived.by(() => {
    const m = status?.machine;
    if (!m) return '';
    const ram = m.ram_gb ? t('{n} Go de mémoire', { n: m.ram_gb }) : t('mémoire inconnue');
    const chip = m.apple_silicon ? 'Apple Silicon (GPU)' : t('processeur, {n} cœurs', { n: m.cores });
    return `${ram}, ${chip}`;
  });
</script>

{#snippet model(e: LocalModelEntry)}
      <div class="model" class:sel={active === e.id} class:off={e.verdict === 'insufficient'} data-model={e.id}>
        <label class="pick">
          <input type="radio" name="local-model" value={e.id} checked={active === e.id} onchange={() => (settings.agent.local_model = e.id)} />
          <span class="grow">
            {#if e === advised}
              <span class="advice"><span class="badge accent">{t('Conseillé pour cet ordinateur')}</span> <span class="small">{why(e)}</span></span>
            {/if}
            <span class="row nm">
              <strong>{e.name}</strong>
              <span class="badge outline">{CLASS[e.size_class] ? t(CLASS[e.size_class]) : e.size_class}</span>
              {#if e.installed}<span class="badge ok">{t('Téléchargé')}</span>{/if}
            </span>
            <span class="faint small meta">
              {t('{size} Go à télécharger', { size: gb(e.size) })} · {t('{n} Go de mémoire', { n: e.min_ram_gb })} · {e.languages.join(', ').toUpperCase()} · {e.license} · {e.author}
            </span>
            <span class="faint small meta">
              {#if e.quality}
                {t('Note à l’essai : {s}/100 (compte rendu d’une réunion fictive de 45 min, en français, comparé au résultat attendu).', { s: decimal(e.quality.score) })}
                {e.quality.minutes == null ? t('Mesure : {on}.', { on: e.quality.measured_on }) : t('Mesure : {on}, compte rendu écrit en {m} min.', { on: e.quality.measured_on, m: decimal(e.quality.minutes) })}
                {#if !e.quality.passed}{t('sous le seuil')}{/if}
              {:else}{t('Khairan n’a pas encore testé ce modèle.')}{/if}
            </span>
            <span class="small meta" class:bad={e.verdict === 'insufficient'}>{status && verdictText(e, status)}</span>
          </span>
        </label>
        <div class="acts">
          {#if downloading(e.id) && dl}
            <span class="prog small tnum" role="status">
              {downloadLabel(dl)}
            </span>
            <progress max={dl.total} value={dl.received} aria-label={t('Téléchargement de {name}', { name: e.name })}></progress>
            <button class="btn sm ghost" onclick={() => local.remove(e.id)} disabled={dl.state === 'verifying'}>{t('Annuler')}</button>
          {:else if e.installed}
            <button class="btn sm ghost" onclick={() => local.remove(e.id)} disabled={busy === e.id} aria-label={t('Supprimer {name}', { name: e.name })}><Icon name="trash" size={13} />{t('Supprimer')}</button>
          {:else}
            <button class="btn sm" onclick={() => local.download(e.id)} disabled={busy === e.id || downloading(e.id)}>
              <Icon name="download" size={13} />{t('Télécharger ({size} Go)', { size: gb(e.size) })}
            </button>
          {/if}
        </div>
        {#if dl && dl.model === e.id && dl.state === 'failed'}<p class="warnline small" role="alert">{dl.error}</p>{/if}
      </div>
{/snippet}

<h2 class="group-title" id="local-ai">{t('IA locale (comptes rendus)')}</h2>
<div class="card-group" data-section="local-models">
  <p class="lead small">
    {t('Un modèle qui tourne sur cet ordinateur rédige les comptes rendus, sans connexion ni abonnement : rien ne sort de l’ordinateur. Il ne répond à aucune question, ne compare pas les comptes rendus avec le code et ne vérifie pas les actions : ces usages restent à votre agent IA.')}
  </p>
  <p class="faint small">
    {t('Pour l’utiliser : choisissez « IA locale » comme agent par défaut, ou pour l’usage « Compte rendu » dans Modèles et réflexion. Rien n’est téléchargé tant que vous ne le demandez pas.')}
  </p>
  {#if status}
    <p class="small muted" data-machine><Icon name="info" size={13} /> {t('Cet ordinateur : {m}.', { m: machine })}</p>
    {#if status.catalog_overridden}
      <p class="warnline small" role="status"><Icon name="warn" size={13} />{t('Catalogue des modèles remplacé par agent/local-models.json du dossier des données : vérifiez d’où viennent ces modèles.')}</p>
    {/if}
    {#if !status.helper}
      <p class="warnline small" role="status"><Icon name="warn" size={13} />{t('Programme khairan-llm introuvable : réinstallez Khairan pour utiliser l’IA locale.')}</p>
    {/if}
    <div class="models" role="radiogroup" aria-label={t('Modèle local utilisé')}>
      {#if advised}
        {@render model(advised)}
        {#if others.length}<h3 class="family small">{t('Autres modèles')}</h3>{/if}
      {/if}
      {#each families as family (family)}
        {#if !advised}
          <h3 class="family small" data-family={family}>{family || t('Autres modèles')}</h3>
        {:else if family}
          <h4 class="family small sub" data-family={family}>{family}</h4>
        {/if}
        {#each others.filter((m) => m.family === family) as e (e.id)}
          {@render model(e)}
        {/each}
      {/each}
    </div>
  {:else}
    <p class="faint small">{t('Vérification…')}</p>
  {/if}
</div>

<style>
  .group-title { margin: 28px 0 8px 4px; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); letter-spacing: 0.01em; }
  .card-group { background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); padding: 14px 16px 16px; display: flex; flex-direction: column; gap: 10px; }
  .lead { line-height: 1.5; color: var(--text-2); }
  .models { display: flex; flex-direction: column; gap: 6px; }
  .family { margin: 6px 0 0; font-weight: 600; color: var(--text-2); }
  .sub { font-weight: 500; }
  .advice { display: flex; flex-wrap: wrap; gap: 4px 8px; align-items: center; margin-bottom: 4px; }
  .model { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 8px 12px; align-items: center; padding: 10px 12px; border: 1px solid var(--line); border-radius: 10px; }
  .model.sel { background: var(--accent-soft); border-color: var(--accent-line); }
  .model.off { opacity: 0.75; }
  .model > .warnline { grid-column: 1 / -1; margin: 0; }
  .pick { display: flex; align-items: flex-start; gap: 10px; min-width: 0; }
  .pick input { margin-top: 3px; }
  .nm { gap: 8px; flex-wrap: wrap; }
  .meta { display: block; margin-top: 2px; }
  .bad { color: var(--warn); }
  .acts { display: flex; align-items: center; gap: 8px; }
  .acts progress { width: 90px; }
  .prog { min-width: 3.5em; text-align: right; }
  .warnline { display: flex; gap: 6px; align-items: flex-start; color: var(--warn); }
</style>
