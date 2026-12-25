// A task item that starts with a reference to an action (`- [ ] [label](steno:action/…)`, #1097):
// its box is that action's status. It shows the status `resolve_links` gives, whatever character
// the text holds; ticking it writes the status, then the character. The character stays out of the
// undo history, or ⌘Z would restore it and not the status. Without a host that writes statuses (a
// meeting's notepad), these items are ordinary ones.
import {
  MapMode,
  Prec,
  StateEffect,
  StateField,
  Transaction,
  type ChangeSet,
  type EditorState,
  type Extension,
  type Text,
} from '@codemirror/state';
import { EditorView, ViewPlugin, keymap, type Command, type ViewUpdate } from '@codemirror/view';
import { actionChange, onActionUndone } from '../actionUndo';
import { t } from '../i18n.svelte';
import { refKey, type ScannedReference } from '../references';
import { toastError } from '../ui.svelte';
import { selectedBoxes, type TaskBox } from './format';
import { hostFacet, referencesIn, refreshReferences, resolvedField, setResolved } from './references';
import type { LinkRef, ResolvedLink } from '../types';

/**
 * The action that the item whose box ends at `markerEnd` starts with, among `refs` (sorted), when
 * boxes are statuses here. A reference further in the sentence belongs to another task: the core
 * reads the same items (`export::task_mark`).
 */
export function boxAction(state: EditorState, refs: readonly ScannedReference[], markerEnd: number): ScannedReference | null {
  if (!state.facet(hostFacet)?.setActionStatus) return null;
  let lo = 0;
  let hi = refs.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (refs[mid].from < markerEnd) lo = mid + 1;
    else hi = mid;
  }
  const r = refs[lo];
  if (!r || r.embed || r.ref.kind !== 'action' || r.from === markerEnd) return null;
  return /^[ \t]+$/.test(state.sliceDoc(markerEnd, r.from)) ? r : null;
}

const actionOf = (state: EditorState, box: TaskBox) =>
  boxAction(state, referencesIn(state, [{ from: box.at + 2, to: box.at + 2 }]), box.at + 2);

/** What an action's box shows: its live status once known, and why it cannot be ticked. */
export function actionBoxShown(state: EditorState, ref: LinkRef, written: boolean): { checked: boolean; reason: string } {
  const r = state.field(resolvedField, false)?.get(refKey(ref));
  if (!r) return { checked: written, reason: '' };
  if (r.status === 'found') return { checked: r.done ?? written, reason: '' };
  return { checked: written, reason: r.status === 'deleted' ? t('Supprimé') : t('Plus dans le compte rendu') };
}

/**
 * The boxes a tick wrote, or is about to write: their character's position and their action. Kept
 * to give the character back on « Annuler », and to find it when an undo removes the box around it.
 */
type Ticked = { at: number; target: string; gesture?: number };
let gestures = 0;
const follow = StateEffect.define<Ticked>();

/** Where the character at `at` is after `changes`; null when it is removed, not written over. */
function charAfter(changes: ChangeSet, at: number): number | null {
  let removed = false;
  changes.iterChangedRanges((from, to, fromB, toB) => {
    if (from <= at && at < to && !(to - from === 1 && toB - fromB === 1)) removed = true;
  }, true);
  return removed ? null : changes.mapPos(at, 1);
}

const ticked = StateField.define<readonly Ticked[]>({
  create: () => [],
  update(value, tr) {
    let next = value;
    if (tr.docChanged && value.length)
      next = value.flatMap((x) => {
        const at = charAfter(tr.changes, x.at);
        return at === null ? [] : [{ ...x, at }];
      });
    for (const e of tr.effects) if (e.is(follow)) next = [...next.filter((x) => x.at !== e.value.at), e.value];
    return next;
  },
});

/** The actions whose boxes were ticked here, kept after their lines are removed. */
const tickedActions = StateField.define<ReadonlySet<string>>({
  create: () => new Set(),
  update(value, tr) {
    let next = value;
    for (const e of tr.effects) if (e.is(follow) && !next.has(e.value.target)) next = new Set([...next, e.value.target]);
    return next;
  },
});

/** Writes `done` in the box whose character is at `at`, if it is still a box of `target`. */
function characterChange(state: EditorState, at: number, target: string, done: boolean) {
  if (at < 1 || at + 2 > state.doc.length) return null;
  const marker = /^\[([ xX])\]$/.exec(state.sliceDoc(at - 1, at + 2));
  if (!marker || (marker[1] !== ' ') === done) return null;
  if (actionOf(state, { at, checked: !done })?.ref.target !== target) return null;
  return { from: at, to: at + 1, insert: done ? 'x' : ' ' };
}

/**
 * The character of each followed box of `actions` (by target), outside the undo history: those of
 * `gesture` only when given.
 */
