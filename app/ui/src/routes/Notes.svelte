<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import { router, href, navigate } from '../lib/router.svelte';
  import type { MeetingNoteSummary, MemoCursor, MemoFilter, MemoPage, MemosChanged, MemoSort, MemoSummary, TagCount } from '../lib/types';
  import { debounce, isoDate, shortDate, time } from '../lib/format';
  import { applyMemoChange, memoListLabel } from '../lib/memos';
  import { MemoReads } from '../lib/memoReads';
  import { confirmDialog, selectDialog, toast, toastError } from '../lib/ui.svelte';
  import { memoMenu, openNoteId } from '../lib/memoActions';
  import { openContextMenu } from '../lib/contextMenu.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Menu, { type MenuItem } from '../lib/components/Menu.svelte';
  import { i18n, t, tn } from '../lib/i18n.svelte';
  import { pickable, projectName, projects } from '../lib/projects.svelte';
  import { memoTags, tagKey } from '../lib/tags';
  import MemoEditor from './notes/MemoEditor.svelte';
  import DayNoteBar from './notes/DayNoteBar.svelte';
  import DayNotesGroup from './notes/DayNotesGroup.svelte';
  import { createDayGroup } from './notes/dayGroup.svelte';
  import { createMeetingRows, mergeRows, type ListRow } from './notes/meetingRows.svelte';
  import { leaveList, openList } from './notes/listReturn';
  import { holdInPlace, watchHands } from './notes/holdInPlace';
  import { useToday } from '../lib/dayNote.svelte';
  import MemoTrash from './notes/MemoTrash.svelte';
  import NoteTemplatesDialog from '../lib/components/NoteTemplatesDialog.svelte';
  import { createFromTemplate, loadNoteTemplates, noteTemplates } from '../lib/noteTemplates.svelte';
  import { newNote, newNoteClick } from '../lib/newNote.svelte';
  import { openMemoImport, shownPlace } from '../lib/memoImport.svelte';
  import { coveringLink } from '../lib/memoSync';
  import { memoSync, useMemoSync } from '../lib/memoSync.svelte';
  import MemoSyncBanner from '../lib/components/MemoSyncBanner.svelte';
  import { folderPath, placeOf } from '../lib/memoFolders';
  import { memoFolders, notesPlace, readPlaceOptions, shownFolders, useFolders } from '../lib/memoFolders.svelte';
  import { endNoteDrag, startNoteDrag } from '../lib/noteDrag';
  import { createRowSelection, escapeClears } from '../lib/selection.svelte';
  import SelectionBar from '../lib/components/SelectionBar.svelte';
  import { modKey } from '../lib/platform';
  import Translated from '../lib/components/Translated.svelte';
  import { prefs } from '../lib/prefs.svelte';

  // Back from a meeting opened from a row: the list is found as it was left (#1297).
  const visit = openList({ path: router.route.path, query: router.route.query, place: { project: notesPlace.project, folder: notesPlace.folder } });
  let back = visit.left;
  let query = $state(back?.query ?? '');
  // The project filter (`all`, `none` for no project, or a project id) and the folder filter
  // (#1221) live in `notesPlace`: the sidebar's folder tree sets them too.
  // Each other visit of the Notes page starts on every note, as its own filters do.
  notesPlace.project = visit.place.project;
  notesPlace.folder = visit.place.folder;
  /** `''` for every note. */
  let tag = $state(back?.tag ?? '');
  /** Which notes are shown (#1297): all, those written outside meetings, or those taken in them. */
  let origin = $state<'all' | 'outside' | 'meeting'>(back?.origin ?? 'all');
  const SORT_KEY = 'khairan.notes.sort';
  function readSavedSort(): MemoSort {
    try {
      const v = localStorage.getItem(SORT_KEY);
      if (v === 'created' || v === 'title' || v === 'updated') return v;
    } catch {
      // Storage unavailable (tests, private mode).
    }
    return 'updated';
  }
  let sort = $state<MemoSort>(back?.sort ?? readSavedSort());
  function saveSort(v: MemoSort) {
    try {
      localStorage.setItem(SORT_KEY, v);
    } catch {
      // Ignore storage errors.
    }
  }
  /** The tags used on notes, for the filter. */
  let tagList = $state<TagCount[]>([]);
  async function loadTags() {
    try {
      tagList = memoTags(await api.listTags());
    } catch {
      tagList = [];
    }
  }
  /** Number of notes in the 30-day trash (#1169), shown on the footer link. */
  let trashTotal = $state(0);
  async function loadTrashCount() {
    try {
      trashTotal = (await api.listTrashedMemos({ limit: 1 })).total;
    } catch {
      // Ignore if unavailable (older mock tests that stub only listMemoSummaries).
    }
  }
  /** Notes asked for at a time (#1111). */
  const PAGE_SIZE = 50;
  /** What the list shows: summaries (no body), replaced whole, never mutated. */
  let list = $state.raw<MemoSummary[]>([]);
  /** Pinned notes matching the current filter (in the order they were pinned, #1171). */
  let pinnedList = $state.raw<MemoSummary[]>([]);
  /** Where the next page starts; `null` once every note is loaded, and for a search (one page). */
  let next = $state.raw<MemoCursor | null>(null);
  let loading = $state(true);
  let resultsStatus = $state('');
  let seq = 0;
  /** A list is being read: until it lands, the rows shown belong to the previous query. */
  let listing = false;

  const filtered = $derived(!!query.trim() || notesPlace.project !== 'all' || notesPlace.folder !== null || !!tag);
  // The selects are too narrow for some names: hovering one gives what it is set to, in full.
  const projectFilterTitle = $derived(
    notesPlace.project === 'all'
      ? t('Tous les projets')
      : notesPlace.project === 'none'
        ? t('Sans projet')
        : (projectName(projects.list, Number(notesPlace.project)) ?? t('Projet')),
  );
  // « Nouvelle note » files the note where the list is: its folder, or its project's root (#1243).
  const newNoteRoute = $derived(
    notesPlace.folder !== null ? `/notes/new?folder=${notesPlace.folder}` : /^\d+$/.test(notesPlace.project) ? `/notes/new?project=${notesPlace.project}` : '/notes/new',
  );
  /** The folder the list shows, as a path (`Lectures › Romans`). */
  /** The link with a folder on disk that holds the notes shown (#1245): its pause or trouble is said above the list. */
  const shownLink = $derived(notesPlace.project === 'all' && notesPlace.folder === null ? null : coveringLink(memoSync.links, shownPlace(), memoFolders.tree.folders));
  const folderLabel = $derived(notesPlace.folder === null ? '' : folderPath(memoFolders.tree.folders, notesPlace.folder).join(' › '));
  /** A note's folder name, for its row. */
  const folderName = (id: number | null | undefined) => (id == null ? null : (memoFolders.tree.folders.find((f) => f.id === id)?.name ?? null));
  const selected = $derived(router.route.parts[1]);

  // « Nouvelle note » from a template (#1172): the user's own first, then the built-in ones.
  let managingTemplates = $state(false);
  function fromTemplate(id: number): Promise<void> {
    const folder = notesPlace.folder;
    const folderProject = folder === null ? null : (memoFolders.tree.folders.find((f) => f.id === folder)?.project_id ?? null);
    const projectId = folder !== null ? folderProject : /^\d+$/.test(notesPlace.project) ? Number(notesPlace.project) : null;
    return createFromTemplate(id, { projectId, folderId: folder, folderProject });
  }
  const templateItems = $derived<MenuItem[]>([
    ...noteTemplates.list.map((x, i, all) => ({
      key: String(x.id),
      label: x.name,
      icon: x.confidential ? 'lock' : 'notes',
      title: x.confidential ? `${x.name} · ${t('Confidentielle')}` : x.name,
      separatorBefore: x.builtin && i > 0 && !all[i - 1].builtin,
      action: () => fromTemplate(x.id),
    })),
    { key: 'manage', label: t('Gérer les modèles…'), icon: 'settings', separatorBefore: true, action: () => void (managingTemplates = true) },
  ]);
  const selectedId = $derived(selected && /^\d+$/.test(selected) ? Number(selected) : null);

  // One editor per note: another note gets a new one (the old one saves, or deletes an emptied
  // note, as it goes). A new note keeps its editor when its route becomes `/notes/<id>`, so the
  // focus, the caret and what is typed meanwhile stay.
  let editor = $state<{ key: string; id: number | null; project: number | null; folder: number | null } | null>(null);
  /** The note the new note's editor just created: its route keeps that editor. */
  let adoptedId: number | null = null;
  let newVisits = 0;
  $effect.pre(() => {
    const part = selected;
    const id = selectedId;
    // « Nouvelle note » on a new note already shown: a fresh editor (`newNote.svelte.ts`).
    void newNote.asked;
    untrack(() => {
      if (id !== null && id === adoptedId) return;
      adoptedId = null;
      // `/notes/new?project=<id>`: « Nouvelle note » from a project page files the note there.
      // `/notes/new?folder=<id>`: « Nouvelle note » while a folder is shown files the note there (#1221).
      const p = router.route.query.project;
      const f = router.route.query.folder;
      if (part === 'new') {
        editor = { key: `new-${++newVisits}`, id: null, project: p && /^\d+$/.test(p) ? Number(p) : null, folder: f && /^\d+$/.test(f) ? Number(f) : null };
      } else editor = id === null ? null : { key: `memo-${id}`, id, project: null, folder: null };
    });
  });
  function created(id: number) {
    adoptedId = id;
    navigate(`/notes/${id}`, { replace: true });
  }

  function filter(): MemoFilter {
    const f: MemoFilter = {};
    if (query.trim()) f.query = query.trim();
    if (notesPlace.folder !== null) f.folderId = notesPlace.folder;
    else if (notesPlace.project === 'none') f.noProject = true;
    else if (notesPlace.project !== 'all') f.projectId = Number(notesPlace.project);
    if (tag) f.tag = tag;
    if (!f.query) {
      f.pinsFirst = true;
      f.groupDayNotes = true;
      if (sort !== 'updated') f.sort = sort;
    }
    return f;
  }
  /**
   * The query the list shown answers: patches and the next page follow it, not what is typed or
   * chosen meanwhile (the search waits for its debounce, a filter for its answer).
   */
  let shown: { filter: MemoFilter; ranked: boolean; sort: MemoSort; origin: typeof origin } = { filter: {}, ranked: false, sort: 'updated', origin: 'all' };
  /** How the rows shown are laid out: a search lists the meetings after the notes. */
  let view = $state.raw<{ ranked: boolean; sort: MemoSort }>({ ranked: false, sort: 'updated' });
  /** The notes changed while the list or a page is being read: a late read never undoes them. */
  const reads = new MemoReads();
  // --- The notes of the day, gathered behind one line (#1178) ---
  const dayGroup = createDayGroup(reads, (m, f) => matchesFilter(m, f));
  const today = useToday();
  /** The note open when it is a note of the day, as the bar read it. */
  let openDayNote = $state.raw<MemoSummary | null>(null);
  const holdsOpenNote = $derived(
    !dayGroup.open && openDayNote !== null && openDayNote.id === selectedId && !openDayNote.pinned_at && matchesFilter(openDayNote, filter()),
  );
  /** Whether a note is a row of the list itself: grouped, a note of the day is not, unless pinned. */
  const inList = (m: MemoSummary, f: MemoFilter) =>
    matchesFilter(m, f) && (!f.pinsFirst || !m.pinned_at) && (!f.groupDayNotes || !m.day);

  // --- The notes taken in meetings, one read-only row per meeting (#1297) ---
  const meetingRows = createMeetingRows();
  /** What `list_meeting_notes` is asked for the notes' filter `f`; `null`: no meeting row. */
  function meetingFilter(f: MemoFilter): MemoFilter | null {
    if (origin === 'outside') return null;
    const { query, projectId, noProject, folderId, tag } = f;
    return { query, projectId, noProject, folderId, tag, sort: f.query ? undefined : sort };
  }
  /** The rows of the list itself: the notes and, at their place, the meetings. */
  const merged = $derived.by((): ReturnType<typeof mergeRows> => {
    if (view.ranked) return { rows: list.map((memo): ListRow => ({ memo })), wait: next ? 'memos' : null };
    return mergeRows(list, next !== null, meetingRows.rows, meetingRows.next !== null, view.sort);
  });
  /** A search's meetings, under their own heading: two full-text rankings do not compare. */
  const foundMeetings = $derived(view.ranked ? meetingRows.rows : []);
  const nothing = $derived(!merged.rows.length && !foundMeetings.length && !pinnedList.length && !dayGroup.total);
  function emptyText(): string {
    if (origin === 'meeting' && !filtered) return t('Les notes tapées pendant une réunion arrivent ici.');
    if (filtered) return t('Aucune note ne correspond.');
    return origin === 'outside' ? t('Aucune note hors réunion pour l’instant.') : t('Aucune note pour l’instant.');
  }

  /** « Toutes les notes du jour », and the home screen's link: every note, the group open. */
  async function showAllDays() {
    query = '';
    loadSoon.cancel();
    notesPlace.project = 'all';
    notesPlace.folder = null;
    tag = '';
    origin = 'all';
    await dayGroup.setOpen(true, toastError);
    await load(true);
    await tick();
    const line = document.querySelector<HTMLElement>('[data-day-group] > button');
    line?.scrollIntoView({ block: 'nearest' });
    line?.focus();
  }
  $effect(() => {
    if (!router.route.query.days) return;
    untrack(() => {
      // Once: going back to this address later leaves the group as it was left.
      navigate('/notes', { replace: true });
      void showAllDays();
    });
  });

  async function load(announceResult = false) {
    const my = ++seq;
    listing = true;
    // A page read for the previous list is dropped (`my !== seq`): the new list asks for its own.
    more = null;
    const f = filter();
    const ranked = !!f.query;
    const activeSort = f.sort ?? 'updated';
    try {
      // A search comes best match first (the 200 best at most, no next page); otherwise the chosen
      // order with pinned notes on top.
      const from = origin;
      const wantsNotes = from !== 'meeting';
      const none: MemoPage = { memos: [], next: null, total: 0 };
      const [page, days, meetings] = await Promise.all([
        wantsNotes
          ? reads.read(api.listMemoSummaries({ ...f, limit: PAGE_SIZE, ranked }), {
              keep: (m) => inList(m, f),
              order: ranked || activeSort !== 'updated' ? 'fixed' : 'recent',
            })
          : none,
        wantsNotes ? dayGroup.fetch(f) : null,
        // The meetings' rows failing never hides the notes.
        meetingRows.fetch(meetingFilter(f)).catch((e: unknown) => {
          if (my === seq) toastError(e);
          return null;
        }),
      ]);
      if (my !== seq) return;
      dayGroup.show(days);
      meetingRows.show(meetings);
      shown = { filter: f, ranked, sort: activeSort, origin: from };
      view = { ranked, sort: activeSort };
      list = page.memos;
      pinnedList = page.pinned ?? [];
      next = page.next;
      if (announceResult) {
        const total = page.total + (meetings?.total ?? 0);
        resultsStatus = !filtered && from === 'all' ? '' : total ? tn(total, '{n} note trouvée', '{n} notes trouvées') : emptyText();
      }
    } catch (e) {
      if (my === seq) toastError(e);
    } finally {
      if (my === seq) loading = listing = false;
    }
  }
  const loadSoon = debounce(() => load(true), 180);

  /** The page being read: the sentinel and the keyboard share it, so a page is asked for once. */
  let more: Promise<void> | null = null;
  /** Reads what comes next in the list: a page of notes, or of meetings. */
  function loadMore(): Promise<void> {
    if (merged.wait === 'meetings') return listing ? Promise.resolve() : meetingRows.loadMore(toastError);
    return loadMoreNotes();
  }
  /** Reads the next page of notes and adds it after the rows already shown. */
  function loadMoreNotes(): Promise<void> {
    if (more) return more;
    // The rows shown and `shown` still answer the previous query: their next page would be added
    // to the new list. The new list's own end asks again once it is shown.
    if (listing || !next || !list.length) return Promise.resolve();
    const my = seq;
    // For the default `updated` order, use the last row shown so an earlier patch never skips a
    // row; for `created` / `title`, use the core's cursor (which carries its sort key).
    const last = list[list.length - 1];
    const after: MemoCursor = shown.sort === 'updated' ? { updated_at: last.updated_at, id: last.id } : next;
    const f = shown.filter;
    const reading: Promise<void> = (async () => {
      try {
        // A note changed meanwhile was patched into the rows shown: the page only drops or updates its copy.
        const page = await reads.read(api.listMemoSummaries({ ...f, limit: PAGE_SIZE, after }), {
          keep: (m) => inList(m, f),
          order: 'fixed',
        });
        if (my !== seq) return;
        const ids = new Set([...pinnedList.map((m) => m.id), ...list.map((m) => m.id)]);
        list = [...list, ...page.memos.filter((m) => !ids.has(m.id))];
        next = page.next;
      } catch (e) {
        if (my === seq) toastError(e);
      }
    })().finally(() => {
      // A reload may have started another list's page meanwhile: that one stays.
      if (more === reading) more = null;
    });
    more = reading;
    return reading;
  }

  /** Loads the next page when the end of the list comes into view. */
  function watchEnd(el: HTMLElement) {
    if (typeof IntersectionObserver === 'undefined') return;
    // A page of one list may bring few rows into view (the other's end is then reached): the end is
    // watched again, so that it is asked for while it stays in sight.
    if (meetingRows.rows.length) void merged.rows.length;
    const io = new IntersectionObserver((entries) => {
      if (entries.some((x) => x.isIntersecting)) void loadMore();
    }, { root: el.closest('.mlist'), rootMargin: '0px 0px 200px 0px' });
    io.observe(el);
    return () => io.disconnect();
  }

  /** Whether a note belongs in the list under filter `f` (the list shown's by default), the text query aside. */
  function matchesFilter(m: MemoSummary, f: MemoFilter = shown.filter): boolean {
    if (f.noProject && m.project_id !== null) return false;
    if (f.projectId !== undefined && m.project_id !== f.projectId) return false;
    // The folder shown and its sub-folders, as the tree last gave them.
    if (f.folderId !== undefined && (m.folder_id == null || !shownFolders(f.folderId)?.has(m.folder_id))) return false;
    return !f.tag || m.tags.some((x) => tagKey(x) === tagKey(f.tag ?? ''));
  }

  $effect(() => {
    // Reload on every filter or sort change. The text query goes through the debounce (`loadSoon`).
    void [notesPlace.project, notesPlace.folder, tag, sort, origin];
    saveSort(sort);
    untrack(() => void load(true).then(restoreList));
  });

  /** The row a meeting is opened from: what the list shows is kept for the way back. */
  function leaveFrom(id: string) {
    const el = document.querySelector<HTMLElement>('[data-notes-list]');
    const row = el?.querySelector<HTMLElement>(`[data-meeting-row="${CSS.escape(id)}"]`);
    if (!el || !row) return;
    leaveList({
      path: router.route.path,
      query,
      place: { project: notesPlace.project, folder: notesPlace.folder },
      tag,
      origin,
      sort,
      notes: list.length,
      meetings: meetingRows.rows.length,
      days: dayGroup.rows.length,
      meetingId: id,
      offset: row.getBoundingClientRect().top - el.getBoundingClientRect().top,
      scroll: el.scrollTop,
      pane: el.closest('.listpane')?.scrollTop ?? 0,
    });
  }

  /** Once the first list is shown: the pages that were read, the scroll position and the row. */
  async function restoreList() {
    const left = back;
    back = null;
    if (!left) return;
    const my = seq;
    // Watched from the start: a user who scrolls or types while the pages are read is not moved.
    const hands = watchHands();
    // Stops at a filter chosen meanwhile, and when a read brings nothing more.
    const readUpTo = async (count: () => number, wanted: number, read: () => Promise<void>) => {
      for (let had = -1; my === seq && count() < wanted && count() > had; ) {
        had = count();
        await read();
      }
    };
    try {
      await readUpTo(() => list.length, left.notes, loadMoreNotes);
      await readUpTo(() => meetingRows.rows.length, left.meetings, () => meetingRows.loadMore(toastError));
      await readUpTo(() => dayGroup.rows.length, left.days, () => dayGroup.loadMore(toastError));
      await tick();
      const el = document.querySelector<HTMLElement>('[data-notes-list]');
      if (my !== seq || !el || hands.taken) return;
      const pane = el.closest('.listpane');
      if (pane) pane.scrollTop = left.pane;
      const row = el.querySelector<HTMLElement>(`[data-meeting-row="${CSS.escape(left.meetingId)}"]`);
      if (!row) {
        el.scrollTop = left.scroll;
        return;
      }
      row.focus({ preventScroll: true });
      await holdInPlace(el, row, left.offset, hands);
    } finally {
      hands.stop();
    }
  }

  /** Right-click on a row: the note's actions, or those of the whole selection when it is one of several checked. */
  function openRowContext(e: MouseEvent, m: MemoSummary) {
    const n = selection.size;
    if (n > 1 && selection.has(m.id)) {
      openContextMenu(e, tn(n, '{n} note sélectionnée', '{n} notes sélectionnées'), [
        { label: t('Déplacer…'), icon: 'folder', action: moveSelected },
        { label: tn(n, 'Mettre {n} note à la corbeille', 'Mettre {n} notes à la corbeille'), icon: 'trash', action: trashSelected, danger: true },
        { label: t('Annuler la sélection'), icon: 'x', action: endSelection, separatorBefore: true },
      ]);
      return;
    }
    const select = { selected: selection.has(m.id), toggle: () => selection.toggle(m.id, !selection.has(m.id)) };
    openContextMenu(e, t('Actions sur « {name} »', { name: memoListLabel(m, i18n.lang) }), memoMenu(m, { select, onTrashChange: () => void loadTrashCount() }));
  }

  // ---- Several notes at once (#1242): ⌘/Ctrl-click, ⇧-click, ⌘/Ctrl+A, « Sélectionner » ----
  // Only the notes shown can be selected: a note that leaves the list leaves the selection.
  const selection = createRowSelection<number>();
  /** « Sélectionner »: the rows show their checkbox before any is checked. */
  let selectMode = $state(false);
  const selecting = $derived(selectMode || selection.size > 0);
  /** The notes shown, in the order of the rows (pinned ones first, then the notes of the day of the open group). */
  const shownIds = $derived([...pinnedList.map((m) => m.id), ...dayGroup.rows.map((m) => m.id), ...merged.rows.flatMap((r) => ('memo' in r ? [r.memo.id] : []))]);
  $effect(() => {
    const rows = shownIds;
    untrack(() => selection.keep(rows));
  });
  /** As the core's `MAX_BULK_IDS`: a longer selection goes in several calls of one transaction each. */
  const BULK_IDS = 1000;
  const inChunks = (ids: number[]) => Array.from({ length: Math.ceil(ids.length / BULK_IDS) }, (_, i) => ids.slice(i * BULK_IDS, (i + 1) * BULK_IDS));
  /** ⌘ on a Mac, Ctrl elsewhere; both are accepted, as every shortcut of the interface. */
  const withMod = (e: MouseEvent | KeyboardEvent) => e.metaKey || e.ctrlKey;

  function endSelection() {
    selection.clear();
    selectMode = false;
  }

  /** A plain click opens the note (and is where a ⇧-click extends from); ⌘-click and ⇧-click select. */
  function rowClick(e: MouseEvent, id: number) {
    if (e.shiftKey) {
      e.preventDefault();
      selection.extend(shownIds, id, selectedId);
    } else if (withMod(e)) {
      e.preventDefault();
      selection.toggle(id, !selection.has(id));
    } else {
      selection.anchor = id;
    }
  }

  /** A meeting's row opens the meeting on « Mes notes »; ⌘-click and ⇧-click select notes only. */
  function meetingClick(e: MouseEvent, id: string) {
    if (e.shiftKey || withMod(e)) e.preventDefault();
    else leaveFrom(id);
  }
  const meetingRoute = (m: MeetingNoteSummary) => `/meetings/${m.meeting_id}?tab=notes`;
  function openMeetingContext(e: MouseEvent, m: MeetingNoteSummary) {
    openContextMenu(e, t('Actions sur « {name} »', { name: meetingTitle(m) }), [
      {
        label: t('Ouvrir la réunion'),
        icon: 'meetings',
        action: () => {
          leaveFrom(m.meeting_id);
          navigate(meetingRoute(m));
        },
      },
    ]);
  }

  async function trashSelected() {
    const ids = selection.ids;
    const n = ids.length;
    if (!n) return;
    const ok = await confirmDialog({
      title: tn(n, 'Mettre {n} note à la corbeille ?', 'Mettre {n} notes à la corbeille ?'),
      message: tn(
        n,
        'Elle reste 30 jours dans la corbeille, d’où vous pouvez la restaurer.',
        'Elles restent 30 jours dans la corbeille, d’où vous pouvez les restaurer.',
      ),
      confirm: tn(n, 'Mettre {n} note à la corbeille', 'Mettre {n} notes à la corbeille'),
      danger: true,
    });
    if (!ok) return;
    let trashed = 0;
    let removed = 0;
    try {
      for (const part of inChunks(ids)) {
        const out = await api.deleteMemos(part);
        trashed += out.trashed.length;
        removed += out.removed.length;
      }
    } catch (e) {
      toastError(e);
    }
    endSelection();
    const open = openNoteId();
    if (open !== null && ids.includes(open)) navigate('/notes');
    void loadTrashCount();
    if (trashed) toast(tn(trashed, '{n} note déplacée dans la corbeille.', '{n} notes déplacées dans la corbeille.'), 'ok');
    if (removed) toast(tn(removed, '{n} note vide supprimée.', '{n} notes vides supprimées.'));
  }

  /** « Déplacer… » for the notes selected: the destinations of « Déplacer vers… » (#1221). */
  async function moveSelected() {
    const ids = selection.ids;
    const n = ids.length;
    if (!n) return;
    const options = (await readPlaceOptions()).map((o) => ({
      value: o.value,
      label: `${'\u00a0\u00a0\u00a0'.repeat(o.depth)}${o.label ?? t('Sans projet')}`,
    }));
    const value = await selectDialog({
      title: tn(n, 'Déplacer {n} note', 'Déplacer {n} notes'),
      message: t('Dans un projet confidentiel, les notes deviennent confidentielles et le restent.'),
      label: t('Destination'),
      options,
      confirm: t('Déplacer'),
    });
    const to = value ? placeOf(value, memoFolders.tree) : null;
    if (!to) return;
    let moved = 0;
    try {
      for (const part of inChunks(ids)) {
        moved += (await api.moveMemos(part, to.folderId !== null ? { folderId: to.folderId } : { projectId: to.projectId })).moved.length;
      }
      endSelection();
    } catch (e) {
      toastError(e);
    }
    if (moved) toast(tn(moved, '{n} note déplacée.', '{n} notes déplacées.'), 'ok');
  }

  // Core events come in bursts (several notes changed, an import): they are coalesced into one reload.
  const RELOAD_DELAY_MS = 300;
  let reloadTimer: ReturnType<typeof setTimeout> | undefined;
  function scheduleReload() {
    clearTimeout(reloadTimer);
    reloadTimer = setTimeout(() => {
      void load();
      void loadTags();
      void loadTrashCount();
    }, RELOAD_DELAY_MS);
  }
  let tagsTimer: ReturnType<typeof setTimeout> | undefined;
  let daysTimer: ReturnType<typeof setTimeout> | undefined;
  /** One note changed: its row is patched (a search keeps its order and never gains a row). */
  function memosChanged(ev: MemosChanged) {
    reads.saw(ev);
    if (ev.change === 'deleted' || ev.id === null) void loadTrashCount();
    // No note is listed: nothing to patch.
    if (shown.origin === 'meeting') {
      clearTimeout(tagsTimer);
      tagsTimer = setTimeout(() => void loadTags(), RELOAD_DELAY_MS);
      return;
    }
    const touchesPin =
      (ev.memo && !!ev.memo.pinned_at) ||
      (ev.id !== null && pinnedList.some((m) => m.id === ev.id));
    if (shown.filter.groupDayNotes && ev.id !== null && !touchesPin) {
      // The group follows on its own: its line and rows, never the whole list again.
      const listed = list.some((m) => m.id === ev.id);
      const ofGroup = !!ev.memo?.day || dayGroup.rows.some((m) => m.id === ev.id);
      if (!listed && dayGroup.changed(ev)) {
        clearTimeout(daysTimer);
        daysTimer = setTimeout(() => void dayGroup.refresh(toastError), RELOAD_DELAY_MS);
      }
      if (ofGroup && !listed) {
        if (ev.change !== 'body') {
          clearTimeout(tagsTimer);
          tagsTimer = setTimeout(() => void loadTags(), RELOAD_DELAY_MS);
        }
        return;
      }
    }
    if (touchesPin || shown.sort !== 'updated') {
      return scheduleReload();
    }
    const patched = applyMemoChange(list, ev, { keep: (m) => matchesFilter(m) && (!shown.filter.groupDayNotes || !m.day), order: shown.ranked ? 'fixed' : 'recent', complete: next === null });
    if (!patched) return scheduleReload();
    list = patched;
    // Every row loaded left the list while older notes remain: neither the sentinel nor the button
    // shows on an empty list, so the list is read again (a skeleton meanwhile, not « no note »).
    if (!list.length && next) {
      loading = true;
      return scheduleReload();
    }
    // A body change leaves the tags alone.
    if (ev.change !== 'body') {
      clearTimeout(tagsTimer);
      tagsTimer = setTimeout(() => void loadTags(), RELOAD_DELAY_MS);
    }
  }
  // Notepads and meetings change in bursts during a meeting: read again once per burst, and never
  // later than the delay after its first change.
  let meetingsTimer: ReturnType<typeof setTimeout> | undefined;
  function meetingsChanged() {
    meetingsTimer ??= setTimeout(() => {
      meetingsTimer = undefined;
      // A list being read may have been answered before the change: read again once it is shown.
      if (listing) return meetingsChanged();
      void meetingRows.refresh(toastError);
    }, RELOAD_DELAY_MS);
  }
  onMount(() => {
    const offs = [onEvent('steno://notes', meetingsChanged), onEvent('steno://meetings', meetingsChanged)];
    return () => {
      for (const off of offs) off();
      clearTimeout(meetingsTimer);
    };
  });
  onMount(() => useFolders());
  onMount(() => void loadNoteTemplates());
  onMount(() => useMemoSync());
  onMount(() => {
    void loadTags();
    void loadTrashCount();
    const off = onEvent('steno://memos', memosChanged);
    return () => {
      off();
      loadSoon.cancel();
      clearTimeout(reloadTimer);
      clearTimeout(tagsTimer);
      clearTimeout(daysTimer);
    };
  });

  /** The line under a titled note's label: its first line, never a confidential note's text. */
  const firstLine = (m: MemoSummary) => (m.title.trim() && !m.confidential ? m.first_line : '');
  /** The time for a note updated today, the date otherwise. */
  const dayOrTime = (date: string) => (isoDate(new Date(date)) === isoDate(new Date()) ? time(date) : shortDate(date));
  const when = (m: MemoSummary) => dayOrTime(m.updated_at);
  const meetingTitle = (m: MeetingNoteSummary) => m.title?.trim() || t('Réunion sans titre');

  const rows = () => [...document.querySelectorAll<HTMLAnchorElement>('.mlist a.mitem')];
  function go(link: HTMLAnchorElement | undefined) {
    link?.focus();
    // A meeting's row is only focused: opening it leaves the notes.
    if (link && !link.hasAttribute('data-meeting-row')) link.click();
  }
  async function listKeydown(e: KeyboardEvent) {
    // ⌘A / Ctrl+A in the list: every note shown (not the page's text).
    if (e.key.toLowerCase() === 'a' && withMod(e) && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      selection.all(shownIds, true);
      return;
    }
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    const links = rows();
    const i = links.indexOf(document.activeElement as HTMLAnchorElement);
    // Not on a row: on « Afficher les notes plus anciennes », up goes to the last row; down stays.
    if (i < 0) {
      if (e.key === 'ArrowUp' && (e.target as Element | null)?.closest('.more') && links.length) {
        e.preventDefault();
        go(links[links.length - 1]);
      }
      return;
    }
    // Down from the last row loaded: the next page first, then the row after it.
    if (e.key === 'ArrowDown' && i >= 0 && i === links.length - 1 && merged.wait) {
      e.preventDefault();
      const from = links[i];
      await loadMore();
      await tick();
      if (document.activeElement !== from) return;
      const now = rows();
      const at = now.indexOf(from);
      if (at >= 0) go(now[at + 1]);
      return;
    }
    const to = links[e.key === 'ArrowDown' ? Math.min(links.length - 1, i + 1) : Math.max(0, i - 1)];
    if (to) {
      e.preventDefault();
      go(to);
    }
  }
