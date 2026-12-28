// The margins of what is printed or saved as a PDF from the computer. The Mac app's print dialog puts none (wry asks macOS for
// margins of zero), so the page gives its own. Windows, Linux and a browser put theirs, and WebKitGTK cuts the bottom of
// every page when the page gives some too.
import { afterEach, expect, it, vi } from 'vitest';

const here = vi.hoisted(() => ({ isMac: true, isTauri: true }));
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get isMac() {
    return here.isMac;
  },
}));
vi.mock('../api', async (orig) => ({
  ...(await orig<typeof import('../api')>()),
  api: { printWindow: async () => null },
  get isTauri() {
    return here.isTauri;
  },
}));

const { printDocument } = await import('../exporting');

afterEach(() => {
  vi.restoreAllMocks();
  document.getElementById('print-doc')?.remove();
  document.documentElement.classList.remove('printing');
});

it.each([
  { where: 'the Mac app', isMac: true, isTauri: true, rules: ['@page { margin: 48pt; }'] },
  { where: 'the Windows and the Linux app', isMac: false, isTauri: true, rules: [] },
  { where: 'a browser on a Mac', isMac: true, isTauri: false, rules: [] },
])('$where: what gives the margins of the paper', async ({ isMac, isTauri, rules }) => {
  Object.assign(here, { isMac, isTauri });
  vi.spyOn(window, 'print').mockImplementation(() => {});
  await printDocument('<h1>Balcon</h1><p>texte</p>');
  const paper = document.getElementById('print-doc')!;
  expect([...paper.querySelectorAll('style')].map((s) => s.textContent)).toEqual(rules);
  expect(paper.querySelector('h1')!.textContent).toBe('Balcon');
  // Printed, the page and its margins leave the window.
  window.dispatchEvent(new Event('afterprint'));
  expect(document.querySelector('#print-doc, body style')).toBeNull();
});
