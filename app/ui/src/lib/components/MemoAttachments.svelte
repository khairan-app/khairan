<script lang="ts" module>
  let sections = 0;
</script>

<script lang="ts">
  // Bottom strip of a note (#1095): lists its attached files (insert, open, save as, delete with
  // confirmation), those that are still on another device, and external `http(s)://` links cited in
  // its body (never fetched). Removing a chip or image from the note body leaves the file attached;
  // only the delete button here deletes it from storage.
  import { openExternal } from '../api';
  import { formatBytes } from '../format';
  import { t, tn } from '../i18n.svelte';
  import type { ExternalLink } from '../references';
  import type { AwaitedFile, MemoFile } from '../types';
  import { confirmDialog, refocusList } from '../ui.svelte';
  import Icon from './Icon.svelte';

  let {
    files,
    awaited = [],
    links,
    onawaited,
    oninsert,
    onopen,
    onsave,
    ondelete,
    onattach,
  }: {
    files: readonly MemoFile[];
    /** Those that are still on another of the user's devices. */
    awaited?: readonly AwaitedFile[];
    links: readonly ExternalLink[];
    onawaited?: (file: AwaitedFile) => void;
    oninsert: (file: MemoFile) => void;
    onopen: (file: MemoFile) => void;
    onsave: (file: MemoFile) => void;
    ondelete: (file: MemoFile) => Promise<void>;
    onattach?: () => void;
  } = $props();

  const listId = `memo-att-${++sections}`;
  let open = $state(true);
  let fileList = $state<HTMLUListElement | undefined>();
  let attachBtn = $state<HTMLButtonElement | undefined>();
  const attached = $derived(files.length + awaited.length);
  const total = $derived(attached + links.length);

  async function remove(file: MemoFile, index: number) {
    const ok = await confirmDialog({
      title: t('Supprimer cette pièce jointe ?'),
      message: t('« {name} » sera supprimée de la note. Les liens vers ce fichier dans le texte apparaîtront comme supprimés.', {
        name: file.name,
      }),
      confirm: t('Supprimer'),
      danger: true,
    });
    if (!ok) return;
    await ondelete(file);
    await refocusList(fileList, '[data-remove]', index, attachBtn);
  }
</script>

{#if total > 0}
  <section class="att" aria-label={t('Pièces jointes et liens')} data-memo-attachments>
    <div class="head-row">
      <h2 class="head">
        <button type="button" class="tgl" aria-expanded={open} aria-controls={listId} onclick={() => (open = !open)}>
          <span class="chev" class:open aria-hidden="true"><Icon name="chevron" size={13} /></span>
          {#if attached > 0 && links.length > 0}
            {t('Pièces jointes et liens')}
          {:else if attached > 0}
            {tn(attached, 'Pièce jointe', 'Pièces jointes')}
          {:else}
            {tn(links.length, 'Lien externe', 'Liens externes')}
          {/if}
          <span class="count tnum">{total}</span>
        </button>
      </h2>
      {#if onattach}
        <button
          type="button"
          class="btn ghost sm add"
          bind:this={attachBtn}
          onclick={onattach}
        ><Icon name="paperclip" size={13} />{t('Joindre un fichier')}</button>
      {/if}
    </div>

    {#if open}
      <div class="body" id={listId}>
        {#if attached > 0}
          <ul class="list" bind:this={fileList} aria-label={t('Pièces jointes')}>
            {#each files as file, i (file.id)}
              <li class="row" data-memo-file={file.id}>
                <button
                  type="button"
                  class="main"
                  onclick={() => onopen(file)}
                  title={t('Ouvrir {name}', { name: file.name })}
                >
                  <Icon name={file.inline ? 'image' : 'paperclip'} size={14} />
                  <span class="name ellipsis">{file.name}</span>
                  <span class="meta tnum">{formatBytes(file.size)}</span>
                </button>
                <span class="acts">
                  <button
                    type="button"
                    class="ibtn"
                    aria-label={t('Insérer {name} dans la note', { name: file.name })}
                    title={t('Insérer dans la note')}
                    onclick={() => oninsert(file)}
                  ><Icon name="plus" size={13} /></button>
                  <button
                    type="button"
                    class="ibtn"
                    aria-label={t('Enregistrer {name} sous…', { name: file.name })}
                    title={t('Enregistrer sous…')}
                    onclick={() => onsave(file)}
                  ><Icon name="download" size={13} /></button>
                  <button
                    type="button"
                    class="ibtn danger"
                    data-remove
                    aria-label={t('Supprimer {name}', { name: file.name })}
                    title={t('Supprimer')}
                    onclick={() => void remove(file, i)}
                  ><Icon name="trash" size={13} /></button>
                </span>
              </li>
            {/each}
            {#each awaited as file (file.uid)}
              <li class="row" data-awaited-file={file.uid}>
                <button type="button" class="main" onclick={() => onawaited?.(file)}>
                  <Icon name={file.inline ? 'image' : 'paperclip'} size={14} />
                  <span class="name ellipsis">{file.name}</span>
                  <span class="meta tnum">{formatBytes(file.size)} · {t('pas encore arrivé')}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}

        {#if links.length > 0}
          <ul class="list links" aria-label={t('Liens externes')}>
            {#each links as link (link.url)}
              <li class="row" data-memo-link={link.url}>
                <button
                  type="button"
                  class="main"
                  onclick={() => void openExternal(link.url)}
                  title={link.url}
                >
                  <Icon name="link" size={14} />
                  <span class="name ellipsis">{link.label}</span>
                  {#if link.label !== link.host}
                    <span class="meta ellipsis">{link.host}</span>
                  {/if}
                  <span class="ext" aria-hidden="true"><Icon name="external" size={12} /></span>
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      </div>
    {/if}
  </section>
{/if}

<style>
  .att { display: flex; flex-direction: column; gap: 6px; }
  .head-row { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
  .head { margin: 0; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); }
  .tgl {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 4px;
    margin: -2px -4px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  .tgl:hover { color: var(--text); background: var(--hover); }
  .chev { display: inline-flex; transition: transform 0.12s ease; }
  .chev.open { transform: rotate(90deg); }
  .count {
    font-size: var(--fs-micro);
    font-weight: 500;
    color: var(--text-2);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 999px;
    padding: 0 6px;
    line-height: 1.5;
  }
  .add { gap: 4px; font-size: var(--fs-meta); }
  .body { display: flex; flex-direction: column; gap: 6px; }
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 2px; }
  .links { padding-top: 4px; border-top: 1px solid var(--line); }
  .list:first-child.links { padding-top: 0; border-top: 0; }
  .row {
    display: flex;
    align-items: center;
    gap: 4px;
    border-radius: 6px;
    padding: 2px 4px;
  }
  .row:hover { background: var(--hover); }
  .main {
    flex: 1;
    min-width: 0;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    padding: 3px 4px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--fs-meta);
    text-align: left;
    cursor: pointer;
  }
  .main :global(.icon) { color: var(--text-2); flex: none; }
  .name { min-width: 0; }
  .meta { color: var(--text-2); font-size: 12px; flex: none; max-width: 180px; }
  .ext { display: inline-flex; color: var(--text-2); flex: none; }
  .acts { display: inline-flex; align-items: center; gap: 2px; flex: none; }
  .ibtn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    padding: 0;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
  }
  .ibtn:hover { background: var(--surface-2); color: var(--text); }
  .ibtn.danger:hover { color: var(--err-text); background: var(--err-soft); }
</style>
