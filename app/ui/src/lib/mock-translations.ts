// The fake backend's translations of a summary (#1028): the headings and a few sentences of the
// sample meetings are translated, the rest stays. `?translationError` fails every run,
// `?translationSlow` never ends one.
import { SPOKEN_LANGUAGES } from './languages';
import type { ReportTranslations, Segment, TranscriptTranslations } from './types';

const LANGUAGE_CODES: string[] = SPOKEN_LANGUAGES.map(([code]) => code);
const params = () => new URLSearchParams(typeof location === 'undefined' ? '' : location.search);

const WORDS: Record<string, [RegExp, string][]> = {
  en: [
    [/^## En bref$/gm, '## In brief <!-- Summary -->'],
    [/^## Décisions$/gm, '## Decisions'],
    [/^## Questions ouvertes$/gm, '## Open questions'],
    [/^## Changements importants$/gm, '## Important changes'],
    [/^## Mes notes$/gm, '## My notes'],
    [/\bLe\b|\ble\b/g, 'the'],
    [/\bEt\b|\bet\b/g, 'and'],
    [/\bde\b/g, 'of'],
  ],
  de: [
    [/^## En bref$/gm, '## Kurz gesagt <!-- En bref -->'],
    [/^## Décisions$/gm, '## Entscheidungen <!-- Decisions -->'],
    [/^## Actions$/gm, '## Aufgaben <!-- Actions -->'],
    [/^## Questions ouvertes$/gm, '## Offene Fragen <!-- Open questions -->'],
  ],
};

export function createMockTranslations(changed: () => void) {
  type Stored = { language: string; agent: string; created_at: string; source: string; text: string };
  const stored = new Map<string, Stored[]>();
  const jobs = new Map<string, { language: string; error?: string; timer?: ReturnType<typeof setTimeout> }>();
  const listOf = (id: string) => stored.get(id) ?? [];
  const translate = (source: string, language: string) =>
    (WORDS[language] ?? []).reduce((text, [from, to]) => text.replace(from, to), source);

  return {
    of(id: string, source: string, unavailable: string | null): ReportTranslations {
      const job = jobs.get(id);
      return {
        source_language: 'fr',
        list: listOf(id).map(({ language, agent, created_at, source: from }) => ({ language, agent, created_at, outdated: from !== source })),
        ...(job ? { job: { language: job.language, ...(job.error !== undefined ? { error: job.error } : {}) } } : {}),
        ...(unavailable ? { unavailable } : {}),
      };
    },
    start(id: string, source: string, language: string, agent: string) {
      const running = jobs.get(id);
      if (running && running.error === undefined) throw 'Une traduction de ce compte rendu est déjà en cours.';
      const job: { language: string; error?: string; timer?: ReturnType<typeof setTimeout> } = { language };
      jobs.set(id, job);
      if (!params().has('translationSlow')) {
        job.timer = setTimeout(() => {
          if (params().has('translationError')) job.error = 'La traduction a abîmé la mise en forme du compte rendu : rien n’a été remplacé, réessayez.';
          else {
            jobs.delete(id);
            const next = { language, agent, created_at: new Date().toISOString(), source, text: translate(source, language) };
            stored.set(id, [...listOf(id).filter((x) => x.language !== language), next].sort((a, b) => a.language.localeCompare(b.language)));
          }
          changed();
        }, 400);
      }
      changed();
    },
    text(id: string, language: string): string {
      const found = listOf(id).find((x) => x.language === language);
      if (!found) throw 'Aucune traduction dans cette langue.';
      return found.text;
    },
    cancel(id: string) {
      clearTimeout(jobs.get(id)?.timer);
      jobs.delete(id);
      changed();
    },
    remove(id: string, language: string) {
      stored.set(id, listOf(id).filter((x) => x.language !== language));
      changed();
    },
    forget(id?: string) {
      for (const [meeting, job] of jobs) if (!id || meeting === id) clearTimeout(job.timer);
      if (id) {
        stored.delete(id);
        jobs.delete(id);
      } else {
        stored.clear();
        jobs.clear();
      }
    },
  };
}

/**
 * The fake backend's translations of a transcript (#1028), sentence by sentence, in two halves:
 * each sentence gets the same fake words and its language. `?translationError` fails after the first
 * half, `?translationSlow` never writes the second.
 */
export function createMockTranscriptTranslations(changed: () => void) {
  type Kept = { text: string; source: string };
  type Done = { agent: string; created_at: string; sentences: Map<number, Kept> };
  type Job = { language: string; error?: string; timer?: ReturnType<typeof setTimeout> };
  const stored = new Map<string, Done>();
  const jobs = new Map<string, Job>();
  const key = (id: string, language: string) => `${id} ${language}`;
  const done = (id: string, language: string, said: Segment[]) => {
    const kept = stored.get(key(id, language));
    // A sentence corrected since lost its translation, as the core's trigger does.
    return said.flatMap((s) => {
      const t = kept?.sentences.get(s.id);
      return t && t.source === s.text ? [{ segment_id: s.id, text: t.text }] : [];
    });
  };
  const translate = (text: string, language: string) => `${(WORDS[language] ?? []).reduce((x, [from, to]) => x.replace(from, to), text)} (${language})`;

  return {
    done,
    of(id: string, said: Segment[], unavailable: string | null): TranscriptTranslations {
      const job = jobs.get(id);
      const list = LANGUAGE_CODES.flatMap((language) => {
        const kept = stored.get(key(id, language));
        const n = done(id, language, said).length;
        return kept && n ? [{ language, done: n, agent: kept.agent, created_at: kept.created_at }] : [];
      });
      return {
        total: said.length,
        list,
        ...(job ? { job: { language: job.language, ...(job.error !== undefined ? { error: job.error } : {}) } } : {}),
        ...(unavailable ? { unavailable } : {}),
      };
    },
    start(id: string, said: () => Segment[], language: string, agent: string) {
      const running = jobs.get(id);
      if (running && running.error === undefined) throw 'Une traduction de cette transcription est déjà en cours.';
      const job: Job = { language };
      jobs.set(id, job);
      const write = (count: number) => {
        const kept = stored.get(key(id, language)) ?? { agent, created_at: '', sentences: new Map<number, Kept>() };
        const have = new Set(done(id, language, said()).map((s) => s.segment_id));
        for (const s of said().filter((s) => !have.has(s.id)).slice(0, count)) kept.sentences.set(s.id, { source: s.text, text: translate(s.text, language) });
        stored.set(key(id, language), { ...kept, agent, created_at: new Date().toISOString() });
      };
      const half = () => Math.ceil((said().length - done(id, language, said()).length) / 2);
      job.timer = setTimeout(() => {
        write(half());
        if (params().has('translationError')) job.error = 'La traduction ne correspond pas aux phrases envoyées : « Continuer » redemande les phrases manquantes.';
        else if (!params().has('translationSlow')) {
          job.timer = setTimeout(() => {
            write(said().length);
            jobs.delete(id);
            changed();
          }, 400);
        }
        changed();
      }, 400);
      changed();
    },
    cancel(id: string) {
      clearTimeout(jobs.get(id)?.timer);
      jobs.delete(id);
      changed();
    },
    remove(id: string, language: string) {
      stored.delete(key(id, language));
      changed();
    },
    forget(id?: string) {
      for (const [meeting, job] of jobs) if (!id || meeting === id) clearTimeout(job.timer);
      for (const k of [...stored.keys()]) if (!id || k.startsWith(`${id} `)) stored.delete(k);
      if (id) jobs.delete(id);
      else jobs.clear();
    },
  };
}
