// Exports côté interface : copie mise en forme (pour Teams, Slack, un mail), impression / PDF,
// enregistrement de fichier (fenêtre « Enregistrer sous… » dans l'app, téléchargement sinon).

import { api, isTauri } from './api';
import { offset } from './format';
import { renderMarkdown } from './markdown';
import { isMac, isWindows } from './platform';
import type { Chapter, Segment } from './types';
import { downloadBase64, downloadText } from './ui.svelte';

export type ExportFormat = 'markdown' | 'txt' | 'srt' | 'vtt' | 'docx';

const MIME: Record<ExportFormat, string> = {
  markdown: 'text/markdown',
  txt: 'text/plain',
  srt: 'application/x-subrip',
  vtt: 'text/vtt',
  docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
};
const EXT: Record<ExportFormat, string> = { markdown: 'md', txt: 'txt', srt: 'srt', vtt: 'vtt', docx: 'docx' };

function escapeHtml(s: string): string {
  return s.replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);
}

/** HTML autonome d'un compte rendu : titre, date, corps rendu (assaini). */
export function reportHtml(title: string, date: string, markdown: string): string {
  return `<h1>${escapeHtml(title)}</h1><p><em>${escapeHtml(date)}</em></p>${renderMarkdown(markdown)}`;
}

/**
 * Printable transcript (issue #1030): title, date, the table of chapters, then the sentences, each
 * chapter's title as a heading before the sentence it starts at. Asides and echoes are never in it.
 * `nameOf` gives a speaker's shown name; `labels` the two headings, in the interface language.
 */
export function transcriptHtml(
  title: string,
  date: string,
  segments: Segment[],
  chapters: Chapter[],
  nameOf: (label: string) => string,
  labels: { chapters: string; transcript: string },
): string {
  const said = segments.filter((s) => !s.private && !s.is_echo);
  const starts = new Map(chapters.map((c) => [c.segment_id, c]));
  const listed = said.map((s) => starts.get(s.id)).filter((c): c is Chapter => !!c);
  let out = `<h1>${escapeHtml(title)}</h1><p><em>${escapeHtml(date)}</em></p>`;
  if (listed.length) {
    out += `<h2>${escapeHtml(labels.chapters)}</h2><ol>`;
    out += listed.map((c) => `<li>${escapeHtml(offset(c.t0))} — ${escapeHtml(c.title)}</li>`).join('');
    out += '</ol>';
  }
  out += `<h2>${escapeHtml(labels.transcript)}</h2>`;
  let last = '';
  for (const s of said) {
    const chapter = starts.get(s.id);
    if (chapter) out += `<h3>${escapeHtml(chapter.title)}</h3>`;
    const who = nameOf(s.speaker);
    const head = chapter || who !== last ? `<strong>${escapeHtml(who)}</strong> ` : '';
    out += `<p>${s.t0 != null ? `[${escapeHtml(offset(s.t0))}] ` : ''}${head}${escapeHtml(s.text)}</p>`;
    last = who;
  }
  return out;
}

