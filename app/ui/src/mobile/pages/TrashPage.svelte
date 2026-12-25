<script lang="ts">
  // What was deleted, for thirty days: notes or meetings, by their titles only.
  import { onMount } from 'svelte';
  import { api, onEvent } from '../../lib/api';
  import { i18n, t } from '../../lib/i18n.svelte';
  import { restoredMessage } from '../../lib/meetingTrash';
  import { memoListLabel } from '../../lib/memos';
  import { expiryInfo } from '../../lib/trash';
  import { confirmDialog, toast, toastError } from '../../lib/ui.svelte';
  import Empty from '../components/Empty.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import type { Entry } from '../nav.svelte';
  import { tn } from '../numbers';
  import { nearEnd } from '../seen';

  let { entry, of }: { entry: Entry; of: 'notes' | 'meetings' } = $props();
  type Item = { id: string; title: string; deleted: string | null | undefined; project: boolean };
  let items = $state.raw<Item[] | null>(null);
  let total = $state(0);
  let busy = $state(false);
  const PAGE = 100;

  async function read(offset: number, limit: number): Promise<{ items: Item[]; total: number }> {
    if (of === 'notes') {
      const p = await api.listTrashedMemos({ limit, offset });
      return { total: p.total, items: p.memos.map((m) => ({ id: String(m.id), title: memoListLabel(m, i18n.lang), deleted: m.deleted_at, project: m.project_id !== null })) };
    }
    const p = await api.listTrashedMeetings({ limit, offset });
    return { total: p.total, items: p.meetings.map((m) => ({ id: m.id, title: m.title?.trim() || t('Réunion sans titre'), deleted: m.deleted_at, project: m.project_id != null })) };
  }
  let seq = 0;
  async function load() {
    const my = ++seq;
    try {
      const p = await read(0, Math.min(200, Math.max(PAGE, items?.length ?? 0)));
      if (my === seq) ({ items, total } = p);
    } catch (e) {
      items ??= [];
      toastError(e);
    }
  }
  async function more() {
    const my = seq;
    const shown = items ?? [];
    const p = await read(shown.length, PAGE).catch(() => null);
    if (!p || my !== seq) return;
    const ids = new Set(shown.map((x) => x.id));
    items = [...shown, ...p.items.filter((x) => !ids.has(x.id))];
  }
  onMount(() => {
    void load();
    return onEvent(of === 'notes' ? 'steno://memos' : 'steno://meetings', () => void load());
  });

  /** One at a time: a second tap waits for the first to end. */
  async function run(what: () => Promise<unknown>) {
    if (busy) return;
    busy = true;
    try {
      await what();
      await load();
    } catch (e) {
      toastError(e);
    } finally {
      busy = false;
    }
  }
  const restore = (x: Item) =>
    run(async () => {
      if (of === 'notes') {
        await api.restoreMemo(Number(x.id));
        toast(t('Note restaurée.'), 'ok');
      } else toast(restoredMessage(await api.restoreMeeting(x.id), x.project ? true : 'unknown'), 'ok');
    });
  async function erase(x: Item) {
    const title = x.title.slice(0, 120);
    const ok = await confirmDialog({
      title: of === 'notes' ? t('Supprimer définitivement cette note ?') : t('Supprimer définitivement cette réunion ?'),
      message:
        of === 'notes'
          ? t('« {title} » et ses pièces jointes seront définitivement effacées. Cette action est irréversible.', { title })
          : t('« {title} » : la transcription, le compte rendu et l’audio conservé seront effacés et ne pourront pas être récupérés.', { title }),
      confirm: t('Supprimer définitivement'),
      danger: true,
    });
    if (!ok) return;
    await run(async () => {
      await (of === 'notes' ? api.permanentlyDeleteMemo(Number(x.id)) : api.permanentlyDeleteMeeting(x.id));
      toast(of === 'notes' ? t('Note supprimée définitivement.') : t('Réunion supprimée définitivement.'), 'ok');
    });
  }
  async function empty() {
    const ok = await confirmDialog({
      title: t('Vider la corbeille ?'),
      message:
        of === 'notes'
          ? tn(total, '{n} note et ses pièces jointes seront définitivement effacées. Cette action est irréversible.', '{n} notes et leurs pièces jointes seront définitivement effacées. Cette action est irréversible.')
          : tn(total, '{n} réunion sera effacée, avec sa transcription, son compte rendu et son audio conservé, et ne pourra pas être récupérée.', '{n} réunions seront effacées, avec leurs transcriptions, comptes rendus et audio conservé, et ne pourront pas être récupérées.'),
      confirm: t('Vider la corbeille'),
      danger: true,
    });
    if (!ok) return;
    await run(async () => {
      await (of === 'notes' ? api.emptyMemoTrash() : api.emptyMeetingTrash());
      toast(t('Corbeille vidée.'), 'ok');
    });
  }
</script>

<NavBar {entry} />
<h1 class="t1 inner">{t('Corbeille')}</h1>
<p class="pp" style="margin-top: 6px">{of === 'notes' ? t('Une note y reste 30 jours, puis elle est effacée.') : t('Une réunion y reste 30 jours, puis elle est effacée.')}</p>
{#if !items}
  <Late />
{:else if !items.length}
  <Empty icon="trash" title={t('La corbeille est vide.')} />
{:else}
  <ul class="plain cd list">
    {#each items as x (x.id)}
      {@const end = expiryInfo(x.deleted)}
      <li>
        <div><b>{x.title}</b>{#if end}<small>{t('Effacée le {date}', { date: end.date })}</small>{/if}</div>
        <button type="button" class="bt sm tap" disabled={busy} aria-label={t('Restaurer « {title} »', { title: x.title })} onclick={() => void restore(x)}>{t('Restaurer')}</button>
        <button type="button" class="tap del" disabled={busy} aria-label={t('Supprimer définitivement « {title} »', { title: x.title })} onclick={() => void erase(x)}><Ico name="trash" size={20} /></button>
      </li>
    {/each}
  </ul>
  {#if items.length < total}<div use:nearEnd={more} style="height: 1px"></div>{/if}
  <button type="button" class="bt gh wide" disabled={busy} onclick={() => void empty()}>{t('Vider la corbeille')}</button>
{/if}

<style>
  .list { margin-top: 16px; }
  li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; gap: 16px; align-items: center; min-height: 62px; padding: 9px 14px; }
  :global(.xl) li { grid-template-columns: minmax(0, 1fr) auto; }
  :global(.xl) li > div { grid-column: 1 / -1; }
  :global(.xl) li > .bt { justify-self: start; }
  b { display: block; font-size: 1.6rem; line-height: 1.3; font-weight: 600; overflow-wrap: anywhere; }
  small { display: block; margin-top: 2px; font-size: 1.35rem; color: var(--text-2); }
  .del { color: var(--live-text) !important; }
</style>
