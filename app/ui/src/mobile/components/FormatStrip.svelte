<script lang="ts">
  // The bar above the keyboard. No button takes the focus: the keyboard stays, and what is typed
  // next goes where it would have gone. « Aa » opens the shapes of a line in the same place.
  import { redo, undo } from '@codemirror/commands';
  import type { EditorView } from '@codemirror/view';
  import { insertLink, setBlock, toggleMark, type Block, type StateCommand } from '../../lib/editor/format';
  import { t } from '../../lib/i18n.svelte';
  import type { BlockHere } from '../blockHere';
  import Ico from './Ico.svelte';

  let {
    view,
    here,
    canTag,
    onphoto,
    onfile,
    ontags,
  }: {
    view: EditorView | null;
    /** What the caret is in. */
    here: BlockHere;
    canTag: boolean;
    onphoto: () => void;
    onfile: () => void;
    ontags: () => void;
  } = $props();
  let shapes = $state(false);

  const run = (command: StateCommand) => () => {
    if (!view) return;
    command({ state: view.state, dispatch: (tr) => view!.dispatch(tr) });
    view.focus();
  };
  const step = (command: (v: EditorView) => boolean) => () => {
    if (view) command(view);
  };
  /** On a chosen text: a link to a page. Otherwise the list of the notes, meetings and projects. */
  function link() {
    if (!view) return;
    if (!view.state.selection.main.empty) return run(insertLink)();
    const at = view.state.selection.main.from;
    view.dispatch({ changes: { from: at, insert: '[[' }, selection: { anchor: at + 2 }, userEvent: 'input.type', scrollIntoView: true });
    view.focus();
  }
  const SHAPES: [Block, string][] = $derived([
    ['paragraph', t('Texte')],
    ['h1', t('Titre 1')],
    ['h2', t('Titre 2')],
    ['h3', t('Titre 3')],
    ['ordered', t('Liste numérotée')],
    ['quote', t('Citation')],
  ]);
  const hold = (e: Event) => e.preventDefault();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions (only keeps the focus in the text) -->
<div class="fmt" onmousedown={hold}>
  {#if shapes}
    <div class="strip" role="toolbar" aria-label={t('Mise en forme')}>
      <button type="button" class="b" aria-label={t('Retour à la barre')} onclick={() => (shapes = false)}><Ico name="back" size={20} stroke={2} /></button>
      {#each SHAPES as [block, name] (block)}
        <button type="button" class="w" class:on={here === block} aria-pressed={here === block} onclick={run(setBlock(block))}>{name}</button>
      {/each}
      <button type="button" class="w it" onclick={run(toggleMark('italic'))}>{t('Italique')}</button>
      <button type="button" class="w st2" onclick={run(toggleMark('strike'))}>{t('Barré')}</button>
    </div>
  {:else}
    <div class="strip" role="toolbar" aria-label={t('Mise en forme')}>
      <button type="button" class="b" class:on={here === 'task'} aria-pressed={here === 'task'} aria-label={t('Liste de cases')} onclick={run(setBlock('task'))}><Ico name="task" size={22} /></button>
      <button type="button" class="b" class:on={here === 'bullet'} aria-pressed={here === 'bullet'} aria-label={t('Liste à puces')} onclick={run(setBlock('bullet'))}><Ico name="bullets" size={22} /></button>
      <button type="button" class="b" aria-label={t('Gras')} onclick={run(toggleMark('bold'))}><b aria-hidden="true">B</b></button>
      <button type="button" class="b" aria-label={t('Titres et autres formes')} onclick={() => (shapes = true)}><span aria-hidden="true">Aa</span></button>
      <button type="button" class="b" aria-label={t('Annuler la frappe')} onclick={step(undo)}><Ico name="undo" size={21} /></button>
      <button type="button" class="b" aria-label={t('Rétablir la frappe')} onclick={step(redo)}><Ico name="redo" size={21} /></button>
      <button type="button" class="b" aria-label={t('Lien vers une note, une réunion ou une page')} onclick={link}><Ico name="link" size={21} /></button>
      <button type="button" class="b" aria-label={t('Ajouter une photo')} onclick={onphoto}><Ico name="camera" size={22} /></button>
      <button type="button" class="b" aria-label={t('Joindre un fichier')} onclick={onfile}><Ico name="paperclip" size={21} /></button>
      <button type="button" class="b" aria-label={t('Étiquettes')} disabled={!canTag} onclick={ontags}><Ico name="tag" size={21} /></button>
    </div>
  {/if}
  <button type="button" class="b hide" aria-label={t('Fermer le clavier')} onclick={() => (document.activeElement as HTMLElement | null)?.blur()}><Ico name="hidekb" size={22} /></button>
</div>

<style>
  .fmt { display: grid; grid-template-columns: minmax(0, 1fr) auto; height: calc(var(--touch) + 3px); background: var(--bg); border-top: 1px solid var(--line-strong); color: var(--text-2); }
  .strip { display: flex; align-items: center; padding-left: 7px; overflow: auto hidden; scrollbar-width: none; }
  .strip::-webkit-scrollbar { display: none; }
  .b, .w { position: relative; display: grid !important; flex: none; place-items: center; height: calc(var(--touch) + 2px); }
  .b { width: 44px; font-size: 18px !important; }
  :global(.android) .b { width: 48px; }
  .b b { font-weight: 700; }
  .w { padding: 0 13px !important; font-size: 15px !important; }
  .w.it { font-style: italic; }
  .w.st2 { text-decoration: line-through; }
  .on { color: var(--accent-text) !important; }
  .on::before { content: ''; position: absolute; z-index: -1; inset: 6px 4px; border-radius: 10px; background: var(--accent-soft-2); }
  .b, .w, .fmt { isolation: isolate; }
  .hide { border-left: 1px solid var(--line) !important; }
</style>
