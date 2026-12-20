<script lang="ts">
  import { onMount } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { navigate } from '../../lib/router.svelte';
  import type { MemoSummary } from '../../lib/types';
  import { shortDate } from '../../lib/format';
  import { memoListLabel } from '../../lib/memos';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { i18n, t, tn } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';

  const TRASH_DAYS = 30;
  const DAY_MS = 86_400_000;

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

  function expiryInfo(deletedAt: string | null | undefined): { date: string; daysLeft: number } | null {
    if (!deletedAt) return null;
    const ms = Date.parse(deletedAt);
    if (!Number.isFinite(ms)) return null;
    const expiryMs = ms + TRASH_DAYS * DAY_MS;
    const daysLeft = Math.max(0, Math.ceil((expiryMs - Date.now()) / DAY_MS));
    return { date: shortDate(new Date(expiryMs).toISOString()), daysLeft };
  }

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

<section class="trash-pane" aria-label={t('Corbeille')} data-memo-trash>
  <header class="thead">
    <div class="row">
      <div class="grow">
        <h1>{t('Corbeille')}</h1>
        <p class="sub">{t('Les notes supprimées sont conservées 30 jours avant d’être définitivement effacées.')}</p>
      </div>
      {#if total > 0}
        <button
          type="button"
          class="btn danger sm"
          disabled={emptying}
          onclick={() => void emptyTrash()}
          data-empty-trash
        >
          <Icon name="trash" size={14} /> {t('Vider la corbeille')}
        </button>
      {/if}
    </div>
  </header>

  <div class="tlist scroll">
    {#if loading}
      <div class="empty full" aria-hidden="true">
        <span class="skeleton" style="width: 180px"></span>
      </div>
    {:else if items.length === 0}
      <div class="empty full">
        <Icon name="trash" size={26} stroke={1.5} />
        <h2>{t('La corbeille est vide')}</h2>
      </div>
    {:else}
      {#each items as m (m.id)}
        {@const label = memoListLabel(m, i18n.lang)}
        {@const exp = expiryInfo(m.deleted_at)}
        {@const proj = projectName(projects.list, m.project_id)}
        <article class="titem" data-trashed-note={m.id}>
          <div class="tinfo grow">
            <div class="ttitle ellipsis">{label}</div>
            <div class="row tmeta">
              {#if exp}
                <span class="texpiry">
                  {t('Suppression définitive le {date}', { date: exp.date })}{' · '}{#if exp.daysLeft > 0}{tn(exp.daysLeft, '{n} jour restant', '{n} jours restants')}{:else}{t('bientôt supprimée')}{/if}
                </span>
              {/if}
              {#if proj}<span class="pill proj"><Icon name="project" size={11} /> {proj}</span>{/if}
              {#if m.confidential}<span class="pill"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
            </div>
          </div>
          <div class="tactions">
            <button
              type="button"
              class="btn sm"
              disabled={busyId === m.id}
              onclick={() => void restore(m)}
              data-restore-memo={m.id}
            >
              <Icon name="refresh" size={13} /> {t('Restaurer')}
            </button>
            <button
              type="button"
              class="btn ghost sm danger-text"
              disabled={busyId === m.id}
              onclick={() => void removeForever(m)}
              data-purge-memo={m.id}
            >
              {t('Supprimer définitivement')}
            </button>
          </div>
        </article>
      {/each}
    {/if}
  </div>
</section>

<style>
  .trash-pane { display: flex; flex-direction: column; min-height: 0; height: 100%; background: var(--surface); }
  .thead { padding: 18px 24px 14px; border-bottom: 1px solid var(--line); }
  .thead h1 { font-size: var(--fs-h2); font-weight: 600; margin: 0 0 4px; }
  .thead .sub { margin: 0; font-size: 13px; color: var(--text-2); }
  .tlist { flex: 1; min-height: 0; overflow: auto; padding: 12px 24px 24px; display: flex; flex-direction: column; gap: 8px; }
  .titem {
    display: flex; align-items: center; gap: 14px; padding: 12px 14px;
    border: 1px solid var(--line); border-radius: 10px; background: var(--bg);
  }
  .tinfo { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .ttitle { font-size: 14px; font-weight: 600; color: var(--text); }
  .tmeta { flex-wrap: wrap; gap: 6px; align-items: center; }
  .texpiry { font-size: var(--fs-meta); color: var(--text-3); }
  .tactions { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
  .danger-text { color: var(--danger); }
  .pill {
    display: inline-flex; align-items: center; gap: 4px; height: 19px; padding: 0 7px;
    border-radius: var(--r-pill); background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line);
    font-size: var(--fs-micro); font-weight: 500; color: var(--text-2);
  }
  .empty.full { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; flex: 1; color: var(--text-3); padding: 48px 24px; text-align: center; }
  .empty.full h2 { font-size: 15px; font-weight: 500; margin: 0; color: var(--text-2); }
</style>
