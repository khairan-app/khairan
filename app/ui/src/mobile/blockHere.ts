import type { EditorState } from '@codemirror/state';
import type { Block } from '../lib/editor/format';

export type BlockHere = Block;

/** What the line of the caret is, read from the line alone: said at every move of the caret. */
export function blockHere(state: EditorState): BlockHere {
  const text = state.doc.lineAt(state.selection.main.head).text.slice(0, 200);
  if (/^\s*(?:[-*+]|\d+[.)])\s+\[[ xX]\](?:\s|$)/.test(text)) return 'task';
  if (/^\s*[-*+]\s/.test(text)) return 'bullet';
  if (/^\s*\d+[.)]\s/.test(text)) return 'ordered';
  if (/^\s*>/.test(text)) return 'quote';
  const level = /^(#{1,3})\s/.exec(text)?.[1].length;
  return level ? (`h${level}` as Block) : 'paragraph';
}
