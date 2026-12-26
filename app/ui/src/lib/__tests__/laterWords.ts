// What another device wrote with a later version of Khairan (docs/contracts.md §10, « Between versions »): a word added
// to a list that is open comes as it is, and the core gives it as it is (`versions_tests/later.rs` has the list). For the
// tests that open every screen on such words.
type Json = Record<string, unknown>;

/** A word that this version does not know, one for each list. */
export const later = (name: string) => `un mot de plus tard (${name})`;

/** The member of an answer that holds such a word, and what tells its object from another that has the same member. */
const WORDS: [name: string, member: string, of: (o: Json) => boolean][] = [
  ['call app', 'call_app', () => true],
  ['title source', 'title_source', () => true],
  ['channel', 'channel', () => true],
  ['summary provider', 'provider', (o) => 'markdown' in o],
  ['reference', 'kind', (o) => 'verified' in o],
  ['document', 'kind', (o) => 'truncated' in o],
  ['origin', 'kind', (o) => 'imported_at' in o],
  ['line', 'source', (o) => 'at_s' in o],
  ['person', 'source', (o) => 'email' in o],
  ['note', 'source', (o) => 'revision' in o],
  ['template', 'template', () => true],
  ['language', 'language', (o) => 'archived' in o],
];

/** The lists met so far. */
export const said = new Set<string>();

/** Makes of each of these words one that this version does not know. */
function sayLater(v: unknown): void {
  if (Array.isArray(v)) return v.forEach(sayLater);
  if (!v || typeof v !== 'object') return;
  const o = v as Json;
  for (const [name, member, of] of WORDS) {
    // A project without a language does not say it.
    if ((typeof o[member] === 'string' || name === 'language') && of(o)) {
      o[member] = later(name);
      said.add(name);
    }
  }
  Object.values(o).forEach(sayLater);
}

/** `mock.ts`, whose answers hold these words. */
export function laterBackend(m: typeof import('../mock')): typeof import('../mock') {
  return {
    ...m,
    createMockBackend: () => {
      const b = m.createMockBackend();
      const invoke = b.invoke.bind(b);
      b.invoke = async <T>(cmd: string, args?: Record<string, unknown>) => {
        const answer = await invoke<T>(cmd, args);
        if (cmd === 'get_meeting') {
          Object.assign(answer as Json, { origin: { kind: 'file', name: 'point.vtt', imported_at: '2026-12-10T09:00:00Z' } });
        }
        if (cmd === 'get_meeting_context') {
          const plan = { id: 1, name: 'plan.odg', kind: 'pdf', size: 1200, chars: 900, truncated: false };
          Object.assign(answer as Json, { files: [plan], template: 'daily' });
        }
        // Its own settings are this device's.
        if (!/settings|templates/.test(cmd)) sayLater(answer);
        return answer;
      };
      return b;
    },
  };
}

/** All that `target` says, one text per line. */
export function textOf(target: Element): string {
  const texts = [...target.querySelectorAll('*')].flatMap((e) => [
    [...e.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent).join(''),
    ...['title', 'aria-label', 'placeholder'].map((a) => e.getAttribute(a) ?? ''),
  ]);
  return texts.map((s) => s.replace(/\s+/g, ' ').trim()).filter(Boolean).join('\n');
}
