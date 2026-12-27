// What this phone needs to write the text of its meetings, as the app follows it (`app/mobile/src/speech.rs`).
import { i18n, t } from '../lib/i18n.svelte';
import { onSpeech, speechState, type SpeechState } from './native';

let state = $state.raw<SpeechState | null>(null);

export const speech = {
  /** `null` until the app has answered. */
  get now(): SpeechState | null {
    return state;
  },
  /** Something is still to be downloaded. */
  get incomplete(): boolean {
    return !!state && state.state !== 'ready' && state.state !== 'unsupported';
  },
  /** Something has to be downloaded before any text is written. */
  get missing(): boolean {
    return this.incomplete && !state?.writes;
  },
  /** It is on its way. */
  get coming(): boolean {
    return !!state && ['fetching', 'waiting', 'retrying', 'installing'].includes(state.state);
  },
};

const take = (s: SpeechState): void => void (state = s);

export async function readSpeech(): Promise<void> {
  await speechState().then(take, () => {});
}

export function followSpeech(): () => void {
  void readSpeech();
  return onSpeech(take);
}

/** « 640 », in the millions of bytes a phone counts in. */
const millions = (bytes: number): string => Math.round(bytes / 1e6).toLocaleString(i18n.lang === 'en' ? 'en-US' : 'fr-FR');
export const size = (bytes: number): string => t('{n} Mo', { n: millions(bytes) });
export const sizeOf = (done: number, total: number): string => t('{done} sur {total} Mo', { done: millions(done), total: millions(total) });
