// The row « Notes » comes back to (#1297). The rows that come into view only get their real height
// once painted (`content-visibility`), some of them many frames later: the row is placed again until
// it has stayed where it must be for a while, or the user takes over.

/** Frames in a row the row must stay at its place before it is let go (a third of a second). */
const STILL = 20;
const GIVE_UP = 1000;
const TAKEOVER = ['wheel', 'keydown', 'pointerdown'] as const;

/** Whether the user has scrolled, pressed a key or clicked since this was asked. */
export function watchHands(): { readonly taken: boolean; stop(): void } {
  let taken = false;
  const take = () => (taken = true);
  for (const type of TAKEOVER) window.addEventListener(type, take, { capture: true, passive: true });
  return {
    get taken() {
      return taken;
    },
    stop() {
      for (const type of TAKEOVER) window.removeEventListener(type, take, { capture: true });
    },
  };
}

/** Scrolls `list` so that `row` stays `offset` from its top. */
export async function holdInPlace(list: HTMLElement, row: HTMLElement, offset: number, hands: { readonly taken: boolean }): Promise<void> {
  const until = Date.now() + GIVE_UP;
  for (let still = 0; still < STILL && Date.now() < until && !hands.taken && row.isConnected; ) {
    const off = row.getBoundingClientRect().top - list.getBoundingClientRect().top - offset;
    // Within a pixel: a scroll position is rounded.
    if (Math.abs(off) <= 1) still++;
    else {
      still = 0;
      list.scrollTop += off;
    }
    await new Promise(requestAnimationFrame);
  }
}
