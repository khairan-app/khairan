<script lang="ts">
  // The formatting bar above a note's body. A button does not take the focus (its `mousedown` is
  // cancelled): the editor keeps its selection, the command applies to it, and typing goes on.
  import type { EditorView } from '@codemirror/view';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import { insertLink, insertTable, setBlock, toggleMark, type StateCommand } from '../editor/format';
  import AiMenu, { type AiControl } from './AiMenu.svelte';
  import Icon from './Icon.svelte';
  import Menu, { type MenuItem } from './Menu.svelte';

  type DictateControl = {
    state: 'idle' | 'recording' | 'transcribing';
    disabled?: boolean;
    toggle: () => void;
    cancel: () => void;
  };

  type FindControl = {
    open: boolean;
    toggle: () => void;
  };

  type OutlineControl = {
    count: number;
    open: boolean;
    toggle: () => void;
  };

  let {
    view,
    compact = false,
    onattach,
    dictate,
    ai,
    find,
    outline,
  }: {
    view: EditorView | null;
    compact?: boolean;
    onattach?: () => void;
    dictate?: DictateControl;
    ai?: AiControl;
    find?: FindControl;
    outline?: OutlineControl;
  } = $props();

  /** `spill`: in a narrow panel, it waits in the « … » menu (see the overflow menu below). */
  type Button = { label: string; key?: string; glyph?: string; icon?: string; command: StateCommand; spill?: boolean };

  // Labels are read at render: the UI language can change while the app runs.
  const buttons = $derived<Button[]>([
    { label: t('Gras'), key: 'B', glyph: 'B', command: toggleMark('bold') },
    { label: t('Italique'), key: 'I', glyph: 'I', command: toggleMark('italic') },
    { label: t('Barré'), glyph: 'S', command: toggleMark('strike'), spill: true },
    { label: t('Code'), key: 'E', glyph: '<>', command: toggleMark('code'), spill: true },
    { label: t('Lien'), key: 'K', icon: 'link', command: insertLink },
    { label: t('Liste à puces'), glyph: '•', command: setBlock('bullet'), spill: true },
    { label: t('Liste numérotée'), glyph: '', command: setBlock('ordered'), spill: true },
    { label: t('Liste de cases'), glyph: '☐', command: setBlock('task'), spill: true },
    { label: t('Citation'), glyph: '❝', command: setBlock('quote'), spill: true },
    { label: t('Tableau'), glyph: '⊞', command: insertTable, spill: true },
  ]);

  // The « … » menu of a narrow panel: the commands that do not fit in the line, and the attachment and
  // the outline, as menu items that run the same commands.
  const overflow = $derived<MenuItem[]>([
    ...buttons.filter((b) => b.spill).map((b) => ({ label: b.label, action: () => run(b.command) })),
    ...(onattach ? [{ label: t('Joindre un fichier'), action: () => onattach?.(), separatorBefore: true }] : []),
    ...(outline && outline.count > 0 ? [{ label: t('Plan de la note'), action: () => outline?.toggle() }] : []),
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
      class:spill={b.spill}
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
      class="fbtn spill"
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
      <span class="flabel">{dictate.state === 'recording' ? t('Arrêter la dictée') : dictate.state === 'transcribing' ? t('Transcription…') : t('Dicter ici')}</span>
    </button>
    {#if dictate.state === 'recording' || dictate.state === 'transcribing'}
      <button
        type="button"
        class="fbtn"
        data-memo-dictate-cancel
        aria-label={t('Annuler la dictée')}
        title={t('Annuler la dictée')}
        onmousedown={(e) => e.preventDefault()}
        onclick={dictate.cancel}
      ><span class="flabel">{t('Annuler')}</span><span class="ficon" aria-hidden="true"><Icon name="x" size={13} /></span></button>
    {/if}
  {/if}
  {#if ai}
    {#if !onattach && !dictate}<span class="fsep" aria-hidden="true"></span>{/if}
    <AiMenu {ai} {view} />
  {/if}
  {#if find || (outline && outline.count > 0)}
    <span class="fsep" aria-hidden="true"></span>
  {/if}
  {#if find}
    <button
      type="button"
      class="fbtn"
      class:active={find.open}
      aria-pressed={find.open}
      aria-label={t('Rechercher dans la note')}
      title={`${t('Rechercher dans la note')} (${modKey}F)`}
      data-note-find-toggle
      onmousedown={(e) => e.preventDefault()}
      onclick={find.toggle}
    ><Icon name="search" size={14} /></button>
  {/if}
  {#if outline && outline.count > 0}
    <button
      type="button"
      class="fbtn fdictate spill"
      class:active={outline.open}
      aria-expanded={outline.open}
      aria-label={t('Plan de la note')}
      title={t('Plan de la note')}
      data-note-outline-toggle
      onmousedown={(e) => e.preventDefault()}
      onclick={outline.toggle}
    >
      <Icon name="sidebar" size={14} />
      <span class="flabel">{t('Plan')}</span>
    </button>
  {/if}
  <span class="overflow">
    <Menu icon="dots" items={overflow} title={t('Autres options de mise en forme')} />
  </span>
</div>

<style>
  .fbar { display: flex; flex-wrap: wrap; align-items: center; gap: 2px; padding: 6px 24px; border-bottom: 1px solid var(--line); }
  .fbar.compact { padding: 3px 6px; gap: 1px; }
  .fbar.compact :global(.fbtn) { min-width: 24px; height: 22px; padding: 0 4px; }
  .fbar :global(:where(.fbtn)) {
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
  .fbar :global(:where(.fbtn):hover) { background: var(--hover); color: var(--text); }
  .fbar :global(:where(.fbtn).active) { background: var(--accent-soft-2); color: var(--accent-text); }
  .fbar :global(:where(.fbtn):disabled) { opacity: 0.5; cursor: default; }
  .fbar :global(:where(.fdictate)) { gap: 5px; padding: 0 8px; }
  .fbar :global(:where(.fdictate).recording) { background: var(--err-soft); color: var(--err-text); font-weight: 600; }
  .fbar :global(:where(.fdictate).recording:hover) { background: var(--err-soft); color: var(--err-text); }
  .fbar :global(:where(.fdictate).transcribing) { color: var(--accent-text); }
  .fsep { width: 1px; height: 16px; background: var(--line); margin: 0 4px; }
  .bold { font-weight: 700; }
  .italic { font-style: italic; }
  .strike { text-decoration: line-through; }
  .mono { font-family: var(--mono); }
  /* "1." drawn by CSS: axe reads a text glyph as visible text missing from the button's name. */
  .ordered::before { content: '1.'; }
  .ficon, .overflow { display: none; }
  /* A note's panel short of a few pixels for the whole bar (625 px in French, 660 in English): « Plan »
     keeps its icon and its name, without its label, so that the bar holds on one line. */
  @container note (min-width: 481px) and (max-width: 660px) {
    .fbar { padding-right: 8px; }
    .fbar [data-note-outline-toggle] { min-width: 24px; padding: 0 5px; }
    .fbar [data-note-outline-toggle] .flabel { display: none; }
  }
  /* A narrow panel (the note's, `container: note` in MemoEditor; elsewhere the bar stays as it is): one
     line. The commands marked `spill` and the attachment and the outline wait in the « … » menu, the
     labels go, and the icons keep the line (issue #1254). */
  @container note (max-width: 480px) {
    .fbar { gap: 1px; padding: 4px 8px; }
    .fsep, .spill, .fbar :global(:where(.flabel)) { display: none; }
    .ficon, .overflow { display: inline-flex; }
    .fbar :global(:where(.fbtn)) { min-width: 26px; padding: 0 5px; }
    .fbar :global(:where(.fdictate)) { gap: 0; padding: 0 5px; }
  }
</style>
