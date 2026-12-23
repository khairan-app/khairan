<script lang="ts">
  // One thing in a trash: its title and dates, never a link to its content.
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes, HTMLButtonAttributes } from 'svelte/elements';
  import Icon from './Icon.svelte';
  import { t } from '../i18n.svelte';

  let {
    title,
    busy,
    onrestore,
    onremove,
    children,
    restoreAttrs = {},
    removeAttrs = {},
    ...rest
  }: {
    title: string;
    busy: boolean;
    onrestore: () => void;
    onremove: () => void;
    children: Snippet;
    restoreAttrs?: HTMLButtonAttributes & Record<`data-${string}`, unknown>;
    removeAttrs?: HTMLButtonAttributes & Record<`data-${string}`, unknown>;
  } & HTMLAttributes<HTMLElement> = $props();
</script>

<article class="titem" aria-label={title} {...rest}>
  <div class="tinfo">
    <div class="ttitle ellipsis">{title}</div>
    <div class="row tmeta">{@render children()}</div>
  </div>
  <div class="tactions">
    <button type="button" class="btn sm" disabled={busy} onclick={onrestore} {...restoreAttrs}>
      <Icon name="refresh" size={13} /> {t('Restaurer')}
    </button>
    <button type="button" class="btn ghost sm danger-text" disabled={busy} onclick={onremove} {...removeAttrs}>
      {t('Supprimer définitivement')}
    </button>
  </div>
</article>

<style>
  /* Rows far from the view are not laid out: a long trash scrolls without delay. */
  .titem {
    display: flex; flex-wrap: wrap; align-items: center; gap: 8px 14px; padding: 12px 14px;
    border: 1px solid var(--line); border-radius: 10px; background: var(--bg);
    flex-shrink: 0; content-visibility: auto; contain-intrinsic-height: auto 66px;
  }
  .tinfo { flex: 1 1 180px; min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .ttitle { font-size: 14px; font-weight: 600; color: var(--text); }
  .tmeta { flex-wrap: wrap; gap: 6px; align-items: center; font-size: var(--fs-meta); color: var(--text-3); }
  .tactions { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .danger-text { color: var(--danger); }
  .tmeta :global(.pill) {
    display: inline-flex; align-items: center; gap: 4px; height: 19px; padding: 0 7px;
    border-radius: var(--r-pill); background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line);
    font-size: var(--fs-micro); font-weight: 500; color: var(--text-2);
  }
</style>