</script>

{#snippet noteRow(m: MemoSummary, pinned: boolean)}
  {@const label = memoListLabel(m, i18n.lang)}
  {@const first = firstLine(m)}
  <div class="nrow">
    {#if selecting}
      <!-- Each row reads its own id only (`createRowSelection`): checking one re-renders that row. -->
      <input
        type="checkbox"
        class="pick"
        checked={selection.has(m.id)}
        onchange={(e) => selection.toggle(m.id, e.currentTarget.checked)}
        aria-label={t('Sélectionner « {title} »', { title: label })}
      />
    {/if}
    <a
      class="mitem"
      class:sel={selectedId === m.id}
      class:picked={selection.has(m.id)}
      href={href(`/notes/${m.id}`)}
      aria-current={selectedId === m.id ? 'true' : undefined}
      data-pinned-note={pinned ? m.id : undefined}
      onclick={(e) => rowClick(e, m.id)}
      onmousedown={(e) => {
        // ⇧-click selects notes, not the text between them.
        if (e.shiftKey) e.preventDefault();
      }}
      oncontextmenu={(e) => openRowContext(e, m)}
      ondragstart={(e) => startNoteDrag(e, m.id)}
      ondragend={endNoteDrag}
    >
      <div class="row top">
        <span class="title grow ellipsis">{label}</span>
        <span class="when">{when(m)}</span>
      </div>
      {#if first}<p class="snippet">{first}</p>{/if}
      {#if projectName(projects.list, m.project_id) || folderName(m.folder_id) || m.tags.length || m.confidential}
        <div class="row meta">
          {#if projectName(projects.list, m.project_id)}<span class="pill proj" title={t('Projet')}><Icon name="project" size={11} /> {projectName(projects.list, m.project_id)}</span>{/if}
          {#if folderName(m.folder_id)}<span class="pill" title={t('Dossier')}><Icon name="folder" size={11} /> {folderName(m.folder_id)}</span>{/if}
          {#each m.tags as x (x)}<span class="pill tag" title={t('Étiquette')}><Icon name="tag" size={11} /> {x}</span>{/each}
          {#if m.confidential}<span class="pill" title={t('Confidentielle')}><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
        </div>
      {/if}
    </a>
  </div>
{/snippet}

{#snippet meetingRow(m: MeetingNoteSummary)}
  {@const first = m.confidential ? '' : m.first_line}
  <div class="nrow">
    <a
      class="mitem"
      data-meeting-row={m.meeting_id}
      draggable="false"
      href={href(meetingRoute(m))}
      onclick={(e) => meetingClick(e, m.meeting_id)}
      onmousedown={(e) => {
        if (e.shiftKey) e.preventDefault();
      }}
      oncontextmenu={(e) => openMeetingContext(e, m)}
    >
      <div class="row top">
        <span class="title grow ellipsis">{meetingTitle(m)}</span>
        <span class="when">{dayOrTime(m.updated_at)}</span>
      </div>
      {#if first}<p class="snippet">{first}</p>{/if}
      <div class="row meta">
        <span class="pill" title={t('Notes prises en réunion')}><Icon name="meetings" size={11} /> {t('Réunion du {date}', { date: shortDate(m.started_at) })}</span>
        {#if projectName(projects.list, m.project_id)}<span class="pill proj" title={t('Projet')}><Icon name="project" size={11} /> {projectName(projects.list, m.project_id)}</span>{/if}
        {#if m.confidential}<span class="pill" title={t('Confidentielle')}><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
      </div>
    </a>
  </div>
{/snippet}

<div class="split">
  <section class="listpane" aria-label={t('Liste des notes')}>
    <header class="lhead">
      <div class="row">
        <h1 class="grow">{t('Notes')}</h1>
        <button
          type="button"
          class="btn sm ghost icon"
          aria-pressed={selecting}
          onclick={() => (selecting ? endSelection() : (selectMode = true))}
          title={t('Sélectionner des notes ({mod}clic, ⇧-clic, {mod}A)', { mod: modKey })}
          aria-label={t('Sélectionner des notes')}
          data-notes-select
        ><Icon name="checkcircle" size={14} /></button>
        <a class="btn sm icon" href={href(newNoteRoute)} onclick={newNoteClick} title={t('Nouvelle note')} aria-label={t('Nouvelle note')}><Icon name="plus" size={14} /></a>
        <span class="from-template">
          <Menu icon="chevron" items={templateItems} title={t('Nouvelle note depuis un modèle')} long />
        </span>
        <button type="button" class="btn sm ghost icon" onclick={() => openMemoImport()} title={t('Importer des notes…')} aria-label={t('Importer des notes…')}><Icon name="download" size={14} /></button>
      </div>
      <label class="searchbox">
        <Icon name="search" size={14} />
        <input
          data-search
          type="search"
          placeholder={t('Rechercher dans les notes')}
          title={t('Plein texte : titres et textes des notes')}
          aria-label={t('Rechercher dans les notes')}
          bind:value={query}
          oninput={loadSoon}
        />
      </label>
      {#if notesPlace.folder !== null}
        <div class="folder-chip" data-notes-folder>
          <Icon name="folder" size={13} />
          <span class="grow ellipsis" title={folderLabel}>{folderLabel}</span>
          <button type="button" class="chip-x" onclick={() => (notesPlace.folder = null)} aria-label={t('Ne plus filtrer par dossier')} title={t('Ne plus filtrer par dossier')}><Icon name="x" size={12} /></button>
        </div>
      {/if}
      {#if shownLink}<MemoSyncBanner link={shownLink} />{/if}
      <div class="filters">
        <select class="input" bind:value={origin} aria-label={t('Origine des notes')}>
          <option value="all">{t('Toutes les notes')}</option>
          <option value="outside">{t('Hors réunion')}</option>
          <option value="meeting">{t('Prises en réunion')}</option>
        </select>
        {#if projects.list.length && notesPlace.folder === null}
          <select class="input" bind:value={notesPlace.project} aria-label={t('Projet')} title={projectFilterTitle}>
            <option value="all">{t('Projets')}</option>
            <option value="none">{t('Sans projet')}</option>
            {#each pickable(projects.list, notesPlace.project === 'all' || notesPlace.project === 'none' ? null : Number(notesPlace.project)) as p (p.id)}<option value={String(p.id)}>{p.name}</option>{/each}
          </select>
        {/if}
        {#if tagList.length || tag}
          <select class="input" bind:value={tag} aria-label={t('Étiquette')} title={tag || t('Toutes les étiquettes')}>
            <option value="">{t('Étiquettes')}</option>
            {#if tag && !tagList.some((x) => tagKey(x.tag) === tagKey(tag))}<option value={tag}>{tag}</option>{/if}
            {#each tagList as x (x.tag)}<option value={x.tag}>{x.tag} ({x.memos})</option>{/each}
          </select>
        {/if}
        <select class="input sort-sel" bind:value={sort} aria-label={t('Trier les notes')} data-notes-sort>
          <option value="updated">{t('Modifiées récemment')}</option>
          <option value="created">{t('Date de création')}</option>
          <option value="title">{t('Titre')}</option>
        </select>
      </div>
    </header>

    {#if selecting}
      <SelectionBar
        count={selection.size}
        total={shownIds.length}
        label={selection.size ? tn(selection.size, '{n} note sélectionnée', '{n} notes sélectionnées') : t('Aucune note sélectionnée')}
        onall={(on) => selection.all(shownIds, on)}
        onclear={endSelection}
        onmove={moveSelected}
        ondelete={trashSelected}
        deleteLabel={t('Mettre à la corbeille')}
      />
    {/if}

    <p class="sr-only" role="status">{resultsStatus}</p>
    <!-- svelte-ignore a11y_no_static_element_interactions, a11y_no_noninteractive_tabindex (delegated keys of the links inside the list; focusable so that ⌘A reaches it after a click, which does not focus a link in WebKit) -->
    <div class="mlist scroll" class:selecting tabindex="-1" onkeydown={listKeydown} data-notes-list>
      {#if loading && nothing}
        <div class="skel" aria-hidden="true">
          {#each [0, 1, 2] as k (k)}
            <div class="skel-item"><span class="skeleton" style="width: {68 - k * 9}%"></span><span class="skeleton short"></span></div>
          {/each}
        </div>
      {:else if nothing}
        <div class="empty">
          <Icon name="notes" size={24} stroke={1.5} />
          <p>{emptyText()}</p>
        </div>
      {/if}
      {#if pinnedList.length}
        <div class="pin-heading" data-notes-pinned-heading>
          <Icon name="pin" size={11} />
          <span>{t('Épinglées')}</span>
        </div>
        {#each pinnedList as m (m.id)}{@render noteRow(m, true)}{/each}
      {/if}
      {#if dayGroup.total}
        {#snippet dayRow(m: MemoSummary)}{@render noteRow(m, false)}{/snippet}
        <DayNotesGroup
          open={dayGroup.open}
          total={dayGroup.total}
          latest={dayGroup.latest}
          rows={dayGroup.rows}
          more={dayGroup.next !== null}
          current={holdsOpenNote}
          today={today.day}
          row={dayRow}
          ontoggle={(on) => void dayGroup.setOpen(on, toastError)}
          onmore={() => dayGroup.loadMore(toastError)}
        />
      {/if}
      {#each merged.rows as r ('memo' in r ? r.memo.id : r.meeting.meeting_id)}
        {#if 'memo' in r}{@render noteRow(r.memo, false)}{:else}{@render meetingRow(r.meeting)}{/if}
      {/each}
      {#if foundMeetings.length}
        <div class="pin-heading" data-notes-meetings-heading>
          <Icon name="meetings" size={11} />
          <span>{t('Prises en réunion')}</span>
        </div>
        {#each foundMeetings as m (m.meeting_id)}{@render meetingRow(m)}{/each}
      {/if}
      {#if merged.wait && (list.length || meetingRows.rows.length)}
        <div class="more" {@attach watchEnd}>
          <button type="button" class="btn ghost sm" onclick={() => void loadMore()}>{t('Afficher les notes plus anciennes')}</button>
        </div>
      {/if}
    </div>
    <footer class="lfoot">
      <a
        class="trash-link"
        class:sel={selected === 'trash'}
        href={href('/notes/trash')}
        aria-current={selected === 'trash' ? 'true' : undefined}
        data-notes-trash-link
      >
        <Icon name="trash" size={14} />
        <span class="grow">{t('Corbeille')}</span>
        {#if trashTotal > 0}<span class="pill" data-notes-trash-count>{trashTotal}</span>{/if}
      </a>
    </footer>
  </section>

  {#if selected === 'trash'}
    <MemoTrash />
  {:else if editor}
    <!-- A section of the split, as every detail: « Aller au détail » finds it, the bar included. -->
    <section class="note">
      {#if selectedId !== null}<DayNoteBar id={selectedId} onnote={(m) => (openDayNote = m)} onall={() => void showAllDays()} />{/if}
      {#key editor.key}<MemoEditor id={editor.id} project={editor.project} folder={editor.folder} oncreated={created} focusEnd={router.route.query.focus === 'end'} initialFind={router.route.query.find ?? ''} />{/key}
    </section>
  {:else}
    <section class="detailpane" aria-label={t('Détail de la note')}>
      <div class="empty full">
        <Icon name="notes" size={26} stroke={1.5} />
        <h2>{t('Choisissez une note')}</h2>
        {#if prefs.slashSearch}
          <p class="small"><Translated text={t('Utilisez {note} pour une nouvelle note, {slash} pour chercher.')}>{#snippet note()}<kbd>{modKey}N</kbd>{/snippet}{#snippet slash()}<kbd>/</kbd>{/snippet}</Translated></p>
        {:else}
          <p class="small"><Translated text={t('Utilisez {note} pour une nouvelle note.')}>{#snippet note()}<kbd>{modKey}N</kbd>{/snippet}</Translated></p>
        {/if}
      </div>
    </section>
  {/if}
</div>

<NoteTemplatesDialog open={managingTemplates} onclose={() => (managingTemplates = false)} />

<svelte:window
  onkeydown={(e) => {
    if (escapeClears(e, selection) || (e.key === 'Escape' && selectMode && !document.querySelector('dialog[open]'))) selectMode = false;
  }}
/>

<style>
  .split { display: grid; grid-template-columns: minmax(290px, 340px) 1fr; height: 100%; }
  .listpane { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); background: var(--bg); }
  .lhead { padding: 20px 16px 12px; display: flex; flex-direction: column; gap: 12px; }
  .lhead h1 { font-size: var(--fs-h2); }
  /* Against its « Nouvelle note », the chevron pointing down as a drop-down list's. */
  .from-template { margin-left: -6px; }
  .from-template :global([aria-haspopup='menu'] > .icon) { transform: rotate(90deg); }
  .searchbox {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 6px 0 10px;
    border-radius: 9px;
    background: var(--surface);
    border: 1px solid var(--field-border);
    box-shadow: var(--shadow-xs);
    color: var(--text-3);
    transition: border-color var(--t-fast) var(--ease), box-shadow var(--t-fast) var(--ease);
  }
  .searchbox:focus-within { border-color: var(--focus); box-shadow: var(--field-ring); }
  .searchbox input { flex: 1; min-width: 0; border: 0; outline: 0; background: transparent; color: var(--text); font: inherit; }
  .searchbox input::-webkit-search-cancel-button { opacity: 0.5; }
  .filters { display: flex; gap: 6px; flex-wrap: wrap; }
  .folder-chip {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 4px 0 10px;
    border-radius: 8px;
    background: var(--surface);
    box-shadow: inset 0 0 0 1px var(--accent-line);
    color: var(--text-2);
    font-size: 12.5px;
    font-weight: 500;
  }
  .chip-x { display: inline-grid; place-items: center; width: 22px; height: 22px; border: 0; border-radius: 6px; background: transparent; color: var(--text-3); cursor: pointer; }
  .chip-x:hover { background: var(--hover); color: var(--text); }
  /* Two on a line, and more lines rather than a name cut short: the order takes the width of its
     longest choice, the others at least that of « Toutes les notes ». */
  .filters .input { flex: 1 1 134px; width: auto; min-width: 0; height: 28px; font-size: 12.5px; }
  .filters .input.sort-sel { flex: 1 0 auto; max-width: 100%; }
  .pin-heading {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 12px 4px;
    font-size: var(--fs-micro);
    font-weight: 600;
    color: var(--text-3);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }
  .lfoot { border-top: 1px solid var(--line); padding: 8px 10px; }
  .trash-link {
    display: flex; align-items: center; gap: 8px; padding: 7px 10px; border-radius: 8px;
    text-decoration: none; color: var(--text-2); font-size: 13px; font-weight: 500;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .trash-link:hover { background: var(--hover); color: var(--text); }
  .trash-link.sel { background: var(--surface); color: var(--text); box-shadow: 0 0 0 1px var(--accent-line); }

  .mlist { flex: 1; min-height: 0; padding: 8px 10px 16px; border-top: 1px solid var(--line); }
  .mitem {
    display: block;
    padding: 10px 12px;
    border-radius: 10px;
    text-decoration: none;
    color: inherit;
    margin-bottom: 2px;
    position: relative;
    transition: background var(--t-fast) var(--ease), box-shadow var(--t-fast) var(--ease);
    animation: appear var(--t) var(--ease) both;
    /* Rows out of view skip layout and paint: the list only grows as it is scrolled (#1111). */
    content-visibility: auto;
    contain-intrinsic-size: auto 64px;
  }
  .more { display: flex; justify-content: center; padding: 8px 0 4px; }
  .mitem:hover { background: var(--hover); }
  .mitem.sel { background: var(--surface); box-shadow: 0 0 0 1px var(--accent-line), var(--shadow-md); }
  .mitem.sel::before { content: ''; position: absolute; left: 0; top: 12px; bottom: 12px; width: 3px; border-radius: 0 3px 3px 0; background: var(--accent); }
  .mitem:focus-visible { outline-offset: -2px; }
  .title { font-weight: 600; font-size: 13.5px; letter-spacing: -0.005em; }
  .when { font-size: var(--fs-meta); color: var(--text-3); font-variant-numeric: tabular-nums; }
  .top { gap: 8px; }
  .meta { gap: 4px; color: var(--text-3); font-size: var(--fs-meta); margin-top: 6px; flex-wrap: wrap; }
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 19px;
    padding: 0 6px;
    border-radius: var(--r-pill);
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: var(--fs-micro);
    font-weight: 500;
    color: var(--text-2);
  }
  .mitem.sel .pill { background: var(--bg); }
  /* Several notes selected (#1242): a checkbox before each row, the rows checked tinted. */
  .mlist:focus { outline: none; }
  .nrow { position: relative; }
  .selecting .mitem { padding-left: 34px; }
  .pick { position: absolute; left: 11px; top: 13px; z-index: 1; }
  .mitem.picked { background: var(--accent-soft); box-shadow: inset 0 0 0 1px var(--accent-line); }
  .mitem.picked.sel { box-shadow: 0 0 0 1px var(--accent-line), var(--shadow-md); }
  .snippet {
    margin-top: 4px;
    color: var(--text-2);
    font-size: 12.5px;
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 1;
    line-clamp: 1;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .skel { padding: 18px 4px; display: flex; flex-direction: column; gap: 18px; }
  .skel-item { padding: 0 8px; }
  .skeleton.short { width: 34%; height: 10px; }

  /* The note, under the bar of the days when it is a note of the day. */
  .note { display: flex; flex-direction: column; min-width: 0; min-height: 0; height: 100%; }
  .note > :global(.editor) { flex: 1; }
  .detailpane { min-width: 0; min-height: 0; height: 100%; background: var(--surface); }
  .empty.full { height: 100%; }

  /* Narrow window (text zoomed in): the list above the note, which keeps most of the height. The list keeps
     two rows, whatever is above it: its pane scrolls. With nothing open, the window is its own. */
  @media (max-width: 680px) {
    .split { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(160px, 34%) minmax(360px, 1fr); }
    .split:has(> .detailpane > .empty.full) { grid-template-rows: minmax(0, 1fr); }
    .detailpane:has(> .empty.full) { display: none; }
    .listpane { border-right: 0; border-bottom: 1px solid var(--line); overflow-y: auto; }
    .mlist { min-height: 132px; }
  }
</style>
