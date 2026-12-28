// The page a PDF is made from. The iPhone's margins come from the app itself (`PdfMaker.swift`); Android's own print screen,
// which saves as PDF, puts none: there, the page gives them.
import { expect, it, vi } from 'vitest';

const phone = vi.hoisted(() => ({ isAndroid: false }));
vi.mock('../system.svelte', async (orig) => ({
  ...(await orig<typeof import('../system.svelte')>()),
  get isAndroid() {
    return phone.isAndroid;
  },
}));

const { paper, paperScale } = await import('../noteActions');
const style = () => new DOMParser().parseFromString(paper('fr', 'Balcon', '<p>texte</p>'), 'text/html').querySelector('style')!.textContent!;

it('has the same margins on both phones, given once', () => {
  phone.isAndroid = true;
  expect(style()).toContain('@page{margin:48pt}');
  phone.isAndroid = false;
  expect(style()).not.toContain('@page');
});

it('makes a heavy image as wide as paper shows it, a scrolled screenshot too', () => {
  const drawn = (width: number, height: number) => [width, height].map((side) => Math.round(side * paperScale(width, height)));
  expect(drawn(4000, 3000)).toEqual([1600, 1200]);
  expect(drawn(1080, 2400)).toEqual([720, 1600]);
  expect(drawn(1080, 9000)).toEqual([1080, 9000]);
  expect(drawn(3200, 12_000)).toEqual([1600, 6000]);
  // No more than a canvas holds on an iPhone.
  const [width, height] = drawn(1440, 40_000);
  expect(width * height).toBeLessThan(16_100_000);
  expect(width).toBeGreaterThan(700);
});

it('keeps an image whole on one sheet, but one as long as a scrolled screenshot', () => {
  expect(style()).toMatch(/img\{max-width:100%;max-height:22\.5cm;[^}]*\}/);
  expect(style()).toMatch(/\.long\{display:block;position:relative;max-width:100%\}\.long img\{position:absolute;[^}]*max-height:none\}/);
});
