// Embedded meeting extracts in the note editor (`![title](steno:extract/<id>)`, issue #1093):
// - Standalone lines holding an embedded extract render as a block card (`StateField`, sharing the
//   same block-widget pattern as `tablePreview.ts` and `attachments.ts`): title, meeting & date,
//   sentences as plain text (`Speaker : text`, never HTML — #1120), and a ▶ / ⏸ button when the
//   meeting's audio is kept and the extract has times.
// - Playback lives outside the widget (`extractAudio.svelte.ts`) so scrolling a card out of view
//   never stops audio.
// - A deleted extract (or one removed when its meeting became confidential) renders struck through
//   with « Supprimé »; one emptied by transcript retention shows its title, meeting & date, and
//   « Ce passage n’est plus dans la transcription. ».
import { syntaxTree } from '@codemirror/language';
import {
  EditorSelection,
  Prec,
  StateEffect,
  StateField,
  type EditorState,
  type Extension,
  type Range,
  type Transaction,
} from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  keymap,
  type DecorationSet,
  type ViewUpdate,
} from '@codemirror/view';
import { canPlayExtract } from '../extractAudio.svelte';
import { extractLabel, extractTimes, sentenceSpeaker } from '../extracts';
import { i18n, t } from '../i18n.svelte';
import { scanLine } from '../references';
import type { Extract, MeetingAudio } from '../types';
import { dayMonth, icon } from './references';
import { inFencedCode, scanLineBlocks, updateLineBlocks } from './embedLines';

/** What embedded extract cards ask of the hosting page (`MemoEditor`). */
export type ExtractEmbedHost = {
  getExtract(id: number): Promise<Extract | null>;
  getMeetingAudio(meetingId: string): Promise<MeetingAudio>;
  openExtract(extract: Extract): void;
  isPlaying(extractId: number): boolean;
  togglePlay(extract: Extract, audio: MeetingAudio): void;
  onPlaybackChange(cb: () => void): () => void;
};

/** Updates cached extracts (`null`: deleted or unknown). */
export const setExtractEntries = StateEffect.define<ReadonlyArray<{ id: number; extract: Extract | null }>>();
/** Updates cached meeting audio metadata (for ▶/⏸ availability). */
export const setMeetingAudios = StateEffect.define<ReadonlyArray<{ meetingId: string; audio: MeetingAudio }>>();
/** Triggers a re-fetch of all embedded extracts and their meetings' audio (`steno://meetings`). */
const refreshExtractsEffect = StateEffect.define<null>();
/** Notifies cards when playback state changes (`play` / `pause` / `ended`). */
const playbackTick = StateEffect.define<number>();
const setFocus = StateEffect.define<boolean>();

/** Cached extracts by id (`undefined` = loading, `null` = deleted, `Extract` = found). */
export const extractDataField = StateField.define<ReadonlyMap<number, Extract | null>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<number, Extract | null> | null = null;
    for (const e of tr.effects) {
      if (e.is(setExtractEntries)) {
        for (const item of e.value) (next ??= new Map(value)).set(item.id, item.extract);
      }
    }
    return next ?? value;
  },
});

/** Cached meeting audio metadata by meeting id. */
export const meetingAudioField = StateField.define<ReadonlyMap<string, MeetingAudio>>({
  create: () => new Map(),
  update(value, tr) {
    let next: Map<string, MeetingAudio> | null = null;
    for (const e of tr.effects) {
      if (e.is(setMeetingAudios)) {
        for (const item of e.value) (next ??= new Map(value)).set(item.meetingId, item.audio);
      }
    }
    return next ?? value;
  },
});

type ExtractBlock = {
  from: number;
  to: number;
  extractId: number;
  label: string;
};

const EXTRACT_NEEDLE = 'steno:extract/';

/** A line holding a lone `![label](steno:extract/<id>)` (fenced code not checked here), or null. */
function readExtractLine(text: string, from: number, to: number): ExtractBlock | null {
  const refs = scanLine(text, from, true);
  if (refs.length !== 1) return null;
  const ref = refs[0];
  if (!ref.embed || ref.ref.kind !== 'extract') return null;
  if (text.slice(0, ref.from - from).trim() !== '' || text.slice(ref.to - from).trim() !== '') return null;
  const extractId = Number(ref.ref.target);
  if (!Number.isSafeInteger(extractId) || extractId <= 0) return null;
  return { from, to, extractId, label: ref.label };
}

