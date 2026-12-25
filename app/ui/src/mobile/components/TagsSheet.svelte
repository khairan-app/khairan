<script lang="ts">
  // The tags of a note or of a meeting: each change is saved at once, one after the other.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { cleanTag, matchingTags, MAX_TAG_CHARS, tagKey } from '../../lib/tags';
  import { TagSaves } from '../../lib/tagSaves.svelte';
  import { sheets } from '../sheets.svelte';
  import Ico from './Ico.svelte';
  import Sheet from './Sheet.svelte';

  let { of, id, tags }: { of: 'note' | 'meeting'; id: string; tags: string[] } = $props();
  let saved = $derived(tags);
  let draft = $state('');
  let known = $state<string[]>([]);
  onMount(() => void api.listTags().then((l) => (known = (l ?? []).map((x) => x.tag)), () => {}));
  const saves = new TagSaves(async (next) => {
    const kept = await (of === 'note' ? api.setMemoTags(Number(id), next) : api.setMeetingTags(id, next));
    saved = kept;
    return kept;
  });
  const shown = $derived(saves.pending ?? saved);
  const offered = $derived(matchingTags(known, draft, shown, 12));
  function add(raw: string) {
    const tag = cleanTag(raw)?.slice(0, MAX_TAG_CHARS);
    draft = '';
    if (tag && !shown.some((x) => tagKey(x) === tagKey(tag))) saves.save([...shown, tag], shown);
  }
  const remove = (tag: string) => saves.save(shown.filter((x) => x !== tag), shown);
</script>

<Sheet title={t('Étiquettes')} onclose={() => (sheets.tags = null)} closeButton>
  <form onsubmit={(e) => { e.preventDefault(); add(draft); }}>
    <span class="boxed"><input class="inp" bind:value={draft} maxlength={MAX_TAG_CHARS} placeholder={t('Ajouter une étiquette')} aria-label={t('Ajouter une étiquette')} enterkeyhint="done" autocapitalize="off" autocomplete="off" /></span>
  </form>
  {#if shown.length}
    <h3 class="st up">{t('Posées')}</h3>
    <div class="cps wrapped">
      {#each shown as tag (tag)}
        <button type="button" class="cp f on tap" aria-label={t('Retirer l’étiquette {tag}', { tag })} onclick={() => remove(tag)}>{tag}<Ico name="x" size={14} stroke={2.2} /></button>
      {/each}
    </div>
  {/if}
  {#if offered.length}
    <h3 class="st up">{t('Déjà utilisées')}</h3>
    <div class="cps wrapped">
      {#each offered as tag (tag)}
        <button type="button" class="cp f tap" onclick={() => add(tag)}><Ico name="plus" size={14} stroke={2} />{tag}</button>
      {/each}
    </div>
  {/if}
</Sheet>
