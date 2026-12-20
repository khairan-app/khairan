<script lang="ts">
  // Side outline of a note's Markdown headings (#1174).
  import { t } from '../../lib/i18n.svelte';
  import type { NoteHeading } from '../../lib/editor/noteTools';
  import Icon from '../../lib/components/Icon.svelte';

  let {
    headings,
    onJump,
    onClose,
  }: {
    headings: readonly NoteHeading[];
    onJump: (from: number) => void;
    onClose: () => void;
  } = $props();

  const minLevel = $derived(headings.reduce((min, h) => Math.min(min, h.level), 6));
</script>

<aside class="outline-pane" aria-label={t('Plan de la note')} data-note-outline>
  <header class="outline-head">
    <strong class="grow">{t('Plan')}</strong>
    <button type="button" class="close-btn" aria-label={t('Fermer le plan')} onclick={onClose}>
      <Icon name="x" size={13} />
    </button>
  </header>
  <nav class="outline-list scroll" aria-label={t('Titres de la note')}>
    <ul>
      {#each headings as h, i (`${h.from}-${i}`)}
        <li>
          <button
            type="button"
            class="outline-item"
            style:padding-left={`${8 + (h.level - minLevel) * 12}px`}
            data-note-outline-item={i}
            onclick={() => onJump(h.from)}
          >{h.text}</button>
        </li>
      {/each}
    </ul>
  </nav>
</aside>

<style>
  .outline-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--bg);
  }
  .outline-head {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 10px 14px;
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-meta);
  }
  .close-btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-2);
    cursor: pointer;
  }
  .close-btn:hover { background: var(--hover); color: var(--text); }
  .outline-list { flex: 1; min-height: 0; padding: 6px; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 1px; }
  .outline-item {
    display: block;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--fs-meta);
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .outline-item:hover,
  .outline-item:focus-visible { background: var(--hover); color: var(--text); }
  @media (max-width: 820px) {
    .outline-pane { border-left: 0; border-top: 1px solid var(--line); }
  }
</style>
