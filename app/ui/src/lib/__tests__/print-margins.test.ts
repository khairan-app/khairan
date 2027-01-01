// The margins of what is printed or saved as a PDF from the computer, and the name of the file. The Mac app's print dialog puts
// no margin (wry asks macOS for zero), so the page gives its own. On Windows, the engine writes the date, the title of the app's
// page, its address and a number at the edge of every sheet, unless the page fills these places itself, the corner too. Linux and a
// browser put their margins, and WebKitGTK cuts the bottom of every page when the page gives some too.
import { afterEach, expect, it, vi } from 'vitest';

const here = vi.hoisted(() => ({ platform: 'macos', isTauri: true, printed: [] as string[], refused: '' }));
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get isMac() {
    return here.platform === 'macos';
  },
  get isWindows() {
    return here.platform === 'windows';
  },
}));
vi.mock('../api', async (orig) => ({
  ...(await orig<typeof import('../api')>()),
  api: {
    printWindow: async () => {
      here.printed.push(document.title);
      if (here.refused) throw new Error(here.refused);
      return null;
    },
  },
  get isTauri() {
    return here.isTauri;
  },
}));

const { printDocument } = await import('../exporting');

afterEach(() => {
  vi.restoreAllMocks();
  document.getElementById('print-doc')?.remove();
  document.documentElement.classList.remove('printing');
  document.title = '';
});

it.each([
  { where: 'the Mac app', platform: 'macos', isTauri: true, rules: ['@page { margin: 48pt; }'] },
  {
    where: 'the Windows app', platform: 'windows', isTauri: true,
    rules: [expect.stringMatching(/^@page \{ margin: 48pt; @top-left \{ content: ''; \} @bottom-right \{ content: counter\(page\) '\/' counter\(pages\); [^}]*\} @bottom-right-corner \{ content: ''; \} \}$/)],
  },
  { where: 'the Linux app', platform: 'linux', isTauri: true, rules: [] },
  { where: 'a browser on a Mac', platform: 'macos', isTauri: false, rules: [] },
  { where: 'a browser on Windows', platform: 'windows', isTauri: false, rules: [] },
])('$where: what gives the margins of the paper', async ({ platform, isTauri, rules }) => {
  Object.assign(here, { platform, isTauri });
  vi.spyOn(window, 'print').mockImplementation(() => {});
  await printDocument('<h1>Balcon</h1><p>texte</p>');
  const paper = document.getElementById('print-doc')!;
  expect([...paper.querySelectorAll('style')].map((s) => s.textContent)).toEqual(rules);
  expect(paper.querySelector('h1')!.textContent).toBe('Balcon');
  // Printed, the page and its margins leave the window.
  window.dispatchEvent(new Event('afterprint'));
  expect(document.querySelector('#print-doc, body style')).toBeNull();
});

it('gives the document its own title while it is printed: the system names the file after it', async () => {
  Object.assign(here, { platform: 'windows', isTauri: true });
  document.title = 'Réunions — Khairan';
  await printDocument('<h1>Balcon &amp; terrasse</h1><p>texte</p>');
  expect(document.title).toBe('Balcon & terrasse');
  window.dispatchEvent(new Event('afterprint'));
  expect(document.title).toBe('Réunions — Khairan');
});

it('leaves the title of the page that took its place meanwhile', async () => {
  Object.assign(here, { platform: 'windows', isTauri: true });
  document.title = 'Réunions — Khairan';
  await printDocument('<h1>Balcon</h1>');
  document.title = 'Notes — Khairan';
  window.dispatchEvent(new Event('afterprint'));
  expect(document.title).toBe('Notes — Khairan');
});

it('puts the title of the page back when that of the document has two spaces in a row', async () => {
  Object.assign(here, { platform: 'windows', isTauri: true });
  document.title = 'Réunions — Khairan';
  await printDocument('<h1>Balcon  terrasse</h1>');
  window.dispatchEvent(new Event('afterprint'));
  expect(document.title).toBe('Réunions — Khairan');
});

it('prints the last document asked when the images of the one before were still loading', async () => {
  Object.assign(here, { platform: 'windows', isTauri: true, printed: [] });
  document.title = 'Réunions — Khairan';
  let loaded = () => {};
  const images = HTMLImageElement.prototype as { decode?: () => Promise<void> };
  images.decode = () => new Promise((done) => (loaded = done));
  const first = printDocument('<h1>Balcon</h1><img alt="Plan">');
  await printDocument('<h1>Terrasse</h1>');
  loaded();
  await first;
  delete images.decode;
  expect(here.printed).toEqual(['Terrasse']);
  expect(document.querySelectorAll('.print-doc')).toHaveLength(1);
  window.dispatchEvent(new Event('afterprint'));
  expect(document.title).toBe('Réunions — Khairan');
  expect(document.querySelector('.print-doc')).toBeNull();
});

it('leaves nothing behind when the system refuses to print', async () => {
  Object.assign(here, { platform: 'windows', isTauri: true, refused: 'no printer' });
  document.title = 'Réunions — Khairan';
  await expect(printDocument('<h1>Balcon</h1>')).rejects.toThrow('no printer');
  here.refused = '';
  expect(document.title).toBe('Réunions — Khairan');
  expect(document.querySelector('.print-doc')).toBeNull();
  expect(document.documentElement.classList.contains('printing')).toBe(false);
});
