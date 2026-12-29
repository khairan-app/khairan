<script lang="ts">
  // On a phone, instead of an interface that would not fit: what the demo shows, on film, and the way
  // back to the website. The film is the website's, beside this page (`film.mp4`, and `film.jpg` for
  // before it plays); without it, none is shown.
  import Logo from '../lib/Logo.svelte';
  import type { Lang } from '../lib/i18n.svelte';
  import { say } from './texts';

  let { lang, onopen }: { lang: Lang; onopen: () => void } = $props();
  let film = $state(true);
</script>

<main>
  <Logo size={52} tile />
  <h1>{say(lang, 'smallTitle')}</h1>
  <p>{say(lang, 'small')}</p>
  {#if film}
    <!-- svelte-ignore a11y_media_has_caption (it has no sound) -->
    <video src="film.mp4" poster="film.jpg" controls muted playsinline preload="metadata" aria-label={say(lang, 'film')} onerror={() => (film = false)}></video>
  {/if}
  <a class="btn primary lg" href="../">{say(lang, 'home')}</a>
  <button class="btn ghost" onclick={onopen}>{say(lang, 'openAnyway')}</button>
</main>

<style>
  main { box-sizing: border-box; height: 100%; overflow-y: auto; display: flex; flex-direction: column; align-items: center; gap: 14px; padding: 40px 20px; text-align: center; }
  h1 { margin: 6px 0 0; max-width: 20ch; font: 600 24px / 1.25 var(--font-display); text-wrap: balance; }
  p { margin: 0; max-width: 38ch; font-size: 16px; line-height: 1.55; color: var(--text-2); }
  video { width: 100%; max-width: 640px; border-radius: var(--radius-lg); border: 1px solid var(--line-strong); }
  .btn.lg { min-height: 46px; font-size: 16px; }
  .btn.ghost { min-height: 44px; font-size: 15px; color: var(--accent-text); }
</style>
