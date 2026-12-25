<script lang="ts">
  // Menu déroulant simple (bouton + liste d'actions), fermé au clic extérieur ou sur Échap.
  // Keyboard: WAI-ARIA menu button pattern; inside the menu, see `MenuList`.
  import { tick, type Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import MenuList from './MenuList.svelte';

  export type MenuItem = {
    label: string;
    /** Told apart from another entry of the same label. */
    key?: string;
    icon?: string;
    hint?: string;
    /** The hint goes under the label, both read whole, however long. */
    stacked?: boolean;
    action: () => void | Promise<void>;
    separatorBefore?: boolean;
    /** Shown but not available; `title` says why. */
    disabled?: boolean;
    title?: string;
    /** With `disabled`: still reached with the keyboard, announced as disabled (`aria-disabled`). */
    reachable?: boolean;
    /** Text above the entry, not an entry itself; `name` marks it for a `describedby`. */
    headings?: { text: string; id?: string; name?: 'line' | 'scope' }[];
    describedby?: string;
    /** `data-*` attributes of the entry. */
    data?: Record<`data-${string}`, string>;
    /** Deletes something: shown in the danger colour. */
    danger?: boolean;
  };

  let {
    label,
    icon,
    items,
    title,
    children,
    long = false,
    bordered = false,
  }: {
    label?: string;
    icon?: string;
    items: MenuItem[];
    title?: string;
    children?: Snippet;
    /** Entries of the user's own, however many and however long: the list scrolls, names are cut. */
    long?: boolean;
    /** The trigger looks like the bordered buttons beside it. */
    bordered?: boolean;
  } = $props();

  let open = $state(false);
  let root: HTMLElement | undefined = $state();
  let trigger: HTMLButtonElement | undefined = $state();
  /** The box around the list, placed under the button. */
  let list: HTMLElement | undefined = $state();
  let entries: ReturnType<typeof MenuList> | undefined = $state();
  /** How far the list is moved right of its place (right edges aligned), to stay in its panel. */
  let shift = $state(0);
  const triggerId = $props.id();
  const menuId = `${triggerId}-menu`;

  /** Horizontal bounds of what shows the list: the window, less every ancestor that clips it. */
  function visibleBounds(): [number, number] {
    let left = 0;
    let right = document.documentElement.clientWidth;
    for (let el = root?.parentElement; el; el = el.parentElement) {
      if (getComputedStyle(el).overflowX === 'visible') continue;
      const r = el.getBoundingClientRect();
      left = Math.max(left, r.left);
      right = Math.min(right, r.right);
    }
    return [left, right];
  }
  function place() {
    if (!root || !list) return;
    const margin = 8;
    const [left, right] = visibleBounds();
    const end = root.getBoundingClientRect().right;
    const start = end - list.offsetWidth;
    // The left edge wins when the panel is narrower than the list: labels start there.
    shift = Math.max(left + margin - start, Math.min(0, right - margin - end));
  }
  /** Scrolls the panel so that a list opened near its bottom shows whole, its button included. */
  function reveal() {
    if (!root || !list) return;
    let el = root.parentElement;
    while (el && !/auto|scroll/.test(getComputedStyle(el).overflowY)) el = el.parentElement;
    if (!el) return;
    const panel = el.getBoundingClientRect();
    const below = list.getBoundingClientRect().bottom + 8 - panel.bottom;
    const room = root.getBoundingClientRect().top - 8 - panel.top;
    if (below > 0 && room > 0) el.scrollTop += Math.min(below, room);
  }

  // WAI-ARIA menu button pattern: focus goes into the menu when it opens, and comes back to the
  // button when the menu closes with Escape or a choice.
  async function openMenu(at: 'first' | 'last') {
    open = true;
    await tick();
    place();
    await tick();
    reveal();
    entries?.focusAt(at);
  }
  function close(refocus: boolean) {
    // Focus the button before the focused item leaves the DOM, so focus never falls to <body>.
    if (refocus) trigger?.focus();
    open = false;
  }

  function onwindowclick(e: MouseEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function ontriggerclick() {
    if (open) close(false);
    else void openMenu('first');
  }
  function ontriggerkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      void openMenu(e.key === 'ArrowDown' ? 'first' : 'last');
    }
  }
  function onkeydown(e: KeyboardEvent) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      close(true);
    }
  }
  function onfocusout(e: FocusEvent) {
    // Focus left the menu (Tab, a click elsewhere that takes focus…). A null `relatedTarget` is
    // left to the outside-click handler: WebKit does not focus a clicked button.
    const to = e.relatedTarget as Node | null;
    if (open && to && root && !root.contains(to)) open = false;
  }
</script>

<svelte:window onclick={onwindowclick} onresize={() => open && place()} />

<div class="menu" bind:this={root} {onkeydown} {onfocusout} role="presentation">
  <button
    bind:this={trigger}
    id={triggerId}
    class="btn sm"
    class:ghost={!bordered}
    class:icon={!label}
    onclick={ontriggerclick}
    onkeydown={ontriggerkeydown}
    aria-haspopup="menu"
    aria-expanded={open}
    aria-controls={open ? menuId : undefined}
    {title}
    aria-label={title ?? label}
  >
    {#if icon}<Icon name={icon} size={15} />{/if}{#if label}{label}<Icon name="chevron" size={12} stroke={2} />{/if}{@render children?.()}
  </button>
  {#if open}
    <div class="at" class:long style:right="{-shift}px" bind:this={list}>
      <MenuList bind:this={entries} {items} id={menuId} labelledby={triggerId} onclose={close} />
    </div>
  {/if}
</div>

<style>
  .menu { position: relative; display: inline-block; }
  .at { position: absolute; right: 0; top: calc(100% + 4px); z-index: 20; }
  /* Its own width, not the button's: `place` reads it. */
  .long { width: max-content; }
  .long :global(.pop) { width: max-content; max-width: min(300px, calc(100vw - 32px)); max-height: min(380px, calc(100vh - 160px)); overflow-y: auto; }
  .long :global(.pop .grow:not(.stacked)) { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
