// Unit tests for embedded meeting extracts (#1093): audio playability & cuts, out-of-DOM playback
// controller (survives widget destruction, stops at t1), `!@` reference trigger & `/` menu item,
// CodeMirror extract block widget (sentences as plain text per #1120, play button without
// collapsing or navigating, retention-emptied state, deleted struck-through state, inline vs block).
import { describe, expect, it, vi } from 'vitest';
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { markdown } from '@codemirror/lang-markdown';
import {
  extractEmbeds,
  isEmbeddedExtractCard,
  setExtractEntries,
  setMeetingAudios,
  type ExtractEmbedHost,
} from '../editor/extractEmbeds';
import { referenceTrigger } from '../editor/referenceMenu';
import { makeSlashSource } from '../editor/slashMenu';
import {
  canPlayExtract,
  extractAudioBounds,
  ExtractAudioController,
} from '../extractAudio.svelte';
import type { Extract, MeetingAudio } from '../types';

const sampleExtract = (overrides: Partial<Extract> = {}): Extract => ({
  id: 12,
  meeting_id: 'daily-cygne',
  meeting_title: 'Daily Cygne',
  meeting_started_at: '2026-11-26T10:00:00Z',
  project_id: 1,
  t0: 120,
  t1: 135,
  title: 'Le client valide le budget',
  created_at: '2026-11-26T10:30:00Z',
  updated_at: '2026-11-26T10:30:00Z',
  sentences: [
    {
      segment_id: 101,
      ts: '2026-11-26T10:02:00Z',
      t0: 120,
      t1: 126,
      speaker: 'Eux-1',
      display_name: 'Marie',
      text: 'On valide le budget Q2.',
    },
    {
      segment_id: 102,
      ts: '2026-11-26T10:02:07Z',
      t0: 127,
      t1: 135,
      speaker: 'Moi',
      display_name: null,
      text: 'Parfait, merci.',
    },
  ],
  ...overrides,
});

const keptAudio = (overrides: Partial<MeetingAudio> = {}): MeetingAudio => ({
  meeting_id: 'daily-cygne',
  state: 'kept',
  bytes: 120_000,
  duration_s: 300,
  mime: 'audio/wav',
  cuts: [[10, 20]],
  error: null,
  no_audio: [],
  ...overrides,
});

describe('extract audio playability and bounds', () => {
  it('checks kept state, times, sentences, and no_audio', () => {
    const ext = sampleExtract();
    expect(canPlayExtract(ext, keptAudio())).toBe(true);
    expect(canPlayExtract(ext, keptAudio({ state: 'off' }))).toBe(false);
    expect(canPlayExtract(ext, keptAudio({ meeting_id: 'other' }))).toBe(false);
    expect(canPlayExtract(sampleExtract({ t0: null }), keptAudio())).toBe(false);
    expect(canPlayExtract(sampleExtract({ sentences: [] }), keptAudio())).toBe(false);
    expect(canPlayExtract(ext, keptAudio({ no_audio: [101, 102] }))).toBe(false);
    expect(canPlayExtract(ext, keptAudio({ no_audio: [101] }))).toBe(true);
  });

  it('adjusts t0 and t1 for cut asides', () => {
    const bounds = extractAudioBounds(sampleExtract({ t0: 120, t1: 135 }), keptAudio({ cuts: [[10, 20]] }));
    expect(bounds).toEqual({ start: 110, end: 125 });
  });
});

