// Where the focus goes once an action's suggestion is answered and its buttons are gone (#1664): the
// action's checkbox or, without one, its row; the heading above it when the row has left too.
import { tick } from 'svelte';

/** Called before the answer is written; returns what moves the focus once the screen is read again. */
export function focusAfterAnswer(from: HTMLElement | null | undefined): () => Promise<void> {
  const row = from?.closest('li');
  const section = from?.closest('section, [role="tabpanel"], .page');
  return async () => {
    await tick();
    const active = document.activeElement;
    if (active && active !== document.body && active.isConnected && !from?.contains(active)) return;
    const target = row?.isConnected
      ? (row.querySelector<HTMLElement>('input[type="checkbox"]') ?? row)
      : (section?.isConnected && section.querySelector<HTMLElement>('h2, h3')) || document.querySelector<HTMLElement>('h1');
    if (!target) return;
    if (target.tabIndex < 0) target.tabIndex = -1;
    target.focus();
  };
}
