// What a notification or a widget opens once touched, on the phone or on a wrist. It starts nothing: « Avant » is shown
// before a meeting, and only its button records, here or on the watch (`start`).
import { tick } from 'svelte';
import { api } from '../lib/api';
import { t } from '../lib/i18n.svelte';
import type { Meeting, UpcomingEvent } from '../lib/types';
import { toast } from '../lib/ui.svelte';
import { elsewhere, listening } from './listening.svelte';
import { askedElsewhere, asTouched, onOpened, takeOpened, type Opened } from './native';
import { closeLayers, nav, onTop, push, switchTab, topEntry, type Tab } from './nav.svelte';
import { refreshCalendar, showCalendar } from './phoneCalendar.svelte';
import { rec, showPart, startRecording } from './recording.svelte';
import { isSecretProject } from './secret.svelte';
import { sheets } from './sheets.svelte';

/** « Réponse prête »: the question, then its meeting, on this phone or `there`, on a computer. */
const ANSWER = /^answer:([^:]+):(there:)?(.+)$/;
/** The question and its answer, on the page of the meeting, or of the recording when that meeting is `live`; on a screen of its own for a
 * meeting that is on a computer only. */
export async function showAnswer(meeting: string, question: string, live = rec.meeting?.id): Promise<void> {
  closeLayers();
  if (live === meeting) {
    showPart('ask');
    rec.open = true;
    return;
  }
  const there = elsewhere(meeting);
  if (there && !there.here) return void (listening.open = meeting);
  await tick();
  onTop();
  push({ kind: 'meeting', id: meeting, question });
}
/** The meeting that a computer had when it answered may be here since, or gone with what was asked about it. */
async function showThere(meeting: string, question: string): Promise<void> {
  const q = (await askedElsewhere(meeting)).find((x) => x.id === question);
  if (q?.meeting_id) return showAnswer(q.meeting_id, question);
  closeLayers();
  if (q) return void (listening.open = meeting);
  await list('today');
  toast(t('Cette réponse n’est plus sur ce téléphone.'));
}

async function show(): Promise<void> {
  const touched = await takeOpened();
  if (!touched) return;
  const live = (await api.liveState()).meeting;
  const [, question, there, asked] = ANSWER.exec(touched.id ?? '') ?? [];
  if (asked) return there ? showThere(asked, question) : showAnswer(asked, question, live?.id);
  if (live && (['recording', 'before', 'start'].includes(touched.open) || (touched.open === 'meeting' && live.id === bare(touched.id)))) {
    if (rec.open) return;
    closeLayers();
    rec.open = true;
    return;
  }
  // What is open above the page is about something else. The page itself stays under the new one, with what is typed in it.
  closeLayers();
  await tick();
  onTop();
  await open(touched);
}

async function open({ open, id }: Opened): Promise<void> {
  switch (open) {
    case 'before':
      sheets.record = (id && (await known(id))) || {};
      return;
    // The user touched « Démarrer » on their watch, with the microphone of this phone, whose screen shows Khairan.
    case 'start': {
      const what = (id && (await known(id))) || {};
      const { meeting, event }: { meeting?: Meeting; event?: UpcomingEvent } = what;
      const project = meeting?.project_id ?? null;
      const title = event?.title || meeting?.title || '';
      const done = await startRecording({ meeting, event, title, project, confidential: !!meeting?.confidential || isSecretProject(project) });
      if (done !== 'started') sheets.record = what;
      return;
    }
    case 'meeting': {
      const named = id && /^(event|secret):/.test(id) ? await known(id) : null;
      const meeting = named ? named.meeting?.id : id && !/^(event|secret):/.test(id) ? bare(id) : undefined;
      return meeting ? push({ kind: 'meeting', id: meeting }) : list('today');
    }
    case 'note':
      return id && /^\d+$/.test(id) ? push({ kind: 'note', id: Number(id) }) : list('notes');
    case 'new': {
      // Touched twice: the new note is still empty.
      const top = topEntry()?.page;
      if (top?.kind === 'note' && top.id === null) return asTouched(() => document.querySelector<HTMLElement>('.cm-content')?.focus());
      return push({ kind: 'note', id: null, start: 'write' });
    }
    case 'list':
    case 'photo':
      return push({ kind: 'note', id: null, start: open });
    case 'notes':
    case 'actions':
      return list(open);
    case 'calendar':
      await list('today');
      await refreshCalendar();
      return showCalendar();
    default:
      // The recording is over since.
      return list('today');
  }
}

/** The list of a tab, above the pages it had open. */
async function list(tab: Tab): Promise<void> {
  if (nav.tab !== tab) await switchTab(tab);
  await switchTab(tab);
}

const bare = (id: string | null) => id?.replace(/^meeting:/, '');

/** The touch may have started the app, which has not read the calendar yet. */
async function known(id: string) {
  const now = await find(id);
  if (now) return now;
  await refreshCalendar();
  return find(id);
}

/** A planned meeting, or a line of the calendar, which may have been planned since. A confidential one is only named by its hour. */
async function find(key: string) {
  const { planned, events } = await api.upcoming(8);
  const at = /^secret:(\d+)$/.exec(key)?.[1];
  const then = (iso: string) => Date.parse(iso) === Number(at) * 1000;
  const id = bare(key)?.replace(/^event:/, '');
  const event = events.find((e) => (at ? then(e.start) : e.id === id));
  const meeting = (at ? planned.find((m) => m.confidential && then(m.started_at)) : undefined) ?? planned.find((m) => m.id === (event?.meeting_id ?? id));
  return meeting ? { meeting } : event ? { event } : null;
}

/** Opens what was touched before the page was there, then what is touched later. */
export function followTouched(): () => void {
  const look = () => void show().catch(() => {});
  look();
  return onOpened(look);
}
