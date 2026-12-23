// Opens the meeting page's transcript panel from the page itself (its toggle, a note's time, a
// summary source, an extract), in a new history entry so that Back closes it. Routes written
// elsewhere (the core, Tauri, Search, the tray, other pages) keep opening it by a plain link.
import { meetingTarget } from './meetingTarget';
import { navigate, parseHash, router, setQuery } from './router.svelte';

/**
 * How the open panel was opened: `byPage` when from the page (not by a deep link), so that it takes
 * the focus; `opener`, the control that opened it, which gets the focus back when the panel closes.
 * The meeting page reads it when the panel mounts and resets it when the panel closes.
 */
export const transcriptOpening = $state<{ byPage: boolean; opener: HTMLElement | null }>({ byPage: false, opener: null });

/**
 * Opens the transcript panel of the meeting shown, at `extra` (`segment`, `sources`, `at`…), in a
 * new history entry. On a section route (`?tab=report`, `?request=…`), that entry first loses its
 * section, or Back would land on it again and scroll the document back to the section.
 */
export function openTranscript(extra: Record<string, string> = {}, opener: HTMLElement | null = null): void {
  const query = router.route.query;
  if (meetingTarget(query).section || query.request) setQuery({ tab: null, request: null, focus: null });
  const { request: _r, segment: _s, sources: _o, at: _a, ...rest } = router.route.query;
  transcriptOpening.byPage = true;
  transcriptOpening.opener = opener;
  navigate(`${router.route.path}?${new URLSearchParams({ ...rest, tab: 'transcript', ...extra })}`);
}

/** The panel's `extra` when `to` (a route, or a link's `#…`) is the transcript of the meeting shown. */
function transcriptHere(to: string): Record<string, string> | null {
  const target = parseHash(to.startsWith('#') ? to : '#' + (to.startsWith('/') ? to : '/' + to));
  if (target.path !== router.route.path || target.query.tab !== 'transcript') return null;
  const { tab: _t, ...extra } = target.query;
  return extra;
}

/**
 * Goes to `to`, a route to a meeting's transcript (`extractRoute`, `sourceRoute`…): through
 * `openTranscript` when it is the meeting shown, as a plain navigation otherwise.
 */
export function goToTranscript(to: string, opener: HTMLElement | null = null): void {
  const extra = transcriptHere(to);
  if (extra) openTranscript(extra, opener);
  else navigate(to);
}

/**
 * Click handler of a link (`<a href>`) to a meeting's transcript: a plain left click on a link to
 * the meeting shown opens it through `openTranscript`; a middle or modified click, or a link to
 * another meeting, keeps the browser's behaviour.
 */
export function transcriptLinkClick(e: MouseEvent): void {
  if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  const a = e.currentTarget;
  if (!(a instanceof HTMLAnchorElement)) return;
  const extra = transcriptHere(a.getAttribute('href') ?? '');
  if (!extra) return;
  e.preventDefault();
  openTranscript(extra, a);
}
