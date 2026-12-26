// The language the text of one meeting is written in. Whether this phone lets the user choose it is what the phone
// answers (`text_languages` in `app/mobile/src/speech.rs`): an empty list is no choice.
import { api } from '../lib/api';
import { transcriptLang } from '../lib/contentLang.svelte';
import { i18n } from '../lib/i18n.svelte';
import { textLanguages, type TextLanguage } from './native';

let list = $state.raw<TextLanguage[]>([]);

export const written = {
  get languages(): readonly TextLanguage[] {
    return list;
  },
  get choosable(): boolean {
    return list.length > 0;
  },
};

export async function readTextLanguages(): Promise<void> {
  await textLanguages().then((all) => void (list = all), () => {});
}

/** The `lang` of a meeting's text, for the screen reader: the one chosen for it, else the usual one if it is known. */
export async function meetingLang(meeting: string, project: number | null | undefined): Promise<string | undefined> {
  const chosen = await api.getMeetingContext(meeting).then((c) => c.language, () => null);
  return chosen ?? transcriptLang(project);
}

/** What a meeting of this project is written in when nothing is chosen for it, as the core picks it. */
export const usualLanguage = (project: number | null | undefined): string => transcriptLang(project) ?? i18n.lang;
