<script lang="ts">
  // The formatting bar above a note's body. A button does not take the focus (its `mousedown` is
  // cancelled): the editor keeps its selection, the command applies to it, and typing goes on.
  import { tick } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { t } from '../i18n.svelte';
  import { modKey } from '../platform';
  import { insertLink, insertTable, setBlock, toggleMark, type StateCommand } from '../editor/format';
  import type { MemoAssistAction } from '../types';
  import Icon from './Icon.svelte';
  import Menu, { type MenuItem } from './Menu.svelte';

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

  type AssistControl = {
    pending: boolean;
    disabled: boolean;
    reason?: string;
    run: (action: MemoAssistAction, targetLang?: string) => void;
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
    rewrite,
    assist,
    find,
    outline,
  }: {
    view: EditorView | null;
    compact?: boolean;
    onattach?: () => void;
    dictate?: DictateControl;
    rewrite?: RewriteControl;
    assist?: AssistControl;
    find?: FindControl;
    outline?: OutlineControl;
  } = $props();

  let assistOpen = $state(false);
  let assistHasSelection = $state(false);
  let assistRoot: HTMLElement | undefined = $state();
  let assistTrigger: HTMLButtonElement | undefined = $state();
  let assistMenu: HTMLElement | undefined = $state();
  const assistMenuId = $props.id();

  type AssistItem = { label: string; action: MemoAssistAction; targetLang?: string; separatorBefore?: boolean };
  const assistItems = $derived<AssistItem[]>([
    { label: t('Corriger l’orthographe'), action: 'fix' },
    { label: t('Clarifier'), action: 'clarify' },
    { label: t('Raccourcir'), action: 'shorten' },
    { label: t('Développer'), action: 'expand' },
    { label: t('Structurer'), action: 'structure' },
    { label: t('Traduire en anglais'), action: 'translate', targetLang: 'en' },
    { label: t('Traduire en français'), action: 'translate', targetLang: 'fr' },
    { label: t('Proposer des liens'), action: 'link', separatorBefore: true },
    { label: t('Extraire les actions'), action: 'extract_actions' },
  ]);

  async function toggleAssistMenu() {
    if (!assist || assist.disabled || assist.pending) return;
    if (assistOpen) {
      assistOpen = false;
      return;
    }
    const sel = view?.state.selection.main;
    assistHasSelection = !!sel && sel.from < sel.to && view!.state.sliceDoc(sel.from, sel.to).trim().length > 0;
    assistOpen = true;
    await tick();
    assistMenu?.querySelector<HTMLElement>('[role="menuitem"]')?.focus();
  }

  function closeAssistMenu(refocus: boolean) {
    if (refocus) assistTrigger?.focus();
    assistOpen = false;
  }

  function pickAssist(item: AssistItem) {
    assistOpen = false;
    assist?.run(item.action, item.targetLang);
  }

  function onAssistWindowClick(e: MouseEvent) {
    if (assistOpen && assistRoot && !assistRoot.contains(e.target as Node)) assistOpen = false;
  }

  function onAssistKeydown(e: KeyboardEvent) {
    if (!assistOpen) return;
    if (e.key === 'Escape') {
      e.stopPropagation();
      closeAssistMenu(true);
      return;
    }
    const items = Array.from(assistMenu?.querySelectorAll<HTMLElement>('[role="menuitem"]') ?? []);
    if (items.length === 0) return;
    const cur = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      items[(cur + 1) % items.length]?.focus();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      items[(cur - 1 + items.length) % items.length]?.focus();
    } else if (e.key === 'Home') {
      e.preventDefault();
      items[0]?.focus();
    } else if (e.key === 'End') {
      e.preventDefault();
      items[items.length - 1]?.focus();
    } else if (e.key === 'Tab') {
      closeAssistMenu(false);
    }
  }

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
      <span class="flabel">{rewrite.pending ? t('Reformulation…') : t('Reformuler')}</span>
    </button>
  {/if}
  {#if assist}
    <div class="assist-wrap" bind:this={assistRoot}>
      <button
        bind:this={assistTrigger}
        type="button"
        class="fbtn fdictate"
        class:transcribing={assist.pending}
        data-memo-assist-trigger
        disabled={assist.disabled || assist.pending}
        aria-haspopup="menu"
        aria-expanded={assistOpen}
        aria-controls={assistOpen ? `${assistMenuId}-menu` : undefined}
        aria-label={assist.pending ? t('Assistant en cours…') : t('Assistant IA')}
        title={assist.reason || (assist.pending ? t('Assistant en cours…') : t('Demander à l’agent d’éditer, lier ou extraire des actions'))}
        onmousedown={(e) => e.preventDefault()}
        onclick={() => void toggleAssistMenu()}
      >
        <span aria-hidden="true">✨</span>
        <span class="flabel">{assist.pending ? t('Assistant…') : t('Assistant')}</span>
      </button>
      {#if assistOpen}
        <div
          class="assist-menu"
          id={`${assistMenuId}-menu`}
          role="menu"
          tabindex="-1"
          aria-label={t('Actions de l’assistant')}
          bind:this={assistMenu}
          onkeydown={onAssistKeydown}
          data-memo-assist-menu
        >
          <div class="assist-scope">{assistHasSelection ? t('Sur la sélection') : t('Sur toute la note')}</div>
          {#each assistItems as item (item.action + (item.targetLang ?? ''))}
            {#if item.separatorBefore}<div class="assist-sep" role="separator"></div>{/if}
            <button
              type="button"
              role="menuitem"
              class="assist-item"
              data-memo-assist-action={item.targetLang ? `${item.action}:${item.targetLang}` : item.action}
              onmousedown={(e) => e.preventDefault()}
              onclick={() => pickAssist(item)}
            >{item.label}</button>
          {/each}
        </div>
      {/if}
    </div>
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

<svelte:window onclick={onAssistWindowClick} />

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
  .fbtn.active { background: var(--accent-soft-2); color: var(--accent-text); }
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
  .assist-wrap { position: relative; display: inline-flex; }
  .assist-menu {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 30;
    min-width: 210px;
    padding: 4px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    box-shadow: var(--shadow-md, 0 8px 24px rgba(0, 0, 0, 0.14));
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .assist-scope {
    padding: 4px 8px 5px;
    font-size: var(--fs-micro);
    color: var(--text-3);
    border-bottom: 1px solid var(--line);
    margin-bottom: 2px;
  }
  .assist-sep { height: 1px; background: var(--line); margin: 3px 4px; }
  .assist-item {
    display: flex;
    align-items: center;
    width: 100%;
    padding: 6px 8px;
    border: 0;
    border-radius: 5px;
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--fs-meta);
    text-align: left;
    cursor: pointer;
  }
  .assist-item:hover,
  .assist-item:focus-visible { background: var(--hover); outline: none; }
  .ficon, .overflow { display: none; }
  /* A narrow panel (the note's, `container: note` in MemoEditor; elsewhere the bar stays as it is): one
     line. The commands marked `spill` and the attachment and the outline wait in the « … » menu, the
     labels go, and the icons keep the line (issue #1254). */
  @container note (max-width: 480px) {
    .fbar { gap: 1px; padding: 4px 8px; }
    .fsep, .spill, .flabel { display: none; }
    .ficon, .overflow { display: inline-flex; }
    .fbtn { min-width: 26px; padding: 0 5px; }
    .fdictate { gap: 0; padding: 0 5px; }
  }
</style>
