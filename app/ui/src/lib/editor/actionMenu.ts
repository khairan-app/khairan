// The `/` menu's two entries that insert actions as a list of boxes (#1097): those of a meeting,
// picked in the reference menu, and the user's open ones. Offered where an item's box is its
// action's status (`actionBoxes.ts`).
import { startCompletion } from '@codemirror/autocomplete';
import { isolateHistory } from '@codemirror/commands';
import { StateEffect, StateField, type EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { t, tn } from '../i18n.svelte';
import { formatAddress, titleLabel } from '../references';
import { toast, toastError } from '../ui.svelte';
import { dismissPick, pickMeeting } from './referenceMenu';
import { RESOLVE_BATCH, hostFacet, setResolved, type ReferenceHost } from './references';
import type { Action, LinkRef, LinkTarget, ResolvedLink } from '../types';

/** Most of « Mes actions ouvertes » inserted at once. */
const MAX_MINE = 20;

/** Where each list being fetched goes, followed through the edits made meanwhile. */
const place = StateEffect.define<{ id: number; at: number | null }>();
const places = StateField.define<ReadonlyMap<number, number>>({
  create: () => new Map(),
  update(value, tr) {
    let next = value;
    if (tr.docChanged && value.size) next = new Map([...value].map(([id, at]) => [id, tr.changes.mapPos(at, 1)]));
    for (const e of tr.effects)
      if (e.is(place)) {
        const copy = new Map(next);
        if (e.value.at === null) copy.delete(e.value.id);
        else copy.set(e.value.id, e.value.at);
        next = copy;
      }
    return next;
  },
});
let ids = 0;

/** `refs` as the core resolves them now, in order. */
async function resolved(host: ReferenceHost, refs: LinkRef[]): Promise<ResolvedLink[]> {
  const out: ResolvedLink[] = [];
  for (let i = 0; i < refs.length; i += RESOLVE_BATCH) out.push(...(await host.resolve(refs.slice(i, i + RESOLVE_BATCH))));
  return out;
}

const refOf = (a: Action): LinkRef => ({ kind: 'action', target: `${a.meeting_id}/${a.id}` });

/** A list of boxes at `at`, one per reference found, in one undo step of its own. */
function insertList(view: EditorView, at: number, links: ResolvedLink[]): void {
  const line = view.state.doc.lineAt(at);
  const before = line.text.slice(0, at - line.from);
  const indent = /^\s*$/.test(before) ? before : '';
  const items = links.map((l) => {
    const label = titleLabel(l.title ?? '') || t('Action');
    return `- [${l.done ? 'x' : ' '}] [${label}](${formatAddress(l)})`;
  });
  const insert = `${indent === before ? '' : '\n'}${items.join(`\n${indent}`)}${at < line.to ? '\n' : ''}`;
  view.dispatch({
    changes: { from: at, insert },
    selection: { anchor: at + insert.length - (at < line.to ? 1 : 0) },
    effects: setResolved.of(links),
    annotations: isolateHistory.of('full'),
    scrollIntoView: true,
  });
}

/** Fetches what to insert at `at` and inserts it there, wherever the edits made meanwhile leave it. */
async function insertFetched(view: EditorView, at: number, fetch: () => Promise<ResolvedLink[]>): Promise<void> {
  const id = ++ids;
  view.dispatch({ effects: [...(view.state.field(places, false) ? [] : [StateEffect.appendConfig.of(places)]), place.of({ id, at })] });
  try {
    const links = await fetch();
    const to = view.state.field(places).get(id);
    if (to !== undefined && links.length) insertList(view, to, links);
  } catch (e) {
    toastError(e);
  } finally {
    view.dispatch({ effects: place.of({ id, at: null }) });
  }
}

function meetingActions(view: EditorView, host: ReferenceHost, target: LinkTarget, at: number): void {
  void insertFetched(view, at, async () => {
    const actions = await host.meetingActions!(target.target);
    const links = (await resolved(host, actions.map(refOf))).filter((l) => l.status === 'found');
    if (!links.length) toast(t('Cette réunion n’a aucune action.'));
    // As picking the meeting in the reference menu does.
    else if (target.confidential) host.picked(target);
    return links;
  });
}

/** Opens the reference menu on the meetings: the one picked gives its actions. */
function fromMeeting(view: EditorView, host: ReferenceHost): void {
  const from = view.state.selection.main.head;
  pickMeeting(view, {
    label: t('Actions de quelle réunion ?'),
    run: (v, target, at) => meetingActions(v, host, target, at),
  });
  startCompletion(view);
  host.find('', ['meeting']).then(
    (found) => {
      if (found.length || view.state.sliceDoc(from, from + 1) !== '@') return;
      dismissPick(view, from);
      toast(t('Aucune réunion.'));
    },
    (e) => toastError(e),
  );
}

/** The core's rule for an action owned by the user (`share::is_me`). */
const isMine = (owner: string | null) => /^(moi|me)$/i.test(owner?.trim() ?? '');
/** A due date to sort on; one written in words (« vendredi ») counts as none. */
const dueKey = (a: Action) => (/^\d{4}-\d{2}-\d{2}/.test(a.due ?? '') ? a.due!.slice(0, 10) : '9999');

function myActions(view: EditorView, host: ReferenceHost): void {
  void insertFetched(view, view.state.selection.main.head, async () => {
    // Oldest due date first, so the overdue ones lead.
    const mine = (await host.openActions!()).filter((a) => isMine(a.owner)).sort((a, b) => dueKey(a).localeCompare(dueKey(b)));
    const found = (await resolved(host, mine.map(refOf))).filter((l) => l.status === 'found');
    // A note that is not confidential must not become so by surprise.
    const usable = host.confidential?.() ? found : found.filter((l) => !l.confidential);
    const secret = found.length - usable.length;
    if (!usable.length && !secret) toast(t('Aucune action ouverte à votre nom.'));
    if (usable.length > MAX_MINE)
      toast(tn(usable.length - MAX_MINE, '{n} autre action ouverte n’est pas insérée.', '{n} autres actions ouvertes ne sont pas insérées.'));
    if (secret)
      toast(
        tn(
          secret,
          '{n} action d’une réunion confidentielle n’est pas insérée : la citer rendrait la note confidentielle.',
          '{n} actions de réunions confidentielles ne sont pas insérées : les citer rendrait la note confidentielle.',
        ),
      );
    return usable.slice(0, MAX_MINE);
  });
}

/** The entries for the `/` menu: none where boxes are not statuses. */
export function actionEntries(state: EditorState): { label: string; run: (view: EditorView) => void }[] {
  const host = state.facet(hostFacet);
  if (!host?.setActionStatus || !host.meetingActions || !host.openActions) return [];
  return [
    { label: t('Actions de la réunion…'), run: (view) => fromMeeting(view, host) },
    { label: t('Mes actions ouvertes'), run: (view) => myActions(view, host) },
  ];
}
