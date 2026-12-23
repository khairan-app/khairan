<script lang="ts">
  import { onMount } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { navigate } from '../../lib/router.svelte';
  import type { MemoSummary } from '../../lib/types';
  import { expiryInfo } from '../../lib/trash';
  import { memoListLabel } from '../../lib/memos';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import TrashPane from '../../lib/components/TrashPane.svelte';
  import TrashRow from '../../lib/components/TrashRow.svelte';
  import { i18n, t, tn } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';

  let items = $state.raw<MemoSummary[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let busyId = $state<number | null>(null);
  let emptying = $state(false);

  async function load() {
    try {
      const page = await api.listTrashedMemos({ limit: 200 });
      items = page.memos;
      total = page.total;
    } catch (e) {
      toastError(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    void load();
    return onEvent('steno://memos', () => {
      void load();
    });
  });

  async function restore(m: MemoSummary) {
    if (busyId !== null) return;
    busyId = m.id;
    try {
      await api.restoreMemo(m.id);
      toast(t('Note restaurée.'), 'ok');
      navigate(`/notes/${m.id}`);
    } catch (e) {
      toastError(e);
    } finally {
      busyId = null;
    }
  }

  async function removeForever(m: MemoSummary) {
    if (busyId !== null) return;
    const label = memoListLabel(m, i18n.lang);
    if (
      !(await confirmDialog({
        title: t('Supprimer définitivement cette note ?'),
        message: t('« {title} » et ses pièces jointes seront définitivement effacées. Cette action est irréversible.', {
          title: label.slice(0, 120),
        }),
        confirm: t('Supprimer définitivement'),
        danger: true,
      }))
    ) {
      return;
    }
    busyId = m.id;
    try {
      await api.permanentlyDeleteMemo(m.id);
      await load();
      toast(t('Note supprimée définitivement.'));
    } catch (e) {
      toastError(e);
    } finally {
      busyId = null;
    }
  }

  async function emptyTrash() {
    if (emptying || total === 0) return;
    if (
      !(await confirmDialog({
        title: t('Vider la corbeille ?'),
        message: tn(
          total,
          '{n} note et ses pièces jointes seront définitivement effacées. Cette action est irréversible.',
          '{n} notes et leurs pièces jointes seront définitivement effacées. Cette action est irréversible.',
        ),
        confirm: t('Vider la corbeille'),
        danger: true,
      }))
    ) {
      return;
    }
    emptying = true;
    try {
      await api.emptyMemoTrash();
      await load();
      toast(t('Corbeille vidée.'));
    } catch (e) {
      toastError(e);
    } finally {
      emptying = false;
    }
  }
</script>

<TrashPane
  subtitle={t('Les notes supprimées sont conservées 30 jours avant d’être définitivement effacées.')}
  {total}
  {loading}
  {emptying}
  onempty={() => void emptyTrash()}
  data-memo-trash
>
  {#each items as m (m.id)}
    {@const exp = expiryInfo(m.deleted_at)}
    {@const proj = projectName(projects.list, m.project_id)}
    <TrashRow
      title={memoListLabel(m, i18n.lang)}
      busy={busyId === m.id}
      onrestore={() => void restore(m)}
      onremove={() => void removeForever(m)}
      restoreAttrs={{ 'data-restore-memo': m.id }}
      removeAttrs={{ 'data-purge-memo': m.id }}
      data-trashed-note={m.id}
    >
      {#if exp}
        <span>
          {t('Suppression définitive le {date}', { date: exp.date })}{' · '}{#if exp.daysLeft > 0}{tn(exp.daysLeft, '{n} jour restant', '{n} jours restants')}{:else}{t('bientôt supprimée')}{/if}
        </span>
      {/if}
      {#if proj}<span class="pill proj"><Icon name="project" size={11} /> {proj}</span>{/if}
      {#if m.confidential}<span class="pill"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
    </TrashRow>
  {/each}
</TrashPane>