function writeCharacters(view: EditorView, actions: ReadonlyMap<string, boolean>, gesture?: number): void {
  const changes = view.state.field(ticked).flatMap((x) => {
    const done = gesture === undefined || x.gesture === gesture ? actions.get(x.target) : undefined;
    const change = done === undefined ? null : characterChange(view.state, x.at, x.target, done);
    return change ? [change] : [];
  });
  if (changes.length) view.dispatch({ changes, annotations: Transaction.addToHistory.of(false), userEvent: 'input.toggle' });
}

async function resolve(view: EditorView, refs: LinkRef[]): Promise<ResolvedLink[]> {
  const links = await view.state.facet(hostFacet)!.resolve(refs);
  if (links.length) view.dispatch({ effects: setResolved.of(links) });
  return links;
}

/**
 * Ticks or unticks `boxes` together, as `toggleTasks` does: all ticked when one is not, else all
 * unticked. Ordinary boxes are an edit of the text; for an action's box the status is written first,
 * then the character. An action gone is left alone.
 */
export async function tickBoxes(view: EditorView, boxes: readonly TaskBox[]): Promise<void> {
  const host = view.state.facet(hostFacet)!;
  const items = boxes.map((box) => ({ box, ref: actionOf(view.state, box) }));
  // Their places are followed while the core answers.
  const gesture = ++gestures;
  view.dispatch({ effects: items.flatMap(({ box, ref }) => (ref ? [follow.of({ at: box.at, target: ref.ref.target, gesture })] : [])) });
  const known = () => view.state.field(resolvedField);
  const unknown = items.flatMap(({ ref }) => (ref && !known().has(refKey(ref.ref)) ? [ref.ref] : []));
  // Ordinary boxes are read now, before anything moves them.
  const usable = items.filter(({ ref }) => !ref || !known().has(refKey(ref.ref)) || known().get(refKey(ref.ref))!.status === 'found');
  try {
    const answers = new Map<string, ResolvedLink>();
    if (unknown.length) {
      const doc = view.state.doc;
      for (const r of await resolve(view, unknown)) answers.set(refKey(r), r);
      // The boxes' places were read before: nothing is written over a text that moved meanwhile.
      if (view.state.doc !== doc) return;
    }
    const found = (ref: LinkRef) => {
      const r = answers.get(refKey(ref)) ?? known().get(refKey(ref));
      return r?.status === 'found' ? r : null;
    };
    const live = usable.filter(({ ref }) => !ref || found(ref.ref));
    if (!live.length) return;
    const done = live.some(({ box, ref }) => !(ref ? found(ref.ref)!.done : box.checked));
    const ordinary = live.filter(({ box, ref }) => !ref && box.checked !== done);
    if (ordinary.length)
      view.dispatch({
        changes: ordinary.map(({ box }) => ({ from: box.at, to: box.at + 1, insert: done ? 'x' : ' ' })),
        userEvent: 'input.toggle',
      });

    const actions = new Map(live.flatMap(({ ref }) => (ref ? [[ref.ref.target, ref] as const] : [])));
    const written: { ref: LinkRef; offerUndo: (() => void) | null }[] = [];
    for (const [target, r] of actions) {
      const link = found(r.ref)!;
      // Done already: the character follows, and nothing is said.
      if (link.done === done) {
        written.push({ ref: r.ref, offerUndo: null });
        continue;
      }
      const id = Number(target.slice(target.indexOf('/') + 1));
      const offerUndo = actionChange({ id, text: link.title ?? r.label }, done);
      try {
        await host.setActionStatus!(id, done);
        written.push({ ref: r.ref, offerUndo });
      } catch (e) {
        toastError(e);
      }
    }
    if (!written.length) return;
    // The core says nothing of an action that went meanwhile: read it again before writing.
    const after = new Map((await resolve(view, written.map((w) => w.ref))).map((r) => [refKey(r), r]));
    const characters = new Map<string, boolean>();
    for (const { ref, offerUndo } of written) {
      const r = after.get(refKey(ref));
      if (r?.status !== 'found' || r.done !== done) continue;
      characters.set(ref.target, done);
      offerUndo?.();
    }
    writeCharacters(view, characters, gesture);
  } catch (e) {
    toastError(e);
  }
}

/**
 * Mod-Enter on lines that hold an action's box. With the caret inside a reference, it opens it (the
 * next binding); at its edges, as at the end of the item, it ticks.
 */
const toggle: Command = (view) => {
  const boxes = selectedBoxes(view.state);
  if (!boxes.some((b) => actionOf(view.state, b))) return false;
  const { empty, head } = view.state.selection.main;
  if (empty && referencesIn(view.state, [{ from: head, to: head }]).some((r) => r.from < head && head < r.to)) return false;
  void tickBoxes(view, boxes);
  return true;
};

