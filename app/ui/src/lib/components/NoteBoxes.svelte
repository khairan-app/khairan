<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, onEvent } from '../api';
  import { i18n, t, tn } from '../i18n.svelte';
  import { memoListLabel } from '../memos';
  import { boxChange, boxError, onNoteBoxUndone } from '../noteBoxUndo';
  import { href } from '../router.svelte';
  import { refocusList, toastError } from '../ui.svelte';
  import type { MemosChanged, NoteBox, NoteBoxFilter, NoteBoxes, NoteBoxesPage } from '../types';
  import Icon from './Icon.svelte';

  /** The checkboxes written in notes, by note, in « Décisions & actions » (#1324). */
  let {
    status,
    projectId,
    fallback,
    found = $bindable(null),
  }: {
    status: 'open' | 'done' | 'all';
    projectId: number | null;
    /** Where the focus goes when the last box leaves the list. */
    fallback?: HTMLElement;
    /** Whether there is a box; `null` until read. */
    found?: boolean | null;
  } = $props();

  const PAGE = 20;
  const MOST = 200;
  /** Changes of notes that come together (an import, a sync) are read once. */
  const GROUP_MS = 500;

  let notes = $state<NoteBoxes[]>([]);
  let next = $state<NoteBoxesPage['next']>(null);
  let leftOut = $state(false);
  let announcement = $state('');
  let container: HTMLElement | undefined = $state();

  // Only the answer to the last request is shown.
  let seq = 0;
  let reading = false;
  let latest = Promise.resolve();
  /**
   * The notes shown since the filters were chosen, in their order: a tick changes its note, which
   * must not move under the pointer. The most recently changed first is the order of the first read.
   */
  let order: number[] = [];

  const filter = (): NoteBoxFilter => ({
    ...(status === 'all' ? {} : { status }),
    ...(projectId === null ? {} : { projectId }),
  });

  /** Reads the list again; resolves once the latest read asked for is shown. */
  const load = () => (latest = read());

  async function read(): Promise<void> {
    const my = ++seq;
    reading = true;
    try {
      const shown = notes.filter((n) => order.includes(n.id));
      // Room for the notes new since, above those shown.
      let page = await api.listNoteBoxes({ ...filter(), limit: shown.length ? Math.min(shown.length + PAGE, MOST) : PAGE });
      if (my !== seq) return latest;
      // A shown note pushed past that room stays shown.
      const ids = new Set(page.notes?.map((n) => n.id));
      if (page.next && shown.some((n) => !ids.has(n.id))) {
        page = await api.listNoteBoxes({ ...filter(), limit: MOST });
        if (my !== seq) return latest;
      }
      arrange(page);
    } catch (e) {
      if (my === seq) toastError(e);
    }
    if (my === seq) reading = false;
  }

  function arrange(page: NoteBoxesPage) {
    const read = page.notes ?? [];
    const known = new Set(order);
    // What comes after the last note shown is the next page: not brought under the pointer.
    let end = read.length;
    if (order.length) {
      const lastShown = read.map((n) => known.has(n.id)).lastIndexOf(true);
      end = lastShown < 0 ? Math.min(read.length, PAGE) : lastShown + 1;
    }
    const kept = read.slice(0, end);
    const fresh = kept.filter((n) => !known.has(n.id)).map((n) => n.id);
    order = kept.some((n) => known.has(n.id)) ? [...fresh, ...order] : [...order, ...fresh];
    const byId = new Map(kept.map((n) => [n.id, n]));
    notes = order.flatMap((id) => byId.get(id) ?? []);
    const last = kept.at(-1);
    next = last && (end < read.length || page.next) ? { updated_at: last.updated_at, id: last.id } : null;
    leftOut = !!page.confidential_left_out;
    found = notes.length > 0;
  }

  async function more() {
    const my = ++seq;
    reading = true;
    try {
      const page = await api.listNoteBoxes({ ...filter(), limit: PAGE, after: next! });
      if (my !== seq) return;
      const shown = new Set(notes.map((n) => n.id));
      const added = page.notes.filter((n) => !shown.has(n.id));
      order = [...order, ...added.map((n) => n.id).filter((id) => !order.includes(id))];
      notes = [...notes, ...added];
      next = page.next;
    } catch (e) {
      toastError(e);
    }
    if (my === seq) reading = false;
  }

  $effect(() => {
    void [status, projectId];
    order = [];
    untrack(() => void load());
  });

  /** The writes of this screen, so that their own events do not read the list again. */
  const writes = new Set<number>();
  let timer: ReturnType<typeof setTimeout> | undefined;
  function changed() {
    timer ??= setTimeout(() => {
      timer = undefined;
      void load();
    }, GROUP_MS);
  }
  onMount(() => {
    const offs = [
      onEvent('steno://memos', (e: MemosChanged) => {
        if (e.write_id === null || !writes.has(e.write_id)) changed();
      }),
      // An action added or removed changes which items only cite one.
      onEvent('steno://meetings', changed),
      onNoteBoxUndone(async (key) => {
        await load();
        await refocusList(container, `input[data-box="${key}"]`, 0, fallback);
      }),
    ];
    return () => {
      clearTimeout(timer);
      offs.forEach((off) => off());
    };
  });

  async function announce(message: string) {
    announcement = '';
    await Promise.resolve();
    announcement = message;
  }

  // The ticks of one note run one after the other, each on the revision the last one gave.
  const queues = new Map<number, Promise<unknown>>();
  const revisions = new Map<number, number>();

  function toggle(note: NoteBoxes, box: NoteBox, input: HTMLInputElement) {
    const done = input.checked;
    const offerUndo = boxChange({ id: note.id, line: box.line, text: box.text }, done);
    const following = notes.slice(notes.findIndex((n) => n.id === note.id) + 1).map((n) => n.id);
    const write = async () => {
      const writeId = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
      writes.add(writeId);
      const revision = Math.max(note.revision, revisions.get(note.id) ?? 0);
      try {
        const saved = await api.tickNoteBox(note.id, { revision, line: box.line, text: box.text, done, writeId });
        revisions.set(note.id, saved.revision);
      } catch (e) {
        input.checked = box.done;
        boxError(e);
        revisions.delete(note.id);
        await load();
        return;
      }
      box.done = done;
      // A list being read may have been read before this write.
      if (reading) void load();
      if (done || status === 'done') {
        announcement = '';
        offerUndo();
      } else void announce(t('Case décochée.'));
      if (status === 'all') return;
      // The row leaves the filtered list shortly after: the focus goes on to the next box.
      setTimeout(async () => {
        await load();
        await refocusList(container, `input[data-box="${nextBox(note.id, box.line, following)}"]`, 0, fallback);
      }, 600);
    };
    queues.set(note.id, (queues.get(note.id) ?? Promise.resolve()).then(write));
  }

  /**
   * Where the focus goes after a tick: the next box of the same note, else the first of a note
   * that followed, else the last box left (`undefined` without one).
   */
  function nextBox(id: number, line: number, following: number[]): string | undefined {
    const same = notes.find((n) => n.id === id)?.boxes.find((b) => b.line > line);
    if (same) return `${id}:${same.line}`;
    const after = following.map((f) => notes.find((n) => n.id === f)).find((n) => n !== undefined);
    const note = after ?? notes.at(-1);
    const box = after ? note?.boxes[0] : note?.boxes.at(-1);
    return note && box ? `${note.id}:${box.line}` : undefined;
  }

  const noteLabel = (n: NoteBoxes) => memoListLabel({ ...n, confidential: false }, i18n.lang);
