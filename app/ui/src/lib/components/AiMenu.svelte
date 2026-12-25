<script lang="ts" module>
  import type { MemoAssistAction } from '../types';

  /** Who reads a group of actions, or why it cannot run: one line for the group. */
  export type AiGroup = { line?: string; blocked: boolean };
  export type AiControl = {
    /** The request that runs: the button says which, and is not usable meanwhile. */
    pending: 'rewrite' | 'assist' | null;
    rewrite: AiGroup;
    assist: AiGroup;
    opened: () => void;
    run: (action: MemoAssistAction | 'rewrite', targetLang?: string) => void;
  };
</script>

<script lang="ts">
  // The « IA » button of a note's toolbar and its menu (#1323): « Reformuler » (the whole note), then
  // the assistant's actions (the selection, or the whole note), each group with who reads it.
  import { tick } from 'svelte';
  import type { EditorView } from '@codemirror/view';
  import { t } from '../i18n.svelte';
  import Icon from './Icon.svelte';
  import type { MenuItem } from './Menu.svelte';
  import MenuList from './MenuList.svelte';

  let { ai, view }: { ai: AiControl; view: EditorView | null } = $props();

  const uid = $props.id();
  const menuId = `${uid}-menu`;
  let open = $state(false);
  let onSelection = $state(false);
  let root: HTMLElement | undefined = $state();
  let trigger: HTMLButtonElement | undefined = $state();
  let box: HTMLElement | undefined = $state();
  let list: ReturnType<typeof MenuList> | undefined = $state();
  let shift = $state(0);
  let height = $state(0);

  const label = $derived(ai.pending === 'rewrite' ? t('Reformulation…') : ai.pending === 'assist' ? t('Assistant…') : t('IA'));

  const items = $derived.by<MenuItem[]>(() => {
    // Said once when both groups are read by the same AI, or unavailable for the same reason.
    const once = !!ai.rewrite.line && ai.rewrite.line === ai.assist.line;
    const line = (g: AiGroup, id: string) => (g.line ? [{ text: g.line, id: `${uid}-${id}`, name: 'line' as const }] : []);
    const entry = (g: AiGroup, id: string, text: string, data: MenuItem['data'], action: () => void): MenuItem => ({
      label: text,
      key: JSON.stringify(data),
      data,
      action,
      disabled: g.blocked,
      reachable: true,
      describedby: g.line ? `${uid}-${once ? 'both' : id}` : undefined,
    });
    const assist = (text: string, action: MemoAssistAction, targetLang?: string) =>
      entry(ai.assist, 'assist', text, { 'data-memo-assist-action': targetLang ? `${action}:${targetLang}` : action }, () =>
        ai.run(action, targetLang),
      );
    const actions = [
      assist(t('Corriger l’orthographe'), 'fix'),
      assist(t('Clarifier'), 'clarify'),
      assist(t('Raccourcir'), 'shorten'),
      assist(t('Développer'), 'expand'),
      assist(t('Structurer'), 'structure'),
      assist(t('Traduire en anglais'), 'translate', 'en'),
      assist(t('Traduire en français'), 'translate', 'fr'),
      { ...assist(t('Proposer des liens'), 'link'), separatorBefore: true },
      assist(t('Extraire les actions'), 'extract_actions'),
    ];
    const scope = (g: AiGroup, text: string) => (g.blocked ? [] : [{ text, name: 'scope' as const }]);
    actions[0] = {
      ...actions[0],
      separatorBefore: true,
      headings: [...(once ? [] : line(ai.assist, 'assist')), ...scope(ai.assist, onSelection ? t('Sur la sélection') : t('Sur toute la note'))],
    };
    const rewrite = {
      ...entry(ai.rewrite, 'rewrite', t('Reformuler'), { 'data-memo-rewrite': '' }, () => ai.run('rewrite')),
      headings: [...line(ai.rewrite, once ? 'both' : 'rewrite'), ...scope(ai.rewrite, t('Sur toute la note'))],
    };
    return [rewrite, ...actions];
  });

  /** Under its button, moved and shortened to stay whole in the window: the list then scrolls. */
  function place() {
    if (!root || !box) return;
    const margin = 8;
    const at = root.getBoundingClientRect();
    const end = document.documentElement.clientWidth - margin;
    shift = Math.max(margin - at.left, Math.min(0, end - at.left - box.offsetWidth));
    height = Math.max(0, window.innerHeight - at.bottom - 4 - margin);
  }

  async function openMenu(at: 'first' | 'last') {
    const sel = view?.state.selection.main;
    onSelection = !!sel && sel.from < sel.to && view!.state.sliceDoc(sel.from, sel.to).trim().length > 0;
    open = true;
    ai.opened();
    await tick();
    place();
    await tick();
    list?.focusAt(at);
  }
  function close(refocus: boolean) {
    // Before the focused entry leaves the page, so that the focus never falls to <body>.
    if (refocus) trigger?.focus();
    open = false;
  }
  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      close(true);
    }
  }
  function ontriggerkeydown(e: KeyboardEvent) {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    void openMenu(e.key === 'ArrowDown' ? 'first' : 'last');
  }
  function onfocusout(e: FocusEvent) {
    const to = e.relatedTarget as Node | null;
    if (open && to && root && !root.contains(to)) open = false;
  }

  $effect(() => {
    if (ai.pending) open = false;
  });
</script>

<svelte:window onclick={(e) => open && root && !root.contains(e.target as Node) && (open = false)} onresize={() => open && place()} />

<div class="ai" bind:this={root} {onkeydown} {onfocusout} role="presentation">
  <button
    bind:this={trigger}
    id={uid}
    type="button"
    class="fbtn fdictate"
    class:transcribing={!!ai.pending}
    data-memo-ai-trigger
    disabled={!!ai.pending}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls={open ? menuId : undefined}
    aria-label={label}
    title={ai.pending ? label : t('Reformuler, corriger, traduire avec l’IA')}
    onmousedown={(e) => e.preventDefault()}
    onclick={() => (open ? close(false) : void openMenu('first'))}
    onkeydown={ontriggerkeydown}
  >
    <Icon name={ai.pending === 'assist' ? 'agent' : 'ask'} size={14} />
    <span class="flabel">{label}</span>
  </button>
  {#if open}
    <div class="at" bind:this={box} style:left="{shift}px" style:max-height="{height}px" data-memo-ai-menu>
      <MenuList bind:this={list} {items} id={menuId} labelledby={uid} onclose={close} />
    </div>
  {/if}
</div>

<style>
  .ai { position: relative; display: inline-flex; }
  .at { position: absolute; top: calc(100% + 4px); z-index: 30; width: 290px; max-width: calc(100vw - 16px); overflow-y: auto; border-radius: 10px; box-shadow: var(--shadow-md, 0 8px 24px rgba(0, 0, 0, 0.16)); }
  .at :global(.pop) { min-width: 0; box-shadow: none; }
  .at :global(.pop button) { padding-block: 5px; }
</style>
