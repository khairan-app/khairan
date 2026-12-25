<script lang="ts">
  // The pencil of an action or a decision row (#1290).
  import { t } from '../i18n.svelte';
  import Icon from './Icon.svelte';

  let { key, text, onclick }: { key: string; text: string; onclick: () => void } = $props();
</script>

<button class="btn sm icon ghost edit" type="button" data-edit={key} {onclick} title={t('Corriger')} aria-label={t('Corriger « {text} »', { text })}><Icon name="pencil" size={14} /></button>

<style>
  .edit { flex: none; color: var(--text-3); }
  .edit:hover { color: var(--text); }
</style>
