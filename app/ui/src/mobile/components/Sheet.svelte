<script lang="ts">
  // A sheet that comes from the bottom, above everything. Back, the shade, a pull on its top and its
  // « Fermer » close it; the focus goes in, and comes back where it was.
  import { onMount, tick, untrack, type Snippet } from 'svelte';
  import { fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { t } from '../../lib/i18n.svelte';
  import { keepFocus } from '../focus';
  import { openLayer, shownLayers } from '../nav.svelte';
  import Ico from './Ico.svelte';

  let {
    title,
    onclose,
    tall = false,
    closeButton = false,
    left,
    right,
    children,
  }: {
    title: string;
    onclose: () => void;
    /** Takes most of the screen whatever it holds; otherwise as high as its content. A place more than a question: Android's screen reader
     * says all that a dialog holds when it opens, and again each time what covered it goes. */
    tall?: boolean;
    closeButton?: boolean;
    left?: Snippet;
    right?: Snippet;
    children: Snippet;
  } = $props();

  let sheet: HTMLElement | undefined = $state();
  let heading: HTMLElement | undefined = $state();
  let depth = $state(0);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  function layer(node: HTMLElement) {
    document.getElementById('layers')?.append(node);
    return { destroy: () => node.remove() };
  }

  // Before anything here has it.
  const giveBack = keepFocus();
  onMount(() => {
    const off = openLayer(() => untrack(() => onclose()));
    depth = shownLayers.count;
    void tick().then(() => {
      if (!sheet?.contains(document.activeElement)) heading?.focus({ preventScroll: true });
    });
    return () => {
      off();
      // Once what is below can be reached again, and unless another sheet has come instead.
      void tick().then(() => giveBack((was) => !was.closest('[inert]')));
    };
  });

  const rise = (node: HTMLElement, { duration = 280 } = {}) => ({
    duration: reduced ? 0 : duration,
    easing: cubicOut,
    css: (_: number, u: number) => `transform: translateY(${u * node.offsetHeight}px)`,
  });

  // The pull on the top of the sheet.
  let y0: number | null = null;
  let pulled = $state(0);
  function down(e: TouchEvent) {
    y0 = e.touches.length === 1 ? e.touches[0].clientY : null;
  }
  function drag(e: TouchEvent) {
    if (y0 !== null) pulled = Math.max(0, e.touches[0].clientY - y0);
  }
  function up() {
    y0 = null;
    if (pulled > 90) onclose();
    pulled = 0;
  }
</script>

<div class="layer" use:layer inert={shownLayers.count > depth && depth > 0}>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (« Fermer » is in the sheet) -->
  <div class="shade" transition:fade={{ duration: reduced ? 0 : 200 }} onclick={onclose}></div>
  <div
    bind:this={sheet}
    class="sheet"
    class:tall
    role={tall ? 'region' : 'dialog'}
    aria-modal={tall ? undefined : 'true'}
    aria-label={title}
    transition:rise
    style:transform={pulled ? `translateY(${pulled}px)` : undefined}
  >
    <!-- svelte-ignore a11y_no_static_element_interactions (a shorter way to « Fermer ») -->
    <div class="top" ontouchstart={down} ontouchmove={drag} ontouchend={up} ontouchcancel={up}>
      <span class="grab"></span>
      <div class="sh">
        <span>{@render left?.()}</span>
        <h2 bind:this={heading} tabindex="-1">{title}</h2>
        <span class="r">
          {@render right?.()}
          {#if closeButton}<button type="button" class="rb in tap" aria-label={t('Fermer')} onclick={onclose}><Ico name="x" size={19} stroke={1.8} /></button>{/if}
        </span>
      </div>
    </div>
    <div class="in-sheet">{@render children()}</div>
    {#if !closeButton}<button type="button" class="sr-only" onclick={onclose}>{t('Fermer')}</button>{/if}
  </div>
</div>

<style>
  .layer { position: absolute; inset: 0; --w: min(100vw, 640px); }
  .shade { position: absolute; inset: 0; background: var(--sheet-shade); }
  .sheet { position: absolute; left: 0; right: 0; bottom: 0; display: flex; flex-direction: column; max-height: calc(100% - var(--safe-t) - 9px); background: var(--bg); border-radius: 36px 36px 0 0; box-shadow: 0 -8px 40px rgba(0, 0, 0, 0.16); }
  .sheet.tall { height: calc(100% - var(--safe-t) - 9px); }
  /* As wide as a column at most; clear of the side where the phone has its clock. */
  :global(.side) .sheet { right: var(--rail-r); max-width: 640px; margin: 0 auto; }
  :global(.strip) .sheet { left: var(--rail-l); }
  /* On a table, below the fold, and above it when the keyboard has the other half. */
  :global(.table) .sheet { max-height: calc(100% - var(--fold-bottom) - 9px); }
  :global(.table) .sheet.tall { height: calc(100% - var(--fold-bottom) - 9px); }
  :global(.table.kb) .sheet { bottom: max(0px, 100% - var(--fold-top)); max-height: calc(min(100%, var(--fold-top)) - var(--safe-t) - 9px); }
  :global(.android) .sheet { border-radius: 28px 28px 0 0; }
  .grab { display: block; width: 38px; height: 5px; margin: 7px auto 0; border-radius: 9px; background: var(--text-3); opacity: 0.45; }
  .top { flex: none; touch-action: none; }
  .sh { display: grid; grid-template-columns: minmax(40px, 1fr) auto minmax(40px, 1fr); align-items: center; gap: 8px; min-height: 40px; padding: 9px 16px 4px; }
  .sh h2 { font-size: min(1.75rem, calc(var(--w) * 0.088)); line-height: 1.3; font-weight: 600; letter-spacing: -0.01em; text-align: center; text-wrap: balance; outline: none; overflow-wrap: anywhere; }
  .sh .r { display: flex; justify-content: flex-end; gap: 8px; }
  .sh :global(.rb.in) { width: 36px; height: 36px; }
  :global(.android) .sh :global(.rb.in) { width: 40px; height: 40px; }
  .in-sheet { flex: 1; min-height: 0; overflow: hidden auto; overscroll-behavior: contain; padding: 10px 0 calc(var(--safe-b) + 14px); }
  :global(.kb) .in-sheet { padding-bottom: 14px; }
</style>
