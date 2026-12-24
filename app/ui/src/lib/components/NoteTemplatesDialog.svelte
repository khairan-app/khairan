<script lang="ts">
  // « Gérer les modèles… » (#1172): the user's templates are renamed and deleted here, the built-in
  // ones only listed. Its own `Toasts`: under a modal dialog the app's cannot be clicked, and a
  // deletion offers « Annuler » there.
  import { t } from '../i18n.svelte';
  import { deleteTemplate, noteTemplates, renameTemplate } from '../noteTemplates.svelte';
  import { refocusList } from '../ui.svelte';
  import Icon from './Icon.svelte';
  import Toasts from './Toasts.svelte';

  let { open, onclose }: { open: boolean; onclose: () => void } = $props();

  let el: HTMLDialogElement | undefined = $state();
  let rows: HTMLElement | undefined = $state();
  let closeButton: HTMLButtonElement | undefined = $state();
  const own = $derived(noteTemplates.list.filter((x) => !x.builtin));
  const builtin = $derived(noteTemplates.list.filter((x) => x.builtin));

  $effect(() => {
    if (open && el && !el.open) el.showModal();
    else if (!open && el?.open) el.close();
  });
</script>

<dialog bind:this={el} oncancel={(e) => { e.preventDefault(); onclose(); }} aria-labelledby="note-templates-title" data-note-templates>
  {#if open}
    <h2 id="note-templates-title">{t('Modèles de notes')}</h2>
    <div class="list scroll" bind:this={rows}>
      {#if !own.length}<p class="faint small">{t('Aucun modèle à vous pour l’instant : « Enregistrer comme modèle… » dans le menu d’une note.')}</p>{/if}
      <ul>
        {#each own as tpl, i (tpl.id)}
          <li>
            {#if tpl.confidential}<span title={t('Confidentielle')}><Icon name="lock" size={13} /><span class="sr-only">{t('Confidentielle')}</span></span>{/if}
            <span class="name ellipsis" title={tpl.name}>{tpl.name}</span>
            <button type="button" class="btn sm ghost" aria-label={t('Renommer « {name} »', { name: tpl.name })} onclick={() => void renameTemplate(tpl)}>{t('Renommer')}</button>
            <button
              type="button"
              class="btn sm ghost icon"
              aria-label={t('Supprimer « {name} »', { name: tpl.name })}
              title={t('Supprimer')}
              onclick={() => {
                deleteTemplate(tpl);
                void refocusList(rows, 'button', i, closeButton);
              }}
            ><Icon name="trash" size={14} /></button>
          </li>
        {/each}
      </ul>
      <h3>{t('Modèles fournis')}</h3>
      <ul>
        {#each builtin as tpl (tpl.id)}<li><span class="name ellipsis">{tpl.name}</span></li>{/each}
      </ul>
    </div>
    <div class="row actions">
      <button type="button" class="btn" bind:this={closeButton} onclick={onclose}>{t('Fermer')}</button>
    </div>
    <Toasts />
  {/if}
</dialog>

<style>
  dialog {
    width: min(480px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    padding: 22px 22px 18px;
    border: 1px solid var(--line);
    border-radius: 16px;
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }
  dialog[open] { display: flex; flex-direction: column; gap: 12px; }
  dialog::backdrop { background: rgba(15, 17, 23, 0.38); }
  h2 { font-size: var(--fs-h3); }
  h3 { font-size: var(--fs-micro); font-weight: 600; color: var(--text-3); text-transform: uppercase; letter-spacing: 0.04em; margin-top: 14px; }
  .list { min-height: 0; overflow-y: auto; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 8px; min-height: 34px; }
  .name { flex: 1; min-width: 0; }
  .actions { justify-content: flex-end; }
</style>
