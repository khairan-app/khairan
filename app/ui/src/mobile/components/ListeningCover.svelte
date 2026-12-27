<script lang="ts">
  // The second screen of a meeting that a computer listens to, above the whole app: what is asked of that computer, and what it answers.
  // Nothing of what is said is shown, it is not on this phone before the meeting itself. Closed by the arrow or by back.
  import { onMount, tick } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import { thisMoment } from '../clock.svelte';
  import { keepFocus, toPage } from '../focus';
  import { layer, rise } from '../layer';
  import { listening, whereLine, whoAnswers, type There } from '../listening.svelte';
  import { meetingTitle } from '../meetingActions';
  import { onTop, openLayer, push, shownLayers } from '../nav.svelte';
  import { isUnseen, questionsOf, readElsewhere, seen } from '../questions.svelte';
  import { canAnswer } from '../syncWords';
  import { screen } from '../system.svelte';
  import AskField from './AskField.svelte';
  import Asks from './Asks.svelte';
  import Ico from './Ico.svelte';
  import Since from './Since.svelte';
  import Suggested from './Suggested.svelte';

  let { meeting: m }: { meeting: There } = $props();
  /** What its questions are kept by. */
  const key = $derived(m.here ?? m.meeting);
  const goesOn = $derived(m.state === 'listening' || m.state === 'paused');
  const line = $derived(whereLine(m));
  const { computer, away } = $derived(whoAnswers(key));
  const project = $derived(projectName(projects.list, m.project_id));
  const seconds = $derived((thisMoment().getTime() - Date.parse(m.started_at)) / 1000);
  $effect(() => {
    if (isUnseen(key)) seen(key);
  });

  let page: HTMLElement | undefined = $state();
  let head = $state(0);
  let foot = $state(0);
  /** Where the window is too low for the whole page, it goes down to the question being written. */
  $effect(() => {
    void [screen.keyboard, head, foot];
    if (page) page.scrollTop = page.scrollHeight;
  });
  const under = $derived(shownLayers.count > 1);
  // Before the page has it.
  const giveBack = keepFocus();
  let reached = false;
  $effect(() => {
    if (under || reached) return;
    reached = true;
    toPage(page);
  });
  onMount(() => {
    const off = openLayer(() => (listening.open = null));
    void readElsewhere(m.meeting).catch(toastError);
    return () => {
      off();
      // Once what is below can be reached again.
      void tick().then(() => giveBack((was) => !was.closest('[inert]')));
    };
  });

  async function openHere(id: string) {
    listening.open = null;
    await tick();
    onTop();
    push({ kind: 'meeting', id });
  }
</script>

