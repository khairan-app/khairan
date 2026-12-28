<script lang="ts">
  // A note: its title and its text, saved as they are typed. The rules of saving are the shared
  // `MemoAutosave`, wired as on the computer (`routes/notes/MemoEditor.svelte`): one queue for
  // writes and reloads, never written over a change made elsewhere, never kept empty.
  import { onDestroy, onMount, tick, untrack } from 'svelte';
  import { EditorView } from '@codemirror/view';
  import { api, MAX_DOCUMENT_BYTES, onEvent } from '../../lib/api';
  import NoteEditor from '../../lib/components/NoteEditor.svelte';
  import type { AttachmentHost } from '../../lib/editor/attachments';
  import type { ExtractEmbedHost } from '../../lib/editor/extractEmbeds';
  import { setBlock } from '../../lib/editor/format';
  import { noteHost } from '../../lib/editor/noteHost';
  import { findNoteMatches } from '../../lib/editor/noteTools';
  import { citationNotice, RESOLVE_BATCH } from '../../lib/editor/references';
  import { ApiError } from '../../lib/errors';
  import { extractAudio } from '../../lib/extractAudio.svelte';
  import { listsStayDrawn } from '../../lib/editor/livePreview';
  import { extractRoute } from '../../lib/extracts';
  import { t } from '../../lib/i18n.svelte';
  import { memoFolders, useFolders } from '../../lib/memoFolders.svelte';
  import { MEMO_MAX_BODY_BYTES, MEMO_NEAR_FULL_BYTES, MemoAutosave, memoFirstLine, type MemoField, type MemoMeta } from '../../lib/memos';
  import { noteFiles } from '../../lib/noteFiles';
  import { projectName, projects } from '../../lib/projects.svelte';
  import { fileMarkdown, refKey, scanReferences } from '../../lib/references';
  import { navigate } from '../../lib/router.svelte';
  import type { AwaitedFile, LinkRef, Memo, MemoFile, MemosChanged, MemoVersionReason } from '../../lib/types';
  import { confirmDialog, selectDialog, toast, toastError } from '../../lib/ui.svelte';
  import { blockHere, type BlockHere } from '../blockHere';
  import { caretTouched } from '../caret';
  import { awaitPhoto } from '../comeBack.svelte';
  import Empty from '../components/Empty.svelte';
  import FormatStrip from '../components/FormatStrip.svelte';
  import Ico from '../components/Ico.svelte';
  import Late from '../components/Late.svelte';
  import NavBar from '../components/NavBar.svelte';
  import { fileChange, Places, withFiles, type Place } from '../filePlace';
  import { fit } from '../fit';
  import { showFile } from '../files';
  import { asTouched, fetchFiles, photoLeft } from '../native';
  import { become, guardLeave, pop, push, type AwaitedPhoto, type Entry, type Page } from '../nav.svelte';
  import { isSecretProject, secretPage } from '../secret.svelte';
  import { registerOpenNote, sheets } from '../sheets.svelte';
  import { sync } from '../sync.svelte';
  import { awaitedWords } from '../syncWords';
  import { inFront, isAndroid, screen, setWriting } from '../system.svelte';

  let { entry, page }: { entry: Entry; page: Extract<Page, { kind: 'note' }> } = $props();
  const first = untrack(() => ({ ...page }));
  const key = untrack(() => entry.key);

  let title = $state('');
  /** The text the editor starts with; afterwards it is in the editor alone. */
  let initialBody = $state('');
  let memo = $state.raw<MemoMeta | null>(null);
  let missing = $state(false);
  let loadError = $state<string | null>(null);
  let deletedText = $state.raw<{ title: string; body: string } | null>(null);
  let unsaved = $state<string | null>(null);
  let conflict = $state(false);
  let bodyBytes = $state<number | null>(null);
  let files = $state.raw<MemoFile[]>([]);
  /** Those still on another device; `null` while they are not known. */
  let awaited = $state.raw<AwaitedFile[] | null>(null);
  let view = $state.raw<EditorView | null>(null);
  let here = $state<BlockHere>('paragraph');
  let titleField: HTMLTextAreaElement | undefined = $state();
  let editor: NoteEditor | undefined = $state();
  let kept: NoteEditor | undefined;
  let photoInput: HTMLInputElement | undefined = $state();
  let cameraInput: HTMLInputElement | undefined = $state();
  let fileInput: HTMLInputElement | undefined = $state();
  let writing = $state(false);
  let destroyed = false;
  /** The files being added, by batch: adding goes on once the page is left. */
  let adding = $state.raw<{ photos: boolean; many: boolean }[]>([]);
  const places = new Places();
  /** The text of a page that was left, with the files added since. */
  let leftBody: string | null = null;
  const leftFiles: string[] = [];

  const editorNow = () => editor ?? kept;
  const bodyText = () => leftBody ?? editorNow()?.getValue() ?? initialBody;
  /** The first box of a list asked for by a widget is not something written yet. */
  const written = (body: string) => (first.start === 'list' && !title.trim() && body.trim() === '- [ ]' ? '' : body);
  const loaded = $derived(first.id === null || memo !== null);

  // Where a new note goes: the folder of the list it was asked from, or its project.
  const folder = $derived(first.folder == null ? null : (memoFolders.tree.folders.find((f) => f.id === first.folder) ?? null));
  const project = $derived(folder ? folder.project_id : first.project != null && projects.list.some((p) => p.id === first.project && !p.archived) ? first.project : null);
  const projectId = $derived(memo ? memo.project_id : project);
  const locked = $derived(isSecretProject(projectId));
  const confidential = $derived(locked || !!memo?.confidential);
  secretPage(key, () => confidential);

  // This page's own writes, told apart in `steno://memos`.
  const ownWrites = new Set<number>();
  function ownWrite(): number {
    const id = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
    ownWrites.add(id);
    if (ownWrites.size > 16) ownWrites.delete(ownWrites.values().next().value as number);
    return id;
  }
  /** Why the next text saved replaces the note's, when the user did not type it: the history then keeps the old one. */
  let replacing: MemoVersionReason | undefined;
  let forget: (() => void) | undefined;

  const saver = new MemoAutosave(
    {
      read: () => ({ title, body: written(bodyText()) }),
      size: () => editorNow()?.length() ?? initialBody.length,
      create: (text) => api.createMemo({ ...text, ...(folder ? { folderId: folder.id } : { projectId: project }), confidential: false, writeId: ownWrite() }),
      async update(id, patch, baseRevision) {
        const why = patch.body === undefined ? undefined : replacing;
        const m = await api.updateMemo(id, { ...patch, baseRevision, writeId: ownWrite(), ...(why ? { replacing: why } : {}) });
        if (why) replacing = undefined;
        return m;
      },
      get: (id) => api.getMemo(id),
      remove: (id) => api.deleteMemo(id),
      stored(m, created, fields) {
        memo = m;
        if (created && !destroyed) {
          become(key, { kind: 'note', id: m.id });
          opened(m.id);
        }
        if (fields.includes('body')) void explain();
      },
      failed: toastError,
      unsaved: (e) => (unsaved = e === null ? null : e instanceof Error ? e.message : String(e)),
      bytes: (n) => (bodyBytes = n),
      conflict: (on) => (conflict = on),
      show: (body) => setBody(body),
      hasFiles: () => files.length > 0 || !!awaited?.length,
    },
    { creates: first.id === null },
  );
  const full = $derived(bodyBytes !== null && bodyBytes >= MEMO_NEAR_FULL_BYTES ? Math.min(999, Math.floor((bodyBytes * 100) / MEMO_MAX_BODY_BYTES)) : null);

  /** The menus and the history act on the text as typed. */
  function opened(id: number) {
    forget?.();
    forget = registerOpenNote(id, {
      async save() {
        await saver.save();
        return !saver.failing && !saver.conflicted;
      },
      async restore(body) {
        await saver.save();
        if (destroyed || !editor || saver.conflicted) return;
        replacing = 'restore';
        editor.applyRewrite(body);
        editor && (document.activeElement as HTMLElement | null)?.blur();
        await saver.save();
        if (saver.failing) return;
        replacing = undefined;
        toast(t('Version restaurée.'), 'ok');
      },
    });
  }

  async function load() {
    if (first.id === null) return;
    loadError = null;
    let m: Memo | null;
    // Asked with the text: a note shows with its images in their places.
    const asked = filesOf(first.id);
    try {
      m = await api.getMemo(first.id);
    } catch (e) {
      loadError = e instanceof Error ? e.message : String(e);
      return;
    }
    if (destroyed) return;
    if (!m) {
      missing = true;
      return;
    }
    title = m.title;
    initialBody = m.body;
    memo = m;
    saver.loaded(m);
    opened(m.id);
    void loadFiles(m.id, asked);
  }
  /** `null` when they could not be read: kept as they were, and the next change asks again. */
  const filesOf = (id: number) => noteFiles(id).catch(() => null);
  let filesRun = 0;
  async function loadFiles(id: number, asked = filesOf(id)) {
    const run = ++filesRun;
    const read = await asked;
    if (!read || run !== filesRun || destroyed || saver.id !== id) return;
    ({ files, awaited } = read);
    askForImages(id);
  }
  /** What was asked for already: once is enough, however many times the note changes. */
  const askedFor = new Set<string>();
  /** The images of a note come as it is read, and not only by Wi-Fi. */
  function askForImages(id: number) {
    const images = (awaited ?? []).filter((f) => f.inline && !askedFor.has(f.uid));
    if (!images.length) return;
    for (const f of images) askedFor.add(f.uid);
    // They come all the same, later.
    void fetchFiles(id).catch(() => {});
  }

  // ---- What changes elsewhere: another device, another page ----
  const held = () => ({ title: document.activeElement === titleField, body: editor?.composing() ?? false });
  function apply(set: Partial<Pick<Memo, 'title' | 'body'>>) {
    if (set.title !== undefined) title = set.title;
    if (set.body !== undefined) setBody(set.body);
  }
  function setBody(v: string) {
    const e = editorNow();
    if (e) e.setValue(v);
    else initialBody = v;
  }
  function gone() {
    if (destroyed || saver.gone) return;
    deletedText = { title, body: bodyText() };
    // The editor goes, and starts again from there if the note comes back.
    initialBody = deletedText.body;
    saver.lost();
  }
  /** The note may be there again: its deletion undone, or restored from the trash. */
  async function lookForIt() {
    if (missing) {
      missing = false;
      return load();
    }
    const id = saver.id;
    if (!deletedText || id === null) return;
    const m = await api.getMemo(id).catch(() => null);
    if (!m || destroyed || !deletedText) return;
    saver.back();
    memo = m;
    const typed = title !== m.title || bodyText() !== m.body;
    apply(saver.merge(m, { title: false, body: false }, m.revision));
    deletedText = null;
    opened(id);
    if (typed) saver.typed();
    void explain();
    void loadFiles(id);
  }
  async function recreate() {
    if (!deletedText) return;
    const usable = memo?.project_id != null && projects.list.some((p) => p.id === memo?.project_id && !p.archived);
    try {
      const m = await api.createMemo({ ...deletedText, projectId: usable ? memo?.project_id : undefined, confidential: memo?.confidential ?? false });
      // It is another note, with a page of its own in place of this one.
      await pop({ force: true, instant: true, key });
      push({ kind: 'note', id: m.id });
    } catch (e) {
      toastError(e);
    }
  }

  let reloadQueued = false;
  let forgets = false;
  function reload(bulk = false) {
    forgets ||= bulk;
    if (reloadQueued) return;
    reloadQueued = true;
    void saver.run(async () => {
      reloadQueued = false;
      if (forgets) cited = null;
      forgets = false;
      if (saver.id === null || destroyed) return;
      let m: Memo | null;
      const asked = filesOf(saver.id);
      try {
        m = await api.getMemo(saver.id);
      } catch (e) {
        toastError(e);
        return;
      }
      if (!m) return gone();
      memo = m;
      // With the text that cites it, a file that has just come is not said to be gone for an instant.
      await loadFiles(m.id, asked);
      apply(saver.merge(m, held(), m.revision));
      void explain();
    });
  }
  const stale = (m: MemoMeta) => memo !== null && m.revision < memo.revision;
  function changed(ev: MemosChanged) {
    if ((missing || deletedText) && ev.change !== 'deleted' && (ev.id === null || ev.id === first.id || ev.id === saver.id)) return void lookForIt();
    if (ev.id === null) return reload(true);
    if (ev.change === 'deleted') {
      if (ev.id === saver.id) void saver.run(async () => gone());
      return;
    }
    if (saver.id !== null && ev.id !== saver.id) return;
    void saver.run(async () => {
      if (ev.id !== saver.id || destroyed) return;
      const m = ev.memo;
      if (!m) return reload();
      if (stale(m)) return;
      if (ev.change === 'meta') {
        memo = m;
        if (saver.follows(m.revision)) apply(saver.merge({ title: m.title }, held(), m.revision));
        else if (!saver.knows(m.revision)) reload();
        void loadFiles(m.id);
      } else if (ev.write_id != null && ownWrites.has(ev.write_id)) memo = m;
      else reload();
    });
  }
  function left(f: MemoField) {
    const v = saver.blurred(f);
    if (v !== undefined) {
      if (f === 'title') title = v;
      else setBody(v);
    }
    void saver.save();
  }
  async function keepMine() {
    replacing = 'conflict';
    await saver.keepMine();
    replacing = undefined;
  }
  async function takeTheirs() {
    const ok = await confirmDialog({
      title: t('Prendre l’autre version ?'),
      message: t('Ce que vous avez écrit ici depuis le dernier enregistrement sera perdu.'),
      confirm: t('Prendre l’autre version'),
      danger: true,
    });
    const m = ok ? await saver.takeTheirs() : null;
    if (!m || destroyed) return;
    memo = m;
    title = m.title;
    setBody(m.body);
  }
  async function leaving(): Promise<boolean> {
    // The page glides away once this answers: not kept waiting when there is nothing to ask.
    if (!saver.conflicted && !saver.failing) return true;
    if (!saver.conflicted) {
      await saver.save();
      if (!saver.failing) return true;
    }
    return !!(await confirmDialog({
      title: t('Quitter sans enregistrer ?'),
      message: saver.conflicted
        ? t('Cette note a été modifiée ailleurs : ce que vous avez écrit ici n’est pas enregistré et sera perdu.')
        : t('La note n’a pas pu être enregistrée : ce qui a été écrit depuis le dernier enregistrement sera perdu.'),
      confirm: t('Quitter sans enregistrer'),
      danger: true,
    }));
  }

  // ---- Why a note is confidential, when what it cites is ----
  let citedNames = $state.raw<string[]>([]);
  let cited: { keys: string; names: Promise<Map<string, string>> } | null = null;
  let citedRun = 0;
  async function secretNames(wanted: LinkRef[]): Promise<Map<string, string>> {
    const names = new Map<string, string>();
    for (let i = 0; i < wanted.length; i += RESOLVE_BATCH)
      for (const r of (await api.resolveLinks(wanted.slice(i, i + RESOLVE_BATCH))) ?? []) if (r.confidential) names.set(refKey(r), r.title ?? '');
    return names;
  }
  async function explain() {
    if (destroyed) return;
    const run = ++citedRun;
    const refs = memo?.confidential && !locked ? scanReferences(bodyText()).filter((r) => r.ref.kind !== 'person' && !(r.ref.kind === 'note' && r.ref.target === String(saver.id))) : [];
    const distinct = new Map(refs.map((r) => [refKey(r.ref), r.ref]));
    const keys = [...distinct.keys()].sort().join('\n');
    if (cited?.keys !== keys) cited = { keys, names: secretNames([...distinct.values()]) };
    const asked = cited;
    try {
      const names = await asked.names;
      if (run !== citedRun || destroyed) return;
      citedNames = [...new Set(refs.filter((r) => names.has(refKey(r.ref))).map((r) => r.label.trim() || names.get(refKey(r.ref))?.trim() || '…'))];
    } catch {
      if (cited === asked) cited = null;
    }
  }
  const secret = $derived(memo?.confidential ?? false);
  $effect(() => {
    void [secret, locked];
    untrack(() => void explain());
  });
  const why = $derived(citationNotice(citedNames));

  // ---- Photos and files ----
  async function attach(items: { blob: Blob; name: string }[], at: number, below = false) {
    for (const i of items.filter((x) => x.blob.size > MAX_DOCUMENT_BYTES))
      toastError(new ApiError(t('« {name} » dépasse {n} Mo', { name: i.name, n: MAX_DOCUMENT_BYTES / 1024 / 1024 })));
    items = items.filter((x) => x.blob.size <= MAX_DOCUMENT_BYTES);
    if (!items.length || destroyed) return;
    const place = places.follow(at);
    const batch = { photos: items.every((x) => x.blob.type.startsWith('image/')), many: items.length > 1 };
    adding = [...adding, batch];
    try {
      await add(items, place, below);
    } finally {
      places.forget(place);
      adding = adding.filter((x) => x !== batch);
      if (destroyed && !adding.length) void saver.leave().then(keepFiles);
    }
  }
  /** The note was left on the version written elsewhere: the files go at its end. */
  async function keepFiles() {
    const id = saver.id;
    if (!leftFiles.length || !saver.conflicted || saver.gone || id === null) return;
    try {
      const m = await api.getMemo(id);
      if (m) await api.updateMemo(id, { body: withFiles(m.body, m.body.length, leftFiles.join('\n'), true), baseRevision: m.revision, writeId: ownWrite() });
    } catch (e) {
      toastError(e);
    }
  }
  async function add(items: { blob: Blob; name: string }[], place: Place, below: boolean) {
    const fallback = items[0].name.replace(/\.[^.]+$/, '') || items[0].name;
    const isNew = saver.id === null;
    const id = isNew ? await saver.ensureCreated(fallback) : saver.id;
    if (id === null) return;
    const named = isNew && !title.trim() && !!memo?.title;
    if (named) title = memo!.title;
    const added: MemoFile[] = [];
    for (const item of items) {
      try {
        added.push(await api.addMemoBrowserFile(id, item.blob, item.name));
      } catch (e) {
        toastError(e);
      }
    }
    if (added.length) {
      files = [...files, ...added.filter((a) => !files.some((x) => x.id === a.id))];
      const image = added.some((f) => f.inline);
      insert(added.map((f) => fileMarkdown(f)).join(image ? '\n' : ' '), place, below || image);
    } else if (named && title === fallback && !bodyText().trim()) {
      // Nothing was attached: a note named after a file it does not hold is not kept.
      title = '';
      saver.typed();
    }
  }
  function insert(markdown: string, place: Place, below: boolean) {
    if (destroyed || !view) {
      leftBody = withFiles(bodyText(), place.at, markdown, below);
      leftFiles.push(markdown);
      return;
    }
    const change = fileChange(view.state.doc, place.at, markdown, below);
    // The caret goes after the file, unless the user went on: then it stays where they write.
    const waited = place.still && view.state.selection.main.head === place.at;
    view.dispatch({ changes: change, ...(waited ? { selection: { anchor: change.from + change.insert.length }, scrollIntoView: true } : {}) });
    if (waited) view.focus();
  }
  /** Android's camera names its photo with some thirty digits. */
  function photoName(taken: Date): string {
    const two = (n: number) => String(n).padStart(2, '0');
    return `photo-${taken.getFullYear()}-${two(taken.getMonth() + 1)}-${two(taken.getDate())}-${two(taken.getHours())}${two(taken.getMinutes())}.jpg`;
  }
  function takePhoto() {
    awaitPhoto(key, view?.state.selection.main.head ?? bodyText().length);
    cameraInput?.click();
  }
  /** The phone closed the app while its camera was open: the photo goes where it was asked for. */
  async function photoAfterAll({ at, since }: AwaitedPhoto) {
    await inFront();
    const photo = await photoLeft(since);
    if (photo) await attach([{ blob: photo, name: photoName(new Date(since)) }], at, true);
  }
  function picked(e: Event & { currentTarget: HTMLInputElement }) {
    const chosen = [...(e.currentTarget.files ?? [])].map((f) => ({ blob: f, name: e.currentTarget === cameraInput ? photoName(new Date()) : f.name }));
    if (e.currentTarget === cameraInput) awaitPhoto(key, null);
    // A photo goes below the line being written: at the caret, it would cut a word in two.
    const below = e.currentTarget !== fileInput;
    e.currentTarget.value = '';
    void attach(chosen, view?.state.selection.main.head ?? bodyText().length, below);
  }
  const addingWords = $derived.by(() => {
    if (!adding.length) return '';
    const many = adding.length > 1 || adding[0].many;
    if (adding.every((x) => x.photos)) return many ? t('Ajout des photos…') : t('Ajout de la photo…');
    return many ? t('Ajout des fichiers…') : t('Ajout du fichier…');
  });
  /** The iPhone asks by itself whether to take a photo or to choose one. Android only shows those it has. */
  async function photo() {
    if (!isAndroid) return photoInput?.click();
    const options = [
      { value: 'take', label: t('Prendre une photo') },
      { value: 'choose', label: t('Choisir des photos') },
    ];
    const how = await selectDialog({ title: t('Ajouter une photo'), label: t('Ajouter une photo'), options, value: '' });
    if (how === 'take') takePhoto();
    else if (how) photoInput?.click();
  }
  const attachments: AttachmentHost = {
    fileUrl: (id) => api.memoFileUrl(id),
    // The system's own viewer also keeps, sends or prints the file.
    open: (f) => void showFile(f).catch(toastError),
    awaited: (f) => {
      toast(awaitedWords(sync.status, sync.away));
      if (saver.id !== null) void fetchFiles(saver.id, f.uid).catch(toastError);
    },
    attachFiles: (items, at) => void attach(items, at ?? view?.state.selection.main.head ?? 0),
    onDragState: () => {},
  };
  const extracts: ExtractEmbedHost = {
    getExtract: (id) => api.getExtract(id),
    getMeetingAudio: (id) => api.getMeetingAudio(id),
    openExtract: (x) => navigate(extractRoute(x)),
    isPlaying: (id) => extractAudio.isPlaying(id),
    togglePlay: (x, audio) => void extractAudio.toggle(x, audio),
    onPlaybackChange: (cb) => extractAudio.subscribe(cb),
  };
  const references = noteHost({ projectId: () => projectId, selfId: () => saver.id, confidential: () => confidential, navigate, amend: (body) => saver.amend(body) });

  /** The caret is kept clear of the bar above the keyboard, and of the way back. */
  const margins = EditorView.scrollMargins.of(() => ({ top: 110, bottom: writing ? 64 : 16 }));
  /** CodeMirror, made for code, asks the keyboard for neither. The system's spelling service stays without the text (`spellcheck`). */
  const prose = EditorView.contentAttributes.of({ autocapitalize: 'sentences', autocorrect: 'on' });
  function moved() {
    if (view) here = blockHere(view.state);
  }
  // The keyboard has just come up over the line written.
  $effect(() => {
    if (!screen.keyboard) return;
    const timer = setTimeout(() => {
      if (view?.hasFocus) view.dispatch({ effects: EditorView.scrollIntoView(view.state.selection.main.head) });
    }, 60);
    return () => clearTimeout(timer);
  });
  function focused() {
    const at = document.activeElement;
    writing = !!at && (at === titleField || !!view?.contentDOM.contains(at));
  }
  $effect(() => {
    setWriting(writing);
    return () => setWriting(false);
  });
  function strip(node: HTMLElement) {
    document.getElementById('strip')?.append(node);
    return { destroy: () => node.remove() };
  }
  function menu() {
    if (memo) sheets.note = { ...memo, title, first_line: memoFirstLine(bodyText().slice(0, 4000)) };
  }

  onMount(() => useFolders());
  onMount(() => {
    void load().then(async () => {
      await tick();
      if (destroyed) return;
      if (first.id === null) {
        if (first.start === 'list' && view) setBlock('task')(view);
        // The camera and the keyboard come for a touch only: the one that opened this note was on a widget.
        if (first.start) void asTouched(() => (first.start === 'photo' ? takePhoto() : editor?.focus())).catch(toastError);
        else editor?.focus();
      }
      else if (first.find && memo) {
        const words = first.find.trim();
        for (const q of [words, words.split(/\s+/)[0]]) {
          const found = q ? findNoteMatches(bodyText(), q, { matchCase: false, limit: 500 }) : [];
          if (!found.length) continue;
          editor?.setHighlights(found, 0);
          editor?.jumpTo(found[0].from, found[0].to, false);
          break;
        }
      }
      if (first.photo && loaded) void photoAfterAll(first.photo).catch(toastError);
    });
    const shown = () => {
      // The system may stop the app without a word once it is hidden: what is typed is saved now.
      if (document.visibilityState === 'hidden') void saver.save();
      else {
        void saver.run(async () => void (destroyed || apply(saver.parked())));
        void lookForIt();
      }
    };
    document.addEventListener('visibilitychange', shown);
    document.addEventListener('focusin', focused);
    const blurred = () => setTimeout(focused);
    document.addEventListener('focusout', blurred);
    const offs = [onEvent('steno://memos', changed), guardLeave(key, () => (saver.conflicted || saver.failing ? leaving() : true))];
    return () => {
      for (const off of offs) off();
      forget?.();
      document.removeEventListener('visibilitychange', shown);
      document.removeEventListener('focusin', focused);
      document.removeEventListener('focusout', blurred);
    };
  });
  onDestroy(() => {
    destroyed = true;
    awaitPhoto(key, null);
    kept = editor;
    extractAudio.stop();
    // What is typed is saved now; the note is left once the files are in it.
    void (adding.length ? saver.save() : saver.leave());
  });
