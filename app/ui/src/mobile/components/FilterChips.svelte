<script lang="ts">
  // What narrows a list of notes or of meetings. A few projects and tags have a chip each, chosen one at a time. More of them
  // would be a row to slide without end: one chip then opens the list of the projects, another the list of the tags, and
  // what is chosen in each narrows together.
  import type { Snippet } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { pickable, projectName, projects } from '../../lib/projects.svelte';
  import type { TagCount } from '../../lib/types';
  import { selectDialog } from '../../lib/ui.svelte';
  import Ico from './Ico.svelte';
  import PickChip from './PickChip.svelte';

  type Props = {
    label: string;
    everything: boolean;
    /** The number of a project, `none` for what is in no project, or nothing. */
    project: string;
    tag: string;
    tags: TagCount[];
    /** What is in no project can be asked for. */
    loose?: boolean;
    onall: () => void;
    onproject: (project: string) => void;
    ontag: (tag: string) => void;
    children?: Snippet;
  };
  let { label, everything, project, tag, tags, loose = false, onall, onproject, ontag, children }: Props = $props();

  /** About two widths of a phone. */
  const MOST = 6;
  const choices = $derived(pickable(projects.list, Number(project)));
  const many = $derived(choices.length + tags.length > MOST);

  /** A second tap on a chip takes its filter away. */
  function only(on: boolean, narrow: () => void) {
    onall();
    if (!on) narrow();
  }
  async function pick(title: string, options: { value: string; label: string }[], value: string, narrow: (value: string) => void) {
    const chosen = await selectDialog({ title, label: title, options, value });
    if (chosen !== null) narrow(chosen);
  }
  const pickProject = () =>
    pick(
      t('Projets'),
      [{ value: '', label: t('Tous les projets') }, ...choices.map((p) => ({ value: String(p.id), label: p.name })), ...(loose ? [{ value: 'none', label: t('Sans projet') }] : [])],
      project,
      onproject,
    );
  const pickTag = () => pick(t('Étiquettes'), [{ value: '', label: t('Toutes les étiquettes') }, ...tags.map((x) => ({ value: x.tag, label: x.tag }))], tag, ontag);
</script>

<div class="cps" role="group" aria-label={label}>
  <button type="button" class="cp f tap" class:on={everything} aria-pressed={everything} onclick={onall}>{t('Toutes')}</button>
  {@render children?.()}
  {#if many}
    {#if choices.length || project}<PickChip label={project === 'none' ? t('Sans projet') : (projectName(projects.list, Number(project)) ?? t('Projets'))} chosen={!!project} onclick={() => void pickProject()} />{/if}
    {#if tags.length || tag}<PickChip label={tag || t('Étiquettes')} chosen={!!tag} onclick={() => void pickTag()} />{/if}
  {:else}
    {#if project === 'none'}<button type="button" class="cp f tap on" aria-pressed="true" onclick={onall}>{t('Sans projet')}</button>{/if}
    {#each choices as p (p.id)}
      {@const on = project === String(p.id)}
      <button type="button" class="cp f tap" class:on aria-pressed={on} onclick={() => only(on, () => onproject(String(p.id)))}><Ico name="project" size={15} stroke={1.8} /><span>{p.name}</span></button>
    {/each}
    {#each tags as x (x.tag)}
      {@const on = tag === x.tag}
      <button type="button" class="cp f tap" class:on aria-pressed={on} onclick={() => only(on, () => ontag(x.tag))}><Ico name="tag" size={15} stroke={1.8} /><span>{x.tag}</span></button>
    {/each}
  {/if}
</div>
