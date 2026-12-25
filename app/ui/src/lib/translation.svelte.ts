// Which translation of a meeting's summary or transcript its tab shows (#1028). A tab opens on the
// original; the text of a translation is read only when it is shown.
import { untrack } from 'svelte';
import { api } from './api';
import { toastError } from './ui.svelte';
import type { MeetingDetail } from './types';

/** What a tab translates: `key` changes with the translation's text, `null` when there is none. */
export type Reading<T> = {
  key: (detail: MeetingDetail, language: string) => string | null;
  read: (meetingId: string, language: string) => Promise<T>;
  empty: T;
};

const reportReading: Reading<string> = {
  key: (d, language) => d.translations?.list.find((x) => x.language === language)?.created_at ?? null,
  read: (id, language) => api.reportTranslation(id, language),
  empty: '',
};

/** The transcript's sentences, by row. */
export const transcriptReading: Reading<Map<number, string>> = {
  key: (d, language) => {
    const x = d.transcript_translations?.list.find((x) => x.language === language);
    return x ? `${x.done} ${x.created_at}` : null;
  },
  read: async (id, language) => new Map((await api.transcriptTranslation(id, language)).map((s) => [s.segment_id, s.text])),
  empty: new Map(),
};

export class Translation<T = string> {
  /** The language picked, `null` for the original. */
  picked = $state<string | null>(null);
  #read = $state.raw<{ key: string; language: string; text: T } | null>(null);
  #meeting = '';
  #reading: Reading<T>;

  constructor(detail: () => MeetingDetail, reading: Reading<T> = reportReading as unknown as Reading<T>) {
    this.#reading = reading;
    // Runs again with each new `detail`: a translation written again is read again, a deleted one
    // gives way to the original.
    $effect(() => {
      const d = detail();
      const language = this.picked;
      untrack(() => {
        const moved = this.#meeting !== d.meeting.id;
        this.#meeting = d.meeting.id;
        const version = language ? reading.key(d, language) : null;
        if (!language || moved || version === null) {
          this.picked = null;
          this.#read = null;
          return;
        }
        const key = `${d.meeting.id} ${language} ${version}`;
        if (this.#read?.key === key) return;
        reading.read(d.meeting.id, language)
          .then((text) => {
            if (this.picked === language && this.#meeting === d.meeting.id) this.#read = { key, language, text };
          })
          .catch((e) => {
            this.picked = null;
            toastError(e);
          });
      });
    });
  }

  show(language: string | null) {
    this.picked = language;
  }

  /** The language on screen: the one picked, once its text is here. */
  get shown(): string | null {
    return this.picked && this.#read?.language === this.picked ? this.#read.language : null;
  }

  get text(): T {
    return this.#read?.text ?? this.#reading.empty;
  }
}
