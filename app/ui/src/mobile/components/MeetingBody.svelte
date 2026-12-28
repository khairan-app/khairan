<script lang="ts">
  // What a meeting's page shows, the same for the example: when and who, the transcript, the
  // summary with its decisions and actions apart, and the notes taken.
  import { api } from '../../lib/api';
  import Markdown from '../../lib/components/Markdown.svelte';
  import { speakerName } from '../../lib/components/speakers';
  import { t } from '../../lib/i18n.svelte';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { isEmptyBody, notesMarkdown, splitReport } from '../../lib/report';
  import { decisionItems, hasSource, matchDecisions } from '../../lib/sources';
  import type { Action, Chapter, MeetingDetail, RecordedHere, Segment } from '../../lib/types';
  import { toastError } from '../../lib/ui.svelte';
  import { dayName } from '../days';
  import { meetingTitle, reportText } from '../meetingActions';
  import { count, duration, second, time } from '../numbers';
  import { questionsOf, sentenceAt } from '../questions.svelte';
  import { rec } from '../recording.svelte';
  import { isSecretProject } from '../secret.svelte';
  import { sync } from '../sync.svelte';
  import { answererLine } from '../syncWords';
  import { isRoom } from '../toRecord';
  import ActionLine from './ActionLine.svelte';
  import AskField from './AskField.svelte';
  import { watch } from '../watch.svelte';
  import Ico from './Ico.svelte';
  import Listen from './Listen.svelte';
  import MeetingNotes from './MeetingNotes.svelte';
  import MeetingSteps from './MeetingSteps.svelte';
  import NoSummary from './NoSummary.svelte';
  import Question from './Question.svelte';
  import Transcript from './Transcript.svelte';
  import { meetingLang } from '../textLanguage.svelte';

  let {
    detail,
    segments,
    chapters,
    openAt,
    readAt,
    question,
    example = false,
    onnamed = () => {},
  }: {
    detail: MeetingDetail;
    segments: () => Promise<Segment[]>;
    chapters: () => Promise<Chapter[]>;
    /** Opens the transcript at this sentence as the page opens. */
    openAt?: number;
    /** Opens it at this one too, which nothing marks: it was read there when the phone closed the app. */
    readAt?: number;
    /** Goes to this question and its answer, once they are there. */
    question?: string;
    example?: boolean;
    /** A speaker was given a name: the meeting is read again. */
    onnamed?: () => void;
  } = $props();

  const m = $derived(detail.meeting);
  const parts = $derived(splitReport(reportText(detail)));
  const shown = (s: { body: string } | null) => !!s && !isEmptyBody(s.body);
  const names = $derived(
    detail.people?.length ? detail.people.map((p) => p.name) : detail.speakers.filter((s) => !['Moi', 'Eux', 'Salle'].includes(s.label)).map((s) => speakerName(s.label, detail.speakers)),
  );
  // The words of the summary, which carry its emphasis, with the sentence each comes from.
  const decisions = $derived.by(() => {
    const items = shown(parts.decisions) ? decisionItems(parts.decisions!.body) : null;
    if (items) {
      const rows = matchDecisions(items, detail.decisions);
      return items.map((text, i) => ({ text, source: rows[i]?.source }));
    }
    return detail.decisions.map((d) => ({ text: d.text, source: d.source }));
  });
  const done = $derived(detail.actions.filter((a) => a.status === 'done').length);
  const planned = $derived(m.status === 'planned');
  /** Taken on a computer, the notes may be a text, with its titles and lists. */
  const oneByOne = $derived(!planned && detail.notes.every((n) => !/^\s*(#|>|[-*+] |\d+[.)] |\|)|\n/.test(n.text)));
  const notes = $derived(oneByOne ? '' : notesMarkdown(detail.notes, '', t('Moment marqué')).replace(/^\s*##\s*\n/, '').trim());
  const live = $derived(m.status === 'live');
  const summarised = $derived(!!reportText(detail));
  /** Recorded by this phone: whether its end is missing, and whether who says what could be told. `undefined`: the core has not said yet. */
  let here = $state<RecordedHere | null>();
  $effect(() => {
    void m.status;
    if (example || !isRoom(m)) return;
    const id = m.id;
    void api.getMeetingContext(id).then((c) => id === m.id && (here = c.recorded_here ?? null), () => id === m.id && (here ??= null));
  });
  /** Not summarised: where it is, when this phone recorded it. What another device recorded comes here once it is written. */
  const steps = $derived(!example && !planned && !live && !summarised && isRoom(m) && (m.status !== 'done' || !!here));
  const unsaid = $derived(!example && !summarised && !steps && isRoom(m) && here === undefined);

  const questions = $derived(example ? [] : questionsOf(m.id));
  /** The AI of a linked computer can be asked about it: never about something confidential, and once its text is written. */
  const asking = $derived(!example && m.status === 'done' && !m.confidential && !isSecretProject(m.project_id) && !!sync.computer);
  const answering = $derived(sync.answerer && answererLine(sync.answerer, sync.looking));

  // svelte-ignore state_referenced_locally (as the page opens)
  let transcript = $state<number[] | null>(openAt !== undefined ? [openAt] : readAt !== undefined ? [] : null);
  // svelte-ignore state_referenced_locally (as above)
  let from = $state<number | null>(readAt ?? null);
  $effect(() => {
    if (openAt !== undefined) transcript = [openAt];
  });
  let asked: HTMLElement | undefined = $state();
  let found: string | undefined;
  $effect(() => {
    if (!question || question === found || !questions.some((q) => q.id === question)) return;
    const node = asked?.querySelector<HTMLElement>(`[data-question="${question}"]`);
    const page = node?.closest('.pg');
    if (!node || !page) return;
    found = question;
    // In the middle, or from its first line when it is long. By hand: the page may still be sliding in, and would be moved sideways.
    const head = (page.querySelector<HTMLElement>('.pg-top')?.offsetHeight ?? 0) + 12;
    page.scrollTop += node.getBoundingClientRect().top - page.getBoundingClientRect().top - Math.max(head, (page.clientHeight - node.offsetHeight) / 2);
  });
  let lang = $state<string>();
  $effect(() => void meetingLang(m.id, m.project_id).then((code) => (lang = code)));
  // The example's actions are ticked on the page only.
  let own = $state<Record<number, Action['status']>>({});
  // A meeting's own actions come with the label of their speaker, not with the name given to them.
  const actions = $derived(
    detail.actions.map((a) => ({ ...a, status: own[a.id] ?? a.status, owner_display_name: detail.speakers.find((s) => s.label === a.owner)?.display_name })),
  );
</script>

{#snippet card(title: string, icon: string, howMany: string | null)}
  <h2 class="hd"><i><Ico name={icon} size={18} stroke={1.8} /></i>{title}{#if howMany}<em>{howMany}</em>{/if}</h2>
{/snippet}

<h1 class="t1 inner">{meetingTitle(m)}</h1>
<div class="meta">
  <span><Ico name="calendar" size={16} />{dayName(m.started_at)}, {time(m.started_at)}</span>
  {#if m.ended_at && !watch.waits(m.id)}<span><Ico name="clock" size={16} />{duration(m.started_at, m.ended_at)}</span>{/if}
  {#if m.confidential}<span><Ico name="lock" size={16} />{t('Confidentielle')}</span>{/if}
  {#if projectName(projects.list, m.project_id)}<span><Ico name="project" size={16} />{projectName(projects.list, m.project_id)}</span>{/if}
  {#if names.length}<span><Ico name="users" size={16} />{names.join(', ')}</span>{/if}
  {#each detail.tags ?? [] as tag (tag)}<span><Ico name="tag" size={16} />{tag}</span>{/each}
</div>

{#if here?.cut_at_s != null && !live}
  <p class="cut"><Ico name="warn" size={18} stroke={1.8} /><span>{here.no_space ? t('Il n’y avait plus de place sur ce téléphone : l’enregistrement s’est arrêté à {time}. Tout ce qui précède est gardé.', { time: second(here.cut_at_s) }) : t('L’app s’est arrêtée à {time} de l’enregistrement. Tout ce qui précède est gardé.', { time: second(here.cut_at_s) })}</span></p>
{/if}
{#if live}
  <button type="button" class="bt pri wide" onclick={() => (rec.open = true)}><Ico name="mic" size={19} stroke={1.8} />{t('Voir l’enregistrement en cours')}</button>
{:else if steps}
  <MeetingSteps meeting={m} onread={() => (transcript = [])} />
{:else if !planned && !unsaid}
  <button type="button" class="bt wide" data-transcript onclick={() => (transcript = [])}><Ico name="wave" size={19} stroke={1.8} />{t('Transcription')}</button>
  {#if !example && isRoom(m)}<div class="heard"><Listen meeting={m} /></div>{/if}
{/if}
{#if shown(parts.brief)}
  <section class="brief"><h2><Ico name="ask" size={16} stroke={1.8} />{t('En bref')}</h2><Markdown source={parts.brief!.body} /></section>
{:else if m.confidential && !planned && (live || !summarised)}
  <div class="inf"><Ico name="shield" size={19} /><p><b>{t('Cette réunion reste sur ce téléphone.')}</b> {t('Ni le son, ni le texte, ni vos notes ne partent. Aucune IA ne la lit : elle n’a pas de compte rendu.')}</p></div>
{:else if steps || live}
  {#if m.status !== 'done'}
    <div class="inf"><Ico name="shield" size={19} /><p>{t('Le son ne quitte jamais ce téléphone. Il est effacé après la transcription, sauf si vous choisissez de le conserver.')}</p></div>
  {/if}
{:else if !planned && !summarised && !unsaid}
  <NoSummary meeting={m} />
{:else if planned}
  <div class="inf"><Ico name="info" size={19} /><div>{t('Cette réunion est prévue. Son compte rendu sera ici ensuite.')}</div></div>
{/if}
{#if shown(parts.changes)}
  <section class="cd sec">{@render card(parts.changes!.heading, 'warn', null)}<div class="doc"><Markdown source={parts.changes!.body} /></div></section>
{/if}
{#if decisions.length}
  <section class="cd sec">
    {@render card(t('Décisions'), 'flag', String(decisions.length))}
    {#each decisions as d, i (i)}
      {@const source = d.source}
      <div class="dec">
        <Markdown source={d.text} />
        {#if hasSource(source)}<button type="button" class="src tap" onclick={() => (transcript = source.segment_ids)}>{t('Voir dans la transcription')}<Ico name="chevron" size={14} stroke={2.2} /></button>{/if}
      </div>
    {/each}
  </section>
{/if}
{#if questions.length || asking}
  <section class="cd sec" bind:this={asked}>
    {@render card(questions.length ? t('Demandes à Khairan') : t('Demander à Khairan'), 'ask', questions.length ? count(questions.length) : null)}
    {#each questions as q (q.id)}
      <Question {q} meeting={m.id} again={asking && !!sync.answerer} onsource={(at) => void sentenceAt(m.id, at).then((ids) => (transcript = ids), toastError)} />
    {/each}
    {#if asking}
      <div class="put">
        {#if answering}
          <AskField meeting={m.id} placeholder={sync.answererAway ? t('Préparer une question…') : t('Poser une question…')} />
          <p><span class="led" class:on={answering.on}></span><span>{answering.text}</span></p>
        {:else}
          <p><Ico name="laptop" size={17} stroke={1.8} /><span>{t('Mettez à jour Khairan sur « {name} »', { name: sync.computer!.name })}. {t('Sa version ne répond pas encore aux questions posées d’un autre appareil.')}</span></p>
        {/if}
      </div>
    {/if}
  </section>
{/if}
{#if detail.actions.length}
  <section class="cd sec">
    {@render card(t('Actions'), 'checkcircle', `${count(done)}/${count(detail.actions.length)}`)}
    {#each actions as a (a.id)}
      <ActionLine action={a} show="meeting" onlocal={example ? (status) => (own[a.id] = status) : undefined} />
    {/each}
  </section>
{/if}
{#if parts.rest}<div class="doc rest"><Markdown source={parts.rest} /></div>{/if}
{#if detail.notes.length && oneByOne}
  <section class="cd sec">{@render card(t('Mes notes'), 'pencil', count(detail.notes.length))}<MeetingNotes meeting={m.id} notes={detail.notes} fixed={example} /></section>
{:else if notes}
  <section class="cd sec">{@render card(t('Mes notes'), 'notes', null)}<div class="doc"><Markdown source={notes} /></div></section>
{/if}

{#if transcript}
  {#key transcript}<Transcript meeting={m.id} read={segments} {chapters} speakers={detail.speakers} voiceless={!!here?.no_voices} at={transcript} {from} edit={example ? undefined : { live, actions: detail.actions, onnamed }} {lang} onclose={() => (transcript = from = null)} />{/key}
{/if}

<style>
  .cut { display: grid; grid-template-columns: 18px minmax(0, 1fr); gap: 10px; margin: 17px var(--side) 0; padding: 12px 14px; border-radius: 14px; background: var(--warn-soft); color: var(--warn-text); font-size: 1.5rem; line-height: 1.42; }
  .heard { margin: 9px var(--side) 0; }
  .meta { display: flex; flex-wrap: wrap; gap: 5px 12px; margin-top: 7px; padding: 0 var(--side); font-size: 1.45rem; line-height: 1.45; color: var(--text-2); }
  .meta span { display: inline-flex; align-items: center; gap: 6px; min-width: 0; overflow-wrap: anywhere; }
  .brief { margin: 17px var(--side) 0; padding: 14px 16px 15px; border-radius: 17px; border: 1px solid var(--accent-line); background: linear-gradient(160deg, var(--accent-soft-2), var(--accent-soft) 45%, transparent 130%), var(--surface); }
  .brief h2 { display: flex; align-items: center; gap: 7px; margin-bottom: 7px; font-size: 1.25rem; line-height: 1.4; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: var(--accent-text); }
  .brief :global(.md) { font-size: 1.6rem; line-height: 1.42; }
  .brief :global(ul) { margin: 0 !important; padding: 0 !important; list-style: none; }
  .brief :global(li) { position: relative; margin: 0 !important; padding-left: 17px !important; }
  .brief :global(li + li) { margin-top: 7px !important; }
  .brief :global(li::before) { content: ''; position: absolute; left: 2px; top: 0.6em; width: 5.5px; height: 5.5px; border-radius: 50%; background: var(--accent); }
  .sec { margin-top: 13px !important; }
  .hd { display: flex; align-items: center; gap: 11px; padding: 11px 14px !important; font-size: 1.65rem; line-height: 1.3; font-weight: 600; }
  .hd i { display: grid; flex: none; place-items: center; width: 31px; height: 31px; border-radius: 9px; background: var(--accent-soft); color: var(--accent-text); }
  .hd em { padding: 2px 9px; border-radius: 99px; background: var(--surface-3); font-style: normal; font-size: 1.3rem; font-weight: 500; color: var(--text-2); }
  .dec { position: relative; padding: 12px 15px 13px 38px; }
  .dec::before { content: ''; position: absolute; left: 17px; top: calc(12px + 0.7em); width: 8px; height: 8px; border-radius: 1.5px; background: var(--accent); transform: rotate(45deg); }
  .dec :global(.md) { font-size: 1.6rem; line-height: 1.42; }
  .src { display: inline-flex; align-items: center; gap: 5px; --more: calc((var(--touch) - 2rem) / 2); min-height: var(--touch); margin: calc(6px - var(--more)) 0 calc(-1 * var(--more)) !important; font-size: 1.4rem !important; font-weight: 500 !important; color: var(--accent-text) !important; }
  .put { padding: 13px 13px 12px; }
  .put p { display: flex; align-items: baseline; gap: 8px; padding: 0 5px; font-size: 1.4rem; line-height: 1.42; color: var(--text-2); }
  .put p > :last-child { min-width: 0; overflow-wrap: anywhere; }
  .put p > :global(.icon) { flex: none; align-self: start; margin-top: 2px; }
  .put > :global(* + *) { margin-top: 9px; }
  .doc { padding: 12px 15px; }
  .doc :global(.md) { font-size: 1.6rem; line-height: 1.5; }
  .doc :global(h3) { font-size: 1.6rem; }
  .doc :global(table) { display: block; overflow-x: auto; font-size: 1.45rem; }
  .inf b { font-weight: 600; }
  .rest { padding: 6px var(--side) 0; }
</style>
