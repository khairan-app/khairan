// The row « Notes » comes back to stays at its place while the rows above take their real height
// (`content-visibility`), until the user takes over (#1297).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { holdInPlace, watchHands } from '../../routes/notes/holdInPlace';

/** A list whose row sits `above` pixels down, what jsdom does not lay out. */
function list(above: number) {
  const el = document.body.appendChild(document.createElement('div'));
  const row = el.appendChild(document.createElement('a'));
  const at = { above };
  el.scrollTop = 0;
  const rect = (top: number) => ({ top }) as DOMRect;
  el.getBoundingClientRect = () => rect(100);
  row.getBoundingClientRect = () => rect(100 + at.above - el.scrollTop);
  return { el, row, at, offset: () => at.above - el.scrollTop };
}
const frames = (n: number) => vi.advanceTimersByTimeAsync(n * 16);

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('the row held at its place', () => {
  it('follows a height taken long after the first frames', async () => {
    const { el, row, at, offset } = list(500);
    const hands = watchHands();
    void holdInPlace(el, row, 40, hands);
    expect(offset()).toBe(40);
    await frames(10);
    at.above += 228;
    await frames(2);
    expect(offset()).toBe(40);
    hands.stop();
  });

  it('lets go once the row has stayed there for several frames', async () => {
    const { el, row, at, offset } = list(500);
    let done = false;
    void holdInPlace(el, row, 40, watchHands()).then(() => (done = true));
    await frames(30);
    expect(done).toBe(true);
    at.above += 50;
    await frames(2);
    expect(offset()).toBe(90);
  });

  it('gives up after a second when the list never settles', async () => {
    const { el, row, at } = list(500);
    let done = false;
    void holdInPlace(el, row, 40, watchHands()).then(() => (done = true));
    for (let i = 0; i < 55; i++) {
      at.above += 10;
      await frames(1);
    }
    expect(done).toBe(false);
    for (let i = 0; i < 15; i++) {
      at.above += 10;
      await frames(1);
    }
    expect(done).toBe(true);
  });

  for (const type of ['wheel', 'keydown', 'pointerdown']) {
    it(`stops at once on ${type}`, async () => {
      const { el, row, at, offset } = list(500);
      const hands = watchHands();
      void holdInPlace(el, row, 40, hands);
      window.dispatchEvent(new Event(type));
      at.above += 50;
      await frames(3);
      expect(offset()).toBe(90);
      expect(hands.taken).toBe(true);
    });
  }
});
