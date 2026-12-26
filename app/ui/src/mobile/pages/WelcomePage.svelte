<script lang="ts">
  // The first opening, once: with a computer, or alone.
  import logo from '../../../public/favicon.svg';
  import { t } from '../../lib/i18n.svelte';
  import Ico from '../components/Ico.svelte';
  import { push } from '../nav.svelte';
  import { welcome } from '../welcome.svelte';
</script>

<div class="welcome">
  <header>
    <img src={logo} alt="" />
    <h1>{t('Bienvenue dans Khairan')}</h1>
    <p>{t('Vos notes et vos réunions, avec vous.')}</p>
  </header>
  <ul class="plain">
    <li><i><Ico name="notes" size={23} /></i><span><b>{t('Écrivez vos notes')}</b><small>{t('Même sans réseau.')}</small></span></li>
    <li><i><Ico name="meetings" size={23} /></i><span><b>{t('Relisez vos réunions')}</b><small>{t('Compte rendu, transcription, actions à cocher.')}</small></span></li>
    <li><i><Ico name="mic" size={23} /></i><span><b>{t('Enregistrez sur place')}</b><small>{t('Le texte est écrit par le téléphone.')}</small></span></li>
  </ul>
  <footer>
    <button type="button" class="bt big first" onclick={() => push({ kind: 'link' })}><Ico name="qr" size={22} stroke={1.8} />{t('Relier à un ordinateur')}</button>
    <button type="button" class="bt big alone" onclick={() => welcome.over()}>{t('Utiliser ce téléphone seul')}</button>
    <small>{t('Gratuit, sans compte et sans serveur de Khairan.')}</small>
  </footer>
</div>

<style>
  .welcome { display: flex; flex-direction: column; min-height: 100%; padding: calc(var(--safe-t) + 60px) var(--safe-r) calc(var(--safe-b) + 12px) var(--safe-l); color: #ecf4f0; background: radial-gradient(120% 55% at 12% 0%, rgba(114, 212, 174, 0.22), transparent 62%), linear-gradient(180deg, #17493a 0%, #0e3126 55%, #09241b 100%); }
  .welcome > * { width: 100%; max-width: 480px; margin-inline: auto; }
  header { padding: 0 26px; text-align: center; }
  header img { width: 88px; height: 88px; }
  h1 { margin-top: 18px; font: 700 min(3.2rem, calc(var(--w) * 0.16)) / 1.19 var(--font-display); letter-spacing: -0.02em; overflow-wrap: anywhere; }
  header p { margin-top: 9px; font-size: 1.75rem; color: #c3d2cb; }
  ul { display: grid; gap: 25px; margin-block: 44px 30px; padding: 0 34px; }
  li { display: grid; grid-template-columns: 44px minmax(0, 1fr); gap: 15px; align-items: center; }
  li i { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 13px; background: rgba(255, 255, 255, 0.1); color: #9fe0c4; }
  li b { display: block; font-size: 1.7rem; line-height: 1.35; font-weight: 600; }
  li small { display: block; font-size: 1.5rem; line-height: 1.4; color: #b4c6be; }
  footer { display: grid; gap: 11px; margin-top: auto; padding: 0 var(--side); text-align: center; }
  footer small { margin-top: 7px; font-size: 1.4rem; line-height: 1.4; color: #b4c6be; }
  .first { background: #f3f8f4 !important; color: #104e3a !important; border: 0 !important; }
  .alone { background: rgba(255, 255, 255, 0.09) !important; color: #ecf4f0 !important; border-color: rgba(255, 255, 255, 0.2) !important; }
  /* A phone lower than it is wide, or nearly: both ways in stay on the screen. */
  @media (max-height: 760px) {
    .welcome { padding-top: calc(var(--safe-t) + 26px); }
    header img { width: 64px; height: 64px; }
    h1 { margin-top: 12px; }
    ul { gap: 16px; margin-block: 26px 20px; }
  }
</style>
