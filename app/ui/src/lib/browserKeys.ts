// The app's window on Windows is a page of Edge's engine, which keeps the ways of a browser: F5 and Ctrl+R load the page
// again, Ctrl+P prints the window, Ctrl+J opens the downloads, and a right click offers to do so. None is Khairan's:
// they do nothing. Its search in the page (Ctrl+F, F3) and its zoom stay, and so does its menu where it has a use.
const KEYS = ['r', 'p', 'j'];
const NOT_WRITTEN = '[type="checkbox"], [type="radio"], [type="range"]';

function onkeydown(e: KeyboardEvent) {
  // Ctrl and Alt together are AltGr: a character is typed.
  const held = e.ctrlKey && !e.altKey && !e.metaKey;
  if (e.key === 'F5' || (held && KEYS.includes(e.key.toLowerCase()))) e.preventDefault();
}

/** Something there is written (cut, paste), selected (copy) or a picture (copy, save). */
function hasAUse(e: MouseEvent): boolean {
  const at = e.target;
  if (!(at instanceof Element)) return false;
  if (at.matches('img')) return true;
  const field = at.closest('input, textarea, [contenteditable]');
  if (field && !field.matches(`${NOT_WRITTEN}, [contenteditable="false"]`)) return true;
  const selection = getSelection();
  if (!selection?.rangeCount || selection.isCollapsed) return false;
  const lines = [...selection.getRangeAt(0).getClientRects()];
  return lines.some((l) => e.clientX >= l.left && e.clientX <= l.right && e.clientY >= l.top && e.clientY <= l.bottom);
}

function oncontextmenu(e: MouseEvent) {
  if (!hasAUse(e)) e.preventDefault();
}

/** Takes the ways of a browser away from the window. Returns the function that gives them back. */
export function initBrowserKeys(): () => void {
  window.addEventListener('keydown', onkeydown);
  window.addEventListener('contextmenu', oncontextmenu);
  return () => {
    window.removeEventListener('keydown', onkeydown);
    window.removeEventListener('contextmenu', oncontextmenu);
  };
}
