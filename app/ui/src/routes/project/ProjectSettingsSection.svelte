<script lang="ts">
  // What the project restricts for its meetings. The saves stay in `ProjectDetail`, in order.
  import type { AgentInfo, AgentTier, AgentTiers, Connector, ProjectDetail, ProjectSettings, Repo } from '../../lib/types';
  import { agentName } from '../../lib/agents';
  import { t, tk } from '../../lib/i18n.svelte';
  import DiskReadWarning from '../../lib/components/DiskReadWarning.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let {
    id,
    project,
    repos,
    connectors,
    detectedAgents,
    agentsList,
    globalRetention,
    retentionChoices,
    projectTiers,
    effortsOf,
    setTier,
    latest,
    saveSettings,
    saveCheck,
    unlinkSeries,
  }: {
    id: number;
    project: ProjectDetail;
    repos: Repo[];
    connectors: Connector[];
    detectedAgents: AgentInfo[];
    agentsList: AgentInfo[];
    globalRetention: number | null;
    retentionChoices: number[];
    projectTiers: () => AgentTiers;
    effortsOf: (tier: AgentTier) => string[];
    setTier: (use: keyof AgentTiers, patch: Partial<AgentTier>) => void;
    latest: () => ProjectSettings;
    saveSettings: (patch: Partial<ProjectSettings>) => void;
    saveCheck: (e: Event, patch: Partial<ProjectSettings>, on: (s: ProjectSettings) => boolean) => void;
    unlinkSeries: (series: string) => void;
  } = $props();

  const USES = [
    { id: 'search', label: tk('Recherches et vérification du code') },
    { id: 'summary', label: tk('Compte rendu') },
    { id: 'quick', label: tk('Notes et récapitulatifs') },
  ] as const;

  function toggleIn<T>(list: T[] | null | undefined, all: T[], item: T, on: boolean): T[] {
    const cur = list ?? all;
    return on ? [...new Set([...cur, item])] : cur.filter((x) => x !== item);
  }
</script>

