<script lang="ts">
  // The earlier texts of a note (#1168): the list, what restoring one would change, and the
  // restoration. The list is read when the panel opens and after each save; a version's text only
  // when it is picked.
  import { untrack } from 'svelte';
  import { api } from '../../lib/api';
  import { computeEditHunks } from '../../lib/assistDiff';
  import { dayLabel, time } from '../../lib/format';
  import { foldHunks, type DiffBlock } from '../../lib/memoHistory';
  import { t, tn } from '../../lib/i18n.svelte';
  import type { MemoVersion, MemoVersionReason, MemoVersionText } from '../../lib/types';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let {
    memoId,
    revision,
    current,
    blocked = false,
    onRestore,
    onClose,
  }: {
    memoId: number;
    /** The note's revision: the list and the differences follow each save. */
    revision: number;
    /** The text shown in the editor. */
    current: () => string;
    /** The note changed elsewhere: nothing is restored until the user chose which text to keep. */
    blocked?: boolean;
    onRestore: (body: string) => void | Promise<void>;
    onClose: () => void;
  } = $props();

  /** Characters of the full text shown: a restoration gives the whole of it all the same. */
  const TEXT_LIMIT = 200_000;

  let versions = $state.raw<MemoVersion[] | null>(null);
  let failed = $state<string | null>(null);
  let picked = $state.raw<MemoVersionText | null>(null);
  let pickedId = $state<number | null>(null);
  let view = $state<'diff' | 'text'>('diff');
  let restoring = $state(false);
  let blocks = $state.raw<DiffBlock[]>([]);
  let same = $state(false);

  let listRun = 0;
  async function load() {
    const run = ++listRun;
    try {
      const list = (await api.listMemoVersions(memoId)) ?? [];
      if (run !== listRun) return;
      versions = list;
      failed = null;
      // Trimmed, or its history deleted from another window.
      if (pickedId !== null && !list.some((v) => v.id === pickedId)) {
        pickedId = null;
        picked = null;
      }
    } catch (e) {
      if (run === listRun) failed = e instanceof Error ? e.message : String(e);
    }
  }

  function compare() {
    if (!picked) return;
    const now = current();
    same = now === picked.body;
    blocks = same ? [] : foldHunks(computeEditHunks(now, picked.body));
  }

  let pickRun = 0;
  async function pick(id: number) {
    const run = ++pickRun;
    pickedId = id;
    try {
      const v = await api.getMemoVersion(memoId, id);
      if (run !== pickRun) return;
      picked = v;
      compare();
    } catch (e) {
      if (run !== pickRun) return;
      pickedId = null;
      picked = null;
      toastError(e);
      void load();
    }
  }

  $effect(() => {
    void memoId;
    void revision;
    untrack(() => {
      void load();
      compare();
    });
  });

  async function restore() {
    if (!picked || restoring) return;
    restoring = true;
    try {
      await onRestore(picked.body);
    } finally {
      restoring = false;
    }
  }

  async function forget() {
    const ok = await confirmDialog({
      title: t('Supprimer l’historique de cette note ?'),
      message: t('Ses versions précédentes seront effacées définitivement. Le texte actuel ne change pas.'),
      confirm: t('Supprimer l’historique'),
      danger: true,
    });
    if (!ok) return;
    try {
      await api.deleteMemoVersions(memoId);
      toast(t('Historique supprimé.'));
    } catch (e) {
      toastError(e);
    }
    void load();
  }

  function reasonText(reason: MemoVersionReason): string | null {
    switch (reason) {
      case 'ai':
        return t('Avant une modification par l’IA');
      case 'restore':
        return t('Avant une restauration');
      case 'conflict':
        return t('Remplacée par « Garder ma version »');
      case 'sync':
        return t('Avant une modification dans le dossier synchronisé');
      case 'device':
        return t('Avant la synchronisation avec un autre appareil');
      default:
        return null;
    }
  }
</script>

