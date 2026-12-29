<script lang="ts">
  // Above the interface, always in sight: what this page is, where to start, and the way to the app.
  import type { Lang } from '../lib/i18n.svelte';
  import { router } from '../lib/router.svelte';
  import { say } from './texts';

  let { lang, steps }: { lang: Lang; steps: { label: string; href: string }[] } = $props();

  // The same screen in the other language: the made-up world is the same in both.
  const other = $derived(`${lang === 'en' ? '../../demo/' : '../en/demo/'}#${router.route.path}`);
</script>

<aside aria-label={say(lang, 'bar')}>
  <p><strong>{say(lang, 'demo')}</strong> {say(lang, 'promise')}</p>
  <nav aria-label={say(lang, 'start')}>
    <span class="start" aria-hidden="true">{say(lang, 'start')}</span>
    <ol>
      {#each steps as step (step.label)}
        <li><a href={step.href}>{step.label}</a></li>
      {/each}
    </ol>
  </nav>
  <div class="end">
    <a class="lang" href={other} lang={lang === 'en' ? 'fr' : 'en'} hreflang={lang === 'en' ? 'fr' : 'en'}>{say(lang, 'otherLanguage')}</a>
    <a class="btn sm primary" href="../#install">{say(lang, 'install')}</a>
  </div>
</aside>

<style>
  :global(body) { display: flex; flex-direction: column; }
  :global(#demo-bar) { flex: none; }
  :global(#app) { flex: 1; height: auto; min-height: 0; }

  aside { display: grid; grid-template: 'what end' 'steps steps' / 1fr auto; align-items: center; gap: 6px 24px; padding: 7px 14px; background: var(--accent-soft); border-bottom: 1px solid var(--line-strong); font-size: var(--fs-ui); }
  @media (min-width: 1360px) { aside { grid-template: 'what steps end' / auto 1fr auto; } nav { justify-content: center; } }
  p { grid-area: what; margin: 0; color: var(--text-2); }
  strong { margin-right: 4px; padding: 2px 8px; border-radius: var(--r-pill); background: var(--accent); color: var(--accent-ink); font-weight: 600; }
  nav { grid-area: steps; display: flex; align-items: center; gap: 8px; min-width: 0; }
  .start { color: var(--text-2); }
  ol { display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 0; padding: 0; list-style: none; counter-reset: step; }
  li { display: flex; align-items: center; gap: 6px; counter-increment: step; }
  li::before { content: counter(step); display: grid; place-items: center; width: 17px; height: 17px; border: 1px solid var(--accent-line); border-radius: 50%; color: var(--accent-text); font-size: 12px; font-variant-numeric: tabular-nums; }
  a:not(.btn) { color: var(--accent-text); text-decoration: none; border-radius: 3px; }
  a:not(.btn):hover { text-decoration: underline; }
  a:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
  .end { grid-area: end; display: flex; align-items: center; gap: 14px; }
</style>
