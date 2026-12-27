<script lang="ts">
  // « Licences »: Khairan and the free projects that it holds, each with the text of its licence.
  import { openExternal } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { toastError } from '../../lib/ui.svelte';
  import { paragraphs, readLicences, type Project } from '../licences';
  import { os } from '../system.svelte';
  import Late from './Late.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  const read = readLicences();
  let shown = $state.raw<Project | null>(null);
  const terms = (p: Project) => (p.licence === 'Public domain' ? t('Domaine public') : p.licence);
  /** « @codemirror/autocomplete » goes to the next line after its « / ». */
  const nameOf = (p: Project) => p.name.replaceAll('/', '/\u200B');
</script>

{#snippet lines(projects: Project[])}
  {#each projects as p (`${p.name} ${p.licence}`)}<Row label={nameOf(p)} sub={terms(p)} more onclick={() => (shown = p)} />{/each}
{/snippet}

<h1 class="t1 inner">{t('Licences')}</h1>
{#await read}
  <Late />
{:then { projects, texts }}
  {@const here = projects.filter((p) => !p.on || p.on.includes(os))}
  <div class="cd first">{@render lines(here.filter((p) => p.name === 'Khairan'))}</div>
  <h2 class="st">{t('Ce qui est téléchargé')}</h2>
  <div class="cd">{@render lines(here.filter((p) => p.downloaded))}</div>
  <h2 class="st">{t('Ce que l’app contient')}</h2>
  <div class="cd">{@render lines(here.filter((p) => !p.downloaded && p.name !== 'Khairan'))}</div>
  {#if shown}
    {@const { version, url } = shown}
    <Sheet title={nameOf(shown)} tall closeButton onclose={() => (shown = null)}>
      <p class="pp terms">{version ? `${t('Version {v}', { v: version })} · ` : ''}{terms(shown)}</p>
      <div class="cd"><Row icon="globe" label={t('Page du projet')} sub={t('S’ouvre dans votre navigateur')} more onclick={() => void openExternal(url).catch(toastError)} /></div>
      <!-- They are in English, whatever the language of the app. -->
      <div class="pp" lang="en">
        {#each shown.texts as at (at)}
          <section>{#each paragraphs(texts[at]) as line, i (i)}<p>{line}</p>{/each}</section>
        {/each}
      </div>
    </Sheet>
  {/if}
{:catch}
  <p class="pp first" role="alert">{t('Les licences n’ont pas pu être lues.')}</p>
{/await}

<style>
  .first { margin-top: 14px; }
  .terms { margin-bottom: 13px; }
  section { margin-top: 18px; }
  section + section { padding-top: 18px; border-top: 1px solid var(--line); }
  /* One of them is as long as a book: what is off the screen is not laid out. */
  section p { margin: 0 0 10px; font-size: 1.4rem; line-height: 1.5; overflow-wrap: anywhere; content-visibility: auto; contain-intrinsic-size: auto 42px; }
</style>
