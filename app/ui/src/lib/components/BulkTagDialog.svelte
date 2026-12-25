<script lang="ts" module>
  /** The meetings checked in the list, and the tags they have (any of them). */
  export type BulkTagRequest = { ids: string[]; tags: string[] };
</script>

<script lang="ts">
  // Tags of several meetings at once (#1034), from the selection of the meetings list: a tag added
  // goes on every selected meeting, a tag removed (×) leaves every one of them. Each change is saved
  // at once.
  import { api } from '../api';
  import { t, tn } from '../i18n.svelte';
  import { MAX_TAG_CHARS, meetingTags, sortTags, tagKey } from '../tags';
  import { toast, toastError } from '../ui.svelte';
  import TagInput from './TagInput.svelte';

  let { request = $bindable(null), ondone }: { request?: BulkTagRequest | null; ondone?: () => void } = $props();
  let el: HTMLDialogElement | undefined = $state();
  let tags = $state<string[]>([]);
  let known = $state<string[]>([]);

  $effect(() => {
    if (request && el && !el.open) {
      tags = sortTags(request.tags);
      el.showModal();
      void readKnown();
    } else if (!request && el?.open) el.close();
  });
  // Read at each opening: the shell keeps this window for as long as the app runs.
  async function readKnown() {
    try {
      known = meetingTags(await api.listTags()).map((x) => x.tag);
    } catch {
      known = [];
    }
  }

  let queue: Promise<unknown> = Promise.resolve();
  function change(next: string[]) {
    const ids = request?.ids ?? [];
    const before = tags;
    const add = next.filter((x) => !before.some((y) => tagKey(x) === tagKey(y)));
    const remove = before.filter((x) => !next.some((y) => tagKey(x) === tagKey(y)));
    if (!ids.length || (!add.length && !remove.length)) return;
    tags = next;
    queue = queue.then(async () => {
      try {
        await api.tagMeetings(ids, add, remove);
        if (add.length) toast(tn(ids.length, 'Étiquette « {tag} » ajoutée à {n} réunion.', 'Étiquette « {tag} » ajoutée à {n} réunions.', { tag: add.join(', ') }));
        else toast(tn(ids.length, 'Étiquette « {tag} » retirée de {n} réunion.', 'Étiquette « {tag} » retirée de {n} réunions.', { tag: remove.join(', ') }));
        ondone?.();
      } catch (e) {
        tags = before;
        toastError(e);
      }
    });
  }
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); request = null; }} aria-labelledby="bulk-tags-title" aria-describedby="bulk-tags-help">
  {#if request}
    <h2 id="bulk-tags-title">{tn(request.ids.length, 'Étiquettes de {n} réunion', 'Étiquettes de {n} réunions')}</h2>
    <p id="bulk-tags-help" class="muted small">{t('Une étiquette ajoutée va sur chaque réunion sélectionnée ; une étiquette retirée (×) quitte chacune d’elles.')}</p>
    <TagInput
      bind:values={() => tags, change}
      label={t('Étiquettes des réunions sélectionnées')}
      placeholder={t('Ajouter une étiquette…')}
      suggestions={known}
      maxlength={MAX_TAG_CHARS}
    />
    <div class="row actions">
      <button type="button" class="btn" onclick={() => (request = null)}>{t('Fermer')}</button>
    </div>
  {/if}
</dialog>

<style>
  dialog { width: min(460px, calc(100vw - 32px)); padding: 22px 22px 18px; border: 1px solid var(--line); border-radius: 16px; background: var(--surface); color: var(--text); box-shadow: var(--shadow); overflow: visible; }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  dialog[open] { display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: var(--fs-h3); }
  .actions { justify-content: flex-end; gap: 8px; margin-top: 6px; }
</style>