<aside class="history-pane" aria-label={t('Historique de la note')} data-memo-history>
  <header class="history-head">
    <strong class="grow">{t('Historique')}</strong>
    {#if versions?.length}
      <button type="button" class="icon-btn" title={t('Supprimer l’historique')} aria-label={t('Supprimer l’historique')} data-memo-history-delete onclick={() => void forget()}>
        <Icon name="trash" size={13} />
      </button>
    {/if}
    <button type="button" class="icon-btn" aria-label={t('Fermer l’historique')} data-memo-history-close onclick={onClose}>
      <Icon name="x" size={13} />
    </button>
  </header>
  {#if failed !== null}
    <p class="note" role="alert">{failed}</p>
  {:else if versions && versions.length === 0}
    <p class="note" data-memo-history-empty>{t('Aucune version précédente pour le moment. Khairan en garde une au fil de vos modifications, et avant chaque remplacement par l’IA.')}</p>
  {:else if versions}
    <ul class="versions scroll" class:short={picked !== null} aria-label={t('Versions de la note')}>
      {#each versions as v (v.id)}
        {@const why = reasonText(v.reason)}
        <li>
          <button type="button" class="version" aria-pressed={pickedId === v.id} data-memo-version={v.id} onclick={() => void pick(v.id)}>
            <span class="when">{dayLabel(v.written_at)} <span class="tnum">{time(v.written_at)}</span></span>
            <span class="size tnum">{tn(v.chars, '{n} caractère', '{n} caractères')}</span>
            {#if why}<span class="why">{why}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
    {#if picked}
      <div class="preview-bar">
        <div class="tabs" role="group" aria-label={t('Affichage de la version')}>
          <button type="button" aria-pressed={view === 'diff'} onclick={() => (view = 'diff')}>{t('Différences')}</button>
          <button type="button" aria-pressed={view === 'text'} data-memo-version-full onclick={() => (view = 'text')}>{t('Texte')}</button>
        </div>
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrolled text must be reachable with the keyboard) -->
      <div class="preview scroll" role="region" aria-label={t('Aperçu de la version')} tabindex="0" data-memo-version-preview>
        {#if view === 'text'}
          <pre class="text">{picked.body.slice(0, TEXT_LIMIT)}</pre>
          {#if picked.body.length > TEXT_LIMIT}<p class="fold">{t('Aperçu coupé : la restauration rend tout le texte.')}</p>{/if}
        {:else if same}
          <p class="note">{t('Cette version est identique au texte actuel.')}</p>
        {:else}
          <p class="legend">{t('« + » : ce que la restauration ramène. « - » : ce qu’elle retire.')}</p>
          {#each blocks as b, i (i)}
            {#if b.kind === 'fold'}
              <p class="fold">{tn(b.lines, '{n} ligne identique', '{n} lignes identiques')}</p>
            {:else if b.kind === 'cut'}
              <p class="fold">{tn(b.lines, '… et {n} autre ligne', '… et {n} autres lignes')}</p>
            {:else}
              <pre class={b.kind}>{b.text}</pre>
            {/if}
          {/each}
        {/if}
      </div>
      <footer class="actions">
        <button
          type="button"
          class="btn primary sm"
          data-memo-version-restore
          disabled={same || blocked || restoring}
          title={blocked ? t('Choisissez d’abord quel texte garder.') : undefined}
          onclick={() => void restore()}>{t('Restaurer cette version')}</button
        >
      </footer>
    {/if}
  {/if}
</aside>

<style>
  .history-pane { display: flex; flex-direction: column; min-width: 0; min-height: 0; border-left: 1px solid var(--line); background: var(--bg); }
  .history-head { display: flex; align-items: center; gap: 6px; padding: 10px 14px; border-bottom: 1px solid var(--line); font-size: var(--fs-meta); }
  .icon-btn { display: inline-flex; padding: 4px; border: 0; border-radius: 5px; background: transparent; color: var(--text-2); cursor: pointer; }
  .icon-btn:hover { background: var(--hover); color: var(--text); }
  .note { margin: 0; padding: 14px 16px; color: var(--text-2); font-size: var(--fs-meta); line-height: 1.5; }
  .versions { flex: 1; min-height: 0; margin: 0; padding: 6px; list-style: none; }
  .versions.short { flex: none; max-height: 34%; }
  .version {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 2px 8px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--fs-meta);
    text-align: left;
    cursor: pointer;
  }
  .version:hover { background: var(--hover); }
  .version[aria-pressed='true'] { background: var(--accent-soft-2); color: var(--accent-text); }
  .size,
  .why { color: var(--text-2); font-size: var(--fs-micro); }
  .version[aria-pressed='true'] .size,
  .version[aria-pressed='true'] .why { color: inherit; }
  .why { grid-column: 1 / -1; }
  .preview-bar { padding: 8px 14px; border-top: 1px solid var(--line); border-bottom: 1px solid var(--line); }
  .tabs { display: inline-flex; gap: 2px; }
  .tabs button { border: 0; border-radius: 5px; padding: 3px 9px; background: transparent; color: var(--text-2); font: inherit; font-size: var(--fs-micro); cursor: pointer; }
  .tabs button:hover { background: var(--hover); }
  .tabs button[aria-pressed='true'] { background: var(--surface-2); color: var(--text); font-weight: 600; }
  .preview { flex: 1; min-height: 0; padding: 10px 14px; display: flex; flex-direction: column; gap: 4px; }
  .preview pre { flex: none; margin: 0; padding: 4px 8px; border-radius: 4px; font-family: var(--mono); font-size: var(--fs-micro); line-height: 1.5; white-space: pre-wrap; overflow-wrap: anywhere; }
  .preview pre.text { padding: 0; font-family: inherit; font-size: var(--fs-meta); line-height: 1.55; }
  .preview pre.equal { color: var(--text-2); }
  .preview pre.del { background: var(--err-soft); color: var(--err-text); }
  .preview pre.add { background: var(--ok-soft, rgba(22, 163, 74, 0.12)); color: var(--ok-text, var(--text)); }
  .preview .note { padding: 4px 0; }
  .legend,
  .fold { flex: none; margin: 0; color: var(--text-2); font-size: var(--fs-micro); }
  .fold { padding: 2px 8px; }
  .actions { display: flex; gap: 8px; padding: 10px 16px; border-top: 1px solid var(--line); background: var(--surface); }
  @media (max-width: 820px) {
    .history-pane { border-left: 0; border-top: 1px solid var(--line); }
  }
</style>
