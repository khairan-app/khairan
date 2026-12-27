// The results of a search as the phone lists them: one line for a meeting or a note, with its best
// passage, and the actions, which the core's search leaves out.
import { cleanSnippet } from '../lib/format';
import { t } from '../lib/i18n.svelte';
import { memoHitLabel } from '../lib/memos';
import type { Action, SearchHit } from '../lib/types';
import { time } from './numbers';

export type Result = { key: string; title: string; at: string; text: string; hit: SearchHit };

/** « 14:12 : « On garde l’export en CSV. » », « Compte rendu : l’export attend. » Nothing for a title, which is shown already. */
export function passage(h: SearchHit): string {
  const text = cleanSnippet(h.snippet);
  switch (h.kind) {
    case 'title':
      return '';
    case 'segment':
      return h.ts ? t('{time} : « {text} »', { time: time(h.ts), text }) : t('« {text} »', { text });
    case 'report':
      return t('Compte rendu : {text}', { text });
    case 'note':
      return t('Mes notes : {text}', { text });
    case 'extract':
      return t('Extrait : {text}', { text });
    case 'memo_file':
      return `${h.file_name ?? t('Fichier joint')} : ${text}`;
    default:
      return text;
  }
}

/** One line for each meeting or note, in the order of their best passage. */
export function resultsOf(hits: readonly SearchHit[], lang: 'fr' | 'en'): { meetings: Result[]; notes: Result[] } {
  const meetings = new Map<string, Result>();
  const notes = new Map<string, Result>();
  for (const hit of hits) {
    const isNote = hit.kind === 'memo' || hit.kind === 'memo_file';
    const key = isNote ? String(hit.memo_id) : hit.meeting_id;
    const into = isNote ? notes : meetings;
    // One found by its title keeps its place: what was said there is only shown under it.
    if (into.get(key)?.text) continue;
    into.set(key, { key, title: isNote ? memoHitLabel(hit, lang) : hit.title?.trim() || t('Réunion sans titre'), at: hit.started_at, text: passage(hit), hit });
  }
  return { meetings: [...meetings.values()], notes: [...notes.values()] };
}

const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
/** The actions that hold every word, at the start of one of theirs, as the core's search does. */
export function actionsWith(actions: readonly Action[], query: string): Action[] {
  const words = fold(query).split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  if (!words.length) return [];
  return actions.filter((a) => {
    const text = ` ${fold(a.text).replace(/[^\p{L}\p{N}]+/gu, ' ')}`;
    return words.every((w) => text.includes(` ${w}`));
  });
}
