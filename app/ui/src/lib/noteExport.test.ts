// A note as it leaves Khairan (#1175): formatted HTML and readable text, without any internal
// address and without anything that runs or loads.
import { describe, expect, it, vi } from 'vitest';
import { api } from './api';
import { copyNote, noteHtml, noteText, paperImage, printNote, selectionHtml, type PaperImage } from './noteExport';
import { imagesLoad } from './__tests__/imagesLoad';
import type { MemoFile } from './types';

const file = (id: number, name: string, inline: boolean, embeds: string[] = []): MemoFile => ({ id, memo_id: 1, name, mime: inline ? 'image/png' : 'application/pdf', size: 10, inline, added_at: '', embeds });

/** The converted HTML as a DOM, to query it. */
function dom(html: string): HTMLElement {
  const el = document.createElement('div');
  el.innerHTML = html;
  return el;
}

const texts = (el: HTMLElement, selector: string) => [...el.querySelectorAll(selector)].map((e) => e.textContent!.trim());

describe('the HTML of a note', () => {
  it('puts the title first, escaped, and no heading without one', () => {
    expect(dom(noteHtml({ title: 'Semis <2>', body: 'Texte', files: [] })).querySelector('h1')!.textContent).toBe('Semis <2>');
    expect(dom(noteHtml({ title: '  ', body: 'Texte', files: [] })).querySelector('h1')).toBeNull();
  });

  it('keeps headings, lists, task lists, tables, code blocks and the lines as typed', () => {
    const body = [
      '## Plan',
      '',
      '- un',
      '  - deux',
      '',
      '1. premier',
      '',
      '- [ ] à faire',
      '- [x] fait',
      '',
      '| Bac | Graine |',
      '| --- | --- |',
      '| 1 | pois |',
      '',
      '```sh',
      '# commentaire',
      'echo <ok> __x__',
      '```',
      '',
      'ligne une',
      'ligne deux',
    ].join('\n');
    const el = dom(noteHtml({ title: '', body, files: [] }));
    expect(el.querySelector('h2')!.textContent).toBe('Plan');
    expect(el.querySelector('ul ul li')!.textContent).toBe('deux');
    expect(el.querySelector('ol li')!.textContent).toBe('premier');
    expect(el.innerHTML).toContain('☐ à faire');
    expect(el.innerHTML).toContain('☑ fait');
    expect(texts(el, 'th')).toEqual(['Bac', 'Graine']);
    expect(texts(el, 'td')).toEqual(['1', 'pois']);
    expect(el.querySelector('pre code')!.textContent).toBe('# commentaire\necho <ok> __x__\n');
    expect(el.querySelector('p:last-of-type br')).not.toBeNull();
  });

  it('writes a reference as its label, however it is written', () => {
    const body = [
      'Voir [Atelier de semis](steno:meeting/abc) et [Zoé](steno:person/zo%C3%A9).',
      'Aussi [Carnet \\[2\\]](steno:note/2), [[Jardin/Bacs|les bacs]] et [par référence][r].',
      '',
      '<div>',
      '[Dans du HTML](steno:note/3)',
      '</div>',
      '',
      '| [Cellule](steno:project/4) |',
      '| --- |',
      '',
      '[r]: steno:note/5',
      '',
      '<steno:note/6> <a href="steno:note/7" title="steno:note/8" data-x="steno:note/9">lien</a>',
    ].join('\n');
    const html = noteHtml({ title: '', body, files: [] });
    const text = dom(html).textContent!;
    for (const label of ['Atelier de semis', 'Zoé', 'Carnet [2]', 'les bacs', 'par référence', 'Dans du HTML', 'Cellule', 'lien'])
      expect(text).toContain(label);
    // HTML typed in the note stays text, as the editor shows it: its addresses are not links.
    expect(dom(html).querySelector('a')).toBeNull();
    expect(html).not.toContain('steno:');
    expect(noteText({ title: '', body, files: [] })).not.toContain('steno:');
  });

  it('keeps a web link and drops any other address', () => {
    const el = dom(noteHtml({ title: '', body: '[site](https://example.org/a) [chemin](../secret/x.md) [m](mailto:a@example.org)', files: [] }));
    expect([...el.querySelectorAll('a')].map((a) => a.getAttribute('href'))).toEqual(['https://example.org/a', 'mailto:a@example.org']);
    expect(el.innerHTML).not.toContain('secret');
  });

  it('writes images and attached files as their names, without loading anything', () => {
    const files = [file(1, 'plan.png', true), file(2, 'liste.pdf', false), file(3, 'bac.png', true, ['Images/bac.png'])];
    const body = [
      '![Plan du jardin](steno:file/1)',
      '[La liste](steno:file/2) puis [](steno:file/2)',
      '![[Images/bac.png]] ![](Images/bac.png)',
      '![Une affiche](https://example.org/affiche.png)',
      '![](data:image/png;base64,AAAA)',
    ].join('\n\n');
    const html = noteHtml({ title: '', body, files });
    const el = dom(html);
    expect(el.querySelector('img')).toBeNull();
    expect(html).not.toContain('steno:');
    expect(html).not.toContain('Images/');
    expect(html).not.toContain('base64');
    for (const name of ['Plan du jardin', 'La liste', 'liste.pdf', 'bac.png', 'Une affiche']) expect(el.textContent).toContain(name);
    // A remote image stays a link: nothing is fetched until it is clicked.
    expect(el.querySelector('a')!.getAttribute('href')).toBe('https://example.org/affiche.png');
  });

  it('shows the attached images on paper, and only those', () => {
    const files = [file(1, 'plan.png', true), file(2, 'liste.pdf', false), file(3, 'bac.png', true, ['Images/bac.png'])];
    const body = '![Plan](steno:file/1)\n\n![](steno:file/2)\n\n![[Images/bac.png]]\n\n![Autre](steno:file/9)\n\n![Loin](https://example.org/x.png)';
    const note = { title: '', body, files };
    const images = new Map([
      [1, { src: 'data:image/png;base64,AAAA' }],
      [3, { src: 'stenofile://localhost/3' }],
    ]);
    const el = dom(noteHtml(note, images));
    expect([...el.querySelectorAll('img')].map((i) => [i.getAttribute('src'), i.alt])).toEqual([
      ['data:image/png;base64,AAAA', 'Plan'],
      ['stenofile://localhost/3', 'bac.png'],
    ]);
    expect(el.textContent).toContain('liste.pdf');
    expect(el.textContent).toContain('Autre');
  });

  it('keeps pasted HTML as text: nothing runs, nothing loads, nothing is lost', () => {
    const body = [
      '<script>alert(1)</script>',
      '<img src="https://example.org/pixel.gif" onerror="alert(1)">',
      '<table background="https://example.org/fond.png"><tr><td>x</td></tr></table>',
      'Un Vec<String> et [clic](javascript:alert(1))',
    ].join('\n\n');
    const el = dom(noteHtml({ title: '', body, files: [] }));
    expect(el.querySelector('script, img, table, iframe, style')).toBeNull();
    for (const e of el.querySelectorAll('*')) for (const a of e.getAttributeNames()) expect(['href', 'rel']).toContain(a);
    expect(el.querySelector('a')?.getAttribute('href') ?? null).toBeNull();
    expect(el.textContent).toContain('<script>alert(1)</script>');
    expect(el.textContent).toContain('Vec<String>');
  });
});