describe('ExtractAudioController', () => {
  /** `asyncPause`: fires `pause` as a later task, like a browser. */
  function fakeAudio({ asyncPause = false } = {}) {
    const listeners = new Map<string, Set<() => void>>();
    const el = {
      src: '',
      preload: '',
      currentTime: 0,
      paused: true,
      addEventListener(name: string, cb: () => void) {
        let s = listeners.get(name);
        if (!s) listeners.set(name, (s = new Set()));
        s.add(cb);
      },
      emit(name: string) {
        for (const cb of listeners.get(name) ?? []) cb();
      },
      play: vi.fn(async function (this: { paused: boolean }) {
        this.paused = false;
      }),
      pause: vi.fn(function (this: { paused: boolean; emit: (n: string) => void }) {
        if (!this.paused) {
          this.paused = true;
          if (asyncPause) setTimeout(() => this.emit('pause'), 0);
          else this.emit('pause');
        }
      }),
    };
    return el;
  }

  it('plays t0→t1 adjusted for cuts, stops automatically at t1, and toggles pause', async () => {
    const audio = fakeAudio();
    const resolveUrl = vi.fn(async (id: string) => `stenoaudio://localhost/${id}`);
    const ctrl = new ExtractAudioController(resolveUrl, () => audio as unknown as HTMLAudioElement);
    const onChange = vi.fn();
    ctrl.subscribe(onChange);

    const ext = sampleExtract({ id: 12, t0: 120, t1: 135 });
    await ctrl.toggle(ext, keptAudio({ cuts: [[10, 20]] }));
    expect(resolveUrl).toHaveBeenCalledWith('daily-cygne');
    expect(audio.src).toBe('stenoaudio://localhost/daily-cygne');
    expect(audio.currentTime).toBe(110);
    expect(ctrl.isPlaying(12)).toBe(true);

    // Reaching t1 (125s after 10s cut) stops playback automatically.
    audio.currentTime = 125.1;
    audio.emit('timeupdate');
    expect(audio.pause).toHaveBeenCalled();
    expect(ctrl.isPlaying(12)).toBe(false);

    // Playing again and toggling pauses manually.
    await ctrl.toggle(ext, keptAudio({ cuts: [[10, 20]] }));
    expect(ctrl.isPlaying(12)).toBe(true);
    await ctrl.toggle(ext, keptAudio({ cuts: [[10, 20]] }));
    expect(ctrl.isPlaying(12)).toBe(false);
    expect(onChange).toHaveBeenCalled();
  });

  it('switching to another extract keeps it playing and stops it at its end (#1203)', async () => {
    const audio = fakeAudio({ asyncPause: true });
    const ctrl = new ExtractAudioController(async (id) => `stenoaudio://localhost/${id}`, () => audio as unknown as HTMLAudioElement);
    const tick = () => new Promise((r) => setTimeout(r, 0));
    await ctrl.toggle(sampleExtract({ id: 12, t0: 120, t1: 135 }), keptAudio());
    await ctrl.toggle(sampleExtract({ id: 13, t0: 200, t1: 210 }), keptAudio());
    await tick();
    expect(ctrl.isPlaying(13)).toBe(true);
    audio.currentTime = 210.5;
    audio.emit('timeupdate');
    expect(ctrl.isPlaying(13)).toBe(false);
    expect(audio.paused).toBe(true);

    // Stopped, then another extract started before the `pause` event arrives.
    await ctrl.toggle(sampleExtract({ id: 12, t0: 120, t1: 135 }), keptAudio());
    ctrl.stop();
    await ctrl.toggle(sampleExtract({ id: 13, t0: 200, t1: 210 }), keptAudio());
    await tick();
    expect(ctrl.isPlaying(13)).toBe(true);

    // A pause that is not ours (system media keys) still ends it.
    audio.pause();
    await tick();
    expect(ctrl.isPlaying(13)).toBe(false);
  });
});

describe('extract embed trigger and slash menu', () => {
  it('recognizes !@ trigger for embedding extracts', () => {
    const state = EditorState.create({ doc: 'Voir !@budget' });
    expect(referenceTrigger(state, state.doc.length)).toEqual({ mark: '!@', from: 5, query: 'budget' });

    const startState = EditorState.create({ doc: '!@' });
    expect(referenceTrigger(startState, 2)).toEqual({ mark: '!@', from: 0, query: '' });
  });

  it('offers « Intégrer un extrait » in the / menu when enabled', () => {
    const source = makeSlashSource({ embedExtract: true });
    const state = EditorState.create({ doc: '/int' });
    const res = source({ state, pos: 4, explicit: false } as never);
    expect(res?.options.some((o) => o.label === 'Intégrer un extrait')).toBe(true);
  });
});

