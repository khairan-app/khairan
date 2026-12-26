<script lang="ts">
  // The made-up meeting of the first day. Nothing of it is in the core.
  import { exampleMeeting } from '../../lib/example/content';
  import { i18n, t } from '../../lib/i18n.svelte';
  import MeetingBody from '../components/MeetingBody.svelte';
  import NavBar from '../components/NavBar.svelte';
  import Ico from '../components/Ico.svelte';
  import { example } from '../example.svelte';
  import { back, type Entry } from '../nav.svelte';

  let { entry }: { entry: Entry } = $props();
  const shown = $derived(exampleMeeting(i18n.lang, new Date()));
  function forget() {
    example.hide();
    back();
  }
</script>

<NavBar {entry} />
<div class="inf top"><Ico name="info" size={19} /><div>{t('Un exemple inventé. Rien n’est enregistré ni envoyé.')}</div></div>
<MeetingBody detail={shown.detail} segments={() => Promise.resolve(shown.segments)} chapters={() => Promise.resolve([])} example />
<button type="button" class="bt gh wide" onclick={forget}><Ico name="trash" size={18} stroke={1.8} />{t('Effacer cet exemple')}</button>

<style>
  .top { margin: 6px var(--side) 12px; }
</style>
