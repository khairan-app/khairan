// The `/` menu: typing `/` at the start of a line lists the blocks that can be inserted (not in
// code, where a `/` is text).
// Built on CodeMirror's autocompletion; its Escape binding (`closeCompletion`) closes the menu
// and prevents the event, so app-level Escape handlers see `defaultPrevented`.
import { startCompletion, type Completion, type CompletionContext, type CompletionResult } from '@codemirror/autocomplete';
import type { EditorView } from '@codemirror/view';
import { provisional } from '../composition';
import { t } from '../i18n.svelte';
import { actionEntries } from './actionMenu';
import { noteAutocomplete } from './completion';
import { insertCodeBlock, insertDivider, insertTable, setBlock, type StateCommand } from './format';
import { CODE, insideNode } from './syntax';

const LINE = /^\s*\/([\p{L}\d]*)$/u;
/** How far into a line, in UTF-16 units, the `/` menu still opens. */
const SLASH_SCAN = 64;

type Item = { label: () => string; command: StateCommand };

// Labels are read when the menu opens: the UI language can change while the app runs.
const ITEMS: Item[] = [
  { label: () => t('Titre 1'), command: setBlock('h1') },
  { label: () => t('Titre 2'), command: setBlock('h2') },
  { label: () => t('Titre 3'), command: setBlock('h3') },
  { label: () => t('Liste à puces'), command: setBlock('bullet') },
  { label: () => t('Liste numérotée'), command: setBlock('ordered') },
  { label: () => t('Liste de cases'), command: setBlock('task') },
  { label: () => t('Citation'), command: setBlock('quote') },
  { label: () => t('Bloc de code'), command: insertCodeBlock },
  { label: () => t('Tableau'), command: insertTable },
  { label: () => t('Séparateur'), command: insertDivider },
];

const fold = (s: string) =>
  s
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase();

const matches = (label: string, query: string) =>
  fold(label)
    .split(/\s+/)
    .some((word) => word.startsWith(query));

function apply(command: StateCommand) {
  return (view: EditorView, _completion: Completion, from: number, to: number) => {
    view.dispatch({ changes: { from, to, insert: '' }, selection: { anchor: from } });
    command({ state: view.state, dispatch: (tr) => view.dispatch(tr) });
  };
}

export function makeSlashSource(extra?: { attachFile?: () => void; embedExtract?: boolean; insertTemplate?: () => void }) {
  return function slashSource(ctx: CompletionContext): CompletionResult | null {
    if (provisional(ctx.view)) return null;
    const line = ctx.state.doc.lineAt(ctx.pos);
    // Only near the start of a line: a long line is never sliced on a keystroke.
    if (ctx.pos - line.from > SLASH_SCAN) return null;
    const m = LINE.exec(ctx.state.sliceDoc(line.from, ctx.pos));
    if (!m || insideNode(ctx.state, ctx.pos, CODE)) return null;
    const query = fold(m[1]);
    const options: Completion[] = ITEMS.map((i) => ({ label: i.label(), command: i.command }))
      .filter((i) => matches(i.label, query))
      .map((i): Completion => ({ label: i.label, apply: apply(i.command) }));
    for (const { label, run } of actionEntries(ctx.state)) {
      if (!matches(label, query)) continue;
      options.push({
        label,
        apply: (view: EditorView, _completion: Completion, from: number, to: number) => {
          view.dispatch({ changes: { from, to, insert: '' }, selection: { anchor: from } });
          run(view);
        },
      });
    }
    if (extra?.embedExtract) {
      const label = t('Intégrer un extrait');
      if (matches(label, query)) {
        options.push({
          label,
          apply: (view: EditorView, _completion: Completion, from: number, to: number) => {
            view.dispatch({ changes: { from, to, insert: '!@' }, selection: { anchor: from + 2 } });
            startCompletion(view);
          },
        });
      }
    }
    // These open something of the page: the `/…` typed goes first.
    for (const [run, label] of [
      [extra?.insertTemplate, t('Modèle…')],
      [extra?.attachFile, t('Joindre un fichier…')],
    ] as const) {
      if (!run || !matches(label, query)) continue;
      options.push({
        label,
        apply: (view: EditorView, _completion: Completion, from: number, to: number) => {
          view.dispatch({ changes: { from, to, insert: '' }, selection: { anchor: from } });
          run();
        },
      });
    }
    if (options.length === 0) return null;
    return { from: ctx.pos - m[1].length - 1, options, filter: false };
  };
}

export const slashSource = makeSlashSource();

/** The `/` menu alone: the editor's autocompletion without references (`completion.ts`). */
export const slashMenu = () => noteAutocomplete();
