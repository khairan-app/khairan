// What a meeting route opens. The page is one document with sections and a transcript panel; the
// `?tab=` values written before it (by the core, Tauri, Search, the tray, sources…) keep working.

export type MeetingSection = 'notes' | 'report' | 'extracts' | 'requests';
export type MeetingTarget = { panel: boolean; section: MeetingSection | null };

const SECTIONS: Record<string, MeetingSection> = { notes: 'notes', report: 'report', requests: 'requests' };

/**
 * What a meeting route opens: `tab=transcript` opens the transcript panel (its `segment` and
 * `sources` or `at` are read by the panel), `tab=report`, `notes` or `requests` scroll the document to that
 * section (as does `focus=notes`, written for a meeting that was still planned), and anything else
 * opens the document at the top.
 */
export function meetingTarget(query: Record<string, string>): MeetingTarget {
  const tab = query.tab ?? '';
  if (tab === 'transcript') return { panel: true, section: null };
  if (!tab && query.focus === 'notes') return { panel: false, section: 'notes' };
  return { panel: false, section: Object.hasOwn(SECTIONS, tab) ? SECTIONS[tab] : null };
}
