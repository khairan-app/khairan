// The fake backend's translations of a summary (#1028): the headings and a few sentences of the
// sample meetings are translated, the rest stays. `?translationError` fails every run,
// `?translationSlow` never ends one.
import type { ReportTranslations } from './types';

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