describe('the plain text of a note', () => {
  it('reads as the note does, without Markdown marks', () => {
    const body = [
      '## Plan',
      '',
      'Du **gras** et [un lien](https://example.org/a) vers [Carnet](steno:note/2).',
      '',
      '- un',
      '  - deux',
      '- [x] fait',
      '',
      '3. trois',
      '4. quatre',
      '',
      '| Bac | Graine |',
      '| --- | --- |',
      '| 1 | pois |',
      '',
      '```',
      '# intact __x__',
      '```',
      '',
      '> cité',
    ].join('\n');
    expect(noteText({ title: 'Semis', body, files: [] })).toBe(
      [
        'Semis',
        'Plan',
        'Du gras et un lien (https://example.org/a) vers Carnet.',
        '- un\n  - deux\n- ☑ fait',
        '3. trois\n4. quatre',
        'Bac\tGraine\n1\tpois',
        '# intact __x__',
        'cité',
      ].join('\n\n'),
    );
  });
});

describe('the HTML of a selection', () => {
  it('has no paragraph around a piece of a line', () => {
    expect(selectionHtml('du **gras**', [])).toBe('du <strong>gras</strong>');
    expect(dom(selectionHtml('## Titre', [])).querySelector('h2')).not.toBeNull();
    expect(selectionHtml('[Carnet](steno:note/2)', [])).toBe('Carnet');
  });
});

