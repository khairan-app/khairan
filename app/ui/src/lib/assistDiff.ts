// Pure helpers for reviewing and applying remote agent assist proposals (#1101):
// - content-anchored line-level tracked-change diff (raw Markdown, per-hunk accept/reject),
// - safe link wrapping (skipping code blocks, inline code, and existing Markdown links),
// - checklist formatting for extracted actions.
import { formatAddress } from './references';
import type { AssistActionItem, AssistLinkSuggestion } from './types';

export type EditHunk =
  | { id: number; kind: 'equal'; lines: string[] }
  | { id: number; kind: 'change'; removedLines: string[]; addedLines: string[] };

const MAX_LCS_CELLS = 2_000_000;

/**
 * Computes raw-Markdown line hunks between `original` and `proposed`.
 * Accepting every `'change'` hunk reproduces `proposed` byte for byte;
 * rejecting every `'change'` hunk reproduces `original` byte for byte.
 */
export function computeEditHunks(original: string, proposed: string): EditHunk[] {
  if (original === proposed) {
    return [{ id: 0, kind: 'equal', lines: original.split('\n') }];
  }
  const a = original.split('\n');
  const b = proposed.split('\n');
  const m = a.length;
  const n = b.length;

  // Trim shared prefix and suffix to keep the DP table small even on long notes.
  let prefix = 0;
  while (prefix < m && prefix < n && a[prefix] === b[prefix]) prefix++;
  let suffix = 0;
  while (suffix < m - prefix && suffix < n - prefix && a[m - 1 - suffix] === b[n - 1 - suffix]) suffix++;

  const aMid = a.slice(prefix, m - suffix);
  const bMid = b.slice(prefix, n - suffix);

  const ops: Array<{ op: 'eq' | 'del' | 'ins'; line: string }> = [];
  for (let i = 0; i < prefix; i++) ops.push({ op: 'eq', line: a[i] });

  if (aMid.length * bMid.length > MAX_LCS_CELLS) {
    for (const line of aMid) ops.push({ op: 'del', line });
    for (const line of bMid) ops.push({ op: 'ins', line });
  } else {
    const am = aMid.length;
    const bn = bMid.length;
    const stride = bn + 1;
    const dp = new Uint32Array((am + 1) * stride);
    for (let i = am - 1; i >= 0; i--) {
      const row = i * stride;
      const next = (i + 1) * stride;
      for (let j = bn - 1; j >= 0; j--) {
        if (aMid[i] === bMid[j]) {
          dp[row + j] = dp[next + j + 1] + 1;
        } else {
          const down = dp[next + j];
          const right = dp[row + j + 1];
          dp[row + j] = down >= right ? down : right;
        }
      }
    }
    let i = 0;
    let j = 0;
    while (i < am && j < bn) {
      if (aMid[i] === bMid[j]) {
        ops.push({ op: 'eq', line: aMid[i] });
        i++;
        j++;
      } else if (dp[(i + 1) * stride + j] >= dp[i * stride + j + 1]) {
        ops.push({ op: 'del', line: aMid[i] });
        i++;
      } else {
        ops.push({ op: 'ins', line: bMid[j] });
        j++;
      }
    }
    while (i < am) ops.push({ op: 'del', line: aMid[i++] });
    while (j < bn) ops.push({ op: 'ins', line: bMid[j++] });
  }

  for (let i = m - suffix; i < m; i++) ops.push({ op: 'eq', line: a[i] });

  const hunks: EditHunk[] = [];
  let nextId = 0;
  let k = 0;
  while (k < ops.length) {
    if (ops[k].op === 'eq') {
      const lines: string[] = [];
      while (k < ops.length && ops[k].op === 'eq') lines.push(ops[k++].line);
      hunks.push({ id: nextId++, kind: 'equal', lines });
    } else {
      const removedLines: string[] = [];
      const addedLines: string[] = [];
      while (k < ops.length && ops[k].op !== 'eq') {
        if (ops[k].op === 'del') removedLines.push(ops[k].line);
        else addedLines.push(ops[k].line);
        k++;
      }
      hunks.push({ id: nextId++, kind: 'change', removedLines, addedLines });
    }
  }
  return hunks;
}

/** Rebuilds the text from `hunks`, taking `addedLines` for accepted hunks and `removedLines` for rejected ones. */
export function buildEditedText(hunks: EditHunk[], accepted: Record<number, boolean>): string {
  const out: string[] = [];
  for (const h of hunks) {
    if (h.kind === 'equal') out.push(...h.lines);
    else out.push(...(accepted[h.id] ? h.addedLines : h.removedLines));
  }
  return out.join('\n');
}

/**
 * Where the selected passage `original` is in `body`: at `at` (where it was selected, while the
 * editor still knows) if it is still there, else its only occurrence. `null` when it is gone, or
 * when it appears several times and nothing tells which one was selected (`ambiguous`): replacing
 * the first one could change a passage the user never selected.
 */
