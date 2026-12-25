<script lang="ts">
  // The base context, reference documents, summary format and language. The text, the guide's
  // answers and the saves stay in `ProjectDetail`: they survive a change of tab.
  import type { ProjectDetail, ProjectFile, ReportTemplate } from '../../lib/types';
  import { SPOKEN_LANGUAGES, cannotRetranscribe, languageName, unlistedLanguage } from '../../lib/languages';
  import { isLinux, isWindows } from '../../lib/platform';
  import { t, tk } from '../../lib/i18n.svelte';
  import { isUnknownFormat } from '../../lib/reportFormats';
  import Icon from '../../lib/components/Icon.svelte';
  import { GUIDE } from './guide';

  let {
    id,
    project,
    contextText = $bindable(),
    guide,
    guideOpen = $bindable(),
    noContext,
    templates,
    templateName,
    uploading,
    contextInput,
    save,
    applyGuide,
    onclosequestions,
    addFiles,
    removeFile,
  }: {
    id: number;
    project: ProjectDetail;
    contextText: string;
    guide: Record<string, string>;
    guideOpen: boolean;
    noContext: boolean;
    templates: ReportTemplate[];
    templateName: (tid: string | null) => string;
    uploading: number;
    contextInput: () => void;
    save: (patch?: { template?: string | null; language?: string | null }) => void;
    applyGuide: () => void;
    onclosequestions: () => void;
    addFiles: (list: FileList | null) => Promise<void>;
    removeFile: (f: ProjectFile) => void;
  } = $props();

  const ACCEPT = '.pdf,.xlsx,.xlsm,.xls,.ods,.csv,.tsv,.docx,.doc,.rtf,.odt,.html,.htm,.md,.markdown,.txt,.json,.yaml,.yml,.xml,.log';
  const KIND_LABEL: Record<string, string> = { pdf: 'PDF', tableur: tk('Tableur'), csv: 'CSV', document: tk('Document'), texte: tk('Texte') };

  const showGuide = $derived(guideOpen || noContext);
  const guideFilled = $derived(GUIDE.some((g) => guide[g.key]?.trim()));
  const overLimit = $derived(project.doc_chars > project.doc_limit);
  const size = (n: number) =>
    n < 1024 ? t('{n} o', { n }) : n < 1048576 ? t('{n} Ko', { n: Math.round(n / 1024) }) : t('{n} Mo', { n: (n / 1048576).toFixed(1) });

  let fileInput: HTMLInputElement | undefined = $state();
  async function picked(input: HTMLInputElement) {
    await addFiles(input.files);
    // The same file can be picked again.
    input.value = '';
  }
</script>

