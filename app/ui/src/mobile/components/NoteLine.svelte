<script lang="ts">
  // A note in a list. A long press opens its menu; slid to the left it goes to the trash, to the
  // right it is pinned.
  import { i18n, t } from '../../lib/i18n.svelte';
  import { togglePin } from '../../lib/memoActions';
  import { memoExcerpt, memoListLabel } from '../../lib/memos';
  import { projectName, projects } from '../../lib/projects.svelte';
  import type { MemoSummary } from '../../lib/types';
  import { line } from '../gestures';
  import { isBeside } from '../nav.svelte';
  import { openNotePage, trashNote } from '../noteActions';
  import { time, tn } from '../numbers';
  import { sheets } from '../sheets.svelte';
  import { picturesOf, type Pictures } from '../thumbs.svelte';
  import Ico from './Ico.svelte';

  let { note, when = time(note.updated_at) }: { note: MemoSummary; when?: string } = $props();
  const project = $derived(projectName(projects.list, note.project_id));
  const excerpt = $derived(memoExcerpt(note, 160));
  let pictures = $state.raw<Pictures>({ count: 0, url: null });

  /** Reads the pictures of the note once its line is in view. */
  function seen(el: HTMLElement, m: MemoSummary) {
    let current = m;
    let near = false;
    const show = () => {
      const asked = current.revision;
      void picturesOf(current).then((p) => asked === current.revision && (pictures = p));
    };
    const io = new IntersectionObserver(([e]) => {
      if (near || !e.isIntersecting) return;
      near = true;
      show();
    });
    io.observe(el);
    return {
      update(next: MemoSummary) {
        // A photo that comes from another device changes nothing but the revision.
        const changed = next.revision !== current.revision || next.confidential !== current.confidential;
        current = next;
        if (changed && near) show();
      },
      destroy: () => io.disconnect(),
    };
  }
</script>

<li class="ln" use:line={{ onHold: () => (sheets.note = note), onLeft: () => void trashNote(note.id), onRight: () => void togglePin(note) }} use:seen={note}>
  <span class="under pin" aria-hidden="true"><Ico name="pin" size={20} />{note.pinned_at ? t('Désépingler') : t('Épingler')}</span>
  <span class="under del" aria-hidden="true">{t('Supprimer')}<Ico name="trash" size={20} /></span>
  <button type="button" data-slide data-note={note.id} aria-current={isBeside('note', note.id)} onclick={() => openNotePage(note.id)}>
    <span class="it">
      <b>{memoListLabel(note, i18n.lang)}</b>
      <time datetime={note.updated_at}>{when}</time>
      {#if excerpt}<p class:wide={!pictures.url}>{excerpt}</p>{/if}
      {#if pictures.url}<img class="thumb" src={pictures.url} alt="" />{/if}
      {#if project || note.tags.length || note.confidential || pictures.count}
        <span class="tgs">
          {#if note.confidential}<span class="cp"><Ico name="lock" size={14} stroke={1.8} />{t('Confidentielle')}</span>{t('Reste sur ce téléphone')}{/if}
          {#if project}<span class="cp"><Ico name="project" size={14} stroke={1.8} /><span>{project}</span></span>{/if}
          {#each note.tags as tag (tag)}<span class="cp"><Ico name="tag" size={14} stroke={1.8} /><span>{tag}</span></span>{/each}
          {#if pictures.count}<span class="cp"><Ico name="image" size={14} stroke={1.8} />{tn(pictures.count, '{n} photo', '{n} photos')}</span>{/if}
        </span>
      {/if}
    </span>
  </button>
</li>
