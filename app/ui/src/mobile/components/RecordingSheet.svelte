<script lang="ts">
  // What can be changed of a meeting while it is recorded: its name, its project, confidential, its sound kept.
  import { api } from '../../lib/api';
  import { t } from '../../lib/i18n.svelte';
  import { pickable, projectName, projects } from '../../lib/projects.svelte';
  import type { Meeting } from '../../lib/types';
  import { confirmDialog, promptDialog, selectDialog, toastError } from '../../lib/ui.svelte';
  import { meetingTitle } from '../meetingActions';
  import { rec } from '../recording.svelte';
  import { isSecretProject } from '../secret.svelte';
  import { usualLanguage } from '../textLanguage.svelte';
  import Ico from './Ico.svelte';
  import LanguageRow from './LanguageRow.svelte';
  import Row from './Row.svelte';
  import Sheet from './Sheet.svelte';

  let { meeting: m, onclose }: { meeting: Meeting; onclose: () => void } = $props();
  const kept = $derived(!!rec.state?.keep_audio);
  const locked = $derived(isSecretProject(m.project_id));
  let language = $state<string | null>(null);
  $effect(() => void api.getMeetingContext(m.id).then((c) => (language = c.language ?? null), () => {}));
  const write = (code: string) => api.setLiveLanguage(code).then(() => void (language = code), toastError);
  async function rename() {
    const name = await promptDialog({ title: t('Nom de la réunion'), value: m.title ?? '', label: t('Nom de la réunion') });
    if (name?.trim()) await api.renameMeeting(m.id, name.trim()).catch(toastError);
  }
  async function move() {
    const v = await selectDialog({
      title: t('Projet'),
      label: t('Projet'),
      value: String(m.project_id ?? ''),
      options: [{ value: '', label: t('Aucun') }, ...pickable(projects.list, m.project_id).map((p) => ({ value: String(p.id), label: p.name }))],
    });
    if (v !== null) await api.setMeetingsProject([m.id], v ? Number(v) : null).catch(toastError);
  }
  async function secret() {
    const on = !m.confidential;
    if (!on && !(await confirmDialog({ title: t('Rendre cette réunion non confidentielle ?'), message: t('Son texte ira sur vos appareils reliés une fois la réunion terminée.'), confirm: t('Rendre non confidentielle') }))) return;
    await api.setLiveConfidential(on).catch(toastError);
  }
</script>

<Sheet title={t('Cette réunion')} {onclose} closeButton>
  <div class="cd">
    <Row icon="pencil" label={t('Nom')} value={meetingTitle(m)} more onclick={() => void rename()} />
    <Row icon="project" label={t('Projet')} value={projectName(projects.list, m.project_id) ?? t('Aucun')} more onclick={() => void move()} />
    <LanguageRow value={language ?? usualLanguage(m.project_id)} started onchoose={(code) => void write(code)} />
    <Row icon="lock" label={t('Confidentielle')} sub={locked ? t('Comme son projet') : t('Rien ne quitte ce téléphone')} checked={m.confidential} disabled={locked} onclick={() => void secret()} />
    {#if !m.confidential}<Row icon="wave" label={t('Conserver l’audio')} sub={t('Sur ce téléphone seulement, pour le réécouter')} checked={kept} onclick={() => void api.setKeepAudio(m.id, !kept).catch(toastError)} />{/if}
  </div>
  {#if m.confidential}<div class="inf"><Ico name="shield" size={19} /><p>{t('Ni le son, ni le texte, ni vos notes ne quittent ce téléphone.')}</p></div>{/if}
</Sheet>
