// Playback for meeting extracts embedded in notes (#1093).
// Owns a single HTMLAudioElement outside CodeMirror's DOM so scrolling an extract card out of
// view (which destroys its widget DOM) never interrupts playback. Plays only t0 → t1 through the
// same `stenoaudio:` / `/api/audio/<id>` / mock silent WAV source as the meeting page.
import { api } from './api';
import { audioTime } from './audioPlayer.svelte';
import type { Extract, MeetingAudio } from './types';

/** Whether an embedded extract can play audio: kept audio, times present, at least one sentence with audio. */
export function canPlayExtract(extract: Extract, audio: MeetingAudio | null | undefined): boolean {
  if (!audio || audio.meeting_id !== extract.meeting_id || audio.state !== 'kept') return false;
  if (extract.t0 == null || extract.sentences.length === 0) return false;
  return !extract.sentences.every((s) => audio.no_audio.includes(s.segment_id));
}

/** Start and stop offsets (in seconds) within the kept audio file, accounting for cut asides. */
export function extractAudioBounds(extract: Extract, audio: MeetingAudio): { start: number; end: number | null } {
  const max = audio.duration_s || Infinity;
  const start = Math.min(audioTime(extract.t0 ?? 0, audio.cuts), max);
  const rawEnd = extract.t1 != null ? Math.min(audioTime(extract.t1, audio.cuts), max) : null;
  const end = rawEnd != null && rawEnd > start ? rawEnd : null;
  return { start, end };
}

export type AudioFactory = () => HTMLAudioElement;
export type AudioUrlResolver = (meetingId: string) => Promise<string>;

export class ExtractAudioController {
  private el: HTMLAudioElement | null = null;
  private playingId: number | null = null;
  private meetingId: string | null = null;
  private endTime: number | null = null;
  private seq = 0;
  /** `pause` events still to come from our own `pause()` calls: the browser fires them later, as a task. */
  private ownPauses = 0;
  private urls = new Map<string, Promise<string>>();
  private listeners = new Set<() => void>();

  constructor(
    private readonly resolveUrl: AudioUrlResolver = (id) => api.meetingAudioUrl(id),
    private readonly createAudio: AudioFactory = () => new Audio(),
  ) {}

  isPlaying(extractId: number): boolean {
    return this.playingId === extractId;
  }

  subscribe(cb: () => void): () => void {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  }

  private notify(): void {
    for (const cb of this.listeners) cb();
  }

  private ensureElement(): HTMLAudioElement {
    if (this.el) return this.el;
    const el = this.createAudio();
    el.preload = 'metadata';
    el.addEventListener('timeupdate', () => {
      if (this.playingId !== null && this.endTime !== null && el.currentTime >= this.endTime) {
        this.pause(el);
        this.playingId = null;
        this.endTime = null;
        this.notify();
      }
    });
    const ended = () => {
      if (this.playingId === null) return;
      this.playingId = null;
      this.endTime = null;
      this.notify();
    };
    el.addEventListener('ended', ended);
    el.addEventListener('pause', () => {
      // Ours: arrives after `toggle` may already have started the next extract, which it must
      // not stop (#1203).
      if (this.ownPauses > 0) {
        this.ownPauses--;
        return;
      }
      ended();
    });
    el.addEventListener('error', ended);
    this.el = el;
    return el;
  }

  private urlFor(meetingId: string): Promise<string> {
    let p = this.urls.get(meetingId);
    if (!p) {
      p = this.resolveUrl(meetingId).catch((err) => {
        this.urls.delete(meetingId);
        throw err;
      });
      this.urls.set(meetingId, p);
    }
    return p;
  }

  /** Plays `extract` from `t0` to `t1`, or pauses it if it is already playing. */
  async toggle(extract: Extract, audio: MeetingAudio): Promise<void> {
    if (this.playingId === extract.id) {
      this.stop();
      return;
    }
    if (!canPlayExtract(extract, audio)) return;
    const run = ++this.seq;
    const el = this.ensureElement();
    this.pause(el);

    let url: string;
    try {
      url = await this.urlFor(extract.meeting_id);
    } catch {
      return;
    }
    if (run !== this.seq) return;

    const { start, end } = extractAudioBounds(extract, audio);
    const sameSource = this.meetingId === extract.meeting_id && el.src !== '';
    this.meetingId = extract.meeting_id;
    this.playingId = extract.id;
    this.endTime = end;
    this.notify();

    if (!sameSource) {
      el.src = url;
    }
    try {
      el.currentTime = start;
    } catch {
      // Wait for metadata if seeking before load fails in this browser.
      el.addEventListener(
        'loadedmetadata',
        () => {
          if (run === this.seq) {
            try {
              el.currentTime = start;
            } catch {
              // Ignore seek errors on unreadable streams.
            }
          }
        },
        { once: true },
      );
    }
    try {
      await el.play();
    } catch {
      if (run === this.seq) {
        this.playingId = null;
        this.endTime = null;
        this.notify();
      }
    }
  }

  /** Pauses `el` if it plays, remembering that the `pause` event it fires is ours. */
  private pause(el: HTMLAudioElement): void {
    if (el.paused) return;
    this.ownPauses++;
    el.pause();
  }

  /** Stops playback and clears cached state (called when leaving a note editor). */
  stop(): void {
    this.seq++;
    if (this.el) this.pause(this.el);
    if (this.playingId !== null) {
      this.playingId = null;
      this.endTime = null;
      this.notify();
    }
  }
}

export const extractAudio = new ExtractAudioController();