</script>

<NavBar {entry}>
  {#if memo && !deletedText}<button type="button" class="rb tap" aria-label={t('Actions de la note')} data-note-menu onclick={menu}><Ico name="dots" size={21} stroke={1.8} /></button>{/if}
</NavBar>

{#if missing}
  <Empty icon="notes" title={t('Note introuvable')} />
{:else if loadError !== null}
  <Empty icon="notes" title={t('La note n’a pas pu être ouverte')} text={loadError}><button type="button" class="bt" onclick={() => void load()}>{t('Réessayer')}</button></Empty>
{:else if deletedText}
  <Empty icon="notes" title={t('Cette note a été supprimée ailleurs')} text={t('Le texte qu’elle affichait ici n’est plus enregistré.')}>
    <button type="button" class="bt pri" onclick={() => void recreate()}>{t('La recréer avec ce texte')}</button>
  </Empty>
{:else if !loaded}
  <Late />
{:else}
  <textarea
    bind:this={titleField}
    class="title"
    rows="1"
    bind:value={title}
    use:fit={title}
    placeholder={t('Titre')}
    aria-label={t('Titre de la note')}
    enterkeyhint="next"
    data-note-title
    oninput={() => saver.typed()}
    onblur={() => left('title')}
    onkeydown={(e) => {
      if (e.key !== 'Enter' || e.isComposing) return;
      e.preventDefault();
      editor?.focus();
    }}
  ></textarea>
  {#if confidential || projectId !== null || memo?.tags?.length}
    <p class="chips">
      {#if confidential}<span class="cp"><Ico name="lock" size={14} stroke={1.8} />{t('Confidentielle')}</span>{/if}
      {#if projectId !== null}<span class="cp"><Ico name="project" size={14} stroke={1.8} /><span>{projectName(projects.list, projectId) ?? '…'}</span></span>{/if}
      {#each memo?.tags ?? [] as tag (tag)}<span class="cp"><Ico name="tag" size={14} stroke={1.8} /><span>{tag}</span></span>{/each}
    </p>
  {/if}
  {#if why}<p class="pp why">{why}</p>{/if}
  {#if conflict}
    <div class="inf bad" role="alert">
      <Ico name="warn" size={19} />
      <div>
        {t('Modifiée ailleurs · ce que vous avez écrit n’est pas enregistré')}
        <span class="two"><button type="button" class="bt sm tap" onclick={() => void keepMine()}>{t('Garder ma version')}</button><button type="button" class="bt sm tap" onclick={() => void takeTheirs()}>{t('Prendre l’autre version')}</button></span>
      </div>
    </div>
  {:else if unsaved !== null}
    <div class="inf bad" role="alert">
      <Ico name="warn" size={19} />
      <div>{t('Pas enregistrée')}{' · '}{unsaved}<span class="two"><button type="button" class="bt sm tap" onclick={() => void saver.save()}>{t('Réessayer')}</button></span></div>
    </div>
  {:else if full !== null}
    <div class="inf" role="status"><Ico name="info" size={19} /><div>{t('Note presque pleine : {n} % de la taille maximale (1 Mo).', { n: full })}</div></div>
  {/if}
  <div class="text">
    <NoteEditor
      bind:this={editor}
      value={initialBody}
      label={t('Texte de la note')}
      placeholder={t('Écrivez ici…')}
      onchange={() => {
        saver.typed();
        moved();
      }}
      onblur={() => left('body')}
      onview={(v) => {
        view = v;
        // What CodeMirror lets the text scroll in, and is a stop for a screen reader, with nothing to say. Here the whole page scrolls.
        v?.scrollDOM.removeAttribute('tabindex');
      }}
      onselection={moved}
      {references}
      {attachments}
      {extracts}
      {files}
      {awaited}
      extensions={[margins, prose, caretTouched, places.extension, listsStayDrawn.of(true)]}
      onAttachFile={() => fileInput?.click()}
    />
  </div>
  <p class="adding" aria-live="polite">{#if adding.length}<span>{addingWords}</span>{/if}</p>
  <input bind:this={photoInput} type="file" accept="image/*" multiple hidden onchange={picked} data-pick="photo" />
  <input bind:this={cameraInput} type="file" accept="image/*" capture="environment" hidden onchange={picked} oncancel={() => awaitPhoto(key, null)} data-pick="camera" />
  <input bind:this={fileInput} type="file" multiple hidden onchange={picked} data-pick="file" />
  {#if writing}
    <div use:strip>
      <FormatStrip
        {view}
        {here}
        canTag={memo !== null}
        onphoto={() => void photo()}
        onfile={() => fileInput?.click()}
        ontags={() => memo && (sheets.tags = { of: 'note', id: String(memo.id), tags: memo.tags })}
      />
    </div>
  {/if}
{/if}

<style>
  .title { display: block; width: calc(100% - 2 * var(--side)); --more: calc((var(--touch) - 3.3rem) / 2); position: relative; z-index: 1; margin: calc(4px - max(0px, var(--more))) var(--side) calc(-1 * max(0px, var(--more))); padding: max(0px, var(--more)) 0; border: 0; outline: none; resize: none; overflow: hidden; background: none; color: var(--text); font: 700 2.7rem / 1.22 var(--font-display); letter-spacing: -0.02em; }
  :global(.android) .title { font-weight: 600; letter-spacing: -0.01em; }
  /* A box as large as in the lists; the whole left of its line ticks it. */
  .text :global(.cm-line:has(.cm-task)) { padding: 0.6rem 0 0.6rem 34px !important; text-indent: -34px; }
  .text :global(.cm-task) { appearance: none; position: relative; display: inline-block; text-indent: 0; width: 23px; height: 23px; margin: -3px 7px 0 0; border: 1.6px solid var(--text-3); border-radius: 7px; background: var(--surface); }
  .text :global(.cm-task::before) { content: ''; position: absolute; inset: -9px -9px -9px -21px; }
  .text :global(.cm-task:checked) { background: var(--accent); border-color: var(--accent); }
  .text :global(.cm-task:checked::after) { content: ''; position: absolute; left: 6.7px; top: 2.6px; width: 6px; height: 11px; border: solid var(--accent-ink); border-width: 0 2.4px 2.4px 0; transform: rotate(45deg); }
  .text :global(.cm-task-done) { color: var(--text-2); text-decoration: line-through; }
  /* As wide as the page, whatever it holds: the long name of a file made the note slide sideways. */
  .text :global(.cm-content) { min-width: 0; }
  .text :global(.cm-file-caption) { margin: 0 -8px -8px 0; font-size: 1.3rem; }
  .text :global(.cm-file-caption:not(:has(.cm-file-btn))) { margin: 6px 0 0; }
  .text :global(.cm-file-actions) { gap: 0; }
  .text :global(.cm-file-btn) { width: var(--touch); height: var(--touch); }
  .text :global(.cm-file-btn-icon) { width: 18px; height: 18px; }
  .text :global(.cm-file-none) { font-size: 1.4rem; }
  /* A chip longer than the line, with a large text. */
  .text :global(.cm-ref) { flex-wrap: wrap; overflow-wrap: anywhere; }
  .chips { display: flex; flex-wrap: wrap; gap: 7px; margin: 8px var(--side) 0; }
  .why { margin-top: 8px; font-size: 1.4rem; }
  /* Above the bar of the keyboard, whatever part of the note is on screen; it moves nothing of it. */
  .adding { position: sticky; bottom: calc(var(--tabs-h) + var(--safe-b) + var(--above-tabs) + 13px); z-index: 2; height: 0; margin: 0; display: grid; align-content: end; justify-content: center; pointer-events: none; }
  :global(.kb) .adding { bottom: 60px; }
  .adding span { padding: 6px 14px; border: 1px solid var(--line); border-radius: 99px; background: var(--surface); color: var(--text-2); font-size: 1.4rem; animation: said 0.2s 0.3s both; }
  @keyframes said { from { opacity: 0; } to { opacity: 1; } }
  .two { display: flex; flex-wrap: wrap; gap: 14px 8px; margin-top: 10px; }
  .bad { background: var(--warn-soft); }
  .text { --note-pad-x: var(--side); margin-top: 6px; }
  /* The page scrolls, not the editor: its title goes up with the text, as on paper. */
  .text :global(.note-editor) { display: block; outline: none !important; }
  .text :global(.cm-editor) { height: auto !important; background: none !important; }
  .text :global(.cm-scroller) { overflow: visible !important; line-height: 1.5 !important; }
  .text :global(.cm-content) { min-height: 46vh; padding-top: 10px !important; }
  /* Android shows a field again at each touch, and brings whole into what the keyboard leaves one that could fit there: the page went up
     and came back. Of a higher one it looks at the caret only. Nothing is laid out under the text: no line moves. */
  :global(.android) .text :global(.cm-content:focus) { min-height: calc(var(--view-h, 100vh) + 1px); }
</style>
