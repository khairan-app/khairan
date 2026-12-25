<script lang="ts">
  // The meetings' trash (#1258, D-022): titles and dates only, nothing of what a meeting holds.
  import { onMount, tick } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { navigate } from '../../lib/router.svelte';
  import type { TrashedMeeting } from '../../lib/types';
  import { shortDate } from '../../lib/format';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import { t, tn } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { expiryInfo } from '../../lib/trash';
  import { restoredMessage } from '../../lib/meetingTrash';
  import Icon from '../../lib/components/Icon.svelte';
  import TrashPane from '../../lib/components/TrashPane.svelte';
  import TrashRow from '../../lib/components/TrashRow.svelte';

  /** Meetings shown at first, and added when the end of the list is reached. */
  const PAGE = 100;
  /** The most the API gives at once. */
  const PAGE_MAX = 200;

  let items = $state.raw<TrashedMeeting[]>([]);
  let total = $state(0);
  let loading = $state(true);
  let busyId = $state<string | null>(null);
  let emptying = $state(false);
  let list: HTMLElement | undefined = $state();
  let seq = 0;

  /** Reads again as many meetings as are shown, so the list does not shrink under the user. */
  async function load() {
    const mine = ++seq;
    const wanted = Math.max(PAGE, items.length);
    const out: TrashedMeeting[] = [];
    try {
      for (;;) {
        const page = await api.listTrashedMeetings({ limit: Math.min(PAGE_MAX, wanted - out.length), offset: out.length });
        if (mine !== seq) return;
        out.push(...page.meetings);
        total = page.total;
        if (!page.meetings.length || out.length >= Math.min(wanted, page.total)) break;
      }
      items = out;
    } catch (e) {
      toastError(e);
    } finally {
      loading = false;
    }
  }

  let loadingMore = false;
  async function loadMore() {
    if (loadingMore || items.length >= total) return;
    loadingMore = true;
    const mine = seq;
    try {
      const page = await api.listTrashedMeetings({ limit: PAGE, offset: items.length });
      if (mine !== seq) return;
      // A meeting trashed meanwhile shifts the pages: never show one twice.
      const ids = new Set(items.map((m) => m.id));
      items = [...items, ...page.meetings.filter((m) => !ids.has(m.id))];
      total = page.total;
    } catch (e) {
      toastError(e);
    } finally {
      loadingMore = false;
    }
  }
  function watchEnd(el: HTMLElement) {
    if (typeof IntersectionObserver === 'undefined') return;
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((x) => x.isIntersecting)) void loadMore();
      },
      { root: el.closest('.tlist'), rootMargin: '0px 0px 200px 0px' },
    );
    io.observe(el);
    return () => io.disconnect();
  }

  onMount(() => {
    void load();
    return onEvent('steno://meetings', () => void load());
  });

  const titleOf = (m: TrashedMeeting) => m.title ?? t('Réunion sans titre');

  async function restore(m: TrashedMeeting) {
    if (busyId !== null) return;
    busyId = m.id;
    try {
      const back = await api.restoreMeeting(m.id);
      toast(restoredMessage(back, m.project_id != null ? true : 'unknown'), 'ok');
      navigate(`/meetings/${m.id}`);
    } catch (e) {
      toastError(e);
    } finally {
      busyId = null;
    }
  }

  async function removeForever(m: TrashedMeeting) {
    if (busyId !== null) return;
    const ok = await confirmDialog({
      title: t('Supprimer définitivement cette réunion ?'),
      message: t('« {title} » : la transcription, le compte rendu et l’audio conservé seront effacés et ne pourront pas être récupérés.', { title: titleOf(m) }),
      confirm: t('Supprimer définitivement'),
      danger: true,
    });
    if (!ok) return;
    busyId = m.id;
    const at = items.findIndex((x) => x.id === m.id);
    try {
      await api.permanentlyDeleteMeeting(m.id);
      await load();
      toast(t('Réunion supprimée définitivement.'));
      // Its row is gone: the keyboard goes on from the one that took its place.
      await tick();
      const next = list?.querySelectorAll<HTMLButtonElement>('[data-restore-meeting]');
      next?.[Math.min(at, next.length - 1)]?.focus();
    } catch (e) {
      toastError(e);
    } finally {
      busyId = null;
    }
  }

  async function emptyTrash() {
    if (emptying || total === 0) return;
    const ok = await confirmDialog({
      title: t('Vider la corbeille ?'),
      message: tn(
        total,
        '{n} réunion sera effacée, avec sa transcription, son compte rendu et son audio conservé, et ne pourra pas être récupérée.',
        '{n} réunions seront effacées, avec leurs transcriptions, comptes rendus et audio conservé, et ne pourront pas être récupérées.',
      ),
      confirm: t('Vider la corbeille'),
      danger: true,
    });
    if (!ok) return;
    emptying = true;
    try {
      await api.emptyMeetingTrash();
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
  subtitle={t('Les réunions supprimées sont conservées 30 jours avant d’être définitivement effacées. La durée de conservation choisie dans les Réglages s’applique aussi ici.')}
  {total}
  {loading}
  {emptying}
  onempty={() => void emptyTrash()}
  data-meeting-trash
>
  <div class="rows" bind:this={list}>
    {#each items as m (m.id)}
      {@const exp = expiryInfo(m.deleted_at)}
      {@const proj = projectName(projects.list, m.project_id)}
      <TrashRow
        title={titleOf(m)}
        busy={busyId === m.id}
        onrestore={() => void restore(m)}
        onremove={() => void removeForever(m)}
        restoreAttrs={{ 'data-restore-meeting': m.id }}
        data-trashed-meeting={m.id}
      >
        <span>{t('Réunion du {date}', { date: shortDate(m.started_at) })}{' · '}{t('Supprimée le {date}', { date: shortDate(m.deleted_at) })}{#if exp}{' · '}{#if exp.daysLeft > 0}{tn(exp.daysLeft, '{n} jour restant', '{n} jours restants')}{:else}{t('bientôt supprimée')}{/if}{/if}</span>
        {#if proj}<span class="pill proj"><Icon name="project" size={11} /> {proj}</span>{/if}
        {#if m.confidential}<span class="pill"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
      </TrashRow>
    {/each}
  </div>
  {#if items.length < total}
    <div class="more" {@attach watchEnd}>
      <button type="button" class="btn ghost sm" onclick={() => void loadMore()}>{t('Afficher les réunions supprimées plus anciennes')}</button>
    </div>
  {/if}
</TrashPane>

<style>
  .rows { display: flex; flex-direction: column; gap: 8px; }
  .more { display: flex; justify-content: center; }
</style>