<div class="cover" use:layer inert={under} transition:rise={{ duration: 300 }}>
  <div bind:this={page} class="page" role="region" aria-label={meetingTitle(m)} data-scroll data-listening data-told style:--foot="{foot}px">
    <div class="above">
      <div class="about" bind:clientHeight={head}>
        <div class="head">
          <button type="button" class="rb tap" aria-label={t('Fermer')} onclick={() => (listening.open = null)}><Ico name="chevdown" size={21} stroke={1.9} /></button>
          <!-- Nothing when its computer is not heard: a `status` would be a stop with nothing to say. -->
          <span class="what {m.state}" aria-live="polite">
            {#if m.state === 'listening'}<i></i>{t('Écoute')}{:else if m.state === 'paused'}<Ico name="pause" size={17} stroke={2.4} />{t('En pause')}{:else if m.state === 'over'}{t('Réunion terminée')}{/if}
          </span>
          {#if project}<span class="cp acc of"><Ico name="project" size={15} stroke={1.8} /><span>{project}</span></span>{/if}
        </div>
        <h1 class="t1 inner">{meetingTitle(m)}</h1>
        {#if !screen.keyboard}
          {#if m.state === 'listening'}<p class="clock"><Since from={m.started_at} said={(time) => t('Écoute depuis {time}', { time })} /></p>{/if}
          <p class="who" role="status"><span class="led" class:on={line.on}></span><span>{line.text}</span></p>
        {/if}
      </div>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (it scrolls) -->
      <section class="asks" aria-label={t('Demander')} tabindex="0" data-scroll>
        <Asks meeting={key} goesOn={m.state === 'over' ? 'no' : 'there'} />
        {#if goesOn}
          <div class="inf"><Ico name="shield" size={20} stroke={1.7} /><p>{t('Vos questions ne s’affichent que sur ce téléphone, même si vous partagez l’écran de l’ordinateur.')}</p></div>
        {:else if m.here}
          <div class="inf" role="status"><Ico name="check" size={20} stroke={1.9} /><p>{questionsOf(m.here).length ? t('La réunion est arrivée sur ce téléphone, avec vos questions.') : t('La réunion est arrivée sur ce téléphone.')}</p></div>
        {:else if m.state === 'over'}
          <div class="inf" role="status"><Ico name="clock" size={20} stroke={1.7} /><p>{canAnswer(m.computer) ? t('La réunion est finie. Elle arrivera ici dès qu’elle sera prête.') : t('La réunion est finie. Elle arrivera ici dès que « {name} » sera à portée.', { name: m.computer.name })}</p></div>
        {/if}
      </section>
    </div>
    {#if computer || m.here}
      <div class="foot" bind:clientHeight={foot}>
        {#if m.here && !goesOn && !screen.keyboard}
          {@const id = m.here}
          <button type="button" class="bt pri wide" onclick={() => void openHere(id)}>{t('Ouvrir la réunion')}</button>
        {:else if goesOn && !away && !screen.keyboard}<Suggested meeting={key} {seconds} />{/if}
        {#if computer}<div class="put"><AskField meeting={key} placeholder={away ? t('Préparer une question…') : t('Votre question…')} /></div>{/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .cover { position: absolute; inset: 0; isolation: isolate; background: var(--bg); }
  /* The tabs keep their side, but on a table, where the whole phone is the meeting's. */
  :global(.side) .cover { --w: min(var(--column), var(--room)); left: var(--rail-l); padding-right: var(--rail-r); }
  .page { container: listening / size; display: flex; flex-direction: column; width: 100%; max-width: var(--column); height: 100%; margin-inline: auto; overflow: hidden auto; overscroll-behavior: contain; outline: none; }
  .above { display: contents; }
  .about { display: grid; grid-template-columns: minmax(0, 1fr) auto; flex: none; align-items: center; padding-bottom: 12px; border-bottom: 1px solid var(--line-strong); }
  .about > * { grid-column: 1 / -1; }
  .head { position: sticky; top: 0; z-index: 2; display: flex; align-items: center; gap: 11px; padding: calc(var(--safe-t) + 4px) var(--side) 6px 14px; background: var(--bg); }
  .what { display: flex; flex: 1; align-items: center; gap: 9px; min-width: 0; font-size: min(1.3rem, calc(var(--w) * 0.045)); font-weight: 600; letter-spacing: 0.09em; text-transform: uppercase; color: var(--text-2); }
  .what.listening { color: var(--live-text); }
  .what.paused { color: var(--warn-text); }
  .what i { flex: none; width: 11px; height: 11px; border-radius: 50%; background: var(--live-solid); box-shadow: 0 0 0 4px var(--live-soft); }
  .of { min-height: 30px; max-width: 45%; padding: 1px 11px; }
  .about > h1 { grid-column: 1; font-size: min(2.4rem, var(--one-word)); }
  .about > .clock { grid-column: 2; padding-right: var(--side); font: 300 min(3.4rem, calc(var(--w) * 0.14)) / 1.1 var(--font-display); letter-spacing: -0.045em; font-variant-numeric: tabular-nums; }
  :global(.xl) .about > :is(h1, .clock) { grid-column: 1 / -1; padding: 0 var(--side); }
  .who { display: flex; align-items: baseline; gap: 8px; margin-top: 7px; padding: 0 var(--side); font-size: 1.45rem; line-height: 1.4; color: var(--text-2); }
  .who > :last-child { min-width: 0; overflow-wrap: anywhere; }
  /* A few lines at least, where the page itself has to scroll. */
  .asks { flex: 1 0 clamp(3em, 100cqh - var(--safe-t) - var(--touch) - 84px - var(--foot), 11em); height: 0; padding: 13px 0 20px; overflow: hidden auto; overscroll-behavior: contain; overflow-anchor: none; outline: none; }
  .foot { flex: none; padding: 6px 0 calc(var(--safe-b) + 10px); background: var(--bg); }
  .foot > .bt { margin: 4px var(--side) 10px !important; }
  .put { padding: 0 var(--side); }
  :global(.kb) .foot { padding-bottom: 10px; }
  /* On a table: what is asked and answered above the fold, the question to write below; all of it above once the keyboard is there. */
  :global(.table) .cover { --w: 100vw; left: 0; padding-right: 0; }
  :global(.table) .page { max-width: none; }
  :global(.table) .above { display: flex; flex: none; flex-direction: column; height: min(100%, var(--fold-top)); }
  :global(.table) .asks { flex: 1; min-height: 0; }
  :global(.table) .foot { margin-top: calc(var(--fold-bottom) - var(--fold-top)); padding-top: 12px; }
  :global(.table.kb) .page { height: min(100%, var(--fold-top)); }
  :global(.table.kb) .above { flex: 1; min-height: 0; height: auto; }
  :global(.table.kb) .foot { margin-top: 0; }
</style>
