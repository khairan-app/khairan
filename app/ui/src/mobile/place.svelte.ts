// The tag the Notes list shows, chosen on the list or in the folders sheet. Its project and its
// folder are in the shared `notesPlace`.
import type { TagCount } from '../lib/types';

export const place = $state<{ tag: string; tags: TagCount[] }>({ tag: '', tags: [] });