describe('CodeMirror extractEmbeds extension', () => {
  function mount(doc: string, hostOverrides: Partial<ExtractEmbedHost> = {}) {
    const parent = document.createElement('div');
    document.body.appendChild(parent);
    const host: ExtractEmbedHost = {
      getExtract: vi.fn(async () => sampleExtract()),
      getMeetingAudio: vi.fn(async () => keptAudio()),
      openExtract: vi.fn(),
      isPlaying: vi.fn(() => false),
      togglePlay: vi.fn(),
      onPlaybackChange: vi.fn(() => () => {}),
      ...hostOverrides,
    };
    const view = new EditorView({
      parent,
      state: EditorState.create({
        doc,
        extensions: [markdown(), extractEmbeds(host)],
      }),
    });
    return {
      view,
      host,
      cleanup: () => {
        view.destroy();
        parent.remove();
      },
    };
  }

  it('renders an extract card with plain-text sentences and play button that does not open the target', () => {
    const xss = sampleExtract({
      sentences: [
        {
          segment_id: 1,
          ts: '2026-11-26T10:02:00Z',
          t0: 120,
          t1: 125,
          speaker: 'Eux-1',
          display_name: 'Marie',
          text: '<img src=x onerror=alert(1)> validé',
        },
      ],
    });
    const { view, host, cleanup } = mount('![Budget](steno:extract/12)');
    try {
      view.dispatch({
        effects: [
          setExtractEntries.of([{ id: 12, extract: xss }]),
          setMeetingAudios.of([{ meetingId: 'daily-cygne', audio: keptAudio() }]),
        ],
      });
      const card = view.dom.querySelector('.cm-extract-card') as HTMLElement | null;
      expect(card).not.toBeNull();
      expect(card?.textContent).toContain('Le client valide le budget');
      expect(card?.textContent).toContain('Daily Cygne');
      expect(card?.textContent).toContain('Marie : <img src=x onerror=alert(1)> validé');
      // Never parsed as HTML (#1120).
      expect(card?.querySelector('img')).toBeNull();

      const playBtn = card?.querySelector('[data-extract-play]') as HTMLButtonElement | null;
      expect(playBtn).not.toBeNull();
      playBtn?.click();
      expect(host.togglePlay).toHaveBeenCalledTimes(1);
      expect(host.openExtract).not.toHaveBeenCalled();

      // Clicking the header opens the extract in the meeting transcript.
      const openBtn = card?.querySelector('.cm-extract-open') as HTMLButtonElement | null;
      openBtn?.click();
      expect(host.openExtract).toHaveBeenCalledWith(xss);
    } finally {
      cleanup();
    }
  });

  it('hides play button when audio is off, handles retention-emptied and deleted extracts, and ignores inline embeds', () => {
    const { view, cleanup } = mount(
      [
        '![Retenu](steno:extract/13)',
        '![Supprimé](steno:extract/99)',
        'Texte ![En ligne](steno:extract/12) suite',
      ].join('\n'),
    );
    try {
      view.dispatch({
        effects: [
          setExtractEntries.of([
            { id: 13, extract: sampleExtract({ id: 13, title: 'Ancien passage', sentences: [] }) },
            { id: 99, extract: null },
            { id: 12, extract: sampleExtract({ id: 12 }) },
          ]),
          setMeetingAudios.of([{ meetingId: 'daily-cygne', audio: keptAudio({ state: 'off' }) }]),
        ],
      });
      const cards = view.dom.querySelectorAll('.cm-extract-card');
      // Only the 2 standalone lines render as block cards; the inline embed stays inline.
      expect(cards.length).toBe(2);
      expect(cards[0].textContent).toContain('Ancien passage');
      expect(cards[0].textContent).toContain('Ce passage n’est plus dans la transcription.');
      expect(cards[0].querySelector('[data-extract-play]')).toBeNull();

      expect(cards[1].classList.contains('cm-extract-deleted')).toBe(true);
      expect(cards[1].textContent).toContain('Supprimé');
    } finally {
      cleanup();
    }
  });

  it('keeps cards right through edits: lines added above, a fence opened and closed, a line broken and fixed', () => {
    const { view, cleanup } = mount(['Intro', '```', '![Caché](steno:extract/13)', '```', '![Budget](steno:extract/12)'].join('\n'));
    const cards = () => [...view.dom.querySelectorAll<HTMLElement>('.cm-extract-card')].map((c) => c.dataset.extractId);
    try {
      expect(cards()).toEqual(['12']);
      // Lines added above: the card moves with its line.
      view.dispatch({ changes: { from: 0, insert: 'Titre\n\n' } });
      expect(cards()).toEqual(['12']);
      // The opening fence goes: the line it held (not edited) becomes a card, and the closing
      // fence left alone now opens a block holding the last line (not edited either).
      const fence = view.state.doc.toString().indexOf('```\n');
      view.dispatch({ changes: { from: fence, to: fence + 4 } });
      expect(cards()).toEqual(['13']);
      const closing = view.state.doc.toString().indexOf('```\n');
      view.dispatch({ changes: { from: closing, to: closing + 4 } });
      expect(cards()).toEqual(['13', '12']);
      // Breaking a line removes its card, fixing it brings the card back.
      const at = view.state.doc.toString().indexOf('(steno:extract/12)') + '(steno:extract/12)'.length;
      view.dispatch({ changes: { from: at, insert: ' x' } });
      expect(cards()).toEqual(['13']);
      view.dispatch({ changes: { from: view.state.doc.length, insert: '\nSuite' } });
      expect(cards()).toEqual(['13']);
      view.dispatch({ changes: { from: at, to: at + 2 } });
      expect(cards()).toEqual(['13', '12']);
    } finally {
      cleanup();
    }
  });

  it('does not rescan a 1 MiB note on each key press (#1111)', () => {
    const line = 'Point budget avec [Projet Cygne](steno:project/7) et détails du suivi trimestriel.\n';
    const body = line.repeat(Math.ceil(524_288 / line.length));
    const doc = `${body}![Budget](steno:extract/12)\n${body}`;
    const host: ExtractEmbedHost = {
      getExtract: vi.fn(async () => sampleExtract()),
      getMeetingAudio: vi.fn(async () => keptAudio()),
      openExtract: vi.fn(),
      isPlaying: vi.fn(() => false),
      togglePlay: vi.fn(),
      onPlaybackChange: vi.fn(() => () => {}),
    };
    // No Markdown parser here: re-parsing a 1 MiB note on every transaction without a view would
    // dominate the timing (in the app it runs in the background). Fenced code is covered above.
    let state = EditorState.create({ doc, extensions: [extractEmbeds(host)] });
    const cardLine = state.doc.lineAt(body.length).from;
    expect(isEmbeddedExtractCard(state, cardLine)).toBe(true);

    const t0 = performance.now();
    for (let i = 0; i < 300; i++) {
      state = state.update({ changes: { from: 10 + i, insert: 'a' } }).state;
    }
    const ms = performance.now() - t0;
    // The card moved with its line, and 300 key presses read a line each instead of scanning the
    // whole note 300 times.
    expect(isEmbeddedExtractCard(state, cardLine + 300)).toBe(true);
    expect(ms).toBeLessThan(300);
  });
});
