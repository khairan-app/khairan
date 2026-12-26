// The questions put from this phone to the AI of a linked computer, during a meeting or after it: as the core gives them, by meeting,
// followed for the whole app. The answer may come on any page.
import { SvelteMap, SvelteSet } from 'svelte/reactivity';
import { api, onEvent } from '../lib/api';
import { t } from '../lib/i18n.svelte';
import type { MeetingDetail, Request } from '../lib/types';
import { toast, toastError } from '../lib/ui.svelte';
import { agree } from './aiAgreement';
import { askQuestion, feel } from './native';
import { topEntry } from './nav.svelte';
import { parts, rec } from './recording.svelte';
import { layout } from './room.svelte';
import { sync } from './sync.svelte';
import { showAnswer } from './touched';

/** Characters of a question: the core refuses a longer one. */
export const LONGEST = 2000;

const asked = new SvelteMap<string, readonly Request[]>();
/** What is typed and not asked yet: the page it is typed in comes and goes. */
const drafts = new SvelteMap<string, string>();
/** The meetings with an answer that has just come, and that was not looked at. */
const unseen = new SvelteSet<string>();
let asking = false;

/** On its way, or being answered. */
export const isOpen = (q: Request): boolean => q.status === 'queued' || q.status === 'running';
const hasFailed = (q: Request): boolean => q.status === 'error' || q.status === 'refused';

/** Those to show, in the order they were asked. One that failed goes once it is asked again. */
export function questionsOf(meeting: string): Request[] {
  const all = (asked.get(meeting) ?? []).filter((q) => q.status !== 'cancelled');
  return all.filter((q, i) => !(hasFailed(q) && all.slice(i + 1).some((x) => x.query === q.query)));
}

export const draftOf = (meeting: string): string => drafts.get(meeting) ?? '';
export const setDraft = (meeting: string, text: string): void => void (text ? drafts.set(meeting, text) : drafts.delete(meeting));

export const isUnseen = (meeting: string): boolean => unseen.has(meeting);
export const seen = (meeting: string): void => void unseen.delete(meeting);

/** Each time the core is asked, or speaks, has its number: what was read before it spoke is older. */
let turns = 0;
const toldAt = new Map<string, number>();

/** `just`: it is what has just happened to it, not what was read. */
function put(q: Request, at: number, just = false): void {
  if (!q.meeting_id || (toldAt.get(q.id) ?? 0) > at) return;
  toldAt.set(q.id, at);
  const all = asked.get(q.meeting_id) ?? [];
  const was = all.find((x) => x.id === q.id);
  asked.set(q.meeting_id, was ? all.map((x) => (x === was ? q : x)) : [...all, q]);
  if (!isOpen(q) && q.status !== 'cancelled' && (was ? isOpen(was) : just)) came(q, q.meeting_id);
}

/** The meeting `id`, and the questions put about it. */
export async function readMeeting(id: string): Promise<MeetingDetail> {
  const at = ++turns;
  const detail = await api.getMeeting(id);
  const read = new Set(detail.requests.map((q) => q.id));
  const all = asked.get(id) ?? [];
  if (all.some((q) => !read.has(q.id) && (toldAt.get(q.id) ?? 0) < at)) asked.set(id, all.filter((q) => read.has(q.id) || (toldAt.get(q.id) ?? 0) > at));
  for (const q of detail.requests) put(q, at);
  return detail;
}

/** An answer, or that there is none. The page that has it shows it; the others say so. With the app out of sight, the phone does. */
function came(q: Request, meeting: string): void {
  if (document.visibilityState === 'visible') feel();
  const recorded = rec.meeting?.id === meeting;
  if (recorded && rec.open && (layout.two ? parts.beside : parts.one) === 'ask') return;
  if (recorded) unseen.add(meeting);
  if (document.visibilityState !== 'visible' || (recorded && rec.open)) return;
  const top = topEntry()?.page;
  if (!rec.open && top?.kind === 'meeting' && top.id === meeting) return;
  const action = { label: t('Voir'), run: () => void showAnswer(meeting, q.id) };
  if (hasFailed(q)) toast(t('Question restée sans réponse'), 'err', { action });
  else toast(t('Réponse prête'), 'ok', { action });
}

/** Asks `question` about the meeting, on the user's action. `false`: it was not put, and the reason was said. */
export async function ask(meeting: string, question: string): Promise<boolean> {
  const text = question.trim();
  if (!text || asking) return false;
  asking = true;
  try {
    const name = sync.answerer?.name;
    const message = name && t('L’IA choisie sur « {name} » lira votre question, le texte de cette réunion, les notes que vous y avez prises et, si besoin, vos réunions passées. Ils sont envoyés à l’entreprise qui propose cette IA, sauf si c’est une IA locale. Le son n’est jamais envoyé. Khairan ne vous le demandera qu’une fois.', { name });
    if (!(await agree(message, t('Poser la question')))) return false;
    const at = ++turns;
    put(await askQuestion(meeting, text), at);
    return true;
  } catch (e) {
    toastError(e);
    return false;
  } finally {
    asking = false;
  }
}
export const cancel = (q: Request): Promise<unknown> => api.cancelRequest(q.id).catch(toastError);

/** The sentence a source of an answer names: the last one begun by the second `at`. */
export async function sentenceAt(meeting: string, at: number): Promise<number[]> {
  const said = (await api.getTranscript(meeting, false)).filter((s) => !s.is_echo && !s.private);
  const last = said.filter((s) => Math.floor(s.t0 ?? 0) <= at).at(-1) ?? said[0];
  return last ? [last.id] : [];
}

export function followQuestions(): () => void {
  const off = onEvent('steno://request', (q) => put(q, ++turns, true));
  // The page slept: what it was told meanwhile is lost.
  const shown = () => {
    if (document.visibilityState !== 'visible') return;
    for (const [id, all] of asked) if (all.some(isOpen)) void readMeeting(id).catch(() => {});
  };
  document.addEventListener('visibilitychange', shown);
  return () => {
    off();
    document.removeEventListener('visibilitychange', shown);
  };
}
