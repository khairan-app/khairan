// The backend of the example meeting's page: it answers the reads about the example from its
// content and refuses every other command about it, so that none ever reaches the core.
import { i18n, t } from '../i18n.svelte';
import { exampleMeeting } from './content';
import { EXAMPLE_ID } from './id';

/** Whether the arguments name the example: its id, or one of its items (their ids are negative). */
function aboutExample(value: unknown, key = ''): boolean {
  if (value === EXAMPLE_ID) return true;
  if (typeof value === 'number') return value < 0 && /^ids?$|Ids?$/.test(key);
  if (Array.isArray(value)) return value.some((v) => aboutExample(v, key));
  return !!value && typeof value === 'object' && Object.entries(value).some(([k, v]) => aboutExample(v, k));
}

/** `undefined`: not about the example, for the backend to answer. */
export function servedByPage(cmd: string, args?: Record<string, unknown>): Promise<unknown> | undefined {
  if (!aboutExample(args)) return undefined;
  const { detail, segments } = exampleMeeting(i18n.lang, new Date());
  const reads: Record<string, () => unknown> = {
    get_meeting: () => detail,
    get_transcript: () => segments,
    get_meeting_audio: () => null,
    get_meeting_context: () => ({ meeting_id: EXAMPLE_ID, text: '', template: null, files: [] }),
    list_chapters: () => [],
    list_extracts: () => [],
    list_extract_suggestions: () => [],
    list_backlinks: () => ({ items: [], next: null, total: 0 }),
  };
  return Object.hasOwn(reads, cmd)
    ? Promise.resolve(reads[cmd]())
    : Promise.reject(t('Exemple : rien n’est enregistré ni envoyé.'));
}
