<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import { router, setQuery, href } from '../lib/router.svelte';
  import { openTranscript, transcriptOpening } from '../lib/openTranscript.svelte';
  import type { MeetingAudio, MeetingDetail, RecordedHere } from '../lib/types';
  import { duration, fullDate, longDate, time, MEETING_STATUS } from '../lib/format';
  import { dismissToast, scrollBehavior, toast, toastError } from '../lib/ui.svelte';
  import { missingSummaryAgent } from '../lib/summaryAgent';
  import { meetingCallChip } from '../lib/listening';
  import { prefs } from '../lib/prefs.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import { findTrashed } from '../lib/meetingTrash';
  import { isReadOnly } from '../lib/readOnly';
  import MeetingGone from './meeting/MeetingGone.svelte';
  import ReportTab, { type OutlinePart } from './meeting/ReportTab.svelte';
  import TranscriptPanel from './meeting/TranscriptPanel.svelte';
  import RequestsTab from './meeting/RequestsTab.svelte';
  import NotesTab from './meeting/NotesTab.svelte';
  import ExtractsSection from './meeting/ExtractsSection.svelte';
  import PlannedPanel from './meeting/PlannedPanel.svelte';
  import MeetingAudioBar from '../lib/components/MeetingAudioBar.svelte';
  import MeetingTags from '../lib/components/MeetingTags.svelte';
  import { personHref } from '../lib/people';
  import { player } from '../lib/audioPlayer.svelte';
  import { t, tn } from '../lib/i18n.svelte';
  import { meetingTarget } from '../lib/meetingTarget';
  import { loadProjects, pickable, projects } from '../lib/projects.svelte';
  import { deleteMeeting, renameMeeting, toggleMeetingConfidential } from '../lib/meetingActions.svelte';
  import { clock, live } from '../lib/live.svelte';
  import { resumeStopped } from '../lib/stop.svelte';
  import { mergedMessage, stenoFiles } from '../lib/stenoFiles.svelte';

  let { id }: { id: string } = $props();
  const readOnly = isReadOnly();

  let detail = $state<MeetingDetail | null>(null);
  let error = $state<string | null>(null);
  // A meeting with a summary shows it first, with « Mes notes » folded right below (#1252). Decided
  // when the page first shows the meeting, and kept: a summary arriving while it is open moves
  // nothing under the user's hands, and the notes editor is never unmounted.
  let summaryFirst = $state(false);
  let notesOpen = $state(false);
  let notesTab: NotesTab | undefined = $state();
  async function addFirstNote() {
    notesOpen = true;
    await tick();
    notesTab?.focusEnd();
  }
  // Kept meeting audio (D-004): shared with the transcript and the summary, whose sentences play it.
  let audio = $state<MeetingAudio | null>(null);
  function setAudio(a: MeetingAudio | null) {
    audio = a;
    player.audio = a;
  }

  // Calendar series of the recurring event the meeting comes from, if any.
  let series = $state<{ id: string; title: string; projectId: number | null } | null>(null);
  // Its text, when Khairan writes it from the recording, and as long as it is not written.
  let recorded = $state<RecordedHere | null>(null);
  const awaited = $derived(recorded && recorded.text !== 'written' && detail?.meeting.status !== 'live' ? recorded : null);
  // Until when the core lets this meeting be resumed.
  let resumableUntil = $state<string | null>(null);
  const resumable = $derived(!!resumableUntil && Date.parse(resumableUntil) > clock.now && !live.s.meeting);
  let resuming = $state(false);
  async function resume() {
    resuming = true;
    try {
      await resumeStopped(id);
    } catch (e) {
      toastError(e);
      void load();
    } finally {
      resuming = false;
    }
  }
  // Reloads can overlap (`steno://meetings` fires for any meeting): only the latest one is applied.
  let seq = 0;
  // How long the meeting, once read, waits for the rest of its header (#1343).
  const HEADER_WAIT_MS = 150;
  async function load() {
    const mine = ++seq;
    // The audio bar and the series are read with the meeting, so that the page shows once, complete:
    // arriving later, they would push the summary down. Neither hides the meeting when it fails, nor
    // holds it back when it is slow: it is then applied on arrival.
    let shown = false;
    const ready: (() => void)[] = [];
    const place = (apply: () => void) => {
      if (!shown) ready.push(apply);
      else if (mine === seq) apply();
    };
    // (An `async` function: even a call that throws at once stays out of the meeting's way.)
    const optional = async <T,>(read: () => Promise<T>) => {
      try {
        return await read();
      } catch {
        return null;
      }
    };
    const header = Promise.all([
      optional(() => api.getMeetingAudio(id)).then((a) => place(() => setAudio(a))),
      // Only to know, the first time, whether « Extraits » will be there: its link is then in the row
      // from the start.
      detail ? null : optional(() => Promise.all([api.listExtracts({ meetingId: id }), api.listExtractSuggestions(id)]))
        .then((x) => place(() => (hasExtracts = !!(x?.[0]?.length || x?.[1]?.length)))),
      optional(() => api.getMeetingContext(id)).then((c) => place(() => {
        // Not read this time: what was known stays.
        if (!c) return;
        resumableUntil = c.resumable_until ?? null;
        recorded = c.recorded_here ?? null;
        series = c.series ? { id: c.series, title: c.series_title ?? '', projectId: c.series_project_id ?? null } : null;
      })),
    ]);
    try {
      const d = await api.getMeeting(id);
      if (mine !== seq) return;
      await Promise.race([header, new Promise((r) => setTimeout(r, HEADER_WAIT_MS))]);
      if (mine !== seq) return;
      const first = !detail;
      if (first) summaryFirst = !!d.report;
      detail = d;
      error = null;
      // In the same pass as the meeting, so that no frame shows one without the other.
      for (const apply of ready) apply();
      shown = true;
      if (first) {
        // Before the first frame: the row is there or not for as long as the page is open.
        await tick();
        long = !!doc && doc.scrollHeight > 2 * doc.clientHeight;
      }
      await header;
    } catch (e) {
      if (mine !== seq) return;
      // A failed background reload keeps the meeting the user is reading; only the first load
      // replaces the page with the error, unless the meeting went to the trash from elsewhere.
      const reload = detail?.meeting.id === id;
      const trashed = reload && (await findTrashed(id));
      if (mine !== seq) return;
      if (reload && !trashed) toastError(e);
      else error = e instanceof Error ? e.message : String(e);
    }
  }

  onMount(() => {
    load();
    const uns = [
      onEvent('steno://report', (p) => p.meeting_id === id && load()),
      onEvent('steno://meetings', () => load()),
      onEvent('steno://request', (r) => {
        if (!detail || r.meeting_id !== id) return;
        const i = detail.requests.findIndex((x) => x.id === r.id);
        if (i >= 0) detail.requests[i] = r;
        else detail.requests.push(r);
      }),
    ];
    return () => {
      // An answer still on its way is for a page that is gone: the player is another one's.
      seq++;
      uns.forEach((u) => u());
      player.audio = null;
      player.ask = null;
    };
  });

  const m = $derived(detail?.meeting);
  const callApp = $derived(meetingCallChip(m?.call_app, prefs.callApps));

  // The row of links to the parts of a long meeting (#1253): only past two screens, and never
  // while listening or on a planned meeting.
  type Part = OutlinePart & { key: string };
  let long = $state(false);
  let hasExtracts = $state(false);
  let reportParts = $state<OutlinePart[]>([]);
  let row: HTMLElement | undefined = $state();
  let docHeight = $state(0);
  const READING_LINE_PX = 88;
  let currentPart = $state<string | null>(null);
  // The link just followed, when its part is too near the end to reach the top: it stays marked
  // there, until the user moves the document themself.
  let followed: string | null = null;
  const ROW_PX = 40;
  const outlined = $derived(long && !!m && m.status !== 'live' && m.status !== 'planned');
  const parts = $derived.by(() => {
    if (!outlined || !detail) return [];
    const byId = (id: string) => (root: HTMLElement) => root.querySelector<HTMLElement>(`#${id}`);
    const report: Part[] = [
      { key: 'report', label: t('Compte rendu'), find: byId('report') },
      ...reportParts.map((p) => ({ ...p, key: `report-${p.label}` })),
    ];
    const notes: Part = { key: 'notes', label: t('Mes notes'), count: detail.notes.length ? String(detail.notes.length) : undefined, find: byId('notes') };
    return [
      ...(summaryFirst ? [...report, notes] : [notes, ...report]),
      ...(hasExtracts ? [{ key: 'extracts', label: t('Extraits'), find: byId('extracts') }] : []),
      ...(readOnly ? [] : [{ key: 'requests', label: t('Demandes'), find: byId('requests') }]),
    ] satisfies Part[];
  });

  // « Extraits » comes and goes with its own reads: the row follows what the page shows. Its element
  // is kept too: known to be there from the first read, it is mounted after the others, and has to be
  // observed then.
  let extractsSection = $state.raw<Element | null>(null);
  $effect(() => {
    const root = doc;
    if (!root || extractsFor !== loadedId) return;
    const read = () => {
      extractsSection = root.querySelector(':scope > #extracts');
      hasExtracts = !!extractsSection;
    };
    read();
    const seen = new MutationObserver(read);
    seen.observe(root, { childList: true });
    return () => seen.disconnect();
  });

  // Which part one is in: the last one whose start is above the reading line, just under the row.
  // Observed only, nothing runs on each scroll. The margin above makes « already passed » count as in view,
  // so a jump over a heading is seen too.
  $effect(() => {
    const root = doc;
    const list = parts;
    const below = Math.max(0, docHeight - READING_LINE_PX);
    void detail;
    void extractsSection;
    if (!root || !list.length || typeof IntersectionObserver !== 'function') return;
    let stop = () => {};
    let gone = false;
    void tick().then(() => {
      if (gone) return;
      const marks = new Map<Element, string>();
      // The other headings of the summary count as the summary.
      for (const h of root.querySelectorAll('#report :is(h2, h3)')) marks.set(h, 'report');
      for (const p of list) {
        const el = p.find(root);
        if (!el) continue;
        // A part of the summary is a card around its heading, or the heading itself.
        for (const h of el.matches('.rcard') ? el.querySelectorAll('h3') : []) marks.delete(h);
        marks.set(el, p.key);
      }
      const order = [...marks.keys()].sort((a, b) => (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1));
      const passed = new Set<Element>();
      const end = root.querySelector('.end');
      let atEnd = false;
      const update = () => {
        const last = order.filter((el) => passed.has(el)).at(-1);
        if (atEnd) currentPart = followed ?? list[list.length - 1].key;
        else currentPart = last ? marks.get(last)! : null;
      };
      const above = new IntersectionObserver(
        (entries) => {
          for (const e of entries) {
            if (e.isIntersecting) passed.add(e.target);
            else passed.delete(e.target);
          }
          update();
        },
        { root, rootMargin: `1000000px 0px -${below}px 0px` },
      );
      for (const el of order) above.observe(el);
      const bottom = new IntersectionObserver(
        ([e]) => {
          if (atEnd && !e.isIntersecting) followed = null;
          atEnd = e.isIntersecting;
          update();
        },
        { root },
      );
      if (end) bottom.observe(end);
      stop = () => {
        above.disconnect();
        bottom.disconnect();
      };
    });
    return () => {
      gone = true;
      stop();
    };
  });

  $effect(() => {
    const root = doc;
    if (!root) return;
    const forget = () => (followed = null);
    const moves = ['wheel', 'touchstart', 'pointerdown', 'keydown'] as const;
    for (const type of moves) root.addEventListener(type, forget, { passive: true });
    return () => {
      for (const type of moves) root.removeEventListener(type, forget);
    };
  });

  // The current link and the focused one stay in sight when the row scrolls sideways; the document
  // does not move.
  $effect(() => {
    const link = currentPart && row?.querySelector<HTMLElement>('[aria-current]');
    if (link) reveal(link);
  });
  function reveal(link: HTMLElement) {
    if (!row) return;
    const box = row.getBoundingClientRect();
    const at = link.getBoundingClientRect();
    // Clear of the faded edges.
    if (at.left < box.left + 16) row.scrollLeft -= box.left + 16 - at.left;
    else if (at.right > box.right - 16) row.scrollLeft += at.right - box.right + 16;
  }

  async function goToPart(p: Part) {
    if (p.key === 'notes') notesOpen = true;
    followed = null;
    currentPart = p.key;
    await tick();
    const el = doc && p.find(doc);
    if (!doc || !el) return;
    const top = doc.scrollTop + el.getBoundingClientRect().top - doc.getBoundingClientRect().top - ROW_PX;
    if (top >= doc.scrollHeight - doc.clientHeight - 1) followed = p.key;
    el.tabIndex = -1;
    el.focus({ preventScroll: true });
    el.scrollIntoView?.({ block: 'start', behavior: scrollBehavior() });
  }

  // What the route opens (`meetingTarget`): a section of the document, or the transcript panel.
  // Primitive values, so a reload of the meeting or a new `segment` does not scroll again.
  const section = $derived(meetingTarget(router.route.query).section);
  const panelOpen = $derived(meetingTarget(router.route.query).panel && !!m && m.status !== 'planned');
  const loadedId = $derived(detail?.meeting.id ?? null);
  // The meeting whose « Extraits » has been read: it appears late and would push the sections
  // after it down, so the scroll to a section waits for it (and never repeats on a refresh).
  let extractsFor = $state<string | null>(null);
  let doc: HTMLElement | undefined = $state();
  let toggle: HTMLButtonElement | undefined = $state();
  // The panel has the whole pane, the document is hidden (never unmounted: a note being typed stays).
  let expanded = $state(false);
  // Below this width of the page pane, the panel covers the document instead of sitting beside it:
  // keep it equal to the `@container meeting (min-width: …)` query in `TranscriptPanel.svelte`.
  const PANEL_BESIDE_MIN = 760;
  let paneWidth = $state(Infinity);
  // Covered by the panel, the document is out of reach of Tab and screen readers.
  const docCovered = $derived(panelOpen && (expanded || paneWidth < PANEL_BESIDE_MIN));
  // A panel opened from another meeting's page is not this one's: it takes no focus here.
  transcriptOpening.byPage = false;
  transcriptOpening.opener = null;
  onMount(() => () => {
    transcriptOpening.byPage = false;
    transcriptOpening.opener = null;
  });

  // A route that leads to the notes unfolds them.
  const notesAsked = $derived(section === 'notes');
  $effect(() => {
    if (notesAsked) untrack(() => (notesOpen = true));
  });

  // Scrolls the asked section to the top of the document once the meeting is shown. A request
  // asked for (`?request=`) places its card itself, once « Extraits » has settled too.
  $effect(() => {
    const id = section;
    if (!id || !loadedId || !doc || extractsFor !== loadedId) return;
    untrack(() => {
      if (id === 'requests' && router.route.query.request) return;
      void tick().then(() => document.getElementById(id)?.scrollIntoView?.({ block: 'start' }));
    });
  });

  // The panel closed (its button, Escape, Back, a link to a section): when the focus was inside the
  // panel, it goes back to what opened it (a source, a note's time, an extract) if still on the
  // page, else to the toggle, without moving the document.
  let wasOpen = false;
  $effect(() => {
    const open = panelOpen;
    untrack(() => {
      if (wasOpen && !open) {
        expanded = false;
        const opener = transcriptOpening.opener;
        transcriptOpening.byPage = false;
        transcriptOpening.opener = null;
        void tick().then(() => {
          const a = document.activeElement;
          if (a && a !== document.body) return;
          // (Not a note's time in notes folded since.)
          (opener?.isConnected && doc?.contains(opener) && !opener.closest('[hidden]') ? opener : toggle)?.focus({ preventScroll: true });
        });
      }
      wasOpen = open;
    });
  });
  /** Closes the panel; the document stays where it is. */
  function closePanel() {
    setQuery({ tab: null, segment: null, sources: null, at: null });
  }

  async function rename() {
    if (m && (await renameMeeting(m))) await load();
  }
  async function toggleConfidential() {
    if (m && (await toggleMeetingConfidential(m, !!detail?.report))) await load();
  }

  // The message that asks to regenerate after a change of project, with its button (#1294). The
  // button is this page's: the message leaves with it, so that it never acts on another meeting.
  let reportTab: ReportTab | undefined = $state();
  let projectMessage: number | null = null;
  let left = false;
  const dropProjectMessage = () => {
    if (projectMessage !== null) dismissToast(projectMessage);
    projectMessage = null;
  };
  onMount(() => () => {
    left = true;
    dropProjectMessage();
  });
  async function sayProjectChanged() {
    // No button without the agent of the summary (#1310). If that cannot be read, the button stays:
    // a failed regeneration says why.
    const missing = detail && (await missingSummaryAgent(detail.meeting).catch(() => null));
    const text = t('Projet changé. Régénérez le compte rendu pour utiliser son contexte et son format.');
    dropProjectMessage();
    if (left || missing || !reportTab?.canRegenerate()) {
      toast(text);
      return;
    }
    projectMessage = toast(text, 'info', {
      // Longer than a plain message: its button is far from the list of projects by keyboard.
      duration: 45_000,
      action: {
        label: t('Régénérer'),
        run: () => {
          if (!left && reportTab?.canRegenerate()) void reportTab.regenerateChecked();
        },
      },
    });
  }

  async function changeProject(v: string) {
    if (!m) return;
    // What the previous message said is no longer the project.
    dropProjectMessage();
    try {
      await api.setMeetingProject(id, v ? Number(v) : null);
      await load();
      await loadProjects();
      if (v && detail?.report && m.status !== 'live') await sayProjectChanged();
    } catch (e) {
      toastError(e);
    }
  }

  async function linkSeries(link: boolean) {
    try {
      const n = await api.linkCalendarSeries(id, link);
      await load();
      if (link) toast(n ? tn(n, 'Série rattachée : une autre réunion a rejoint le projet.', 'Série rattachée : {n} autres réunions ont rejoint le projet.') : t('Série rattachée : les prochaines réunions rejoindront le projet.'));
    } catch (e) {
      toastError(e);
    }
  }

  // A newer export of this imported meeting (or of a file merged into it), received from a `.steno`
  // file: offered, never applied by itself. For a merged file, only its new content is merged.
  const update = $derived(stenoFiles.update?.meetingId === id ? stenoFiles.update : null);
  const remerge = $derived(!!update?.preview.existing?.merged);
  let updating = $state(false);
  async function applyUpdate() {
    if (!update) return;
    updating = true;
    try {
      if (remerge) {
        const out = update.password ? await api.mergeMeetingFile(update.data, id, update.password) : await api.mergeMeetingFile(update.data, id);
        stenoFiles.update = null;
        toast(mergedMessage(out));
      } else {
        const out = await api.importMeetingFile(update.data, { update: true, ...(update.password ? { password: update.password } : {}) });
        stenoFiles.update = null;
        toast(out.status === 'updated' ? t('Réunion mise à jour.') : t('Cette réunion est déjà à jour.'));
      }
      await load();
    } catch (e) {
      toastError(e);
    } finally {
      updating = false;
    }
  }

  async function remove() {
    if (m) await deleteMeeting(m);
  }
