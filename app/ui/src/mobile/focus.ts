/** Nothing has the focus, or what has it is going away. */
function lost(): boolean {
  const now = document.activeElement;
  return !now || now === document.body || !!now.closest('[inert]');
}

/** The page the user looks at, the last of them when two are shown (`Mobile.svelte`). */
const inFront = () => [...document.querySelectorAll<HTMLElement>('.pane:not(.off) > [data-page]:not([inert])')].at(-1);

/** Tells a screen reader where the user is: the page has the focus, and its name is said. It can have it for that time only. A page that
 * always could would be a stop of its own before its first line, and would take the focus again at each text that is read in it. */
export function toPage(page: HTMLElement | undefined): void {
  if (!page) return;
  page.tabIndex = -1;
  page.focus({ preventScroll: true });
  if (document.activeElement === page) page.addEventListener('blur', () => page.removeAttribute('tabindex'), { once: true });
  else page.removeAttribute('tabindex');
}

/** Remembers what has the focus, before a layer or a page takes it. The function returned gives it back, unless `when` says no, and to the
 * page shown when what had it has gone, or when nothing had it: an iPhone gives none to what is touched. It leaves it where it is when
 * something else has it by now, as the page that a sheet has opened. In a note, the cursor is where it was too: a text that is given the
 * focus starts again from its first letter. */
export function keepFocus(): (when?: (was: HTMLElement) => boolean) => void {
  const was = document.activeElement;
  const selection = document.getSelection();
  const cursor = was instanceof HTMLElement && was.isContentEditable && selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : null;
  return (when = () => true) => {
    if (!lost()) return;
    if (was instanceof HTMLElement && was.isConnected && when(was)) was.focus({ preventScroll: true });
    if (lost()) return toPage(inFront());
    if (!cursor || !was?.contains(cursor.startContainer)) return;
    selection?.removeAllRanges();
    selection?.addRange(cursor);
  };
}
