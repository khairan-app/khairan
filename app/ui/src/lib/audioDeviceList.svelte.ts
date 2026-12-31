// The microphones and the audio outputs of the computer, for the pages of the settings that offer them.

import { untrack } from 'svelte';
import { api } from './api';
import { live } from './live.svelte';
import type { AudioDevice } from './types';

/** The program that lists them runs a moment before it has: an empty answer is asked for again, once a second, so many times. */
const TRIES = 10;

/** Read as the page opens, and again once the program that lists them is back. To be made as a component is, like its effects. */
export class AudioDeviceList {
  inputs = $state.raw<AudioDevice[]>([]);
  outputs = $state.raw<AudioDevice[]>([]);
  loading = $state(true);
  error = $state('');
  /** An empty list means that nothing is plugged in, and not that it has yet to come. */
  known = $state(false);
  /** Answers may come in another order than they were asked for: only the last one asked for counts. */
  #asked = 0;

  constructor() {
    // The state is replaced several times a second while listening: only this one matters here.
    const running = $derived(live.s.sidecar === 'running');
    $effect(() => {
      let tries = running ? TRIES : 1;
      let timer: ReturnType<typeof setTimeout> | undefined;
      let left = false;
      const ask = async () => {
        await this.#read();
        if (left) return;
        this.loading = false;
        tries -= 1;
        if (running && (this.inputs.length || this.outputs.length || !tries)) this.known = true;
        else if (tries) timer = setTimeout(ask, 1000);
      };
      untrack(() => {
        this.known = false;
        void ask();
      });
      return () => {
        left = true;
        clearTimeout(timer);
      };
    });
  }

  /** The user asks for them again: something was just plugged in. */
  refresh = async (): Promise<void> => {
    this.loading = true;
    await this.#read();
    this.loading = false;
  };

  async #read(): Promise<void> {
    const asked = ++this.#asked;
    try {
      const { inputs, outputs } = await api.listAudioDevices();
      if (asked !== this.#asked) return;
      this.inputs = inputs;
      this.outputs = outputs;
      this.error = '';
    } catch (e) {
      if (asked !== this.#asked) return;
      this.inputs = [];
      this.outputs = [];
      this.error = e instanceof Error ? e.message : String(e);
    }
  }
}
