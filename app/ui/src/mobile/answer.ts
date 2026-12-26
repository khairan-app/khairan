// An answer of a computer's AI as the phone shows it: its text, and the moments of the meeting it comes from, which the
// user touches to read them. The AI is asked to end with « Sources : [22:41] Sophie ; [22:58] Moi » (`phone_question`,
// `crates/khairan-core/src/prompts.rs`), and writes that line in many ways.
import { marked } from 'marked';
import { t } from '../lib/i18n.svelte';
import { stripTldr } from '../lib/markdown';
import { second } from './numbers';

export interface Source {
  /** The second of the transcript. */
  at: number;
  /** Who spoke then; empty when nobody was told apart. */
  name: string;
}

/** Asked for three at most: a longer list is no longer one to choose from. */
const MOST = 6;
/** « Sources : », in bold, in italics or as a title. Not « Sources de données : ». */
const LABEL = /^\s*(?:#{1,6}\s+)?[*_]{0,3}\s*sources?\s*[*_]{0,3}\s*(?::\s*[*_]{0,3}\s*|$)/i;
const BULLET = /^\s*(?:[-*+•]|\d{1,2}[.)])\s+/;
const TIME = String.raw`(?:\d{1,2}:[0-5]\d|\d{1,3}):[0-5]\d(?![\w:])`;
const DECOR = '[\\s*_`"«»]*';
const FIRST = new RegExp(`^${DECOR}[[(]?\\s*(${TIME})\\s*[\\])]?`);
/** After a name, only between brackets: « Datadog, hier 14:05 » is no moment of the meeting. */
const LAST = new RegExp(`[[(]\\s*(${TIME})\\s*[\\])]${DECOR}\\.?$`);
const BETWEEN = new RegExp(`\\s*[;,]\\s*(?=${DECOR}[[(]?\\s*${TIME})|\\s+;\\s*|\\s*;\\s+|(?<=[\\])])\\s*,\\s*`);
const EDGES = /^[\s*_`"«»:–—,.-]+|[\s*_`"«»:–—,;.-]+$/g;
/** A phone writes everyone in the room under one name, until the voices are told apart. */
const EVERYONE = /^(?:salle|room)$/i;

function moment(said: string): Source | null {
  const first = FIRST.exec(said);
  const found = first ?? LAST.exec(said);
  if (!found) return null;
  const rest = first ? said.slice(first[0].length) : said.slice(0, found.index);
  // « [22:41]–[22:58] Sophie »: where it begins.
  const name = rest.replace(new RegExp(`[[(]?${TIME}[\\])]?`, 'g'), '').replace(EDGES, '');
  return { at: found[1].split(':').reduce((all, part) => all * 60 + Number(part), 0), name: EVERYONE.test(name) ? '' : name };
}

/** What a line holds of moments, and what else: a ticket, a file. */
function parts(line: string): { found: Source[]; others: string[] } {
  const found: Source[] = [];
  const others: string[] = [];
  for (const said of line.split(BETWEEN)) {
    const at = moment(said);
    if (at) found.push(at);
    else if (said.replace(EDGES, '')) others.push(said.trim());
  }
  return { found, others };
}

/** « Sources : … » at this line, with what is under it; `null` for anything else. */
function sourcesAt(lines: string[], from: number): { found: Source[]; left: string[]; next: number } | null {
  const label = LABEL.exec(lines[from])?.[0];
  if (label === undefined) return null;
  const own = lines[from].slice(label.length);
  const first = parts(own);
  const alone = !own.trim();
  if (!alone && !first.found.length) return null;
  const found = first.found;
  const left = first.others.length ? [`${label.trimEnd()} ${first.others.join(' ; ')}`] : [];
  let next = from + 1;
  for (let i = next; i < lines.length; i++) {
    if (!lines[i].trim()) {
      if (alone) continue;
      break;
    }
    const bullet = BULLET.exec(lines[i])?.[0] ?? '';
    const here = parts(lines[i].slice(bullet.length));
    // Under a title, a list is that of the sources, whatever they are.
    if (!here.found.length && !(alone && bullet)) break;
    found.push(...here.found);
    if (here.others.length) {
      if (!left.length) left.push(label.trimEnd());
      left.push(here.found.length ? bullet + here.others.join(' ; ') : lines[i]);
    }
    next = i + 1;
  }
  return found.length ? { found, left, next } : null;
}

/** The text of an answer, without « TL;DR: », and where it comes from. */
export function readAnswer(md: string): { text: string; sources: Source[] } {
  const all = stripTldr(md).trim();
  const lines = all.split('\n');
  const kept: string[] = [];
  const found = new Map<string, Source>();
  let fence = false;
  for (let i = 0; i < lines.length; ) {
    if (/^\s*(?:```|~~~)/.test(lines[i])) fence = !fence;
    const here = fence ? null : sourcesAt(lines, i);
    if (here) {
      for (const s of here.found) found.set(`${s.at} ${s.name}`, s);
      kept.push(...here.left);
      i = here.next;
    } else kept.push(lines[i++]);
  }
  // The line that set the sources apart goes with them.
  const text = kept.join('\n').trim().replace(/\n\s*([-*_])(?:\s*\1){2,}\s*$/, '').trimEnd();
  return found.size && text ? { text, sources: [...found.values()].slice(0, MOST) } : { text: all, sources: [] };
}

/** « 22:41 Sophie », in the language of the interface. */
export function sourceWords({ at, name }: Source): string {
  const n = /^(?:Intervenant|Speaker) (\d+)$/.exec(name)?.[1];
  const who = n ? t('Intervenant {n}', { n }) : /^(?:Moi|Me)$/.test(name) ? t('Moi') : name;
  return who ? `${second(at)} ${who}` : second(at);
}

/** Longer than that, an answer is folded. */
const SHORT = 320;
/** What is read of a long answer until the user asks for the rest: its first paragraph. */
export function beginning(text: string): { start: string; more: boolean } {
  if (text.length > SHORT) {
    let start = '';
    for (const token of marked.lexer(text)) {
      start += token.raw;
      if (token.type !== 'space' && token.type !== 'heading') break;
    }
    start = start.trimEnd();
    if (start.length < text.trimEnd().length) return { start, more: true };
  }
  return { start: text, more: false };
}