export function locateSelection(body: string, original: string, at?: number): { index: number | null; ambiguous: boolean } {
  if (!original) return { index: null, ambiguous: false };
  if (at !== undefined && at >= 0 && body.startsWith(original, at)) return { index: at, ambiguous: false };
  const first = body.indexOf(original);
  if (first === -1) return { index: null, ambiguous: false };
  if (body.indexOf(original, first + 1) !== -1) return { index: null, ambiguous: true };
  return { index: first, ambiguous: false };
}

/**
 * Replaces `original` with `replacement` in `body` (content-anchored: at `at` when the passage is
 * still there, else at its only occurrence, see [`locateSelection`]). When `isSelection` is false,
 * replaces the whole body and reports `found = (body === original)`.
 */
export function replaceAnchored(
  body: string,
  original: string,
  replacement: string,
  isSelection: boolean,
  at?: number,
): { next: string; found: boolean; ambiguous?: boolean } {
  if (!isSelection) {
    return { next: replacement, found: body === original };
  }
  const { index, ambiguous } = locateSelection(body, original, at);
  if (index === null) return ambiguous ? { next: body, found: false, ambiguous } : { next: body, found: false };
  return {
    next: body.slice(0, index) + replacement + body.slice(index + original.length),
    found: true,
  };
}

/** Ranges in Markdown where a link must not be wrapped: fenced code, inline code, existing links. */
function protectedRanges(text: string): Array<[number, number]> {
  const ranges: Array<[number, number]> = [];
  // Fenced code blocks, inline code spans, and Markdown links/images.
  const re = /```[\s\S]*?```|~~~[\s\S]*?~~~|`[^`\n]+`|!?\[[^\]]*\]\([^)\n]*\)/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    ranges.push([m.index, m.index + m[0].length]);
  }
  return ranges;
}

function overlaps(ranges: Array<[number, number]>, start: number, end: number): boolean {
  for (const [a, b] of ranges) {
    if (start < b && end > a) return true;
  }
  return false;
}

/**
 * Wraps the first unprotected occurrence of each ticked suggestion's verbatim `quote` inside
 * `original` (or the whole note) into `[quote](steno:<kind>/<target>)`, the address written as the
 * core parses it (`formatAddress`: a person's name, which may hold spaces, percent-encoded). A
 * selection is found as by [`replaceAnchored`].
 */
export function applySelectedLinks(
  body: string,
  original: string,
  isSelection: boolean,
  links: AssistLinkSuggestion[],
  at?: number,
): { next: string; applied: number; found: boolean; ambiguous?: boolean } {
  let sliceStart = 0;
  let sliceEnd = body.length;
  if (isSelection) {
    const { index, ambiguous } = locateSelection(body, original, at);
    if (index === null) return ambiguous ? { next: body, applied: 0, found: false, ambiguous } : { next: body, applied: 0, found: false };
    sliceStart = index;
    sliceEnd = index + original.length;
  }
  const slice = body.slice(sliceStart, sliceEnd);
  const blocked = protectedRanges(slice);

  // Longest quotes first so a shorter quote inside a longer one does not preempt it.
  const ordered = [...links].sort((x, y) => y.quote.length - x.quote.length);
  const replacements: Array<{ start: number; end: number; md: string }> = [];
  const seenQuotes = new Set<string>();

  for (const link of ordered) {
    if (!link.quote || seenQuotes.has(link.quote)) continue;
    let from = 0;
    while (from <= slice.length - link.quote.length) {
      const idx = slice.indexOf(link.quote, from);
      if (idx === -1) break;
      const end = idx + link.quote.length;
      if (!overlaps(blocked, idx, end)) {
        const label = link.quote.replaceAll(']', '\\]');
        replacements.push({ start: idx, end, md: `[${label}](${formatAddress({ kind: link.kind, target: link.target })})` });
        blocked.push([idx, end]);
        seenQuotes.add(link.quote);
        break;
      }
      from = idx + 1;
    }
  }

  if (replacements.length === 0) {
    return { next: body, applied: 0, found: true };
  }

  replacements.sort((x, y) => y.start - x.start);
  let updated = slice;
  for (const r of replacements) {
    updated = updated.slice(0, r.start) + r.md + updated.slice(r.end);
  }
  return {
    next: body.slice(0, sliceStart) + updated + body.slice(sliceEnd),
    applied: replacements.length,
    found: true,
  };
}

/** Formats ticked action items as Markdown task list lines. */
export function formatExtractedActions(actions: AssistActionItem[]): string {
  return actions
    .map((a) => {
      const text = a.text.trim();
      const meta = [a.owner?.trim(), a.due?.trim()].filter(Boolean).join(' · ');
      return meta ? `- [ ] ${text} (${meta})` : `- [ ] ${text}`;
    })
    .join('\n');
}

/** Appends ticked action items at the end of `body`, separated by a blank line when non-empty. */
export function appendExtractedActions(body: string, actions: AssistActionItem[]): string {
  const block = formatExtractedActions(actions);
  if (!block) return body;
  const trimmedEnd = body.replace(/\s+$/, '');
  return trimmedEnd ? `${trimmedEnd}\n\n${block}\n` : `${block}\n`;
}
