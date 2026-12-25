<script lang="ts">
  // The entries of a menu, their look and their keyboard (WAI-ARIA menu pattern: arrows between the
  // enabled entries, Home/End, Escape and Tab close). Shown by a button (`Menu`) or a right-click
  // (`ContextMenu`), which place it and own whether it is open.
  import Icon from './Icon.svelte';
  import type { MenuItem } from './Menu.svelte';

  let {
    items,
    id,
    label,
    labelledby,
    onclose,
  }: {
    items: MenuItem[];
    id?: string;
    label?: string;
    labelledby?: string;
    /** `refocus`: the focus goes back to what opened the menu. */
    onclose: (refocus: boolean) => void;
  } = $props();

  let list: HTMLElement | undefined = $state();
  /** Index of the item that holds `tabindex="0"` (roving tabindex); -1 while none was reached. */
  let active = $state(-1);

  const enabled = () => items.flatMap((it, i) => (it.disabled && !it.reachable ? [] : [i]));

  function focusItem(index: number) {
    active = index;
    list?.querySelectorAll<HTMLElement>('[role="menuitem"]')[index]?.focus();
  }
  /** Puts the focus in the menu, once it is placed: on an entry, or on the list with no entry highlighted. */
  export function focusAt(at: 'first' | 'last' | 'list') {
    const choices = enabled();
    if (at === 'list') list?.focus({ preventScroll: true });
    else focusItem((at === 'first' ? choices[0] : choices[choices.length - 1]) ?? 0);
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.stopPropagation();
      onclose(true);
      return;
    }
    if (e.key === 'Tab') {
      // Let the browser move focus on, out of the menu.
      onclose(false);
      return;
    }
    const choices = enabled();
    const pos = choices.indexOf(active);
    const last = choices.length - 1;
    let next: number | undefined;
    if (e.key === 'ArrowDown') next = choices[pos >= last ? 0 : pos + 1];
    else if (e.key === 'ArrowUp') next = choices[pos <= 0 ? last : pos - 1];
    else if (e.key === 'Home') next = choices[0];
    else if (e.key === 'End') next = choices[last];
    else return;
    e.preventDefault();
    if (next !== undefined) focusItem(next);
  }
  async function run(it: MenuItem) {
    if (it.disabled) return;
    onclose(true);
    await it.action();
  }
</script>

<ul class="pop" role="menu" {id} aria-label={label} aria-labelledby={labelledby} tabindex="-1" bind:this={list} {onkeydown}>
  {#each items as it, i (it.key ?? it.label)}
    {#if it.separatorBefore}<li class="sep" role="separator"></li>{/if}
    {#each it.headings ?? [] as h (h.text)}
      <li role="presentation" class="heading" id={h.id} data-ai-line={h.name === 'line' ? '' : undefined} data-ai-scope={h.name === 'scope' ? '' : undefined}>{h.text}</li>
    {/each}
    <li role="none">
      <button {...it.data} role="menuitem" class:danger={it.danger} tabindex={i === active ? 0 : -1} onclick={() => run(it)} onfocus={() => (active = i)} disabled={it.disabled && !it.reachable} aria-disabled={it.disabled && it.reachable ? 'true' : undefined} aria-describedby={it.describedby} title={it.title}>
        {#if it.icon}<Icon name={it.icon} size={14} />{/if}
        {#if it.stacked}
          <span class="grow stacked"><span>{it.label}</span>{#if it.hint}<span class="hint">{it.hint}</span>{/if}</span>
        {:else}
          <span class="grow">{it.label}</span>
          {#if it.hint}<span class="hint">{it.hint}</span>{/if}
        {/if}
      </button>
    </li>
  {/each}
</ul>

<style>
  .pop {
    box-sizing: border-box;
    min-width: 250px;
    list-style: none;
    margin: 0;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--surface);
    box-shadow: var(--shadow-md, 0 8px 24px rgba(0, 0, 0, 0.16));
    animation: appear 120ms var(--ease);
  }
  /* Focused itself only while no entry is: the open menu says enough. */
  .pop:focus { outline: none; }
  .pop button {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    padding: 7px 10px;
    border-radius: 7px;
    font-size: var(--fs-ui);
    color: var(--text);
    cursor: pointer;
  }
  .pop button.danger { color: var(--err); }
  .pop button:hover, .pop button:focus-visible { background: var(--accent-soft); }
  .pop button:disabled { opacity: 0.5; cursor: default; background: none; }
  .pop button[aria-disabled='true'] { opacity: 0.5; cursor: default; background: none; }
  /* `all: unset` above also resets the outline; restore the keyboard focus ring (WCAG 2.4.7). */
  .pop button:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  .hint { color: var(--text-3); font-size: var(--fs-micro); }
  /* A long word of the label is never squeezed under its hint, which wraps instead. */
  .pop .grow:not(.stacked) { min-width: min-content; }
  .stacked { display: flex; flex-direction: column; gap: 2px; min-width: 0; overflow-wrap: anywhere; }
  .heading { padding: 4px 10px; font-size: var(--fs-micro); color: var(--text-3); line-height: 1.4; }
  .sep { height: 1px; margin: 4px 6px; background: var(--line); }
</style>