/** The candidate lines outside fenced code blocks (as parsed so far). */
function outsideFences(state: EditorState, candidates: readonly ExtractBlock[]): ExtractBlock[] {
  if (!candidates.length) return [];
  const tree = syntaxTree(state);
  return candidates.filter((c) => !inFencedCode(tree, c.from));
}

function sameBlocks(a: ExtractBlock[], b: ExtractBlock[]): boolean {
  return (
    a.length === b.length &&
    a.every((x, i) => x.from === b[i].from && x.to === b[i].to && x.extractId === b[i].extractId && x.label === b[i].label)
  );
}

function sameExtract(a: Extract | null | undefined, b: Extract | null | undefined): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  if (
    a.id !== b.id ||
    a.title !== b.title ||
    a.meeting_title !== b.meeting_title ||
    a.meeting_started_at !== b.meeting_started_at ||
    a.t0 !== b.t0 ||
    a.t1 !== b.t1 ||
    a.updated_at !== b.updated_at ||
    a.sentences.length !== b.sentences.length
  )
    return false;
  for (let i = 0; i < a.sentences.length; i++) {
    const sa = a.sentences[i];
    const sb = b.sentences[i];
    if (sa.segment_id !== sb.segment_id || sa.text !== sb.text || sa.speaker !== sb.speaker || sa.display_name !== sb.display_name)
      return false;
  }
  return true;
}

class ExtractCardWidget extends WidgetType {
  constructor(
    readonly extractId: number,
    readonly label: string,
    readonly extract: Extract | null | undefined,
    readonly audio: MeetingAudio | undefined,
    readonly playable: boolean,
    readonly playing: boolean,
    readonly host: ExtractEmbedHost,
  ) {
    super();
  }

  eq(other: ExtractCardWidget): boolean {
    return (
      other.extractId === this.extractId &&
      other.label === this.label &&
      other.playable === this.playable &&
      other.playing === this.playing &&
      sameExtract(other.extract, this.extract)
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const { extractId, label, extract, audio, playable, playing, host } = this;
    const card = document.createElement('article');
    card.dataset.extractId = String(extractId);

    const editRaw = () => {
      const start = view.posAtDOM(card);
      const pos = Math.min(start + 1, view.state.doc.length);
      view.dispatch({ selection: { anchor: pos }, scrollIntoView: true });
      view.focus();
    };

    const makeIconBtn = (iconName: string, ariaLabel: string, onClick: () => void, extra?: { pressed?: boolean; play?: boolean }) => {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `cm-extract-btn${extra?.play ? ' cm-extract-play' : ''}`;
      btn.setAttribute('aria-label', ariaLabel);
      btn.title = ariaLabel;
      if (extra?.play) btn.dataset.extractPlay = String(extractId);
      if (extra?.pressed !== undefined) btn.setAttribute('aria-pressed', String(extra.pressed));
      btn.append(icon(iconName, 'cm-extract-btn-icon'));
      btn.addEventListener('mousedown', (e) => {
        e.preventDefault();
        e.stopPropagation();
      });
      btn.addEventListener('click', (e) => {
        e.preventDefault();
        e.stopPropagation();
        onClick();
      });
      return btn;
    };

    // Deleted (or removed when its meeting became confidential).
    if (extract === null) {
      card.className = 'cm-extract-card cm-extract-deleted';
      card.setAttribute('aria-label', t('Extrait supprimé : {title}', { title: label || String(extractId) }));
      const row = document.createElement('div');
      row.className = 'cm-extract-head';
      const info = document.createElement('div');
      info.className = 'cm-extract-deleted-info';
      info.append(icon('paperclip', 'cm-extract-icon'));
      const titleEl = document.createElement('span');
      titleEl.className = 'cm-extract-title';
      titleEl.textContent = label || t('Extrait');
      const status = document.createElement('span');
      status.className = 'cm-extract-status';
      status.textContent = t('Supprimé');
      info.append(titleEl, document.createTextNode(' '), status);
      info.addEventListener('mousedown', (e) => {
        if (e.button !== 0) return;
        e.preventDefault();
        editRaw();
      });
      row.append(info, makeIconBtn('pencil', t('Modifier la référence'), editRaw));
      card.append(row);
      return card;
    }

    // Loading state before `get_extract` answers.
    if (extract === undefined) {
      card.className = 'cm-extract-card cm-extract-loading';
      const row = document.createElement('div');
      row.className = 'cm-extract-head';
      const info = document.createElement('div');
      info.className = 'cm-extract-deleted-info';
      info.append(icon('paperclip', 'cm-extract-icon'));
      const titleEl = document.createElement('span');
      titleEl.className = 'cm-extract-title';
      titleEl.textContent = label || t('Extrait');
      const status = document.createElement('span');
      status.className = 'cm-extract-status';
      status.textContent = t('Chargement…');
      info.append(titleEl, document.createTextNode(' '), status);
      row.append(info, makeIconBtn('pencil', t('Modifier la référence'), editRaw));
      card.append(row);
      return card;
    }

    // Loaded extract card.
    const heading = extract.title || label || extractLabel(extract);
    card.className = 'cm-extract-card';
    card.setAttribute('aria-label', t('Extrait : {title}', { title: heading }));

    const head = document.createElement('div');
    head.className = 'cm-extract-head';

    const openBtn = document.createElement('button');
    openBtn.type = 'button';
    openBtn.className = 'cm-extract-open';
    openBtn.addEventListener('mousedown', (e) => {
      e.preventDefault();
      e.stopPropagation();
    });
    openBtn.addEventListener('click', (e) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.metaKey || e.ctrlKey) editRaw();
      else host.openExtract(extract);
    });

