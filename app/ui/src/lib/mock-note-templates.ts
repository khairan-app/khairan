// The fake backend's note templates (#1172), with the core's rules (`core/note_templates.rs`).
// No runtime import: `mock.ts` and `api.ts` import each other, and this must be loaded before them.
import type { Memo, NoteTemplate, NoteTemplateText } from './types';

type Stored = Omit<NoteTemplate, 'builtin'> & Omit<NoteTemplateText, 'confidential'>;

/** The built-in templates: `[id, French name, English name, French text, English text]`. */
const BUILT_IN: [number, string, string, string, string][] = [
  [-1, 'Entretien en tête-à-tête', 'One-to-one', '## Entretien du {date}\n\n## Sujets à aborder\n\n- \n\n## Actions\n\n- [ ] \n', '## One-to-one, {date}\n\n## Topics\n\n- \n\n## Actions\n\n- [ ] \n'],
  [-2, 'Revue de la semaine', 'Weekly review', '## Semaine du {date}\n\n## Ce qui a avancé\n\n- \n\n## La semaine prochaine\n\n- [ ] \n', '## Week of {date}\n\n## What moved forward\n\n- \n\n## Next week\n\n- [ ] \n'],
  [-3, 'Fiche de lecture', 'Reading note', '## Référence\n\n- Lu le : {date}\n\n## Passages à garder\n\n> \n', '## Reference\n\n- Read on: {date}\n\n## Passages to keep\n\n> \n'],
];

export function mockNoteTemplates(core: {
  memo: (id: unknown) => Memo;
  project: (id: number | null) => { archived: boolean; confidential?: boolean } | undefined;
  english: () => boolean;
  files: (body: string) => { from: number; to: number; label: string }[];
  tagKey: (tag: string) => string;
}) {
  let own: Stored[] = [];
  let nextId = 1;
  // Sticky, as the core's triggers, once seen.
  const confidential = (t: Stored) => (t.confidential ||= !!core.project(t.project_id)?.confidential);
  const listed = (t: Stored): NoteTemplate => ({ id: t.id, name: t.name, confidential: confidential(t), builtin: false });
  const checked = (name: unknown) => {
    const n = String(name ?? '').replace(/\s+/g, ' ').trim();
    if (!n) throw 'Le nom du modèle est vide.';
    return n;
  };
  const holder = (name: string) => own.find((t) => t.name.toLowerCase() === name.toLowerCase());
  const find = (id: unknown) => {
    if (Number(id) < 0) throw 'Un modèle fourni ne se modifie pas.';
    const t = own.find((x) => x.id === Number(id));
    if (!t) throw 'Modèle introuvable.';
    return t;
  };
  return {
    clear: () => (own = []),
    list: (): NoteTemplate[] => [
      ...[...own].sort((a, b) => (a.name.toLowerCase() < b.name.toLowerCase() ? -1 : 1)).map(listed),
      ...BUILT_IN.map(([id, fr, en]) => ({ id, name: core.english() ? en : fr, confidential: false, builtin: true })),
    ],
    get: (a: Record<string, unknown>): NoteTemplateText => {
      const built = BUILT_IN.find((b) => b[0] === Number(a.id));
      if (built) return { body: core.english() ? built[4] : built[3], tags: [], project_id: null, confidential: false };
      const t = find(a.id);
      const project = core.project(t.project_id);
      return { body: t.body, tags: [...t.tags], project_id: project && !project.archived ? t.project_id : null, confidential: confidential(t) };
    },
    save: (a: Record<string, unknown>): NoteTemplate => {
      const name = checked(a.name);
      const m = core.memo(a.memoId);
      let body = m.body;
      for (const f of core.files(body).reverse()) body = body.slice(0, f.from) + f.label + body.slice(f.to);
      if (!body.trim()) throw 'Cette note n’a pas de texte à garder.';
      const held = holder(name);
      if (held && !a.replace) throw 'Un modèle porte déjà ce nom.';
      const kept: Stored = {
        id: held?.id ?? nextId++,
        name,
        body,
        tags: [...m.tags].sort((x, y) => (core.tagKey(x) < core.tagKey(y) ? -1 : 1)),
        project_id: m.project_id,
        confidential: m.confidential || !!core.project(m.project_id)?.confidential,
      };
      own = [...own.filter((t) => t !== held), kept];
      return listed(kept);
    },
    rename: (a: Record<string, unknown>): NoteTemplate => {
      const t = find(a.id);
      const name = checked(a.name);
      if (holder(name) && holder(name) !== t) throw 'Un modèle porte déjà ce nom.';
      t.name = name;
      return listed(t);
    },
    remove: (a: Record<string, unknown>) => {
      const t = find(a.id);
      own = own.filter((x) => x !== t);
      return null;
    },
  };
}