/** Texte brut lisible d'un markdown (repli de la copie mise en forme). */
export function plainText(markdown: string): string {
  return markdown
    // The mark that finds a heading's section again (`## Überblick <!-- Summary -->`) is not text.
    .replace(/^(#{1,6} .*?)[ \t]*<!--.*?-->[ \t]*$/gm, '$1')
    .replace(/^#{1,6}\s+/gm, '')
    .replace(/\*\*(.+?)\*\*/g, '$1')
    .replace(/__(.+?)__/g, '$1')
    .replace(/`([^`]+)`/g, '$1')
    .replace(/\[([^\]]+)\]\((https?:[^)]+)\)/g, '$1 ($2)');
}

/**
 * Copie mise en forme : HTML (titres, listes, gras conservés au collage) + texte brut.
 * Doit être appelée pendant le geste de l'utilisateur (clic).
 *
 * Contents still being made are given as promises: the clipboard write starts at once all the same
 * (#1175). One that fails rejects the call, and nothing is copied.
 */
export async function copyRich(html: string | Promise<string>, text: string | Promise<string>): Promise<boolean> {
  const blob = (value: string | Promise<string>, type: string) =>
    typeof value === 'string' ? new Blob([value], { type }) : value.then((s) => new Blob([s], { type }));
  // Read by the clipboard only: without it, its failure is that of `html`, awaited below.
  if (typeof text !== 'string') text.catch(() => {});
  try {
    if (typeof ClipboardItem !== 'undefined' && navigator.clipboard?.write) {
      await navigator.clipboard.write([
        new ClipboardItem({
          'text/html': blob(html, 'text/html'),
          'text/plain': blob(text, 'text/plain'),
        }),
      ]);
      return true;
    }
  } catch {
    // Repli ci-dessous.
  }
  // Repli : sélection d'un bloc hors écran puis copie (garde la mise en forme).
  const content = await html;
  const el = document.createElement('div');
  el.contentEditable = 'true';
  el.innerHTML = content;
  el.style.cssText = 'position:fixed;left:-9999px;top:0;opacity:0;';
  document.body.appendChild(el);
  const range = document.createRange();
  range.selectNodeContents(el);
  const sel = window.getSelection();
  sel?.removeAllRanges();
  sel?.addRange(range);
  const ok = document.execCommand('copy');
  sel?.removeAllRanges();
  el.remove();
  return ok;
}

/**
 * What the paper needs from the page. macOS: wry asks for no margin. Windows: the engine writes the date, the title of the app's page and
 * its address (`tauri.localhost/#/meetings/…`) at the edge of every sheet, unless the page fills the top and the bottom itself: nothing
 * above, the number of the sheet below. Its own number may still be drawn in the corner, beside ours: the corner is filled too. Linux puts
 * its own margins, and WebKitGTK would cut the bottom of every sheet with such a rule.
 */
const paper = (): string => {
  if (isTauri && isMac) return '@page { margin: 48pt; }';
  if (isTauri && isWindows)
    return "@page { margin: 48pt; @top-left { content: ''; } @bottom-right { content: counter(page) '/' counter(pages); font: 9pt 'Segoe UI'; color: #666; } @bottom-right-corner { content: ''; } }";
  return '';
};

/** Takes away the document asked last: its dialog closed without saying so, or another one takes its place. */
let takeAway: (() => void) | undefined;

/**
 * Impression d'un document (la fenêtre système propose « Enregistrer au format PDF »).
 * Le document est placé dans un bloc dédié, seul visible à l'impression.
 */
export async function printDocument(html: string): Promise<void> {
  takeAway?.();
  const el = document.createElement('div');
  el.id = 'print-doc';
  el.className = 'print-doc md';
  el.innerHTML = html;
  const rule = paper();
  if (rule) {
    const style = document.createElement('style');
    style.textContent = rule;
    el.append(style);
  }
  document.body.appendChild(el);
  let giveTitleBack = () => {};
  const cleanup = () => {
    takeAway = undefined;
    document.documentElement.classList.remove('printing');
    el.remove();
    giveTitleBack();
    window.removeEventListener('afterprint', cleanup);
  };
  takeAway = cleanup;
  // A note's images (#1175): on paper only once loaded. One that fails prints as its name.
  await Promise.all([...el.querySelectorAll('img')].map((img) => img.decode?.().catch(() => {})));
  // Another document was asked meanwhile.
  if (takeAway !== cleanup) return;
  document.documentElement.classList.add('printing');
  // The system names the file, and the printer its job, after the title of the page.
  const page = document.title;
  document.title = el.querySelector('h1')?.textContent?.trim() || page;
  // As the page says it: it makes one space of several.
  const printed = document.title;
  giveTitleBack = () => {
    if (document.title === printed) document.title = page;
  };
  window.addEventListener('afterprint', cleanup);
  try {
    if (isTauri) await api.printWindow();
    else window.print();
  } catch (e) {
    if (takeAway === cleanup) cleanup();
    throw e;
  }
  // Sans événement `afterprint` (impression native asynchrone) : nettoyage différé.
  setTimeout(() => {
    if (takeAway === cleanup) cleanup();
  }, 120_000);
}

/**
 * Enregistre un export. Dans l'app : fenêtre « Enregistrer sous… » (renvoie le chemin, ou
 * null si annulé). Hors app : téléchargement du fichier.
 */
export async function saveExport(meetingId: string, format: ExportFormat, fallbackName: string, language?: string): Promise<string | null> {
  if (isTauri) return api.saveExport(meetingId, format, language);
  const content = await api.exportMeeting(meetingId, format, language);
  // A Word file is binary: it comes in base64.
  const download = format === 'docx' ? downloadBase64 : downloadText;
  download(`${fallbackName}.${EXT[format]}`, content, MIME[format]);
  return `${fallbackName}.${EXT[format]}`;
}
