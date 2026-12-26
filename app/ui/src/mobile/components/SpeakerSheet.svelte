<script lang="ts">
  // Names a speaker for the whole meeting (#1447). The names already known come first: those of this
  // meeting, then, as one types, the people of the others, most recently met first.
  import { api } from '../../lib/api';
  import { speakerName } from '../../lib/components/speakers';
  import { t } from '../../lib/i18n.svelte';
  import type { MeetingDetail, Speaker } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import Sheet from './Sheet.svelte';

  let {
    meeting,
    label,
    speakers,
    actions,
    onnamed,
    onclose,
  }: {
    meeting: string;
    label: string;
    speakers: Speaker[];
    actions: MeetingDetail['actions'];
    onnamed: () => void;
    onclose: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally (as the sheet opens)
  const given = speakers.find((s) => s.label === label)?.display_name ?? '';
  let typed = $state(given);
  /** Until something is typed, the field holds the name given and filters nothing. */
  let touched = $state(false);
  let guests = $state.raw<string[]>([]);
  let others = $state.raw<string[]>([]);
  let saving = false;

  const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase().trim();
  const isLabel = (s: string) => /^(Moi|Eux|Salle)(-\d+)?$/.test(s);
  const wanted = $derived(touched ? fold(typed) : '');
  const here = $derived([...speakers.map((s) => s.display_name ?? ''), ...guests, ...actions.map((a) => a.owner ?? '')]);
  const names = $derived.by(() => {
    const seen = new Set([fold(given), '']);
    return [...here.filter((n) => fold(n).includes(wanted)), ...others].filter((n) => !isLabel(n) && !seen.has(fold(n)) && !!seen.add(fold(n)));
  });

  // svelte-ignore state_referenced_locally
  void api.getParticipants(meeting).then((p) => (guests = p.map((x) => x.name)), () => {});
  let turn = 0;
  async function look() {
    touched = true;
    const my = ++turn;
    const query = typed.trim();
    // An extra: without it, the name is typed in full.
    const found = query ? await api.findPeople(query).catch(() => []) : [];
    if (my === turn) others = found.map((p) => p.name);
  }

  async function save(name: string) {
    if (saving) return;
    saving = true;
    try {
      if (name.trim() !== given) {
        await api.renameSpeaker(meeting, label, name.trim());
        onnamed();
      }
      onclose();
    } catch (e) {
      // The sheet stays, with what was typed.
      toastError(e);
    } finally {
      saving = false;
    }
  }
</script>

<Sheet title={t('Nommer l’intervenant')} {onclose} closeButton>
  <form onsubmit={(e) => { e.preventDefault(); void save(typed); }}>
    <span class="boxed"><input class="inp" bind:value={typed} oninput={() => void look()} placeholder={t('Prénom Nom')} aria-label={t('Nom affiché pour {label}', { label: speakerName(label, []) })} enterkeyhint="done" autocomplete="off" autocapitalize="words" /></span>
    <button type="submit" class="bt big wide pri">{t('Enregistrer')}</button>
  </form>
  {#if names.length}
    <div class="cd known" role="group" aria-label={t('Noms déjà connus')}>
      {#each names as name (name)}
        <button type="button" class="rw noic" data-name onclick={() => void save(name)}><b>{name}</b></button>
      {/each}
    </div>
  {/if}
</Sheet>

<style>
  .known { margin-top: 13px !important; }
</style>