    const titleRow = document.createElement('span');
    titleRow.className = 'cm-extract-title-row';
    titleRow.append(icon('paperclip', 'cm-extract-icon'));
    const titleEl = document.createElement('span');
    titleEl.className = 'cm-extract-title';
    titleEl.textContent = heading;
    titleRow.append(titleEl);

    const meta = document.createElement('span');
    meta.className = 'cm-extract-meta';
    const meetingName = extract.meeting_title?.trim() || t('Réunion sans titre');
    const day = dayMonth(extract.meeting_started_at);
    const times = extractTimes(extract);
    meta.textContent = [meetingName, day, times].filter(Boolean).join(' · ');

    openBtn.append(titleRow, meta);

    const actions = document.createElement('span');
    actions.className = 'cm-extract-actions';
    if (playable && audio) {
      actions.append(
        makeIconBtn(
          playing ? 'pause' : 'play',
          playing ? t('Mettre en pause l’extrait') : t('Écouter l’extrait'),
          () => host.togglePlay(extract, audio),
          { play: true, pressed: playing },
        ),
      );
    }
    actions.append(makeIconBtn('pencil', t('Modifier la référence'), editRaw));

    head.append(openBtn, actions);
    card.append(head);

    const body = document.createElement('div');
    body.className = 'cm-extract-body';
    if (extract.sentences.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'cm-extract-empty';
      empty.textContent = t('Ce passage n’est plus dans la transcription.');
      body.append(empty);
    } else {
      const sep = i18n.lang === 'en' ? ': ' : ' : ';
      const list = document.createElement('ul');
      list.className = 'cm-extract-sentences';
      for (const s of extract.sentences) {
        const li = document.createElement('li');
        li.className = 'cm-extract-sentence';
        const speaker = document.createElement('strong');
        speaker.className = 'cm-extract-speaker';
        speaker.textContent = `${sentenceSpeaker(s)}${sep}`;
        // Always plain text (never innerHTML — #1120).
        li.append(speaker, document.createTextNode(s.text));
        list.append(li);
      }
      body.append(list);
    }
    card.append(body);