<div class="ctx">
  {#if showGuide}
    <section class="guide" aria-label={t('Questions pour démarrer')}>
      <p class="ptitle"><Icon name="note" size={13} />{t('Préparer le contexte de base')}</p>
      <p class="small faint">{t('Quelques questions pour bien démarrer : l’IA s’en sert pour chaque compte rendu du projet. Répondez à celles qui comptent, laissez les autres vides.')}</p>
      {#each GUIDE as g (g.key)}
        <label class="gq">
          <span class="small">{t(g.question)}</span>
          <textarea class="input" rows="2" bind:value={guide[g.key]} placeholder={t(g.placeholder)} aria-label={t(g.label)}></textarea>
        </label>
      {/each}
      <div class="row pacts">
        <button class="btn sm primary" onclick={applyGuide} disabled={!guideFilled}>{t('Ajouter au contexte')}</button>
        {#if guideOpen}<button class="btn sm ghost" onclick={onclosequestions}>{t('Annuler')}</button>{/if}
      </div>
    </section>
  {/if}
  <div class="row docs-h">
    <label class="lbl" for="pctx-{id}">{t('Contexte de base')}</label>
    {#if !showGuide}<button class="btn ghost sm" onclick={() => (guideOpen = true)}><Icon name="plus" size={12} />{t('Compléter avec les questions')}</button>{/if}
  </div>
  <p class="faint small">{t('Repris pour chaque réunion du projet. Le contexte d’une réunion l’emporte en cas de contradiction.')}</p>
  <textarea
    id="pctx-{id}"
    class="input"
    rows="6"
    bind:value={contextText}
    oninput={contextInput}
    onblur={() => save()}
    placeholder={t('Objectif, vocabulaire, chiffres et règles à surveiller… Ex. « Refonte Nova : mise en production fin mars, TVA belge à 21 % ».')}
  ></textarea>

  <div class="row docs-h">
    <span class="lbl">{t('Documents de référence')}</span>
    <span class="faint small">{t('Lus par l’IA pour chaque compte rendu du projet.')}</span>
  </div>
  {#if project.files.length}
    <ul class="files">
      {#each project.files as f (f.id)}
        <li>
          <Icon name="file" size={14} />
          <span class="grow ellipsis" title={f.name}>{f.name}</span>
          <span class="badge outline">{KIND_LABEL[f.kind] ? t(KIND_LABEL[f.kind]) : f.kind}</span>
          <span class="faint small tnum">{size(f.size)}</span>
          {#if f.truncated}<span class="badge warn" title={t('Document long : seul le début est lu par l’IA')}>{t('extrait')}</span>{/if}
          <button class="btn ghost sm icon" onclick={() => removeFile(f)} title={t('Retirer ce document')} aria-label={t('Retirer {name}', { name: f.name })}><Icon name="x" size={13} /></button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if overLimit}
    <p class="warnline small" role="status"><Icon name="warn" size={13} />{t('Les documents dépassent ce que l’IA lit pour chaque compte rendu : les derniers seront laissés de côté. Retirez ceux qui ne servent plus.')}</p>
  {/if}
  <div class="row">
    <button class="btn sm" onclick={() => fileInput?.click()} disabled={uploading > 0}>
      {#if uploading}<span class="spin" aria-hidden="true"></span>{t('Lecture…')}{:else}<Icon name="paperclip" size={14} />{t('Ajouter des documents')}{/if}
    </button>
    <input bind:this={fileInput} type="file" multiple accept={ACCEPT} hidden onchange={(e) => picked(e.currentTarget)} />
  </div>

  <label class="lbl" for="ptpl-{id}">{t('Format du compte rendu')}</label>
  <select id="ptpl-{id}" class="input tpl" value={project.template ?? ''} onchange={(e) => save({ template: e.currentTarget.value || null })}>
    <option value="">{t('Par défaut ({name})', { name: templateName(null) })}</option>
    <optgroup label={t('Formats prédéfinis')}>
      {#each templates.filter((x) => x.builtin) as tpl (tpl.id)}<option value={tpl.id}>{tpl.name}</option>{/each}
    </optgroup>
    {#if templates.some((x) => !x.builtin)}
      <optgroup label={t('Mes formats')}>
        {#each templates.filter((x) => !x.builtin) as tpl (tpl.id)}<option value={tpl.id}>{tpl.name}</option>{/each}
      </optgroup>
    {/if}
    {#if isUnknownFormat(project.template, templates)}<option value={project.template}>{t('Format absent de cet ordinateur')}</option>{/if}
  </select>
  <p class="faint small">
    {t('Utilisé pour les réunions du projet qui n’ont pas de format choisi.')}
    {#if isUnknownFormat(project.template, templates)}{t('Un compte rendu écrit sur cet ordinateur suit le format « Standard ».')}{/if}
  </p>

  <label class="lbl" for="plang-{id}">{t('Langue des réunions')}</label>
  <select id="plang-{id}" class="input tpl" value={project.language ?? ''} onchange={(e) => save({ language: e.currentTarget.value || null })}>
    <option value="">{t('Celle des réglages')}</option>
    {#each SPOKEN_LANGUAGES as [code, label] (code)}<option value={code}>{t(label)}</option>{/each}
    {#if unlistedLanguage(project.language, SPOKEN_LANGUAGES)}<option value={project.language}>{languageName(project.language!)}</option>{/if}
  </select>
  <p class="faint small">{t('Transcription en direct, retranscription de fin de réunion et compte rendu. S’applique aussi aux comptes rendus régénérés.')}</p>
  {#if cannotRetranscribe(project.language, isLinux || isWindows)}<p class="faint small">{isWindows ? t('Sous Windows, la retranscription de fin de réunion ne se fait qu’en français, anglais, espagnol ou allemand : dans cette langue, la réunion garde la transcription du direct.') : t('Sous Linux, la retranscription de fin de réunion ne se fait qu’en français, anglais, espagnol ou allemand : dans cette langue, la réunion garde la transcription du direct.')}</p>{/if}
</div>

<style>
  .ctx { display: flex; flex-direction: column; gap: 8px; max-width: 720px; container: ctx / inline-size; }
  .lbl { font-weight: 600; font-size: var(--fs-ui); margin-top: 6px; }
  .ctx > .lbl:first-child { margin-top: 0; }
  textarea { resize: vertical; min-height: 96px; line-height: 1.5; font: inherit; }
  .docs-h { gap: 8px; align-items: baseline; flex-wrap: wrap; margin-top: 10px; }
  .docs-h .lbl { margin-top: 0; }
  .files { list-style: none; margin: 0; padding: 0; border: 1px solid var(--line); border-radius: var(--radius-lg, 10px); background: var(--surface); }
  .files li { display: flex; align-items: center; gap: 8px; padding: 6px 8px 6px 10px; border-top: 1px solid var(--line); color: var(--text-2); }
  .files li:first-child { border-top: 0; }
  .files li .grow { color: var(--text); }
  .warnline { display: flex; align-items: center; gap: 6px; color: var(--warn); }
  .tpl { max-width: 360px; }
  .spin { width: 12px; height: 12px; border: 1.5px solid currentColor; border-right-color: transparent; border-radius: 50%; animation: spin 0.8s linear infinite; }
  .guide { margin-bottom: 16px; padding: 12px 14px; border-radius: var(--radius-lg); border: 1px dashed var(--line-strong); display: flex; flex-direction: column; gap: 8px; }
  .gq { display: flex; flex-direction: column; gap: 4px; }
  .ptitle { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; color: var(--accent-text); font-size: 13px; }
  .pacts { gap: 6px; }
</style>
