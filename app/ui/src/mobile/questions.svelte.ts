// The questions put from this phone to the AI of a linked computer, during a meeting or after it: as the core gives them, by meeting,
// followed for the whole app. The answer may come on any page. The meeting may be on a computer only: it is then named as the devices
// call it, and what is kept here about it goes with it once it comes.
import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import { api, onEvent } from '../lib/api';
import { t } from '../lib/i18n.svelte';
import type { DeviceSyncStatus, MeetingDetail, Request } from '../lib/types';
import { dismissToast, toast, toastError } from '../lib/ui.svelte';
import { agree } from './aiAgreement.svelte';
import { inSight } from './inSight.svelte';
import { mayAnswer } from './listening.svelte';
import { askedElsewhere, askElsewhere, askQuestion, feel } from './native';
import { rec } from './recording.svelte';
import { onSync } from './sync.svelte';
import { showAnswer } from './touched';

/** Characters of a question: the core refuses a longer one. */
export const LONGEST = 2000;

const asked = new SvelteMap<string, readonly Request[]>();
/** What is typed and not asked yet: the page it is typed in comes and goes. */
const drafts = new SvelteMap<string, string>();
/** The meetings about which an answer has just come, or only that there is none, and that was not looked at. */
const unseen = new SvelteMap<string, 'answer' | 'none'>();
/** The messages on the screen that say so. */
const told = new Map<string, number[]>();
/** The meetings that are on a computer only, by what the devices call them. */
const apart = new Set<string>();
/** Those that came since: their id on this phone. */
const became = new Map<string, string>();
/** What the meeting `id` is called by now. */
const nowOf = (id: string): string => became.get(id) ?? id;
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
/** What has come about it and was not looked at, in words. */
export function newsOf(meeting: string): { text: string; failed: boolean } | null {
  const news = unseen.get(meeting);
  return news ? { text: news === 'answer' ? t('Réponse prête') : t('Question restée sans réponse'), failed: news === 'none' } : null;
}
/** An answer counts more than a question left without one. */
function isNews(meeting: string, news: 'answer' | 'none'): void {
  if (unseen.get(meeting) !== 'answer') unseen.set(meeting, news);
}
/** Its questions are on the screen: nothing says it above them. */
export function seen(meeting: string): void {
  unseen.delete(meeting);
  hush(meeting);
}
function hush(meeting: string): void {
  untrack(() => told.get(meeting)?.forEach(dismissToast));
  told.delete(meeting);
}

/** Each time the core is asked, or speaks, has its number: what was read before it spoke is older. */
let turns = 0;
const toldAt = new Map<string, number>();

/** `just`: it is what has just happened to it, not what was read. */
function put(q: Request, at: number, just = false): void {
  const meeting = q.meeting_id ?? (q.asked_about ? nowOf(q.asked_about) : null);
  if (!meeting || (toldAt.get(q.id) ?? 0) > at) return;
  toldAt.set(q.id, at);
  if (!q.meeting_id && meeting === q.asked_about) apart.add(meeting);
  const all = asked.get(meeting) ?? [];
  const was = all.find((x) => x.id === q.id);
  asked.set(meeting, was ? all.map((x) => (x === was ? q : x)) : [...all, q]);
  if (!isOpen(q) && q.status !== 'cancelled' && (was ? isOpen(was) : just)) came(q, meeting);
}
/** `all` that was asked about `meeting`, read at the turn `at`. */
function took(meeting: string, all: readonly Request[], at: number): void {
  const read = new Set(all.map((q) => q.id));
  const had = asked.get(meeting) ?? [];
  const left = had.filter((q) => read.has(q.id) || (toldAt.get(q.id) ?? 0) > at);
  if (left.length < had.length) asked.set(meeting, left);
  for (const q of all) put(q, at);
}

/** The meeting `id`, and the questions put about it. */
export async function readMeeting(id: string): Promise<MeetingDetail> {
  const at = ++turns;
  const detail = await api.getMeeting(id);
  took(id, detail.requests, at);
  return detail;
}
/** The questions put about a meeting that a computer has. */
export async function readElsewhere(meeting: string): Promise<void> {
  const at = ++turns;
  const all = await askedElsewhere(meeting);
  took(nowOf(meeting), all, at);
}

/** The state of the sync tells which meetings came, and which will not. */
function follow({ elsewhere }: DeviceSyncStatus): void {
  for (const { meeting, here } of elsewhere) {
    if (here) comes(meeting, here);
    else {
      became.delete(meeting);
      apart.add(meeting);
    }
  }
  for (const id of apart) if (!elsewhere.some((m) => m.meeting === id)) forget(id);
}
function comes(from: string, to: string): void {
  if (became.get(from) === to) return;
  became.set(from, to);
  const here = asked.get(to) ?? [];
  const all = (asked.get(from) ?? []).map((q) => here.find((x) => x.id === q.id) ?? q);
  if (all.length) asked.set(to, [...all, ...here.filter((q) => !all.includes(q))]);
  if (!draftOf(to)) setDraft(to, draftOf(from));
  const news = unseen.get(from);
  if (news) isNews(to, news);
  told.set(to, [...(told.get(to) ?? []), ...(told.get(from) ?? [])]);
  told.delete(from);
  forget(from);
}
function forget(meeting: string): void {
  hush(meeting);
  for (const kept of [asked, drafts, unseen, apart]) kept.delete(meeting);
}

/** An answer, or that there is none. The page that has it shows it; the others say so. With the app out of sight, the phone does. */
function came(q: Request, meeting: string): void {
  if (document.visibilityState === 'visible') feel();
  if (inSight() === meeting) return;
  const recorded = rec.meeting?.id === meeting;
  const failed = hasFailed(q);
  if (recorded || apart.has(meeting)) isNews(meeting, failed ? 'none' : 'answer');
  if (document.visibilityState !== 'visible' || (recorded && rec.open)) return;
  const action = { label: t('Voir'), run: () => void showAnswer(nowOf(meeting), q.id) };
  const id = failed ? toast(t('Question restée sans réponse'), 'err', { action }) : toast(t('Réponse prête'), 'ok', { action });
  if (unseen.has(meeting)) told.set(meeting, [...(told.get(meeting) ?? []), id]);
}

/** Asks `question` about the meeting, on the user's action. `false`: it was not put, and the reason was said. */
export async function ask(meeting: string, question: string): Promise<boolean> {
  const text = question.trim();
  if (!text || asking) return false;
  asking = true;
  try {
    const agrees = () => agree('question', t('Poser la question'), mayAnswer(meeting));
    const there = apart.has(nowOf(meeting));
    if (!(await agrees())) return false;
    // It may have come while the user was reading: any of the computers answers then.
    if (there && !apart.has(nowOf(meeting)) && !(await agrees())) return false;
    const now = nowOf(meeting);
    const at = ++turns;
    put(await (apart.has(now) ? askElsewhere : askQuestion)(now, text), at);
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
    for (const [id, all] of asked) if (all.some(isOpen)) void (apart.has(id) ? readElsewhere : readMeeting)(id).catch(() => {});
  };
  document.addEventListener('visibilitychange', shown);
  const offSync = onSync(follow);
  return () => {
    off();
    offSync();
    document.removeEventListener('visibilitychange', shown);
  };
}
