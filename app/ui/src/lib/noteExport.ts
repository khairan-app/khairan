// A note as it leaves Khairan (#1175): copied formatted, printed or saved as PDF. A reference
// leaves as its label and an image or a file as its name (on paper, images are shown): their
// addresses mean nothing outside the app. HTML typed in the note stays text, as the editor shows
// it, so nothing in it runs, loads or gets lost. The references of a whole note are read by the
// core before (`render_memo_copy`): the titles of now and what stays confidential are its rules.
import DOMPurify from 'dompurify';
import { Marked, type Tokens } from 'marked';
import { api } from './api';
import { copyRich, printDocument } from './exporting';
import { parseFileAddress, scanEmbedLine, scanLine, wikilinksAsText } from './references';
import type { MemoFile } from './types';

export type ExportedNote = { title: string; body: string; files: readonly MemoFile[] };
/** An attached image as paper shows it. `long`: the size of one that runs over several sheets, the others being whole on one. */
export type PaperImage = { src: string; long?: [width: number, height: number] };

const ESCAPES: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };
const escapeHtml = (s: string) => s.replace(/[&<>"]/g, (c) => ESCAPES[c]);
const unescapeMarkdown = (s: string) => s.replace(/\\([!-/:-@[-`{-~])/g, '$1');
const WEB = /^(https?|mailto):/i;
/** A quoted attribute of typed HTML whose value is an internal address. */
const INTERNAL_ATTRIBUTE = /\s[\w:-]+\s*=\s*(["'])steno:.*?\1/gi;
/** Marks where an attached image goes; typed HTML stays text, so a note cannot forge one. */
const IMAGE_CLASS = 'note-image-';

/** The body as sanitized elements; `images` gives the address of those to show (paper only). */
function convert(body: string, files: readonly MemoFile[], images: ReadonlyMap<number, PaperImage>): HTMLElement {
  const byId = new Map(files.map((f) => [f.id, f]));
  const byPath = new Map(files.flatMap((f) => f.embeds.map((path) => [path, f] as const)));
  const picture = (file: MemoFile | undefined, label: string) => {
    const name = escapeHtml(label || file?.name || '');
    return file?.inline && images.has(file.id) ? `<span class="${IMAGE_CLASS}${file.id}">${name}</span>` : name;
  };
  const embedded = (raw: string) => {
    const found = scanEmbedLine(raw)[0];
    return found && byPath.get(found.target);
  };

  const marked = new Marked({
    gfm: true,
    // A line of a note shows as a line.
    breaks: true,
    renderer: {
      link({ href, tokens, text }: Tokens.Link): string {
        const file = parseFileAddress(href);
        if (file !== null) return escapeHtml(unescapeMarkdown(text) || byId.get(file)?.name || '');
        // `<steno:note/1>`: the address is its own label.
        if (text === href && href.startsWith('steno:')) return '';
        if (href.startsWith('steno:')) return escapeHtml(unescapeMarkdown(text));
        const label = this.parser.parseInline(tokens);
        return WEB.test(href) ? `<a href="${escapeHtml(href)}">${label}</a>` : label;
      },
      image({ href, text, raw }: Tokens.Image): string {
        const label = unescapeMarkdown(text);
        const id = parseFileAddress(href);
        if (id !== null) return picture(byId.get(id), label);
        // A remote image stays a link: showing it would load it from the internet.
        if (WEB.test(href)) return `<a href="${escapeHtml(href)}">${escapeHtml(label || href)}</a>`;
        const file = embedded(raw);
        const name = href.startsWith('data:') ? 'image' : href.slice(href.lastIndexOf('/') + 1);
        return picture(file, label || file?.name || name);
      },
      html({ text, block }: Tokens.HTML | Tokens.Tag): string {
        const typed = escapeHtml(text.replace(INTERNAL_ATTRIBUTE, ''));
        return block ? `<p>${typed.trimEnd().replace(/\n/g, '<br>')}</p>` : typed;
      },
      checkbox: ({ checked }: Tokens.Checkbox) => (checked ? '☑ ' : '☐ '),
      // Its box stands for the bullet on paper (`app.css`).
      listitem(item: Tokens.ListItem): string | false {
        return item.task ? `<li class="task">${this.parser.parse(item.tokens)}</li>` : false;
      },
    },
  });

  const root = DOMPurify.sanitize(marked.parse(body, { async: false }) as string, {
    USE_PROFILES: { html: true },
    RETURN_DOM: true,
  }) as HTMLElement;

  // What Markdown does not read as a link: references inside typed HTML, wikilinks and embeds.
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const texts: Text[] = [];
  while (walker.nextNode()) texts.push(walker.currentNode as Text);
  const placed: { node: Text; html: string }[] = [];
  for (const node of texts) {
    const text = node.data;
    if (!text.includes('[') || node.parentElement?.closest('code, pre')) continue;
    let out = '';
    let last = 0;
    for (const r of scanLine(text)) {
      out += text.slice(last, r.from) + r.label;
      last = r.to;
    }
    out = wikilinksAsText(out + text.slice(last));
    if (out.includes('![[')) {
      let html = '';
      let end = 0;
      for (const e of scanEmbedLine(out)) {
        const file = byPath.get(e.target);
        html += escapeHtml(out.slice(end, e.from)) + picture(file, e.label || file?.name || e.target.slice(e.target.lastIndexOf('/') + 1));
        end = e.to;
      }
      placed.push({ node, html: html + escapeHtml(out.slice(end)) });
    } else if (out !== text) node.data = out;
  }
  for (const { node, html } of placed) {
    const holder = document.createElement('template');
    holder.innerHTML = html;
    node.replaceWith(holder.content);
  }

  for (const mark of root.querySelectorAll(`span[class^="${IMAGE_CLASS}"]`)) {
    const image = document.createElement('img');
    const { src, long } = images.get(Number(mark.className.slice(IMAGE_CLASS.length)))!;
    image.alt = mark.textContent ?? '';
    image.src = src;
    if (long) {
      // In a box of its shape, cut from sheet to sheet as a text is. Chromium would start the image itself on a new sheet, and add a
      // blank one at the end.
      const box = document.createElement('span');
      box.className = 'long';
      box.setAttribute('style', `width: ${long[0]}px; aspect-ratio: ${long.join(' / ')}`);
      mark.replaceWith(box);
      box.append(image);
    } else mark.replaceWith(image);
  }
  return root;
}

const heading = (title: string) => (title.trim() ? `<h1>${escapeHtml(title.trim())}</h1>` : '');

/** The note's HTML, title first. `images`: the attached images to show, for paper. */
export function noteHtml(note: ExportedNote, images: ReadonlyMap<number, PaperImage> = new Map(), date?: string): string {
  const dated = date ? `<p><em>${escapeHtml(date)}</em></p>` : '';
  return heading(note.title) + dated + convert(note.body, note.files, images).innerHTML;
}

/** The HTML of a passage selected in a note: a piece of a line comes without a paragraph around it. */
export function selectionHtml(markdown: string, files: readonly MemoFile[]): string {
  const root = convert(markdown, files, new Map());
  const only = root.children.length === 1 && root.firstElementChild?.tagName === 'P' ? root.firstElementChild : null;
  return (only && !markdown.trimEnd().includes('\n') ? only : root).innerHTML.trim();
}

/** Elements whose text is a block of its own. */
const BLOCKS = new Set(['P', 'H1', 'H2', 'H3', 'H4', 'H5', 'H6', 'PRE', 'BLOCKQUOTE', 'TABLE', 'UL', 'OL', 'HR']);
/** Elements in which the line breaks between tags are not text. */
const CONTAINERS = new Set(['BODY', 'UL', 'OL', 'TABLE', 'THEAD', 'TBODY', 'TR', 'BLOCKQUOTE']);

/** The text of `node` as it reads: blocks apart, list markers, a tab between cells. */
function readable(node: Node): string {
  if (node.nodeType === Node.TEXT_NODE) return node.textContent ?? '';
  const el = node as Element;
  const tag = el.tagName;
  if (tag === 'BR') return '\n';
  if (tag === 'PRE') return (el.textContent ?? '').replace(/\n$/, '');
  let children = [...el.childNodes];
  if (CONTAINERS.has(tag)) children = children.filter((c) => c.nodeType !== Node.TEXT_NODE || c.textContent!.trim());
  if (tag === 'TR') return children.map(readable).join('\t');
  if (tag === 'THEAD' || tag === 'TBODY') return children.map(readable).join('\n');
  if (tag === 'TABLE') return children.map(readable).join('\n');
  if (tag === 'UL' || tag === 'OL') {
    const start = Number(el.getAttribute('start') ?? 1);
    return children
      .map((li, i) => {
        const marker = tag === 'OL' ? `${start + i}. ` : '- ';
        return marker + readable(li).replace(/\n/g, `\n${' '.repeat(marker.length)}`);
      })
      .join('\n');
  }
  // In pieces, joined once: reading the end of one growing string at each node is quadratic.
  const parts: string[] = [];
  let lineStart = true;
  const push = (text: string) => {
    if (!text) return;
    parts.push(text);
    lineStart = text.endsWith('\n');
  };
  for (const child of children) {
    const block = child.nodeType === Node.ELEMENT_NODE && BLOCKS.has((child as Element).tagName);
    let text = readable(child);
    // In a list item, a nested list follows its line; elsewhere blocks are a blank line apart.
    const gap = tag === 'LI' ? '\n' : '\n\n';
    if (block) {
      while (parts.length && !(parts[parts.length - 1] = parts[parts.length - 1].replace(/\n+$/, ''))) parts.pop();
      if (parts.length) push(gap);
      push(text);
      push(gap);
    } else {
      if (child.nodeType === Node.TEXT_NODE && lineStart) text = text.replace(/^\n/, '');
      push(text);
    }
  }
  const out = parts.join('');
  if (tag === 'A') {
    const href = el.getAttribute('href') ?? '';
    if (/^https?:/i.test(href) && href !== out) return `${out} (${href})`;
  }
  return out.replace(/\n+$/, '');
}

const titled = (title: string, body: string) => [title.trim(), body].filter(Boolean).join('\n\n');

/** The note's text, title first, as it reads rather than as Markdown. */
export function noteText(note: ExportedNote): string {
  return titled(note.title, readable(convert(note.body, note.files, new Map())));
}

/**
 * Copies the note formatted (HTML and plain text), converted once. `body`: the note's text with
 * its references as the core reads them, still being asked for. To call from a click: the
 * clipboard write starts before it comes, which WebKit would refuse after an `await`. Rejects,
 * with nothing copied, when the core cannot answer.
 */
export function copyNote(note: ExportedNote, body: Promise<string>): Promise<boolean> {
  const content = body.then((read) => {
    const root = convert(read, note.files, new Map());
    return { html: heading(note.title) + root.innerHTML, text: titled(note.title, readable(root)) };
  });
  return copyRich(
    content.then((c) => c.html),
    content.then((c) => c.text),
  );
}

/** Taller than any photo or any screen: a scrolled screenshot, which nobody could read whole on one sheet of paper. */
export const isLong = (width: number, height: number) => height > 3 * width;

/** The image at `src`, for paper. Its shape is known once loaded, before it is decoded. */
export const paperImage = (src: string): Promise<PaperImage> =>
  new Promise((done) => {
    const image = new Image();
    // One that cannot be read is printed as its name.
    image.onload = image.onerror = () => {
      const { naturalWidth: width, naturalHeight: height } = image;
      done(isLong(width, height) ? { src, long: [width, height] } : { src });
    };
    image.src = src;
  });

/** Prints the note (or saves it as PDF), laid out as a meeting's summary, its images shown. */
export async function printNote(note: ExportedNote, date: string): Promise<void> {
  const images = new Map<number, PaperImage>();
  for (const file of note.files) {
    if (!file.inline) continue;
    // An image that cannot be had is printed as its name.
    const url = await api.memoFileUrl(file.id, 'paper').catch(() => null);
    if (url) images.set(file.id, await paperImage(url));
  }
  await printDocument(noteHtml(note, images, date));
}