/** « Annuler » of a tick, here or on another screen: the box follows, and the character a tick wrote. */
const undone = ViewPlugin.define((view) => {
  const off = onActionUndone(async (id) => {
    if (!view.state.facet(hostFacet)?.setActionStatus) return;
    refreshReferences(view);
    const targets = new Set(view.state.field(ticked).flatMap((x) => (x.target.endsWith(`/${id}`) ? [x.target] : [])));
    if (!targets.size) return;
    try {
      const links = await resolve(view, [...targets].map((target) => ({ kind: 'action', target })));
      writeCharacters(view, new Map(links.flatMap((r) => (r.status === 'found' ? [[r.target, !!r.done] as const] : []))));
    } catch (e) {
      toastError(e);
    }
  });
  return { destroy: off };
});

/** A task item, up to its box's character, and the action it starts with if it starts with one. */
const BOX = /^((?: {0,3}> ?)*\s*(?:[-*+]|\d{1,9}[.)]) +\[)([ xX]?)(?:\](?:[ \t]+\[.*?\]\(steno:action\/([^)\s]+)\))?|$)/;

/** The box of the item on the line of `pos`: its character's place, what it holds, its action. */
function boxLine(doc: Text, pos: number) {
  const line = doc.lineAt(pos);
  const m = BOX.exec(line.text);
  return m ? { at: line.from + m[1].length, mark: m[2], target: m[3] } : null;
}

/**
 * The characters that undo or redo left without their box. A tick writes a box's character outside
 * the history, so removing the text around it keeps it, and it would stay as text nobody typed.
 * Only a character a tick wrote: followed, or in the box of an action ticked here.
 */
function strays(tr: Transaction): number[] {
  const before = tr.startState.doc;
  const followed = new Set(tr.startState.field(ticked).map((x) => x.at));
  const actions = tr.startState.field(tickedActions);
  const found = new Set<number>();
  const check = (at: number) => {
    const now = charAfter(tr.changes, at);
    if (now === null || !/^[ xX]$/.test(before.sliceString(at, at + 1))) return;
    const box = boxLine(before, at);
    if (!followed.has(at) && !(box?.at === at && box.target && actions.has(box.target))) return;
    const doc = tr.newDoc;
    if (doc.sliceString(Math.max(0, now - 1), now) !== '[' || doc.sliceString(now + 1, now + 2) !== ']') found.add(now);
  };
  // The characters next to a removed bracket.
  tr.changes.iterChangedRanges((from, to) => {
    if (to > from && before.sliceString(to - 1, to) === '[' && to < before.length) check(to);
    if (to > from && before.sliceString(from, from + 1) === ']' && from > 0) check(from - 1);
  }, true);
  return [...found];
}

/**
 * After undo or redo: a character left without its box goes, a box of a ticked action put back
 * empty gets one, and every box a tick wrote says its action's status again.
 */
function mend(u: ViewUpdate): void {
  for (const tr of u.transactions) {
    if (!tr.isUserEvent('undo') && !tr.isUserEvent('redo')) continue;
    const state = u.state;
    const actions = state.field(tickedActions);
    if (!actions.size) continue;
    const status = (target: string) => state.field(resolvedField, false)?.get(refKey({ kind: 'action', target }))?.done;
    const changes: { from: number; to?: number; insert: string }[] = strays(tr).map((at) => ({ from: at, to: at + 1, insert: '' }));
    const boxes = new Map(state.field(ticked).map((x) => [x.at, x.target]));
    const back: Ticked[] = [];
    let seen = 0;
    tr.changes.iterChangedRanges((_fromA, _toA, from, to) => {
      for (let pos = from; pos <= to; ) {
        const line = state.doc.lineAt(pos);
        pos = line.to + 1;
        if (line.number <= seen) continue;
        seen = line.number;
        const box = boxLine(state.doc, line.from);
        if (!box?.target || !actions.has(box.target)) continue;
        if (!box.mark) changes.push({ from: box.at, insert: status(box.target) ? 'x' : ' ' });
        // A box this undo or redo brought back is followed again.
        else if (from <= box.at && box.at < to) boxes.set(box.at, box.target);
        else continue;
        back.push({ at: box.at, target: box.target });
      }
    });
    for (const [at, target] of boxes) {
      const done = status(target);
      const change = done === undefined ? null : characterChange(state, at, target, done);
      if (change) changes.push(change);
    }
    if (!changes.length && !back.length) continue;
    const set = state.changes(changes);
    u.view.dispatch({
      changes: set,
      effects: back.map((x) => follow.of({ ...x, at: set.mapPos(x.at, -1) })),
      annotations: Transaction.addToHistory.of(false),
    });
  }
}

export function actionBoxes(): Extension {
  return [
    ticked,
    tickedActions,
    undone,
    Prec.high(keymap.of([{ key: 'Mod-Enter', run: toggle }])),
    EditorView.updateListener.of(mend),
  ];
}
