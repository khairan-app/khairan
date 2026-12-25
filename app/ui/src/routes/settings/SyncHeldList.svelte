<script lang="ts">
  // Under the question about the deletions made on another device: which things they are, to be looked at
  // before the answer. Read when it is opened, and again when what waits changes.
  import { api } from '../../lib/api';
  import { dayLabel } from '../../lib/format';
  import { t } from '../../lib/i18n.svelte';
  import { href } from '../../lib/router.svelte';
  import type { DeviceSyncHeldItem, DeviceSyncStatus } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import Icon from '../../lib/components/Icon.svelte';

  let { held }: { held: NonNullable<DeviceSyncStatus['held']> } = $props();

  /** Drawn a hundred at a time: a whole computer may have been emptied. */
  const STEP = 100;
  let open = $state(false);
  let items = $state.raw<DeviceSyncHeldItem[]>([]);
  let room = $state(STEP);
  const ICONS = { note: 'note', meeting: 'meetings', project: 'project', folder: 'folder' } as const;
  const kinds = $derived({ note: t('Note'), meeting: t('Réunion'), project: t('Projet'), folder: t('Dossier') });

  let seq = 0;
  async function load() {
    const my = ++seq;
    try {
      const read = await api.deviceSyncHeldItems();
      if (my === seq) items = read;
    } catch (e) {
      if (my === seq) toastError(e);
    }
  }
  /** What waits, as the list last read it. */
  const counts = $derived(JSON.stringify(held));
  $effect(() => {
    void counts;
    if (open) void load();
  });

  function name(x: DeviceSyncHeldItem): string {
    if (x.title.trim()) return x.title;
    if (x.kind === 'note' && x.confidential) return t('Note confidentielle');
    return x.kind === 'meeting' ? t('Réunion sans titre') : t('Sans titre');
  }
  const page = (x: DeviceSyncHeldItem) => (x.kind === 'note' ? href(`/notes/${x.id}`) : x.kind === 'meeting' ? href(`/meetings/${encodeURIComponent(x.id)}`) : null);
</script>

<button type="button" class="toggle" aria-expanded={open} aria-controls="sync-held-list" onclick={() => (open = !open)}>
  <span class="chev" class:open aria-hidden="true"><Icon name="chevron" size={13} /></span>{open ? t('Masquer la liste') : t('Voir la liste')}
</button>
<div id="sync-held-list" class="scroll" hidden={!open}>
  <ul aria-label={t('Supprimé sur un autre appareil')}>
    {#each items.slice(0, room) as x (`${x.kind} ${x.id}`)}
      {@const to = page(x)}
      <li>
        <Icon name={ICONS[x.kind]} size={14} />
        {#if to}<a class="name" href={to}>{name(x)}</a>{:else}<span class="name">{name(x)}</span>{/if}
        {#if x.confidential}<span class="lock" role="img" aria-label={t('Confidentielle')}><Icon name="lock" size={12} /></span>{/if}
        <span class="when">{x.at ? dayLabel(x.at) : kinds[x.kind]}</span>
      </li>
    {/each}
  </ul>
  {#if items.length > room}<button type="button" class="btn ghost sm" onclick={() => (room += STEP)}>{t('Afficher plus')}</button>{/if}
</div>

<style>
  .toggle { display: inline-flex; align-items: center; gap: 6px; align-self: flex-start; min-height: 24px; padding: 0; border: 0; background: none; font: inherit; font-weight: 500; color: var(--text); cursor: pointer; }
  .toggle:hover { text-decoration: underline; }
  .chev { display: inline-flex; }
  .chev.open { transform: rotate(90deg); }
  .scroll { max-height: 264px; overflow: auto; border: 1px solid var(--line); border-radius: var(--radius); background: var(--surface); }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 4px 12px; }
  li + li { border-top: 1px solid var(--line); }
  li > :global(.icon), .lock { flex: none; color: var(--text-2); }
  .name { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--text); }
  a.name { line-height: 24px; }
  .when { flex: none; margin-left: auto; color: var(--text-2); }
  .scroll > .btn { margin: 6px; }
</style>
