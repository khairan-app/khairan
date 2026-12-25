<script lang="ts">
  // The four tabs, and the microphone in the middle. They keep their size with a large text.
  import { t } from '../../lib/i18n.svelte';
  import { nav, switchTab, type Tab } from '../nav.svelte';
  import { tabName } from '../pageName';
  import { rec } from '../recording.svelte';
  import { sheets } from '../sheets.svelte';
  import { screen } from '../system.svelte';
  import Ico from './Ico.svelte';

  const ICONS: Record<Tab, string> = { today: 'sun', notes: 'notes', meetings: 'meetings', actions: 'actions' };
  async function go(tab: Tab) {
    if ((await switchTab(tab)) !== 'top') return;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    document.querySelector(`[data-page][data-tab='${tab}']`)?.scrollTo({ top: 0, behavior: still ? 'auto' : 'smooth' });
  }
</script>

{#snippet tab(name: Tab)}
  <button type="button" class:on={nav.tab === name} aria-current={nav.tab === name ? 'page' : undefined} data-go={name} onclick={() => void go(name)}>
    <i><Ico name={ICONS[name]} size={25} stroke={nav.tab === name ? 1.9 : 1.6} /></i><span>{tabName(name)}</span>
  </button>
{/snippet}

{#if !screen.keyboard && !screen.writing}
  <nav class="tabs" aria-label={t('Navigation principale')}>
    {@render tab('today')}
    {@render tab('notes')}
    <button type="button" class="rec" class:busy={!!rec.meeting} aria-label={rec.meeting ? t('Voir l’enregistrement en cours') : t('Enregistrer une réunion')} onclick={() => (rec.meeting ? (rec.open = true) : (sheets.record = {}))}><i><Ico name="mic" size={27} stroke={1.8} /></i></button>
    {@render tab('meetings')}
    {@render tab('actions')}
  </nav>
{/if}

<style>
  .tabs { position: absolute; left: 0; right: 0; bottom: 0; z-index: 30; display: grid; grid-template-columns: 1.12fr 1fr 70px 1fr 1fr; height: calc(var(--tabs-h) + var(--safe-b)); padding: 0 6px; background: var(--bar); backdrop-filter: blur(18px) saturate(1.5); -webkit-backdrop-filter: blur(18px) saturate(1.5); border-top: 1px solid var(--line-strong); color: var(--text-3); }
  .tabs > button { display: grid !important; justify-items: center; align-content: start; gap: 3px; height: var(--tabs-h); padding-top: 7px !important; font-size: 10.5px !important; line-height: 1.3 !important; font-weight: 500 !important; letter-spacing: 0 !important; text-align: center !important; white-space: nowrap; }
  .tabs i { display: grid; place-items: center; }
  .tabs > .on { color: var(--accent-text) !important; font-weight: 600 !important; }
  .rec { overflow: visible; padding-top: 0 !important; }
  .rec i { width: 56px; height: 56px; margin-top: -9px; border-radius: 50%; color: #fff; background: linear-gradient(180deg, var(--start-1), var(--start-2)); box-shadow: 0 5px 14px rgba(10, 50, 36, 0.32), inset 0 1px 0 rgba(255, 255, 255, 0.18); }
  .rec.busy i { color: var(--live-text); background: color-mix(in srgb, var(--live) 16%, var(--bg)); border: 1px solid color-mix(in srgb, var(--live) 30%, transparent); box-shadow: none; }
  :global(.android) .tabs { background: var(--bg-2); border-top-color: transparent; color: var(--text-2); }
  :global(.android) .tabs > button { font-size: 12px !important; gap: 4px; padding-top: 11px !important; }
  :global(.android) .tabs > button:not(.rec) i { width: 60px; height: 32px; border-radius: 16px; }
  :global(.android) .tabs > .on i { background: var(--accent-soft-2); }
  :global(.android) .tabs > .rec { padding-top: 0 !important; }
  :global(.android) .rec i { margin-top: 5px; border-radius: 19px; }
</style>