</script>

{#snippet notes(d: MeetingDetail)}
  {@const folded = summaryFirst && !notesOpen}
  <section id="notes" class="sec" class:folded aria-labelledby="notes-label">
    <div class="sec-head">
      <h2 id="notes-title" class="sec-h">
        {#if summaryFirst}
          <button type="button" class="fold" aria-expanded={notesOpen} aria-controls="notes-body" onclick={() => (notesOpen = !notesOpen)}>
            <span class="chev" aria-hidden="true"><Icon name="chevron" size={14} /></span>
            <span id="notes-label">{t('Mes notes')}</span>
            {#if d.notes.length}<span class="faint small count">{tn(d.notes.length, '{n} note', '{n} notes')}</span>{/if}
          </button>
        {:else}
          <span id="notes-label">{t('Mes notes')}</span>
        {/if}
      </h2>
      {#if folded && !d.notes.length}
        <button type="button" class="btn sm" onclick={addFirstNote}><Icon name="plus" size={13} />{t('Ajouter une note')}</button>
      {/if}
    </div>
    <!-- Hidden when folded, never unmounted: the editor keeps its text and its pending saves. -->
    <div id="notes-body" hidden={folded}>
      <NotesTab bind:this={notesTab} detail={d} onNotesChange={(next) => { if (detail) detail.notes = next; }} />
    </div>
  </section>
{/snippet}

{#snippet report(d: MeetingDetail)}
  <section id="report" class="sec" aria-labelledby="report-title">
    <h2 id="report-title" class="sec-h">{t('Compte rendu')}</h2>
    <ReportTab bind:this={reportTab} detail={d} {awaited} reload={load} bind:outline={reportParts} />
  </section>
{/snippet}

{#if error}
  <MeetingGone {id} {error} onrestored={load} />
{:else if detail && m}
  <div class="detail" bind:clientWidth={paneWidth}>
    <div class="doc scroll" class:outlined bind:this={doc} bind:clientHeight={docHeight} hidden={panelOpen && expanded} inert={docCovered}>
      <header class="dhead">
        <div class="row titlerow">
          <h1 class="grow">{m.title ?? t('Réunion sans titre')}</h1>
          <div class="row tools">
            {#if m.status !== 'planned'}
              <button
                class="btn sm ghost tgl"
                bind:this={toggle}
                aria-expanded={panelOpen}
                aria-controls="transcript-panel"
                onclick={() => (panelOpen ? closePanel() : openTranscript({}, toggle ?? null))}
              ><Icon name="wave" size={14} />{t('Transcription')}</button>
            {/if}
            {#if !readOnly}
            {#if resumable}
              <button class="btn sm" onclick={resume} disabled={resuming} title={t('La même réunion continue : possible pendant 15 minutes après l’arrêt, tant qu’aucune autre n’a commencé.')}><Icon name="mic" size={14} />{t('Reprendre l’écoute')}</button>
            {/if}
            <button class="btn ghost icon" onclick={rename} title={t('Renommer')} aria-label={t('Renommer la réunion')}><Icon name="pencil" /></button>
            <button class="btn ghost icon" class:on={m.confidential} onclick={toggleConfidential} title={m.confidential ? t('Confidentielle (cliquer pour lever)') : t('Marquer confidentielle')} aria-label={t('Réunion confidentielle')} aria-pressed={m.confidential}><Icon name="lock" /></button>
            <!-- The meeting being listened to cannot be deleted: listening never stops on its own. -->
            <button class="btn ghost icon" onclick={remove} disabled={m.status === 'live'} title={m.status === 'live' ? t('Arrêtez l’écoute pour supprimer cette réunion') : t('Supprimer')} aria-label={t('Supprimer la réunion')}><Icon name="trash" /></button>
            {/if}
          </div>
        </div>
        {#if detail.import}
          <!-- The sender's name is what they typed: plain text, never trusted. -->
          <p class="imported small muted">
            <Icon name="file" size={13} />
            {#if detail.import.from}
              {t('Importée de {sender} le {date} (exportée le {exported})', { sender: detail.import.from, date: longDate(detail.import.imported_at), exported: longDate(detail.import.exported_at) })}
            {:else}
              {t('Importée le {date} (exportée le {exported})', { date: longDate(detail.import.imported_at), exported: longDate(detail.import.exported_at) })}
            {/if}
          </p>
        {/if}
        {#if detail.origin}
          <!-- The file's name is plain text, never trusted. -->
          <p class="imported small muted">
            <Icon name="note" size={13} />
            {detail.origin.kind === 'granola'
              ? t('Importée de Granola ({name}) le {date}', { name: detail.origin.name, date: longDate(detail.origin.imported_at) })
              : t('Importée du fichier {name} le {date}', { name: detail.origin.name, date: longDate(detail.origin.imported_at) })}
          </p>
        {/if}
        <div class="row meta wrap">
          <span class="mi"><Icon name="calendar" size={13} />{fullDate(m.started_at)}</span>
          <span class="mi tnum"><Icon name="clock" size={13} />{time(m.started_at)}{#if m.ended_at}{' – '}{time(m.ended_at)}{/if}{#if m.status !== 'planned'}<span class="sep">·</span>{duration(m.started_at, m.ended_at)}{/if}</span>
          {#if callApp}<span class="mi app" title={t('Appel {app}', { app: callApp })}><Icon name="phone" size={13} />{callApp}</span>{/if}
          {#if !readOnly}<span class="mi proj">
            <Icon name="project" size={13} />
            <select class="projsel chevron" value={m.project_id ? String(m.project_id) : ''} onchange={(e) => changeProject(e.currentTarget.value)} aria-label={t('Projet de la réunion')}>
              <option value="">{t('Sans projet')}</option>
              {#each pickable(projects.list, m.project_id) as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
            </select>
            {#if m.project_id}<a class="projlink" href={href(`/projects/${m.project_id}`)} title={t('Ouvrir le projet')} aria-label={t('Ouvrir le projet')}><Icon name="arrowright" size={12} /></a>{/if}
          </span>{/if}
          {#if series && m.project_id}
            {#if series.projectId === m.project_id}
              <span class="mi series" title={t('Toutes les réunions « {title} » du calendrier rejoignent ce projet.', { title: series.title })}>
                <Icon name="refresh" size={13} />{t('Série rattachée')}
                <button class="btn ghost sm icon" onclick={() => linkSeries(false)} aria-label={t('Détacher la série « {title} » du projet', { title: series.title })}><Icon name="x" size={11} /></button>
              </span>
            {:else}
              <button class="btn ghost sm" onclick={() => linkSeries(true)} title={t('Toutes les réunions « {title} » du calendrier rejoindront ce projet.', { title: series.title })}><Icon name="refresh" size={12} />{t('Rattacher toute la série')}</button>
            {/if}
          {/if}
          {#if detail.speakers.length}
            <span class="mi"><Icon name="users" size={13} />{tn(detail.speakers.length, '{n} intervenant', '{n} intervenants')}</span>
          {/if}
          {#if m.status === 'live'}<span class="badge live"><span class="dot live" style="width:6px;height:6px"></span>{t('En direct')}</span>
          {:else if m.status !== 'done'}<span class="badge">{t(MEETING_STATUS[m.status])}</span>{/if}
          {#if m.confidential}<span class="badge warn"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
          {#if detail.report?.correlated}<span class="badge accent"><Icon name="link2" size={11} /> {t('Vérifié avec le code')}</span>{/if}
        </div>
        {#if m.status !== 'planned' && !readOnly}
          <div class="row labels">
            <div class="row tagsrow"><Icon name="tag" size={13} /><MeetingTags meetingId={m.id} tags={detail.tags ?? []} /></div>
            {#if detail.people?.length}
              <div class="row peoplerow">
                <Icon name="users" size={13} />
                <ul class="people" aria-label={t('Participants')}>
                  {#each detail.people as p (p.key)}<li><a href={personHref(p.key)} title={t('Réunions, actions et décisions de {name}', { name: p.name })}>{p.name}</a></li>{/each}
                </ul>
              </div>
            {/if}
          </div>
        {/if}
        {#if audio}<MeetingAudioBar meeting={m} {audio} changed={setAudio} />{/if}
        {#if update}
          <div class="update row" role="status">
            <Icon name="refresh" size={15} />
            <div class="grow">
              {#if remerge}
                <p class="small">
                  {#if update.preview.sender}{t('Une version plus récente du fichier fusionné dans cette réunion a été reçue de {sender}.', { sender: update.preview.sender })}
                  {:else}{t('Une version plus récente du fichier fusionné dans cette réunion a été reçue (expéditeur non indiqué).')}{/if}
                </p>
                <p class="faint small">
                  {#if update.preview.existing?.from}{t('Fusion précédente : {sender}.', { sender: update.preview.existing.from })}
                  {:else}{t('Fusion précédente : expéditeur non indiqué.')}{/if}
                  {t('Noms saisis par les expéditeurs, non vérifiés. Seul son nouveau contenu est ajouté : rien de la réunion n’est retiré.')}
                </p>
              {:else}
                <p class="small">
                  {#if update.preview.sender}{t('Une version plus récente de cette réunion a été reçue de {sender}.', { sender: update.preview.sender })}
                  {:else}{t('Une version plus récente de cette réunion a été reçue (expéditeur non indiqué).')}{/if}
                </p>
                <p class="faint small">
                  {#if update.preview.existing?.from}{t('Import précédent : {sender}.', { sender: update.preview.existing.from })}
                  {:else}{t('Import précédent : expéditeur non indiqué.')}{/if}
                  {t('Noms saisis par les expéditeurs, non vérifiés. Le titre, le projet et la confidentialité restent les vôtres.')}
                </p>
              {/if}
            </div>
            <button class="btn sm primary" onclick={applyUpdate} disabled={updating}>{t('Mettre à jour')}</button>
            <button class="btn sm" onclick={() => (stenoFiles.update = null)}>{t('Ignorer')}</button>
          </div>
        {/if}
      </header>

      {#if parts.length}
        <nav class="toc" aria-label={t('Sur cette page')}>
          <div class="toc-row" bind:this={row}>
            {#each parts as p (p.key)}
              <button type="button" aria-current={currentPart === p.key ? 'location' : undefined} onclick={() => goToPart(p)} onfocus={(e) => reveal(e.currentTarget)}>
                {p.label}{#if p.count}{' '}<span class="toc-count">{p.count}</span>{/if}
              </button>
            {/each}
          </div>
        </nav>
      {/if}

      {#if m.status === 'planned'}
        {#key m.id}
          <PlannedPanel {detail} focusNotes={router.route.query.focus === 'notes'} focusBrief={router.route.query.focus === 'brief'} onNotesChange={(next) => { if (detail) detail.notes = next; }} />
        {/key}
      {:else}
        {#if summaryFirst}
          {@render report(detail)}
          {@render notes(detail)}
        {:else}
          {@render notes(detail)}
          {@render report(detail)}
        {/if}
        <ExtractsSection {detail} bind:settledFor={extractsFor} />
        {#if !readOnly}<section id="requests" class="sec" aria-labelledby="requests-title">
          <h2 id="requests-title" class="sec-h">{t('Demandes')}</h2>
          <!-- The card scrolls itself into view once focused: only after « Extraits » has settled. -->
          <RequestsTab {detail} focusId={extractsFor === loadedId ? router.route.query.request : undefined} />
        </section>{/if}
        <div class="end" aria-hidden="true"></div>
      {/if}
    </div>
    {#if panelOpen}
      <TranscriptPanel
        {detail}
        {awaited}
        focusId={router.route.query.segment}
        sourceIds={router.route.query.sources}
        at={router.route.query.at}
        focusHeading={transcriptOpening.byPage}
        covers={docCovered}
        bind:expanded
        onclose={closePanel}
        reload={load}
      />
    {/if}
  </div>
{/if}

<style>
  /* The document and, while open, the transcript panel: beside it when the page pane is wide
     enough, over it otherwise (`TranscriptPanel`, by the same container query). */
  .detail { position: relative; display: flex; height: 100%; min-height: 0; container: meeting / inline-size; }
  .doc { flex: 1; min-width: 0; min-height: 0; }
  .dhead { padding: 16px 32px 12px; border-bottom: 1px solid var(--line); }
  .titlerow { align-items: flex-start; flex-wrap: wrap; }
  /* Under this width the title takes its line, the buttons the next one, and they wrap in turn:
     at the window's minimum size the meeting is read in a panel narrower than all of them (#1315). */
  .titlerow h1 { padding-top: 1px; flex-basis: 150px; overflow-wrap: anywhere; }
  .tools { flex-wrap: wrap; gap: 6px 2px; color: var(--text-2); }
  .btn.on { color: var(--warn); background: var(--warn-soft); }
  .tgl { gap: 6px; margin-right: 4px; color: var(--text-2); }
  .tgl[aria-expanded='true'] { color: var(--accent-text); background: var(--accent-soft); }
  /* Tags and participants share a line when they fit (#1252). */
  .labels { flex-wrap: wrap; align-items: center; gap: 4px 18px; margin-top: 4px; color: var(--text-2); }
  .tagsrow, .peoplerow { gap: 6px; min-width: 0; align-items: center; }
  .people { list-style: none; margin: 0; padding: 0; display: flex; flex-wrap: wrap; gap: 4px 6px; font-size: var(--fs-meta); }
  .people a { display: inline-flex; align-items: center; height: 22px; padding: 0 9px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text-2); text-decoration: none; }
  .people a:hover { background: var(--accent-soft); color: var(--accent-text); }
  .meta { gap: 4px 14px; margin-top: 6px; color: var(--text-2); font-size: 12.5px; }
  .meta .btn.sm { height: 24px; }
  .meta .btn.sm.icon { width: 24px; }
  .imported { display: flex; align-items: center; gap: 6px; margin-top: 4px; overflow-wrap: anywhere; }
  .imported :global(.icon) { color: var(--text-3); flex: none; }
  .update { gap: 10px; align-items: center; flex-wrap: wrap; margin-top: 12px; padding: 10px 12px; border-radius: var(--radius); background: var(--accent-soft); }
  .update p { margin: 0; overflow-wrap: anywhere; }
  .update > :global(.icon) { color: var(--accent-text); flex: none; }
  .mi { display: inline-flex; align-items: center; gap: 6px; }
  .mi :global(.icon) { color: var(--text-3); }
  /* A long project name gives way, so that the chevron and the link stay in a narrow column. */
  .mi.proj { min-width: 0; max-width: 100%; }
  .projsel { border: 0; background-color: transparent; color: inherit; font: inherit; margin-inline: -2px; border-radius: 5px; cursor: pointer; min-width: 0; max-width: 220px; }
  .projsel:hover { background-color: var(--hover); }
  .projlink { display: inline-flex; color: var(--text-3); position: relative; }
  .projlink::after { content: ''; position: absolute; inset: -6px -8px -6px -4px; }
  .projlink:hover { color: var(--accent-text); }
  .sep { color: var(--text-3); margin: 0 6px; }
  /* `ExtractsSection` draws its own top border: its section is not styled from this component. */
  .sec:not(:first-of-type) { border-top: 1px solid var(--line); }
  .sec-h { margin: 0; padding: 26px 32px 0; font-size: var(--fs-h2); font-weight: 600; }
  .sec-head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; padding: 26px 32px 0; }
  .sec-head > .sec-h { padding: 0; }
  .sec.folded { padding-bottom: 22px; }
  /* One line that stays at the top (#1253). Its height is mostly taken back from the space above the
     first title, so the summary moves by less than a line of text. */
  .toc { position: sticky; top: 0; z-index: 5; border-bottom: 1px solid var(--line); background: var(--surface); }
  /* When it does not fit, the row scrolls sideways and fades at the edge it goes on past; the fade
     lies over the padding when everything fits. */
  .toc-row { display: flex; overflow-x: auto; scrollbar-width: none; padding: 3px 16px 3px 27px; mask-image: linear-gradient(to right, transparent, #000 16px, #000 calc(100% - 16px), transparent); }
  .toc button { flex: none; min-width: 24px; height: 24px; padding: 0 5px; border: 0; border-radius: var(--r-pill); background: transparent; color: var(--text-2); font: inherit; font-size: var(--fs-meta); white-space: nowrap; cursor: pointer; }
  .toc button:hover { background: var(--hover); color: var(--text); }
  .toc button:focus-visible { outline-offset: -2px; }
  .toc button[aria-current] { background: var(--accent-soft); color: var(--accent-text); }
  .toc-count { font-variant-numeric: tabular-nums; }
  .toc + :global(.sec .sec-h), .toc + :global(.sec .sec-head) { padding-top: 18px; }
  .toc + :global(.sec .sec-head .sec-h) { padding-top: 0; }
  /* Whatever is scrolled to (a link of the row, `?tab=`, Tab) stops below the row. */
  .doc.outlined { scroll-padding-top: 40px; } /* `ROW_PX` */
  .end { height: 1px; margin-top: -1px; }
  .fold { display: inline-flex; align-items: center; gap: 8px; margin: 0 -6px; padding: 2px 6px; border: 0; border-radius: var(--r-pill); background: transparent; color: inherit; font: inherit; cursor: pointer; }
  .fold:hover { background: var(--hover); }
  .chev { display: inline-flex; color: var(--text-3); }
  .fold[aria-expanded='true'] .chev { transform: rotate(90deg); }
  .count { font-weight: 400; }
</style>
