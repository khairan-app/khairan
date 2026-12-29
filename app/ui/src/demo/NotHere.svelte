<script lang="ts">
  // In place of « En direct » and « Réglages » in the demo's build (`vite.demo.config.ts`): both are about
  // the visitor's computer, which the demo never touches.
  import { i18n } from '../lib/i18n.svelte';
  import { href, router } from '../lib/router.svelte';
  import { say } from './texts';
  import { DAILY } from './world';

  const live = $derived(router.route.parts[0] === 'live');
  const { lang } = i18n;
</script>

<div class="page">
  <h1>{say(lang, live ? 'liveTitle' : 'settingsTitle')}</h1>
  <p>{say(lang, live ? 'live' : 'settings')}</p>
  <div class="ways">
    <a class="btn" href={href(live ? `/meetings/${DAILY}` : '/today')}>{say(lang, live ? 'liveInstead' : 'settingsInstead')}</a>
    <a class="btn primary" href="../#install">{say(lang, 'install')}</a>
  </div>
</div>

<style>
  .page { max-width: 560px; margin: 0 auto; padding: 18vh 32px 40px; }
  h1 { margin: 0 0 10px; font: 600 var(--fs-h1) / 1.25 var(--font-display); }
  p { margin: 0 0 20px; font-size: var(--fs-body); line-height: 1.6; color: var(--text-2); }
  .ways { display: flex; flex-wrap: wrap; gap: 10px; }
</style>
