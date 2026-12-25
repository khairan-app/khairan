// The project page's tabs and the `?tab=` values that open them (#1295). The nine former tabs keep
// their address: each opens the tab that holds them, at their section.
import { tk } from '../../lib/i18n.svelte';

export const TABS = [
  { id: 'overview', label: tk('Vue d’ensemble') },
  { id: 'meetings', label: tk('Réunions') },
  { id: 'notes', label: tk('Notes et extraits') },
  { id: 'actions', label: tk('Actions et décisions') },
  { id: 'context', label: tk('Contexte et réglages') },
] as const;

export type Tab = (typeof TABS)[number]['id'];

const FORMER: Record<string, Tab> = { status: 'overview', reports: 'meetings', extracts: 'notes', decisions: 'actions', settings: 'context' };

/** The tab an address opens: the overview for none or an unknown one. */
export function tabOf(query: string | undefined): Tab {
  const own = TABS.find((x) => x.id === query);
  return own?.id ?? (query && Object.hasOwn(FORMER, query) ? FORMER[query] : 'overview');
}

/** The sections that come second in their tab: the page scrolls to them. */
export const LOWER_SECTIONS = ['extracts', 'decisions', 'settings'];
