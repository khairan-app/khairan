// Regroupements et prédicats purs utilisés par les listes (réunions, recherche, actions).

import { dayLabel, isoDate } from './format';
import { tk } from './i18n.svelte';
import type { Action, ActionCheck, MeetingSummary, SearchHit } from './types';

/** Regroupe des réunions (déjà triées) par jour : « Aujourd'hui », « Hier », « Lundi 24 novembre »… */
export function groupByDay(list: MeetingSummary[]): { day: string; items: MeetingSummary[] }[] {
  const out: { day: string; items: MeetingSummary[] }[] = [];
  for (const m of list) {
    const day = dayLabel(m.started_at);
    const last = out.at(-1);
    if (last && last.day === day) last.items.push(m);
    else out.push({ day, items: [m] });
  }
  return out;
}

/**
 * Sort order of meetings by start, oldest first, comparing instants: a time keeps the offset of
 * the place and season it was written in (`09:00+01:00` is before `08:30-05:00`).
 */
export function byStart(a: Pick<MeetingSummary, 'started_at'>, b: Pick<MeetingSummary, 'started_at'>): number {
  const d = Date.parse(a.started_at) - Date.parse(b.started_at);
  return Number.isNaN(d) ? a.started_at.localeCompare(b.started_at) : d;
}

/** `meeting`: the hits of one meeting, none when only its title was found; `memo`: every hit on a note outside meetings (`id` is then `memos`). */
export type HitGroup = { kind: 'meeting' | 'memo'; id: string; title: string | null; started_at: string; hits: SearchHit[] };

/** Groups search results by meeting, in arrival order; the hits on notes (#1081) share one group. */
export function groupHits(hits: SearchHit[]): HitGroup[] {
  const map = new Map<string, HitGroup>();
  for (const h of hits) {
    const kind = h.kind === 'memo' || h.kind === 'memo_file' ? 'memo' : 'meeting';
    const key = kind === 'memo' ? 'memos' : h.meeting_id;
    let g = map.get(key);
    if (!g) map.set(key, (g = { kind, id: key, title: kind === 'memo' ? null : h.title, started_at: h.started_at, hits: [] }));
    if (h.kind !== 'title') g.hits.push(h);
  }
  return [...map.values()];
}

/**
 * Where a hit leads. A title opens the meeting, a report excerpt the report, a meeting note the notes; a sentence
 * opens the transcript at that sentence, an extract at its first one; a note opens the note.
 */
export function hitPath(h: SearchHit, find?: string): string {
  if (h.kind === 'memo' || h.kind === 'memo_file') {
    const q = find?.trim();
    return q && h.kind === 'memo' ? `/notes/${h.memo_id}?find=${encodeURIComponent(q)}` : `/notes/${h.memo_id}`;
  }
  if (h.kind === 'title') return `/meetings/${h.meeting_id}`;
  if (h.kind === 'report') return `/meetings/${h.meeting_id}?tab=report`;
  if (h.kind === 'note') return `/meetings/${h.meeting_id}?tab=notes`;
  return `/meetings/${h.meeting_id}?tab=transcript${h.segment_id != null ? `&segment=${h.segment_id}` : ''}`;
}

/**
 * Earliest and latest meeting among search results (`null`: none). The groups come in relevance
 * order, not by date, so neither the first nor the last one is an end of the range. Compares
 * instants: two meetings can carry different UTC offsets (daylight saving time).
 */
export function dateRange(groups: Pick<HitGroup, 'started_at'>[]): { from: string; to: string } | null {
  if (!groups.length) return null;
  const at = (iso: string) => {
    const t = Date.parse(iso);
    return Number.isNaN(t) ? 0 : t;
  };
  let from = groups[0].started_at;
  let to = from;
  for (const g of groups) {
    if (at(g.started_at) < at(from)) from = g.started_at;
    if (at(g.started_at) > at(to)) to = g.started_at;
  }
  return { from, to };
}

/** Most hits the core returns for each kind (sentences, notes, summaries) of a search (`search`, docs/contracts.md). */
export const SEARCH_LIMIT = 100;

/** A kind of hit reached [SEARCH_LIMIT]: the less relevant ones were left out. */
export function searchCapped(hits: Pick<SearchHit, 'kind'>[], limit = SEARCH_LIMIT): boolean {
  const counts = new Map<SearchHit['kind'], number>();
  for (const h of hits) counts.set(h.kind, (counts.get(h.kind) ?? 0) + 1);
  return [...counts.values()].some((n) => n >= limit);
}

/** Action ouverte dont l'échéance (date ISO) est passée. Une échéance libre (« vendredi ») n'est jamais en retard. */
export function isOverdue(a: Pick<Action, 'status' | 'due'>, today: Date = new Date()): boolean {
  return a.status === 'open' && !!a.due && /^\d{4}-\d{2}-\d{2}/.test(a.due) && a.due.slice(0, 10) < isoDate(today);
}

/** A copy of `actions` with the overdue ones first; each group keeps its order. */
export function overdueFirst<T extends Pick<Action, 'status' | 'due'>>(actions: readonly T[], today: Date = new Date()): T[] {
  return [...actions].sort((a, b) => Number(isOverdue(b, today)) - Number(isOverdue(a, today)));
}

/**
 * Insère une phrase à sa place chronologique (début `t0`) : les deux canaux arrivent avec un
 * décalage, une longue phrase du micro après les réponses courtes de l'appel. Renvoie l'indice.
 */
export function insertChrono<T extends { t0: number | null }>(list: T[], item: T): number {
  if (item.t0 == null) {
    list.push(item);
    return list.length - 1;
  }
  let i = list.length;
  while (i > 0) {
    const prev = list[i - 1].t0;
    if (prev == null || prev <= item.t0) break;
    i--;
  }
  list.splice(i, 0, item);
  return i;
}

/** Replaces the item of `list` with the same id as `item`, or appends it; true when appended. */
export function upsertById<T extends { id: number }>(list: T[], item: T): boolean {
  const i = list.findIndex((x) => x.id === item.id);
  if (i < 0) list.push(item);
  else list[i] = item;
  return i < 0;
}

/** What the agent's check of an action found, in the French source text. */
export const CHECK_LABEL: Record<ActionCheck['status'], string> = {
  done: tk('Semble faite'),
  in_progress: tk('En cours'),
  not_started: tk('Pas commencée'),
  unknown: tk('Rien trouvé'),
};
