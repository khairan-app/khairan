<script lang="ts">
  // The four tabs, and the microphone in the middle. They keep their size with a large text. On an iPhone they float over the page.
  // On a wide screen they stand on its left, the microphone at the top; or in the strip the phone keeps on a side for its clock and its
  // camera, without their names and the microphone at the bottom.
  import { t } from '../../lib/i18n.svelte';
  import { listening } from '../listening.svelte';
  import { nav, push, switchTab, type Tab } from '../nav.svelte';
  import { tabName } from '../pageName';
  import { rec } from '../recording.svelte';
  import { layout } from '../room.svelte';
  import { sheets } from '../sheets.svelte';
  import { isAndroid, screen } from '../system.svelte';
  import Ico from './Ico.svelte';

  const ICONS: Record<Tab, string> = { today: 'sun', notes: 'notes', meetings: 'meetings', actions: 'actions' };
  const side = $derived(layout.side);
  /** The settings are a page of « Aujourd’hui », with a place of their own when there is one. */
  const settings = $derived(layout.settings && nav.tab === 'today' && nav.piles.today.some((e) => e.page.kind === 'settings' && !e.page.part));
  /** The screen of a meeting that goes on is beside the tabs: it leaves its place to what they open. */
  function uncover() {
    rec.open = false;
    listening.open = null;
  }
  async function go(tab: Tab) {
    uncover();
    if ((await switchTab(tab)) !== 'top') return;
    const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
    document.querySelector(`[data-page][data-tab='${tab}']`)?.scrollTo({ top: 0, behavior: still ? 'auto' : 'smooth' });
  }
  async function openSettings() {
    uncover();
    if (nav.tab !== 'today') await switchTab('today');
    if (!settings) push({ kind: 'settings' });
  }
</script>

