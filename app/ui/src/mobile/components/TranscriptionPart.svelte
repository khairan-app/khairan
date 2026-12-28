<script lang="ts">
  // How the text of the meetings is written on this phone: its model, the network it comes by, the language.
  import { onMount } from 'svelte';
  import { t } from '../../lib/i18n.svelte';
  import type { Settings } from '../../lib/types';
  import { selectDialog, toastError } from '../../lib/ui.svelte';
  import { cancelSpeech, fetchSpeech, speechOverAnyNetwork } from '../native';
  import { readSpeech, size, sizeOf, speech } from '../speech.svelte';
  import { isAndroid } from '../system.svelte';
  import Ico from './Ico.svelte';
  import Row from './Row.svelte';

  let { settings, save }: { settings: Settings | null; save: (change: (s: Settings) => void) => Promise<void> } = $props();
  onMount(() => void readSpeech());
  const now = $derived(speech.now);
  /** What is downloaded: on an iPhone that already writes, only what tells the voices apart. */
  const what = $derived(now?.writes ? t('Fichier des voix') : t('Modèle de transcription'));
  const share = $derived(now && now.total > 0 ? Math.min(1, now.done / now.total) : 0);

  const LANGUAGES = $derived({ auto: t('Comme l’app'), fr: 'Français', en: 'English', es: 'Español', de: 'Deutsch' });
  const kept = $derived(settings?.audio.final_transcription ?? 'auto');
  const language = $derived(kept in LANGUAGES ? (kept as keyof typeof LANGUAGES) : 'auto');
  async function pickLanguage() {
    const options = Object.entries(LANGUAGES).map(([value, label]) => ({ value, label }));
    const v = await selectDialog({ title: t('Langue des réunions'), label: t('Langue des réunions'), options, value: language });
    if (!v) return;
    await save((s) => (s.audio.final_transcription = v));
    await readSpeech();
  }
  const WHY = $derived({
    network: t('Le téléchargement s’est arrêté. Vérifiez le réseau, puis réessayez.'),
    space: t('Il n’y a pas assez de place sur ce téléphone. Libérez-en, puis réessayez.'),
    damaged: t('Le fichier reçu n’est pas celui attendu. Il a été effacé, et rien n’a été installé.'),
  });
  const ask = (what: () => Promise<void>) => void what().catch(toastError);
</script>

<h1 class="t1 inner">{t('Transcription vocale')}</h1>
{#if now?.state === 'unsupported'}
  <p class="pp">{t('Ce téléphone ne peut pas écrire le texte d’une réunion. Il n’est pas assez récent, et le son ne part jamais ailleurs. Tout le reste marche.')}</p>
{:else if now?.state === 'ready' || now?.writes}
  <p class="pp">{t('Le texte de vos réunions est écrit par ce téléphone, sans rien envoyer ailleurs.')}</p>
{:else}
  <p class="pp">{t('Pour écrire le texte de vos réunions, ce téléphone a besoin d’un modèle. Il se télécharge une fois. Ensuite tout se fait ici, sans réseau.')}</p>
{/if}
{#if now && now.state !== 'unsupported'}
  <div class="cd model" aria-live="polite">
    <div class="line">
      <b>{what}</b>
      <span>
        {#if now.state === 'ready'}<Ico name="check" size={20} stroke={2.2} />
        {:else if speech.coming}{sizeOf(now.done, now.total)}
        {:else}{size(now.total)}{/if}
      </span>
    </div>
    {#if speech.coming}
      <span class="bar" role="progressbar" aria-label={what} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(share * 100)}><i style:width="{share * 100}%"></i></span>
    {/if}
    <p class:bad={now.state === 'failed'}>
      {#if now.state === 'ready'}{t('Prêt. Tout se fait sur ce téléphone.')}
      {:else if now.state === 'installing'}{t('Vérification et installation…')}
      {:else if now.state === 'waiting'}{now.any_network ? t('En attente du réseau. Le téléchargement reprendra tout seul.') : t('En attente du Wi-Fi. Le téléchargement reprendra tout seul.')}
      {:else if now.state === 'retrying'}{t('Le serveur ne répond pas pour l’instant. Le téléchargement reprendra tout seul.')}
      {:else if now.state === 'fetching'}{t('Le téléchargement continue si vous quittez Khairan.')}
      {:else if now.state === 'failed'}{WHY[now.why ?? 'network']}
      {:else}{t('Pas encore sur ce téléphone.')}{/if}
    </p>
    {#if now.writes && now.state !== 'ready'}<p>{t('En attendant, le texte est écrit sans distinguer les voix.')}</p>{/if}
    {#if now.state === 'missing' || now.state === 'failed'}
      <button type="button" class="bt pri" onclick={() => ask(fetchSpeech)}><Ico name="download" size={18} stroke={1.8} />{now.state === 'failed' ? t('Réessayer') : t('Télécharger')}</button>
    {:else if now.state !== 'installing' && now.state !== 'ready'}
      <button type="button" class="bt no" onclick={() => ask(cancelSpeech)}>{t('Annuler')}</button>
    {/if}
  </div>
{/if}
{#if now && now.state !== 'unsupported'}<div class="cd">
  {#if speech.incomplete}<Row icon="wifi" label={t('En Wi-Fi seulement')} checked={!now?.any_network} onclick={() => ask(() => speechOverAnyNetwork(!now?.any_network))} />{/if}
  <Row icon="globe" label={t('Langue des réunions')} value={LANGUAGES[language]} more disabled={!settings} onclick={() => void pickLanguage()} />
</div>{/if}
{#if speech.incomplete}
  {#if !now?.writes}<div class="inf"><Ico name="info" size={19} /><p>{t('Vous pouvez enregistrer dès maintenant : le texte sera écrit dès que le modèle sera prêt.')}</p></div>{/if}
  <div class="inf"><Ico name="shield" size={19} /><p>{t('Rien de vos notes ni de vos réunions n’est envoyé pour ce téléchargement.')}</p></div>
{:else if now?.state === 'ready'}
  <div class="inf"><Ico name="shield" size={19} /><p>{isAndroid ? t('Le modèle est dans l’app. Aucun service de reconnaissance vocale n’est appelé.') : t('Le texte est écrit par l’iPhone lui-même. Rien n’est envoyé à Apple ni à d’autres.')}</p></div>
{/if}

<style>
  .model { margin-top: 18px; padding: 16px; }
  .line { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 14px; font-size: 1.65rem; line-height: 1.4; }
  .line span { color: var(--text-2); font-variant-numeric: tabular-nums; }
  .line :global(.icon) { color: var(--accent-text); }
  .model p { margin: 9px 0 0; border: 0; font-size: 1.45rem; line-height: 1.42; color: var(--text-2); }
  .model p.bad { color: var(--live-text); }
  .model .bt { margin-top: 13px; }
  .no { color: var(--live-text); }
  .bar { display: block; height: 6px; margin-top: 11px; border-radius: 9px; background: var(--surface-3); overflow: hidden; }
  .bar i { display: block; height: 100%; border-radius: 9px; background: var(--accent); transition: width 300ms; }
</style>
