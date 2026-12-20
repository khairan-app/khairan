<script lang="ts">
  // The formatting bar above a note's body. A button does not take the focus (its `mousedown` is
  // cancelled): the editor keeps its selection, the command applies to it, and typing goes on.
  import type { EditorView } from '@codemirror/view';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import { insertLink, insertTable, setBlock, toggleMark, type StateCommand } from '../editor/format';
  import Icon from './Icon.svelte';

  type DictateControl = {
    state: 'idle' | 'recording' | 'transcribing';
    disabled?: boolean;
    toggle: () => void;
    cancel: () => void;
  };

  type RewriteControl = {
    pending: boolean;
    disabled: boolean;
    reason?: string;
    run: () => void;
  };

  let {
    view,
    compact = false,
    onattach,
    dictate,
    rewrite,
  }: { view: EditorView | null; compact?: boolean; onattach?: () => void; dictate?: DictateControl; rewrite?: RewriteControl } = $props();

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
  {#if dictate}
    {#if !onattach}<span class="fsep" aria-hidden="true"></span>{/if}
    <button
      type="button"
      class="fbtn fdictate"
      class:recording={dictate.state === 'recording'}
      class:transcribing={dictate.state === 'transcribing'}
      data-memo-dictate
      disabled={dictate.disabled || dictate.state === 'transcribing'}
      aria-pressed={dictate.state === 'recording'}
      aria-label={dictate.state === 'recording' ? t('Arrêter la dictée') : dictate.state === 'transcribing' ? t('Transcription…') : t('Dicter ici')}
      title={dictate.state === 'recording' ? t('Arrêter la dictée') : dictate.state === 'transcribing' ? t('Transcription…') : t('Dicter ici')}
      onmousedown={(e) => e.preventDefault()}
      onclick={dictate.toggle}
    >
      <Icon name={dictate.state === 'recording' ? 'stop' : 'mic'} size={14} />
      <span>{dictate.state === 'recording' ? t('Arrêter la dictée') : dictate.state === 'transcribing' ? t('Transcription…') : t('Dicter ici')}</span>
    </button>
    {#if dictate.state === 'recording'}
      <button
        type="button"
        class="fbtn"
        data-memo-dictate-cancel
        aria-label={t('Annuler la dictée')}
        title={t('Annuler la dictée')}
        onmousedown={(e) => e.preventDefault()}
        onclick={dictate.cancel}
      >{t('Annuler')}</button>
    {/if}
  {/if}
  {#if rewrite}
    {#if !onattach && !dictate}<span class="fsep" aria-hidden="true"></span>{/if}
    <button
      type="button"
      class="fbtn fdictate"
      class:transcribing={rewrite.pending}
      data-memo-rewrite
      disabled={rewrite.disabled || rewrite.pending}
      aria-label={rewrite.pending ? t('Reformulation…') : t('Reformuler')}
      title={rewrite.reason || (rewrite.pending ? t('Reformulation…') : t('Reformuler'))}
      onmousedown={(e) => e.preventDefault()}
      onclick={rewrite.run}
    >
      <Icon name="ask" size={14} />
      <span>{rewrite.pending ? t('Reformulation…') : t('Reformuler')}</span>
    </button>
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
  .fbtn:disabled { opacity: 0.5; cursor: default; }
  .fdictate { gap: 5px; padding: 0 8px; }
  .fdictate.recording { background: var(--err-soft); color: var(--err-text); font-weight: 600; }
  .fdictate.recording:hover { background: var(--err-soft); color: var(--err-text); }
  .fdictate.transcribing { color: var(--accent-text); }
  .fsep { width: 1px; height: 16px; background: var(--line); margin: 0 4px; }
  .bold { font-weight: 700; }
  .italic { font-style: italic; }
  .strike { text-decoration: line-through; }
  .mono { font-family: var(--mono); }
  /* "1." drawn by CSS: axe reads a text glyph as visible text missing from the button's name. */
  .ordered::before { content: '1.'; }
</style>
