<script lang="ts">
  // The earlier texts of a note, and what restoring one would change (`routes/notes/MemoHistory.svelte`).
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { computeEditHunks } from '../../lib/assistDiff';
  import { t } from '../../lib/i18n.svelte';
  import { foldHunks, type DiffBlock } from '../../lib/memoHistory';
  import type { MemoMeta } from '../../lib/memos';
  import type { MemoVersion, MemoVersionReason } from '../../lib/types';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import Sheet from '../components/Sheet.svelte';
  import { dayName } from '../days';
  import { pop, type Entry } from '../nav.svelte';
  import { time, tn } from '../numbers';
  import { isSecretProject, secretPage } from '../secret.svelte';
  import { openNote } from '../sheets.svelte';

  let { entry, id }: { entry: Entry; id: number } = $props();
  let versions = $state.raw<MemoVersion[] | null>(null);
  let picked = $state.raw<{ version: MemoVersion; body: string; blocks: DiffBlock[]; same: boolean } | null>(null);
  let busy = $state(false);
  let note = $state.raw<MemoMeta | null>(null);
  secretPage(untrack(() => entry.key), () => !!note && (note.confidential || isSecretProject(note.project_id)));

  const load = () => {
    void api.getMemo(id).then((m) => (note = m), () => {});
    return api.listMemoVersions(id).then(
      (l) => (versions = l ?? []),
      (e) => {
        versions ??= [];
        toastError(e);
      },
    );
  };
  onMount(() => {
    void load();
    return onEvent('steno://memos', (ev) => ev.id === id && void load());
  });

  const reason = (r: MemoVersionReason) =>
    ({
      edit: null,
      ai: t('Avant une modification par l’IA'),
      restore: t('Avant une restauration'),
      conflict: t('Remplacée par « Garder ma version »'),
      sync: t('Avant une modification dans le dossier synchronisé'),
      device: t('Avant la synchronisation avec un autre appareil'),
    })[r];

  async function pick(version: MemoVersion) {
    try {
      const [old, note] = await Promise.all([api.getMemoVersion(id, version.id), api.getMemo(id)]);
      if (!note) throw new Error(t('Note introuvable'));
      const same = note.body === old.body;
      picked = { version, body: old.body, same, blocks: same ? [] : foldHunks(computeEditHunks(note.body, old.body)) };
    } catch (e) {
      toastError(e);
    }
  }
  async function restore() {
    if (!picked || busy) return;
    busy = true;
    const { body } = picked;
    try {
      const note = openNote(id);
      if (note) await note.restore(body);
      else {
        const now = await api.getMemo(id);
        await api.updateMemo(id, { body, baseRevision: now?.revision, replacing: 'restore' });
        toast(t('Version restaurée.'), 'ok');
      }
      picked = null;
      await pop({ key: entry.key });
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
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
      await api.deleteMemoVersions(id);
      toast(t('Historique supprimé.'), 'ok');
    } catch (e) {
      toastError(e);
    }
    await load();
  }
</script>

<NavBar {entry}>
  {#if versions?.length}<button type="button" class="rb tap" aria-label={t('Supprimer l’historique')} onclick={() => void forget()}><Ico name="trash" size={20} stroke={1.8} /></button>{/if}
</NavBar>
<h1 class="t1 inner">{t('Historique')}</h1>
{#if !versions}
  <Late />
{:else if !versions.length}
  <Empty icon="clock" title={t('Aucune version précédente pour le moment.')} text={t('Khairan en garde une au fil de vos modifications.')} />
{:else}
  <div class="cd list">
    {#each versions as v (v.id)}
      <button type="button" class="rw noic" onclick={() => void pick(v)}>
        <span><b>{dayName(v.written_at)}, {time(v.written_at)}</b><small>{tn(v.chars, '{n} caractère', '{n} caractères')}{#if reason(v.reason)}{' · '}{reason(v.reason)}{/if}</small></span>
        <span class="v"><Ico name="chevron" size={16} stroke={2} /></span>
      </button>
    {/each}
  </div>
{/if}

{#if picked}
  <Sheet title={`${dayName(picked.version.written_at)}, ${time(picked.version.written_at)}`} onclose={() => (picked = null)} tall closeButton>
    {#if picked.same}
      <p class="pp">{t('Cette version est identique au texte actuel.')}</p>
    {:else}
      <p class="pp">{t('En vert, ce que la restauration ramène. Barré en rouge, ce qu’elle retire.')}</p>
      <button type="button" class="bt pri wide" disabled={busy} onclick={() => void restore()}>{t('Restaurer cette version')}</button>
      <div class="diff">
        {#each picked.blocks as b, i (i)}
          {#if b.kind === 'fold'}
            <p class="cut">{tn(b.lines, '{n} ligne identique', '{n} lignes identiques')}</p>
          {:else if b.kind === 'cut'}
            <p class="cut">{tn(b.lines, '… et {n} autre ligne', '… et {n} autres lignes')}</p>
          {:else}
            <pre class={b.kind}>{#if b.kind !== 'equal'}<span class="sr-only">{b.kind === 'del' ? t('Retiré :') : t('Ramené :')} </span>{/if}{b.text}</pre>
          {/if}
        {/each}
      </div>
    {/if}
  </Sheet>
{/if}

<style>
  .list { margin-top: 14px; }
  .diff { margin: 16px var(--side) 0; }
  pre { margin: 0; padding: 4px 10px; border-left: 3px solid transparent; font: inherit; font-size: 1.55rem; line-height: 1.45; white-space: pre-wrap; overflow-wrap: anywhere; }
  .add { border-color: var(--accent); background: var(--accent-soft); }
  .del { border-color: var(--live-solid); background: var(--live-soft); text-decoration: line-through; text-decoration-color: var(--live-text); }
  .cut { padding: 8px 10px; font-size: 1.35rem; color: var(--text-3); }
</style>