describe('a note copied where `ClipboardItem` is missing', () => {
  const note = { title: 'Suivi', body: 'tel que tapé', files: [] };

  it('waits for the text read by the core, then copies it', async () => {
    const copied: string[] = [];
    document.execCommand = vi.fn(() => {
      copied.push(window.getSelection()!.toString().trim());
      return true;
    });
    expect(await copyNote(note, Promise.resolve('**lu** par le cœur'))).toBe(true);
    expect(copied).toEqual(['Suivilu par le cœur']);
  });

  it('copies nothing when the core cannot answer', async () => {
    document.execCommand = vi.fn(() => true);
    await expect(copyNote(note, Promise.reject(new Error('non')))).rejects.toThrow('non');
    expect(document.execCommand).not.toHaveBeenCalled();
  });
});

describe('the paper of a note', () => {
  it('asks for its images as they go on paper: a photo would say where it was taken in the PDF', async () => {
    const asked = vi.spyOn(api, 'memoFileUrl').mockImplementation(async (id, use) => `stenofile://localhost/${id}${use ? `?${use}` : ''}`);
    const print = vi.spyOn(window, 'print').mockImplementation(() => {});
    imagesLoad({ '1?paper': [4000, 3000] });
    try {
      const files = [file(1, 'balcon.jpg', true), file(2, 'liste.pdf', false)];
      await printNote({ title: 'Balcon', body: '![Le balcon](steno:file/1)\n\n[](steno:file/2)', files }, '26 novembre 2026');
      expect(print).toHaveBeenCalledOnce();
      expect([...document.querySelectorAll('#print-doc img')].map((i) => i.getAttribute('src'))).toEqual(['stenofile://localhost/1?paper']);
      expect(asked.mock.calls).toEqual([[1, 'paper']]);
    } finally {
      vi.unstubAllGlobals();
      asked.mockRestore();
      print.mockRestore();
      document.getElementById('print-doc')?.remove();
      document.documentElement.classList.remove('printing');
    }
  });

  it('says which image is as long as a scrolled screenshot: whole on one sheet, nobody could read it', async () => {
    imagesLoad({ phone: [1080, 2400], scrolled: [1080, 9000], lost: null });
    try {
      const images = new Map<number, PaperImage>();
      for (const [i, name] of ['phone', 'scrolled', 'lost'].entries()) images.set(i + 1, await paperImage(`stenofile://localhost/${name}`));
      expect([...images.values()].map((i) => i.long)).toEqual([undefined, [1080, 9000], undefined]);
      const files = [1, 2, 3].map((id) => file(id, `${id}.png`, true));
      const el = dom(noteHtml({ title: '', body: '![a](steno:file/1) ![b](steno:file/2) ![c](steno:file/3)', files }, images));
      expect([...el.querySelectorAll('img')].map((i) => [i.alt, i.parentElement!.tagName])).toEqual([['a', 'P'], ['b', 'SPAN'], ['c', 'P']]);
      // The box the sheets cut has the shape of the image, and no more than its width.
      expect(el.querySelector('.long')!.getAttribute('style')).toBe('width: 1080px; aspect-ratio: 1080 / 9000');
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