</script>

<p class="sr-only" role="status">{announcement}</p>
{#if notes.length}
  <section class="boxes" aria-labelledby="note-boxes-h">
    <h2 id="note-boxes-h" tabindex="-1">{t('À cocher dans vos notes')}</h2>
    <div class="card" bind:this={container}>
      {#each notes as n (n.id)}
        <div class="note">
          <h3><a href={href(`/notes/${n.id}`)}><Icon name="notes" size={13} />{noteLabel(n)}</a></h3>
          <ul>
            {#each n.boxes as b (b.line)}
              <li class:done={b.done}>
                <input class="tick" type="checkbox" data-box="{n.id}:{b.line}" checked={b.done}
                  onchange={(e) => toggle(n, b, e.currentTarget)} aria-label={t('Fait : {text}', { text: b.text })} />
                <a class="txt" href={href(`/notes/${n.id}?find=${encodeURIComponent(b.find)}`)}>{b.text}</a>
              </li>
            {/each}
          </ul>
          {#if n.more}
            <a class="others small" href={href(`/notes/${n.id}`)}>{tn(n.more, 'Voir l’autre dans la note', 'Voir les {n} autres dans la note')}</a>
          {/if}
        </div>
      {/each}
    </div>
    {#if next}<button class="btn sm" onclick={more}>{t('Afficher plus')}</button>{/if}
  </section>
{/if}
{#if leftOut}<p class="left-out small faint">{t('Les cases de vos notes confidentielles n’apparaissent pas ici.')}</p>{/if}

<style>
  .boxes { margin-top: 24px; }
  h2 { font-size: var(--fs-body); font-weight: 600; margin: 0 0 8px; }
  .card { background: var(--surface); border: 1px solid var(--line); border-radius: var(--radius-lg); box-shadow: var(--shadow-sm); }
  .note { padding: 12px 16px; border-top: 1px solid var(--line); }
  .note:first-child { border-top: 0; }
  h3 { font-size: var(--fs-body); font-weight: 600; margin: 0 0 4px; overflow-wrap: anywhere; }
  h3 a { display: inline-flex; align-items: center; gap: 6px; min-height: 24px; color: var(--text-2); text-decoration: none; }
  h3 a :global(.icon) { color: var(--text-3); flex: none; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: flex-start; gap: 14px; padding: 3px 0; }
  li input { margin-top: 3px; }
  .txt { flex: 1; min-width: 0; min-height: 24px; font-size: var(--fs-body); line-height: 1.6; color: inherit; text-decoration: none; overflow-wrap: anywhere; }
  li.done .txt { color: var(--text-3); text-decoration: line-through; text-decoration-color: var(--line-strong); }
  h3 a:hover, .txt:hover, .others:hover { color: var(--accent-text); }
  .others { display: inline-block; min-height: 24px; line-height: 24px; margin-left: 32px; color: var(--text-2); }
  .boxes > .btn { margin-top: 10px; }
  .left-out { margin: 10px 0 0; }
</style>
