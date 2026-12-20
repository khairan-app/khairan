/**
 * Formats dictated text for insertion at `[from, to]` in `docText` so adjacent words keep a
 * single space while punctuation, line starts and opening brackets stay clean.
 */
export function dictationInsertion(docText: string, from: number, to: number, text: string): string {
  const cleaned = text.trim();
  if (!cleaned) return '';
  const before = from > 0 ? docText[from - 1] : '';
  const after = to < docText.length ? docText[to] : '';
  const lead = before && !/[\s([{«"']/.test(before) ? ' ' : '';
  const trail = after && !/[\s.,;:!?)\]}»"']/.test(after) ? ' ' : '';
  return `${lead}${cleaned}${trail}`;
}