{#snippet tab(name: Tab)}
  {@const on = nav.tab === name && !(settings && name === 'today')}
  <button type="button" class:on aria-current={on ? 'page' : undefined} data-go={name} onclick={() => void go(name)}>
    <i><Ico name={ICONS[name]} size={25} stroke={on ? 1.9 : 1.6} /></i><span>{tabName(name)}</span>
  </button>
{/snippet}

{#snippet mic()}
  <button type="button" class="rec" class:busy={!!rec.meeting} aria-label={rec.meeting ? t('Voir l’enregistrement en cours') : t('Enregistrer une réunion')} onclick={() => (rec.meeting ? (rec.open = true) : (sheets.record = {}))}><i><Ico name="mic" size={27} stroke={1.8} /></i></button>
{/snippet}

{#if side !== 'none'}
  <nav class="rail {side}" class:strip={layout.strip} aria-label={t('Navigation principale')}>
    <div class="col">
      {#if !layout.strip}{@render mic()}{/if}
      <div class="four">
        {@render tab('today')}
        {@render tab('notes')}
        {@render tab('meetings')}
        {@render tab('actions')}
      </div>
      {#if layout.strip}{@render mic()}{/if}
      {#if layout.settings}
        <button type="button" class="end" class:on={settings} data-go="settings" aria-current={settings ? 'page' : undefined} onclick={() => void openSettings()}><i><Ico name="settings" size={24} stroke={settings ? 1.9 : 1.6} /></i><span>{t('Réglages')}</span></button>
      {/if}
    </div>
  </nav>
{:else if !screen.keyboard && !screen.writing}
  {#if !isAndroid}<div class="fade"></div>{/if}
  <nav class="tabs glass" aria-label={t('Navigation principale')}>
    {@render tab('today')}
    {@render tab('notes')}
    {@render mic()}
    {@render tab('meetings')}
    {@render tab('actions')}
  </nav>
{/if}

<style>
  .tabs { position: absolute; z-index: 30; display: grid; color: var(--text); }
  .tabs > button { display: grid !important; justify-items: center; font-size: 12px !important; line-height: 1.3 !important; font-weight: 500 !important; letter-spacing: 0 !important; text-align: center !important; white-space: nowrap; }
  .tabs i { display: grid; place-items: center; }
  .tabs > .on { color: var(--accent-text) !important; font-weight: 600 !important; }
  .rec { overflow: visible; padding-top: 0 !important; }
  .rec i { width: 56px; height: 56px; border-radius: 50%; color: #fff; background: linear-gradient(180deg, var(--start-1), var(--start-2)); box-shadow: 0 5px 14px rgba(10, 50, 36, 0.32), inset 0 1px 0 rgba(255, 255, 255, 0.18); }
  .rec.busy i { color: var(--live-text); background: color-mix(in srgb, var(--live) 16%, var(--bg)); border: 1px solid color-mix(in srgb, var(--live) 30%, transparent); box-shadow: none; }

  :global(.ios) .tabs { --name: minmax(max-content, 1fr); left: var(--tabs-x); right: var(--tabs-x); bottom: var(--tabs-b); grid-template-columns: minmax(max-content, 1.14fr) var(--name) 58px var(--name) var(--name); align-items: center; height: 62px; padding: 0 4px; border-radius: 31px; }
  :global(.ios) .tabs > button { align-content: center; gap: 2px; height: 54px; padding: 0 3px !important; border-radius: 27px; }
  :global(.ios) .tabs > .on { background: var(--glass-chosen); }
  :global(.ios) .tabs .rec i { width: 52px; height: 52px; box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.18); }
  /* The page goes away under them, down to the edge of the screen. */
  .fade { position: absolute; z-index: 27; left: 0; right: 0; bottom: 0; height: calc(var(--tabs-b) + 53px); background: linear-gradient(transparent, color-mix(in srgb, var(--bg) 88%, transparent) 62%, var(--bg)); pointer-events: none; }

  :global(.android) .tabs { left: 0; right: 0; bottom: 0; grid-template-columns: 1.12fr 1fr 70px 1fr 1fr; height: calc(var(--tabs-h) + var(--safe-b)); padding: 0 6px; background: var(--bg-2); border-top: 1px solid transparent; color: var(--text-2); }
  :global(.android) .tabs > button { align-content: start; gap: 4px; height: var(--tabs-h); padding-top: 11px !important; }
  :global(.android) .tabs > button:not(.rec) i { width: min(60px, 100%); height: 32px; border-radius: 16px; }
  :global(.android) .tabs > .on i { background: var(--accent-soft-2); }
  :global(.android) .tabs > .rec { padding-top: 0 !important; }
  :global(.android) .rec i { margin-top: 5px; border-radius: 19px; }

  .rail { position: absolute; z-index: 30; top: 0; bottom: 0; color: var(--text-3); container-type: size; }
  .rail.left { left: 0; width: var(--rail-l); }
  .rail.right { right: 0; width: var(--rail-r); }
  .rail:not(.strip) { background: var(--bg-2); color: var(--text-2); }
  .rail.strip { top: var(--rail-from); bottom: var(--rail-below); pointer-events: none; }
  :global(.table) .rail { top: var(--fold-bottom); }
  .col { display: flex; flex-direction: column; align-items: center; height: 100%; padding: calc(var(--safe-t) + 14px) 0 calc(var(--safe-b) + 10px); padding-left: var(--safe-l); }
  :global(.table) .col { padding-top: 14px; }
  .strip .col { justify-content: flex-end; gap: 12px; padding: 0 0 max(8px, var(--safe-b) - 8px - var(--rail-below)); }
  .strip .col > * { pointer-events: auto; }
  .rail button { display: grid !important; justify-items: center; align-content: center; gap: 4px; width: 100%; min-height: 60px; font-size: 12px !important; line-height: 1.3 !important; font-weight: 500 !important; letter-spacing: 0 !important; text-align: center !important; }
  .rail i { display: grid; place-items: center; }
  .rail .on { color: var(--accent-text) !important; font-weight: 600 !important; }
  .rail:not(.strip) .four { width: 100%; margin-top: 18px; }
  .rail:not(.strip) button:not(.rec) i { width: 58px; height: 32px; border-radius: 16px; }
  .rail .on i { background: var(--accent-soft-2); }
  .rail .end { margin-top: auto; }
  .rail .rec { min-height: 56px; }
  .rail .rec i { margin: 0; border-radius: 19px; }
  .strip .rec { width: 56px; }
  .strip .rec i { border-radius: 50%; }
  .strip .four { display: grid; width: 50px; padding: 2px; border: 1px solid var(--line); border-radius: 26px; background: var(--surface); box-shadow: var(--shadow-xs), 0 3px 12px rgba(20, 40, 32, 0.07); }
  .strip .four button { min-height: 48px; }
  .strip .four i { width: 44px; height: 44px; border-radius: 50%; }
  /* Their names go where there is no room, and come back; a reader always has them. */
  .strip .four span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  @container (max-height: 470px) {
    .rail:not(.strip) .four { margin-top: 8px; }
    .rail:not(.strip) button { min-height: 48px; }
    .rail:not(.strip) button span { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  }
  /* A closed phone held sideways: the buttons of the page are in the strip too. */
  @container (max-height: 400px) {
    .strip .col { gap: 8px; }
    .strip .four button { min-height: 44px; }
    .strip .four i { height: 40px; }
  }
  /* A keyboard has taken the room, of the settings first. */
  @container (max-height: 380px) {
    .rail .end { display: none !important; }
  }
  @container (max-height: 270px) {
    .col { visibility: hidden; }
  }
</style>