<div class="ctx">
  <p class="faint small">{t('Ces réglages restreignent ceux de Khairan pour les réunions du projet : ils n’ajoutent jamais un dépôt, un connecteur ni une durée de conservation.')}</p>

  <span class="lbl">{t('Dossiers lisibles')}</span>
  <label class="check small"><input type="radio" name="prepos-{id}" checked={project.repo_ids == null} onchange={(e) => saveCheck(e, { repoIds: null }, (s) => s.repoIds == null)} /> {t('Tous ceux cochés dans les réglages')}</label>
  <label class="check small"><input type="radio" name="prepos-{id}" checked={project.repo_ids != null} onchange={(e) => saveCheck(e, { repoIds: repos.map((r) => r.id) }, (s) => s.repoIds != null)} /> {t('Seulement ceux-ci :')}</label>
  {#if project.repo_ids != null}
    <div class="picks">
      {#each repos as r (r.id)}
        <label class="check small"><input type="checkbox" checked={project.repo_ids.includes(r.id)} onchange={(e) => saveCheck(e, { repoIds: toggleIn(latest().repoIds, repos.map((x) => x.id), r.id, e.currentTarget.checked) }, (s) => !!s.repoIds?.includes(r.id))} /> {r.label || r.path}</label>
      {:else}
        <p class="faint small">{t('Aucun dépôt coché dans les réglages.')}</p>
      {/each}
    </div>
  {/if}

  <span class="lbl">{t('Connecteurs')}</span>
  <label class="check small"><input type="radio" name="pconn-{id}" checked={project.connectors == null} onchange={(e) => saveCheck(e, { connectors: null }, (s) => s.connectors == null)} /> {t('Tous ceux cochés dans les réglages')}</label>
  <label class="check small"><input type="radio" name="pconn-{id}" checked={project.connectors != null} onchange={(e) => saveCheck(e, { connectors: connectors.map((c) => c.name) }, (s) => s.connectors != null)} /> {t('Seulement ceux-ci :')}</label>
  {#if project.connectors != null}
    <div class="picks">
      {#each connectors as c (c.id)}
        <label class="check small"><input type="checkbox" checked={project.connectors.includes(c.name)} onchange={(e) => saveCheck(e, { connectors: toggleIn(latest().connectors, connectors.map((x) => x.name), c.name, e.currentTarget.checked) }, (s) => !!s.connectors?.includes(c.name))} /> {c.name}</label>
      {:else}
        <p class="faint small">{t('Aucun connecteur coché dans les réglages.')}</p>
      {/each}
    </div>
  {/if}

  <span class="lbl">{t('Agent IA')}</span>
  <p class="faint small">{t('Par usage, pour les réunions du projet. Vide : comme les réglages. Un connecteur reste désactivé si l’agent choisi ne sait pas bloquer ses outils d’écriture.')}</p>
  <div class="tiers">
    {#each USES as u (u.id)}
      {@const tier = projectTiers()[u.id]}
      <span class="small">{t(u.label)}</span>
      <select class="input" value={tier.agent} onchange={(e) => setTier(u.id, { agent: e.currentTarget.value })} aria-label={t('Agent : {use}', { use: t(u.label) })}>
        <option value="">{t('Comme les réglages')}</option>
        {#each agentsList as a (a.id)}<option value={a.id}>{agentName(a.id, agentsList)}</option>{/each}
        {#if tier.agent && !agentsList.some((a) => a.id === tier.agent)}<option value={tier.agent}>{tier.agent}</option>{/if}
      </select>
      <input class="input" value={tier.model} placeholder={t('Modèle (comme les réglages)')} onchange={(e) => setTier(u.id, { model: e.currentTarget.value.trim() })} aria-label={t('Modèle : {use}', { use: t(u.label) })} />
      <select class="input" value={tier.effort} onchange={(e) => setTier(u.id, { effort: e.currentTarget.value })} aria-label={t('Réflexion : {use}', { use: t(u.label) })} disabled={!effortsOf(tier).length && !tier.effort}>
        <option value="">{t('Réflexion (comme les réglages)')}</option>
        {#each effortsOf(tier) as ef (ef)}<option value={ef}>{ef}</option>{/each}
        {#if tier.effort && !effortsOf(tier).includes(tier.effort)}<option value={tier.effort}>{tier.effort}</option>{/if}
      </select>
      <div class="twarn"><DiskReadWarning agent={tier.agent} agents={detectedAgents} /></div>
    {/each}
  </div>

  <label class="lbl" for="pcorr-{id}">{t('Vérification avec le code et les outils')}</label>
  <select id="pcorr-{id}" class="input tpl" value={project.correlation ?? ''} onchange={(e) => saveSettings({ correlation: (e.currentTarget.value || null) as ProjectSettings['correlation'] })}>
    <option value="">{t('Comme la réunion (réglages au démarrage)')}</option>
    <option value="off">{t('Désactivée')}</option>
    <option value="on_demand">{t('À la demande')}</option>
    <option value="auto">{t('Automatique')}</option>
  </select>

  <label class="lbl" for="pret-{id}">{t('Conservation des transcriptions')}</label>
  <select id="pret-{id}" class="input tpl" value={project.retention_days ? String(project.retention_days) : ''} onchange={(e) => saveSettings({ retentionDays: e.currentTarget.value ? Number(e.currentTarget.value) : null })}>
    <option value="">{globalRetention ? t('Comme les réglages ({n} jours)', { n: globalRetention }) : t('Comme les réglages (sans limite)')}</option>
    {#each retentionChoices as d (d)}<option value={String(d)}>{globalRetention && d > globalRetention ? t('{n} jours (limite des réglages : {m} jours)', { n: d, m: globalRetention }) : t('{n} jours', { n: d })}</option>{/each}
  </select>

  <span class="lbl">{t('Séries du calendrier')}</span>
  {#if project.series?.length}
    <ul class="files">
      {#each project.series as s (s.series)}
        <li>
          <Icon name="refresh" size={14} />
          <span class="grow ellipsis">{s.title || s.series}</span>
          <button class="btn ghost sm icon" onclick={() => unlinkSeries(s.series)} title={t('Détacher cette série')} aria-label={t('Détacher la série « {title} » du projet', { title: s.title || s.series })}><Icon name="x" size={13} /></button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="faint small">{t('Aucune. Depuis une réunion issue d’un événement récurrent du calendrier, « Rattacher toute la série » y fait entrer toutes ses occurrences.')}</p>
  {/if}

  <label class="check conf"><input type="checkbox" checked={!!project.confidential} onchange={(e) => saveCheck(e, { confidential: e.currentTarget.checked }, (s) => s.confidential)} /> {t('Projet confidentiel')}</label>
  <p class="faint small">{project.confidential ? t('Les réunions du projet sont confidentielles : aucun appel à une IA qui quitte l’ordinateur (un compte rendu par l’IA locale seulement). Si vous décochez, celles qui existent le restent.') : t('Aucun appel à une IA qui quitte l’ordinateur pour les réunions du projet (un compte rendu par l’IA locale seulement), et elles sont exclues des questions sur l’historique et de khairan mcp.')}</p>
</div>

<style>
  .check { margin-top: 8px; padding: 8px 10px; border-radius: 8px; background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: var(--fs-meta); }
  .ctx { display: flex; flex-direction: column; gap: 8px; max-width: 720px; container: ctx / inline-size; }
  .lbl { font-weight: 600; font-size: var(--fs-ui); margin-top: 6px; }
  .ctx > .lbl:first-child { margin-top: 0; }
  .files { list-style: none; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius-lg, 10px); background: var(--surface); }
  .files li { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 10px; border-top: 1px solid var(--line); color: var(--text-2); }
  .files li:first-child { border-top: 0; }
  .files li .grow { color: var(--text); }
  .tpl { max-width: 360px; }
  .picks { display: flex; flex-direction: column; gap: 4px; padding-left: 22px; }
  .tiers { display: grid; grid-template-columns: max-content 1fr 1fr 1fr; gap: 6px 8px; align-items: center; }
  .tiers .input { height: 30px; font-size: 12.5px; min-width: 0; }
  .twarn { grid-column: 1 / -1; }
  .twarn:not(:has(p)) { position: absolute; }
  /* Narrow panel: each use is a small group, its name then its choices under it. */
  @container ctx (max-width: 500px) {
    .tiers { grid-template-columns: minmax(0, 1fr); }
    .tiers > span { margin-top: 8px; font-weight: 600; }
    .tiers > span:first-child { margin-top: 0; }
  }
</style>
