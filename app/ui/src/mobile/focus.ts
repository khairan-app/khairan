/** Remembers what has the focus, before a layer or a page takes it. The function returned gives it back, unless `when` says no. In a
 * note, the cursor is where it was too: a text that is given the focus starts again from its first letter. */
export function keepFocus(): (when?: (was: HTMLElement) => boolean) => void {
  const was = document.activeElement;
  const selection = document.getSelection();
  const cursor = was instanceof HTMLElement && was.isContentEditable && selection?.rangeCount ? selection.getRangeAt(0).cloneRange() : null;
  return (when = () => true) => {
    if (!(was instanceof HTMLElement) || !was.isConnected || !when(was)) return;
    was.focus({ preventScroll: true });
    if (!cursor || !was.contains(cursor.startContainer)) return;
    selection?.removeAllRanges();
    selection?.addRange(cursor);
  };
}
