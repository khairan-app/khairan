<script lang="ts">
  // The formatting bar above a note's body. A button does not take the focus (its `mousedown` is
  // cancelled): the editor keeps its selection, the command applies to it, and typing goes on.
  import type { EditorView } from '@codemirror/view';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import { insertLink, insertTable, setBlock, toggleMark, type StateCommand } from '../editor/format';
  import Icon from './Icon.svelte';

  let { view, compact = false, onattach }: { view: EditorView | null; compact?: boolean; onattach?: () => void } = $props();

  type Button = { label: string; key?: string; glyph?: string; icon?: string; command: StateCommand };

  // Labels are read at render: the UI language can change while the app runs.
  const buttons = $derived<Button[]>([
    { label: t('Gras'), key: 'B', glyph: 'B', command: toggleMark('bold') },
    { label: t('Italique'), key: 'I', glyph: 'I', command: toggleMark('italic') },
    { label: t('Barré'), glyph: 'S', command: toggleMark('strike') },
    { label: t('Code'), key: 'E', glyph: '<>', command: toggleMark('code') },
    { label: t('Lien'), key: 'K', icon: 'link', command: insertLink },
    { label: t('Liste à puces'), glyph: '•', command: setBlock('bullet') },
    { label: t('Liste numérotée'), glyph: '', command: setBlock('ordered') },
    { label: t('Liste de cases'), glyph: '☐', command: setBlock('task') },
    { label: t('Citation'), glyph: '❝', command: setBlock('quote') },
    { label: t('Tableau'), glyph: '⊞', command: insertTable },
  ]);

  function run(command: StateCommand) {
    if (!view) return;
    command({ state: view.state, dispatch: (tr) => view?.dispatch(tr) });
    view.focus();
  }
</script>

<div class="fbar" class:compact role="toolbar" aria-label={t('Mise en forme')}>
  {#each buttons as b (b.label)}
    <button
      type="button"
      class="fbtn"
      class:bold={b.glyph === 'B'}
      class:italic={b.glyph === 'I'}
      class:strike={b.glyph === 'S'}
      class:mono={b.glyph === '<>'}
      aria-label={b.label}
      title={b.key ? `${b.label} (${modKey}${b.key})` : b.label}
      onmousedown={(e) => e.preventDefault()}
      onclick={() => run(b.command)}
    >
      {#if b.icon}<Icon name={b.icon} size={14} />{:else}<span aria-hidden="true" class:ordered={b.label === t('Liste numérotée')}>{b.glyph}</span>{/if}
    </button>
  {/each}
  {#if onattach}
    <span class="fsep" aria-hidden="true"></span>
    <button
      type="button"
      class="fbtn"
      aria-label={t('Joindre un fichier')}
      title={t('Joindre un fichier')}
      onmousedown={(e) => e.preventDefault()}
      onclick={onattach}
    ><Icon name="paperclip" size={14} /></button>
  {/if}
</div>

<style>
  .fbar { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; padding: 6px 24px; border-bottom: 1px solid var(--line); }
  .fbar.compact { padding: 3px 6px; gap: 1px; }
  .fbar.compact .fbtn { min-width: 24px; height: 22px; padding: 0 4px; }
  .fbtn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 28px;
    height: 26px;
    padding: 0 6px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--text-2);
    font: inherit;
    font-size: var(--fs-meta);
    cursor: pointer;
  }
  .fbtn:hover { background: var(--hover); color: var(--text); }
  .fsep { width: 1px; height: 16px; background: var(--line); margin: 0 4px; }
  .bold { font-weight: 700; }
  .italic { font-style: italic; }
  .strike { text-decoration: line-through; }
  .mono { font-family: var(--mono); }
  /* "1." drawn by CSS: axe reads a text glyph as visible text missing from the button's name. */
  .ordered::before { content: '1.'; }
</style>
