<script lang="ts">
  // One action above the page, with the way to its meeting.
  import { t } from '../../lib/i18n.svelte';
  import type { Action } from '../../lib/types';
  import { push } from '../nav.svelte';
  import { sheets } from '../sheets.svelte';
  import ActionForm from './ActionForm.svelte';
  import Sheet from './Sheet.svelte';

  let { action }: { action: Action } = $props();
  const close = () => (sheets.action = null);
  function meeting(segment?: number) {
    const id = action.meeting_id;
    close();
    push({ kind: 'meeting', id, ...(segment === undefined ? {} : { segment }) });
  }
</script>

<Sheet title={t('Modifier l’action')} onclose={close} closeButton>
  <ActionForm {action} ondone={close} onmeeting={meeting} />
</Sheet>