    return card;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

type BlocksState = { blocks: ExtractBlock[]; focused: boolean; tick: number; decorations: DecorationSet };

/** Whether `livePreview.ts` should skip drawing an inline chip for `ref` (block card owns the line). */
export function isEmbeddedExtractCard(state: EditorState, lineFrom: number): boolean {
  const blocks = state.field(extractBlocksMetaField, false);
  if (!blocks || !blocks.blocks.length) return false;
  if (!blocks.blocks.some((b) => b.from === lineFrom)) return false;
  if (!blocks.focused) return true;
  const line = state.doc.lineAt(lineFrom);
  return !state.selection.ranges.some((r) => r.from <= line.to && r.to >= line.from);
}

type ExtractLines = {
  /** Lines holding a lone embedded extract, inside fenced code or not. */
  candidates: readonly ExtractBlock[];
  /** The candidates outside fenced code: the lines drawn as cards. */
  blocks: ExtractBlock[];
  focused: boolean;
};

/**
 * Embedded extract lines, kept up to date incrementally (`embedLines.ts`): a change reads again
 * only the lines it touched, and the fenced-code check runs only for candidate lines. Read by
 * `livePreview.ts` without needing the host, and by the card field below.
 */
const extractBlocksMetaField = StateField.define<ExtractLines>({
  create(state) {
    const candidates = scanLineBlocks(state.doc, EXTRACT_NEEDLE, readExtractLine);
    return { candidates, blocks: outsideFences(state, candidates), focused: false };
  },
  update(value, tr) {
    let focused = value.focused;
    for (const e of tr.effects) if (e.is(setFocus)) focused = e.value;
    const candidates = updateLineBlocks(value.candidates, tr, EXTRACT_NEEDLE, readExtractLine);
    let blocks = value.blocks;
    if (candidates !== value.candidates || (candidates.length > 0 && syntaxTree(tr.startState) !== syntaxTree(tr.state))) {
      const found = outsideFences(tr.state, candidates);
      if (!sameBlocks(found, value.blocks)) blocks = found;
    }
    if (candidates === value.candidates && blocks === value.blocks && focused === value.focused) return value;
    return { candidates, blocks, focused };
  },
});

const theme = EditorView.baseTheme({
  '.cm-extract-card': {
    margin: '6px 0',
    padding: '10px 12px',
    border: '1px solid var(--line)',
    borderLeft: '3px solid var(--accent)',
    borderRadius: '8px',
    backgroundColor: 'var(--surface-2)',
    color: 'var(--text)',
    fontSize: 'max(var(--fs-micro), 0.93em)',
    lineHeight: '1.5',
  },
  '.cm-extract-deleted': {
    borderLeftColor: 'var(--line-strong)',
    backgroundColor: 'var(--surface)',
    padding: '7px 10px',
  },
  '.cm-extract-loading': {
    borderLeftColor: 'var(--line-strong)',
    padding: '7px 10px',
  },
  '.cm-extract-head': {
    display: 'flex',
    alignItems: 'flex-start',
    justifyContent: 'space-between',
    gap: '8px',
  },
  '.cm-extract-deleted-info': {
    display: 'inline-flex',
    alignItems: 'baseline',
    gap: '6px',
    minWidth: '0',
    cursor: 'pointer',
  },
  '.cm-extract-deleted .cm-extract-title': {
    textDecoration: 'line-through',
    color: 'var(--text-2)',
  },
  '.cm-extract-status': {
    color: 'var(--text-2)',
    fontSize: 'max(var(--fs-micro), 0.9em)',
  },
  '.cm-extract-open': {
    flex: '1',
    minWidth: '0',
    display: 'flex',
    flexDirection: 'column',
    gap: '2px',
    padding: '0',
    border: '0',
    backgroundColor: 'transparent',
    color: 'inherit',
    font: 'inherit',
    textAlign: 'left',
    cursor: 'pointer',
  },
  '.cm-extract-open:hover .cm-extract-title': {
    textDecoration: 'underline',
  },
  '.cm-extract-title-row': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '6px',
    minWidth: '0',
  },
  '.cm-extract-icon': {
    flex: 'none',
    color: 'var(--text-2)',
  },
  '.cm-extract-title': {
    fontWeight: '600',
    color: 'var(--text)',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  },
  '.cm-extract-meta': {
    fontSize: 'max(var(--fs-micro), 0.86em)',
    color: 'var(--text-2)',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  },
  '.cm-extract-actions': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '4px',
    flex: 'none',
  },
  '.cm-extract-btn': {
    display: 'inline-flex',
    alignItems: 'center',
    justifyContent: 'center',
    width: '26px',
    height: '26px',
    padding: '0',
    border: '1px solid transparent',
    borderRadius: '6px',
    backgroundColor: 'transparent',
    color: 'var(--text-2)',
    cursor: 'pointer',
  },
  '.cm-extract-btn:hover': {
    backgroundColor: 'var(--surface)',
    borderColor: 'var(--line)',
    color: 'var(--text)',
  },
  '.cm-extract-play': {
    borderColor: 'var(--line)',
    backgroundColor: 'var(--surface)',
    color: 'var(--text)',
  },
  '.cm-extract-play[aria-pressed="true"]': {
    borderColor: 'var(--accent)',
    color: 'var(--accent-text)',
    backgroundColor: 'var(--accent-soft-2)',
  },
  '.cm-extract-body': {
    marginTop: '8px',
    paddingTop: '8px',
    borderTop: '1px solid var(--line)',
  },
  '.cm-extract-sentences': {
    listStyle: 'none',
    margin: '0',
    padding: '0',
    display: 'flex',
    flexDirection: 'column',
    gap: '4px',
  },
  '.cm-extract-sentence': {
    color: 'var(--text)',
    whiteSpace: 'pre-wrap',
    wordBreak: 'break-word',
  },
  '.cm-extract-speaker': {
    fontWeight: '600',
    color: 'var(--text)',
  },
  '.cm-extract-empty': {
    margin: '0',
    fontStyle: 'italic',
    color: 'var(--text-2)',
  },
});

