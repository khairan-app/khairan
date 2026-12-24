// Which translation of a meeting's summary the report tab shows (#1028). The tab opens on the
// original; the text of a translation is read only when it is shown.
import { untrack } from 'svelte';
import { api } from './api';
import { toastError } from './ui.svelte';
import type { MeetingDetail } from './types';

export class Translation {
  /** The language picked, `null` for the original. */
  picked = $state<string | null>(null);
  #read = $state<{ key: string; language: string; text: string } | null>(null);
  #meeting = '';

  constructor(detail: () => MeetingDetail) {
    // Runs again with each new `detail`: a translation written again is read again, a deleted one
    // gives way to the original.
    $effect(() => {
      const d = detail();
      const language = this.picked;
      untrack(() => {
        const moved = this.#meeting !== d.meeting.id;
        this.#meeting = d.meeting.id;
        const entry = d.translations?.list.find((x) => x.language === language);
        if (!language || moved || !entry) {
          this.picked = null;
          this.#read = null;
          return;
        }
        const key = `${d.meeting.id} ${language} ${entry.created_at}`;
        if (this.#read?.key === key) return;
        api.reportTranslation(d.meeting.id, language)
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

  get text(): string {
    return this.#read?.text ?? '';
  }
}
