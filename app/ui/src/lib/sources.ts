// Where a decision or an action of a summary comes from (#1099): the transcript sentences its
// summary names. The summary plays them or opens the transcript panel at them, highlighted.

import { EXAMPLE_ID, EXAMPLE_PATH } from './example/id';
import type { Decision, ItemSource } from './types';

/** Whether a decision or an action has source sentences left (an empty list is no source). */
export function hasSource(s: ItemSource | undefined | null): s is ItemSource {
  return !!s && s.segment_ids.length > 0;
}

/** Route of the meeting's transcript at the sources, all of them highlighted. */
export function sourceRoute(meetingId: string, s: ItemSource): string {
  const page = meetingId === EXAMPLE_ID ? EXAMPLE_PATH : `/meetings/${meetingId}`;
  return `${page}?tab=transcript&segment=${s.segment_ids[0]}&sources=${s.segment_ids.join(',')}`;
}

/**
 * A decision's text as compared between the summary and the decision rows: inline emphasis marks
 * (`*`, `_`, backticks) removed, since the summary's items carry them and the rows do not, then
 * spacing and case ignored. No other fuzziness: a reworded decision does not match.
 */
export function decisionKey(text: string): string {
  return text.normalize('NFC').replace(/[*_`]/g, '').replace(/\s+/g, ' ').trim().toLowerCase();
}

const ITEM = /^(?:[-*+]|\d+[.)]) (?=\S)/;
/** An item that starts a block of its own (heading, quote, nested list): not plain text. */
const BLOCK_SYNTAX = /^(?:#{1,6} |> |\d+[.)] |[-*+] )/;

/**
 * The items of a summary's decisions, without their list marker, when every non-blank line is a
 * top-level list item; `null` otherwise (nested lists, paragraphs, tables), shown as written.
 */
export function decisionItems(body: string): string[] | null {
  const lines = body.split(/\r?\n/).filter((l) => l.trim());
  if (!lines.length || !lines.every((l) => ITEM.test(l))) return null;
  const items = lines.map((l) => l.replace(ITEM, '').trimEnd());
  return items.some((i) => BLOCK_SYNTAX.test(i)) ? null : items;
}

/** For each item, the first decision row not yet taken with the same text (`decisionKey`), or `null`. */
export function matchDecisions(items: string[], rows: Decision[]): (Decision | null)[] {
  const taken = new Set<number>();
  return items.map((item) => {
    const key = decisionKey(item);
    const row = rows.find((r) => !taken.has(r.id) && decisionKey(r.text) === key);
    if (!row) return null;
    taken.add(row.id);
    return row;
  });
}