/** Triggers a reload of every embedded extract and its meeting's audio (e.g. after `steno://meetings`). */
export function refreshEmbeddedExtracts(view: EditorView): void {
  view.dispatch({ effects: refreshExtractsEffect.of(null) });
}

/**
 * Embedded meeting extracts extension (#1093):
 * - renders standalone `![title](steno:extract/<id>)` lines as block cards (`StateField`)
 * - loads extract content + meeting audio metadata on demand and refreshes on `steno://meetings`
 * - subscribes to out-of-DOM playback state so scrolling never stops audio
 * - ArrowUp/ArrowDown enters a card to edit its raw Markdown
 */
export function extractEmbeds(host: ExtractEmbedHost): Extension {
  const decorateBlocks = (state: EditorState, blocks: ExtractBlock[], focused: boolean): DecorationSet => {
    if (!blocks.length) return Decoration.none;
    const ranges = focused ? state.selection.ranges : [];
    const data = state.field(extractDataField);
    const audios = state.field(meetingAudioField);
    const out: Range<Decoration>[] = [];
    for (const b of blocks) {
      if (ranges.some((r) => r.from <= b.to && r.to >= b.from)) continue;
      const entry = data.has(b.extractId) ? data.get(b.extractId) : undefined;
      const audio = entry ? audios.get(entry.meeting_id) : undefined;
      const playable = entry ? canPlayExtract(entry, audio) : false;
      const playing = playable && host.isPlaying(b.extractId);
      out.push(
        Decoration.replace({
          widget: new ExtractCardWidget(b.extractId, b.label, entry, audio, playable, playing, host),
          block: true,
        }).range(b.from, b.to),
      );
    }
    return Decoration.set(out);
  };

  const blocksField = StateField.define<BlocksState>({
    create(state) {
      const blocks = state.field(extractBlocksMetaField).blocks;
      return { blocks, focused: false, tick: 0, decorations: decorateBlocks(state, blocks, false) };
    },
    update(value, tr: Transaction) {
      let focused = value.focused;
      let tick = value.tick;
      let dataChanged = false;
      for (const e of tr.effects) {
        if (e.is(setFocus)) focused = e.value;
        if (e.is(setExtractEntries) || e.is(setMeetingAudios)) dataChanged = true;
        if (e.is(playbackTick)) tick = e.value;
      }
      const blocks = tr.state.field(extractBlocksMetaField).blocks;
      if (
        blocks === value.blocks &&
        focused === value.focused &&
        tick === value.tick &&
        !dataChanged &&
        ((!tr.selection && !tr.docChanged) || blocks.length === 0)
      )
        return value;
      return { blocks, focused, tick, decorations: decorateBlocks(tr.state, blocks, focused) };
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.decorations),
  });

  let tickSeq = 0;

  const loaderPlugin = ViewPlugin.fromClass(
    class {
      requestedExtracts = new Set<number>();
      requestedAudios = new Set<string>();
      generation = 0;
      destroyed = false;
      offPlayback: () => void;

      constructor(readonly view: EditorView) {
        this.offPlayback = host.onPlaybackChange(() => {
          if (!this.destroyed) {
            this.view.dispatch({ effects: playbackTick.of(++tickSeq) });
          }
        });
        this.loadMissing();
      }

      update(u: ViewUpdate) {
        const refreshed = u.transactions.some((tr) => tr.effects.some((e) => e.is(refreshExtractsEffect)));
        if (refreshed) {
          this.generation++;
          this.requestedExtracts.clear();
          this.requestedAudios.clear();
          this.loadMissing();
          return;
        }
        if (u.state.field(blocksField).blocks !== u.startState.field(blocksField).blocks) {
          this.loadMissing();
        }
      }

      loadMissing() {
        const blocks = this.view.state.field(blocksField).blocks;
        const missingIds: number[] = [];
        for (const b of blocks) {
          if (this.requestedExtracts.has(b.extractId)) continue;
          this.requestedExtracts.add(b.extractId);
          missingIds.push(b.extractId);
        }
        if (missingIds.length === 0) return;
        const gen = this.generation;
        void Promise.all(
          missingIds.map(async (id) => {
            try {
              const extract = await host.getExtract(id);
              return { id, extract };
            } catch {
              this.requestedExtracts.delete(id);
              return null;
            }
          }),
        ).then((results) => {
          if (this.destroyed || gen !== this.generation) return;
          const ready = results.filter((r): r is { id: number; extract: Extract | null } => r !== null);
          if (ready.length > 0) {
            this.view.dispatch({ effects: setExtractEntries.of(ready) });
          }
          const meetingIds = new Set<string>();
          for (const r of ready) {
            if (r.extract && !this.requestedAudios.has(r.extract.meeting_id)) {
              this.requestedAudios.add(r.extract.meeting_id);
              meetingIds.add(r.extract.meeting_id);
            }
          }
          if (meetingIds.size === 0) return;
          void Promise.all(
            [...meetingIds].map(async (meetingId) => {
              try {
                const audio = await host.getMeetingAudio(meetingId);
                return { meetingId, audio };
              } catch {
                this.requestedAudios.delete(meetingId);
                return null;
              }
            }),
          ).then((audioResults) => {
            if (this.destroyed || gen !== this.generation) return;
            const readyAudios = audioResults.filter(
              (a): a is { meetingId: string; audio: MeetingAudio } => a !== null,
            );
            if (readyAudios.length > 0) {
              this.view.dispatch({ effects: setMeetingAudios.of(readyAudios) });
            }
          });
        });
      }

      destroy() {
        this.destroyed = true;
        this.offPlayback();
      }
    },
  );

  const enterBlock = (forward: boolean) => (view: EditorView): boolean => {
    const main = view.state.selection.main;
    if (!main.empty) return false;
    const { blocks } = view.state.field(blocksField);
    if (!blocks.length) return false;
    const moved = view.moveVertically(main, forward).head;
    const head = main.head;
    const crossed = blocks.find((b) => (forward ? b.from > head && b.from <= moved : b.to < head && b.to >= moved));
    if (!crossed) return false;
    const doc = view.state.doc;
    const column = head - doc.lineAt(head).from;
    const line = doc.lineAt(crossed.from);
    view.dispatch({ selection: EditorSelection.cursor(line.from + Math.min(column, line.length)), scrollIntoView: true });
    return true;
  };

  return [
    extractDataField,
    meetingAudioField,
    extractBlocksMetaField,
    blocksField,
    loaderPlugin,
    EditorView.focusChangeEffect.of((_state, focusing) => setFocus.of(focusing)),
    Prec.high(
      keymap.of([
        { key: 'ArrowUp', run: enterBlock(false) },
        { key: 'ArrowDown', run: enterBlock(true) },
      ]),
    ),
    theme,
  ];
}
