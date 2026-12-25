<script lang="ts">
  // The right-click menu (`contextMenu.svelte.ts`), mounted once for the main window: at the pointer,
  // moved to stay whole inside the window.
  import { closeContextMenu, contextMenu } from '../contextMenu.svelte';
  import MenuList from './MenuList.svelte';

  const MARGIN = 8;
  let host: HTMLElement | undefined = $state();
  let list: ReturnType<typeof MenuList> | undefined = $state();
  let left = $state(0);
  let top = $state(0);

  $effect(() => {
    const m = contextMenu.current;
    if (!m || !host || !list) return;
    left = Math.max(MARGIN, Math.min(m.x, window.innerWidth - host.offsetWidth - MARGIN));
    top = Math.max(MARGIN, Math.min(m.y, window.innerHeight - host.offsetHeight - MARGIN));
    list.focusAt('list');
  });

  // Anything the user does elsewhere closes it. A scroll counts only when it moves the row the menu
  // is about: the live transcript scrolls by itself, and the end of a scroll made before the
  // right-click is reported after it. The same goes for a change of address.
  $effect(() => {
    const opener = contextMenu.current?.opener;
    if (!contextMenu.current) return;
    const at = opener?.getBoundingClientRect();
    const address = location.hash;
    const close = () => closeContextMenu();
    const moved = () => {
      if (location.hash !== address) close();
    };
    const press = (e: Event) => {
      if (!host?.contains(e.target as Node)) close();
    };
    const scroll = () => {
      const now = opener?.isConnected ? opener.getBoundingClientRect() : at;
      if (at && now && (Math.abs(now.top - at.top) > 1 || Math.abs(now.left - at.left) > 1)) close();
    };
    window.addEventListener('pointerdown', press, true);
    window.addEventListener('scroll', scroll, true);
    window.addEventListener('resize', close);
    window.addEventListener('hashchange', moved);
    window.addEventListener('blur', close);
    return () => {
      window.removeEventListener('pointerdown', press, true);
      window.removeEventListener('scroll', scroll, true);
      window.removeEventListener('resize', close);
      window.removeEventListener('hashchange', moved);
      window.removeEventListener('blur', close);
    };
  });
</script>

{#key contextMenu.current}
  {#if contextMenu.current}
    <!-- Always back to the row, Tab included: the menu is at the end of the page, far from the list. -->
    <!-- svelte-ignore a11y_no_static_element_interactions (only keeps the system's menu off this one) -->
    <div class="ctx" bind:this={host} style:left="{left}px" style:top="{top}px" oncontextmenu={(e) => e.preventDefault()} data-context-menu>
      <MenuList bind:this={list} items={contextMenu.current.items} label={contextMenu.current.label} onclose={() => closeContextMenu(true)} />
    </div>
  {/if}
{/key}

<style>
  .ctx { position: fixed; z-index: 60; max-width: calc(100vw - 16px); max-height: calc(100vh - 16px); overflow-y: auto; border-radius: 10px; box-shadow: var(--shadow-md, 0 8px 24px rgba(0, 0, 0, 0.16)); }
</style>
