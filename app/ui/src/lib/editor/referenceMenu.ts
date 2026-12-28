// The reference menu (issue #1092): `[[` lists notes, `@` meetings, extracts, people, projects,
// actions and decisions. Picking one inserts `[title](steno:kind/id)`, or `[[Name]]` for a note of
// the same linked folder; `[[` also offers to create a note with the typed title. A bar of kind filters sits above the trigger while the
// menu is open (a click or Alt-←/→). The source lives in the editor's only `autocompletion()`
// (`completion.ts`), next to the `/` menu's.
import {
  closeCompletion,
  completionStatus,
  insertCompletionText,
  pickedCompletion,
  startCompletion,
  type Completion,
  type CompletionContext,
  type CompletionResult,
  type CompletionSource,
} from '@codemirror/autocomplete';
import { Prec, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { ViewPlugin, keymap, showTooltip, type Command, type EditorView, type Tooltip, type TooltipView } from '@codemirror/view';
import { provisional } from '../composition';
import { t } from '../i18n.svelte';
import { LINK_KINDS, formatAddress, titleLabel } from '../references';
import type { LinkKind, LinkTarget } from '../types';
import { FIND_LIMIT, TRIGGER_SCAN, narrowTargets } from './linkMatch';
import { ICONS, dayMonth, icon, kindLabel, referencesIn, type ReferenceHost } from './references';
import { CODE, insideNode } from './syntax';

/** Where a reference is being typed: `[[`, `@`, or `!@` (embed extract), its position and query. */
export type Trigger = { mark: '[[' | '@' | '!@'; from: number; query: string };

/** The kinds the menu lists: `all` is every kind but notes. */
export type FilterChoice = 'all' | LinkKind;

const WIKI = /\[\[([^\[\]()\n]{0,60})$/;
const EMBED_EXTRACT = /(?:^|[\s(])!@((?:[^\s@\[\]()][^@\[\]()\n]{0,59})?)$/u;
const MENTION = /(?:^|[\s(])@((?:[^\s@\[\]()][^@\[\]()\n]{0,59})?)$/u;

/** No menu inside code, links, images and bare addresses. */
const NO_MENU: ReadonlySet<string> = new Set([...CODE, 'Link', 'Image', 'URL']);

/**
 * The reference being typed just before `pos`, or `null`. Reads at most `TRIGGER_SCAN` units
 * before `pos`, and the line around it as the chips read it (`referencesIn`: whole up to
 * `LONG_BLOCK` units, else `REFERENCE_SCAN` around `pos`): a 1 MiB line stays cheap.
 */
export function referenceTrigger(state: EditorState, pos: number): Trigger | null {
  const line = state.doc.lineAt(pos);
  const start = Math.max(line.from, pos - TRIGGER_SCAN);
  const before = state.sliceDoc(start, pos);
  let trigger: Trigger | null = null;
  const wiki = WIKI.exec(before);
  if (wiki) trigger = { mark: '[[', from: start + wiki.index, query: wiki[1] };
  else {
    const embed = EMBED_EXTRACT.exec(before);
    const embedCut =
      embed?.index === 0 && before[0] === '!' && start > line.from && !/[\s(]/u.test(state.sliceDoc(start - 1, start));
    if (embed && !embedCut) trigger = { mark: '!@', from: pos - embed[1].length - 2, query: embed[1] };
    else {
      const mention = MENTION.exec(before);
      // An @ opening a window cut inside the line (a query of astral characters can be that long):
      // `^` stood for the cut, so the character before the window decides.
      const cut =
        mention?.index === 0 && before[0] === '@' && start > line.from && !/[\s(]/u.test(state.sliceDoc(start - 1, start));
      if (mention && !cut) trigger = { mark: '@', from: pos - mention[1].length - 1, query: mention[1] };
    }
  }
  if (!trigger || insideNode(state, pos, NO_MENU)) return null;
  // Editing the label of a reference that is already there (read as the chips read it).
  if (referencesIn(state, [{ from: pos, to: pos }]).some((r) => r.from < pos && pos < r.to)) return null;
  return trigger;
}

/** The order of the filter bar, and of Alt-←/→. */
const FILTERS: readonly FilterChoice[] = ['all', 'meeting', 'extract', 'person', 'project', 'action', 'decision', 'note'];
const ALL_KINDS: LinkKind[] = LINK_KINDS.filter((k) => k !== 'note');

function filterLabel(choice: FilterChoice): string {
  switch (choice) {
    case 'all':
      return t('Tout');
    case 'meeting':
      return t('Réunions');
    case 'extract':
      return t('Extraits');
    case 'person':
      return t('Personnes');
    case 'project':
      return t('Projets');
    case 'action':
      return t('Actions');
    case 'decision':
      return t('Décisions');
    case 'note':
      return t('Notes');
  }
}

/** A menu opened to pick a meeting for something else than citing it (« Actions de la réunion… »). */
export type MeetingPick = {
  /** Said instead of the kind filters. */
  label: string;
  /** The meeting picked; its trigger is gone, and `at` is where it was. */
  run(view: EditorView, target: LinkTarget, at: number): void;
};

type Filter = { from: number; choice: FilterChoice; pick?: MeetingPick };

const setFilter = StateEffect.define<Filter | null>();

/** The filter chosen for the trigger at `from`; forgotten once the cursor leaves that trigger. */
export const referenceFilter = StateField.define<Filter | null>({
  create: () => null,
  update(value, tr) {
    for (const e of tr.effects) if (e.is(setFilter)) return e.value;
    if (!value || (!tr.docChanged && !tr.selection)) return value;
    const from = tr.changes.mapPos(value.from, 1);
    const trigger = referenceTrigger(tr.state, tr.state.selection.main.head);
    if (!trigger || trigger.from !== from) return null;
    return from === value.from ? value : { ...value, from };
  },
});

/** The filter chosen for `trigger`, or `null` when none was. */
function chosenFor(state: EditorState, trigger: Trigger): FilterChoice | null {
  const chosen = state.field(referenceFilter, false);
  return chosen && chosen.from === trigger.from ? chosen.choice : null;
}

/** The filter in effect for `trigger`: the chosen one, else notes for `[[`, extracts for `!@`, and the rest for `@`. */
function choiceFor(state: EditorState, trigger: Trigger): FilterChoice {
  return chosenFor(state, trigger) ?? (trigger.mark === '[[' ? 'note' : trigger.mark === '!@' ? 'extract' : 'all');
}

/** Types the `@` of a menu of meetings at the caret, for `pick`; the caller starts the completion. */
export function pickMeeting(view: EditorView, pick: MeetingPick): void {
  const from = view.state.selection.main.head;
  view.dispatch({
    changes: { from, insert: '@' },
    selection: { anchor: from + 1 },
    effects: setFilter.of({ from, choice: 'meeting', pick }),
    userEvent: 'input',
  });
}

/** Takes back the `@` of [`pickMeeting`] at `from`, when there is nothing to pick. */
export function dismissPick(view: EditorView, from: number): void {
  view.dispatch({ changes: { from, to: from + 1 }, effects: setFilter.of(null) });
  closeCompletion(view);
}

function chooseFilter(view: EditorView, from: number, choice: FilterChoice): void {
  view.dispatch({ effects: setFilter.of({ from, choice }) });
  startCompletion(view);
}

/**
 * The trigger of the open reference menu, or `null` (no menu, or the `/` menu). A filter chosen
 * for the trigger keeps it open with no list: a kind with no result must not trap the user.
 */
function openTrigger(state: EditorState): Trigger | null {
  const open = completionStatus(state) !== null;
  if (!open && !state.field(referenceFilter, false)) return null;
  const trigger = referenceTrigger(state, state.selection.main.head);
  return trigger && (open || chosenFor(state, trigger) !== null) ? trigger : null;
}

/** Escape with a chosen filter: closes the menu and its bar, and forgets the choice. */
const dismiss: Command = (view) => {
  const trigger = openTrigger(view.state);
  if (!trigger || chosenFor(view.state, trigger) === null) return false;
  view.dispatch({ effects: setFilter.of(null) });
  closeCompletion(view);
  return true;
};

function stepFilter(step: number): Command {
  return (view) => {
    const trigger = openTrigger(view.state);
    if (!trigger || view.state.field(referenceFilter, false)?.pick) return false;
    const at = FILTERS.indexOf(choiceFor(view.state, trigger));
    chooseFilter(view, trigger.from, FILTERS[(at + step + FILTERS.length) % FILTERS.length]);
    return true;
  };
}
export const nextFilter = stepFilter(1);
export const previousFilter = stepFilter(-1);

function filterBarView(view: EditorView): TooltipView {
  const dom = document.createElement('div');
  dom.className = 'cm-reference-filter';
  dom.setAttribute('role', 'toolbar');
  const pick = view.state.field(referenceFilter, false)?.pick;
  if (pick) {
    dom.setAttribute('role', 'status');
    dom.textContent = pick.label;
    return { dom };
  }
  dom.setAttribute('aria-label', t('Types de référence'));
  const buttons = new Map<FilterChoice, HTMLButtonElement>();
  for (const choice of FILTERS) {
    if (choice === 'note') {
      const separator = document.createElement('span');
      separator.className = 'cm-reference-filter-separator';
      separator.setAttribute('role', 'separator');
      dom.appendChild(separator);
    }
    const button = document.createElement('button');
    button.type = 'button';
    // Not a tab stop: the keyboard path is Alt-←/→, without leaving the text.
    button.tabIndex = -1;
    button.textContent = filterLabel(choice);
    // The editor keeps the focus, so the menu stays open.
    button.addEventListener('mousedown', (e) => e.preventDefault());
    button.addEventListener('click', () => {
      const trigger = openTrigger(view.state);
      if (trigger) chooseFilter(view, trigger.from, choice);
    });
    buttons.set(choice, button);
    dom.appendChild(button);
  }
  const sync = (state: EditorState) => {
    const trigger = referenceTrigger(state, state.selection.main.head);
    const current = trigger ? choiceFor(state, trigger) : null;
    for (const [choice, button] of buttons) button.setAttribute('aria-pressed', String(choice === current));
  };
  sync(view.state);
  return { dom, update: (u) => sync(u.state) };
}

/** The filter bar, above the trigger while a reference menu is open. */
const filterBar = StateField.define<Tooltip | null>({
  create: () => null,
  update(tip, tr) {
    const trigger = openTrigger(tr.state);
    if (!trigger) return null;
    return tip && tip.pos === trigger.from ? tip : { pos: trigger.from, above: true, create: filterBarView };
  },
  provide: (f) => showTooltip.from(f),
});

/** A note being created from the menu: where its reference goes once the core answers. */
type Creation = { from: number; to: number };
const trackCreation = StateEffect.define<{ id: number; range: Creation }>();
const endCreation = StateEffect.define<number>();
let creationIds = 0;

/** The ranges of the notes being created, mapped through the edits made meanwhile. */
const creations = StateField.define<ReadonlyMap<number, Creation>>({
  create: () => new Map(),
  update(value, tr) {
    let next = value;
    if (tr.docChanged && value.size) {
      const mapped = new Map<number, Creation>();
      for (const [id, r] of value) {
        const from = tr.changes.mapPos(r.from, 1);
        // Deleted meanwhile: the reference goes where the range was.
        mapped.set(id, { from, to: Math.max(from, tr.changes.mapPos(r.to, -1)) });
      }
      next = mapped;
    }
    for (const e of tr.effects) {
      if (e.is(trackCreation)) (next = new Map(next)).set(e.value.id, e.value.range);
      if (e.is(endCreation) && next.has(e.value)) (next = new Map(next)).delete(e.value);
    }
    return next;
  },
});

/** Editors destroyed: CodeMirror ignores what is dispatched to them. */
const closed = new WeakSet<EditorView>();
const closedTracker = ViewPlugin.define((view) => ({ destroy: () => closed.add(view) }));

function finishCreation(view: EditorView, host: ReferenceHost, id: number, title: string, noteId: number | null): void {
  const range = view.state.field(creations, false)?.get(id);
  if (!range) return;
  const insert = noteId === null ? '' : `[${titleLabel(title)}](${formatAddress({ kind: 'note', target: String(noteId) })})`;
  if (closed.has(view)) {
    // The page was left before the core answered: the reference goes into the editor's last text,
    // which the page saves in its place (#1108).
    if (noteId !== null) host.createdAfterClose?.(view.state.sliceDoc(0, range.from) + insert + view.state.sliceDoc(range.to), noteId);
    return;
  }
  if (noteId === null) {
    view.dispatch({ effects: endCreation.of(id) });
    return;
  }
  const sel = view.state.selection.main;
  // A cursor still right after the typed title goes after the reference; elsewhere it stays.
  const follow = sel.empty && sel.head === range.to;
  view.dispatch({
    changes: { from: range.from, to: range.to, insert },
    effects: endCreation.of(id),
    ...(follow ? { selection: { anchor: range.from + insert.length } } : {}),
  });
}

/** A completion of the reference menu; `target` is absent for « Créer la note ». */
export type ReferenceCompletion = Completion & { target?: LinkTarget };

function detail(target: LinkTarget): string {
  const day = target.date ? dayMonth(target.date) : '';
  return [day, target.meeting ?? target.project ?? ''].filter(Boolean).join(' · ');
}

function targetOption(host: ReferenceHost, target: LinkTarget, embed = false, pick?: MeetingPick): ReferenceCompletion {
  const isEmbed = embed && target.kind === 'extract';
  // Between two notes of one linked folder, the link its other tools read too (#1279).
  const refText = target.wikilink ? `[[${target.wikilink}]]` : `${isEmbed ? '!' : ''}[${titleLabel(target.title)}](${formatAddress({ kind: target.kind, target: target.target })})`;
  return {
    label: target.title,
    type: target.kind,
    detail: detail(target) || undefined,
    target,
    apply: (view, completion, from, to) => {
      if (pick) {
        view.dispatch({ changes: { from, to }, selection: { anchor: from }, effects: setFilter.of(null), annotations: pickedCompletion.of(completion) });
        pick.run(view, target, from);
        return;
      }
      if (isEmbed) {
        const line = view.state.doc.lineAt(from);
        const needsLead = from > line.from && line.text.slice(0, from - line.from).trim() !== '';
        const text = `${needsLead ? '\n' : ''}${refText}\n`;
        view.dispatch({ ...insertCompletionText(view.state, text, from, to), annotations: pickedCompletion.of(completion) });
      } else {
        view.dispatch({ ...insertCompletionText(view.state, refText, from, to), annotations: pickedCompletion.of(completion) });
      }
      if (target.confidential) host.picked(target);
    },
  };
}

function createOption(host: ReferenceHost, title: string): ReferenceCompletion {
  return {
    label: t('Créer la note « {title} »', { title }),
    type: 'create',
    apply: (view, _completion, from, to) => {
      const id = ++creationIds;
      view.dispatch({ effects: trackCreation.of({ id, range: { from, to } }) });
      closeCompletion(view);
      host.createNote(title).then(
        (noteId) => finishCreation(view, host, id, title, noteId),
        () => finishCreation(view, host, id, title, null),
      );
    },
  };
}

const fold = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/** The title « Créer la note » offers for `trigger` among `found`, or `null` when it offers none. */
function creationTitle(trigger: Trigger, choice: FilterChoice, found: readonly LinkTarget[]): string | null {
  const title = trigger.query.trim();
  if (trigger.mark !== '[[' || choice !== 'note' || !title) return null;
  return found.some((target) => target.kind === 'note' && fold(target.title) === fold(title)) ? null : title;
}

/** What the core answered for a query, which typing narrows (`narrowTargets`). */
type Answer = { query: string; found: readonly LinkTarget[]; complete: boolean };

/**
 * The menu for `trigger` showing `targets`. While the user types, `update` narrows the core's
 * `answer` without asking again; it returns `null`, and CodeMirror asks the source, when the
 * trigger moved, the filter changed or only the core can tell (`narrowTargets`).
 */
function referenceResult(
  host: ReferenceHost,
  trigger: Trigger,
  choice: FilterChoice,
  answer: Answer,
  targets: readonly LinkTarget[],
  pick?: MeetingPick,
): CompletionResult | null {
  const options = targets.map((target) => targetOption(host, target, trigger.mark === '!@', pick));
  const title = creationTitle(trigger, choice, targets);
  if (title) options.push(createOption(host, title));
  if (!options.length) return null;
  return {
    from: trigger.from,
    options,
    filter: false,
    update(_current, from, _to, ctx) {
      const now = referenceTrigger(ctx.state, ctx.pos);
      if (!now || now.mark !== trigger.mark || now.from !== from || choiceFor(ctx.state, now) !== choice) return null;
      const narrowed = narrowTargets(answer, now.query);
      return narrowed && referenceResult(host, now, choice, answer, narrowed, pick);
    },
  };
}

/** The `[[` / `@` source: asks the host for targets of the current filter. */
export function referenceSource(host: ReferenceHost): CompletionSource {
  return async (ctx: CompletionContext): Promise<CompletionResult | null> => {
    if (provisional(ctx.view)) return null;
    const trigger = referenceTrigger(ctx.state, ctx.pos);
    if (!trigger) return null;
    const choice = choiceFor(ctx.state, trigger);
    let found: LinkTarget[];
    try {
      found = await host.find(trigger.query, choice === 'all' ? ALL_KINDS : [choice]);
    } catch {
      return null;
    }
    if (ctx.aborted) return null;
    const answer = { query: trigger.query, found, complete: found.length < FIND_LIMIT };
    const chosen = ctx.state.field(referenceFilter, false);
    return referenceResult(host, trigger, choice, answer, found, chosen?.from === trigger.from ? chosen.pick : undefined);
  };
}

/** The kind icon before an option, and the lock after a confidential one (`addToOptions`). */
export const referenceOptionParts = [
  {
    position: 20,
    render(completion: Completion): Node | null {
      const kind = completion.type;
      // The kind is spoken: a meeting and a project with one title must not sound alike.
      if (kind === 'create') return icon('plus', 'cm-completionKind');
      return kind && kind in ICONS ? icon(ICONS[kind as LinkKind], 'cm-completionKind', kindLabel(kind as LinkKind)) : null;
    },
  },
  {
    position: 90,
    render(completion: Completion): Node | null {
      if (!(completion as ReferenceCompletion).target?.confidential) return null;
      const lock = document.createElement('span');
      lock.className = 'cm-completionLock';
      lock.setAttribute('role', 'img');
      lock.setAttribute('aria-label', t('Confidentiel'));
      lock.appendChild(icon('lock', 'cm-completionLockIcon'));
      return lock;
    },
  },
];

/**
 * What the reference menu adds next to its source: filter state and bar, creations, keys. Put
 * before `autocompletion()`, so its Escape runs before the completion keymap's.
 */
export function referenceMenu(): Extension {
  return [
    referenceFilter,
    filterBar,
    creations,
    closedTracker,
    Prec.highest(
      keymap.of([
        { key: 'Alt-ArrowRight', run: nextFilter },
        { key: 'Alt-ArrowLeft', run: previousFilter },
        { key: 'Escape', run: dismiss },
      ]),
    ),
  ];
}
