// What another device wrote with a later version of Khairan (docs/contracts.md §10, « Between versions »): a word added
// to a list that is open comes as it is, and the core gives it as it is (`versions_tests/later.rs` has the list). Every
// screen opens on it: what it does not know is shown as it came, under the general name, or left out.
import { flushSync, mount, tick, unmount, type Component } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import Actions from '../../routes/Actions.svelte';
import MeetingDetail from '../../routes/MeetingDetail.svelte';
import Meetings from '../../routes/Meetings.svelte';
import Notes from '../../routes/Notes.svelte';
import Person from '../../routes/Person.svelte';
import ProjectDetail from '../../routes/ProjectDetail.svelte';
import Projects from '../../routes/Projects.svelte';
import Search from '../../routes/Search.svelte';
import Today from '../../routes/Today.svelte';
import { api } from '../api';
import { loadProjects } from '../projects.svelte';
import { parseHash, router } from '../router.svelte';
import { toasts } from '../ui.svelte';

type Json = Record<string, unknown>;

const { later, sayLater, said } = vi.hoisted(() => {
  /** A word that this version does not know, one for each list. */
  const later = (name: string) => `un mot de plus tard (${name})`;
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
  const said = new Set<string>();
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
  return { later, sayLater, said };
});

vi.mock('../mock', async (original) => {
  const m = await original<typeof import('../mock')>();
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
        // Its own settings are this computer's.
        if (!/settings|templates/.test(cmd)) sayLater(answer);
        return answer;
      };
      return b;
    },
  };
});

let target: HTMLElement;
let component: ReturnType<typeof mount> | undefined;
beforeEach(async () => {
  target = document.body.appendChild(document.createElement('div'));
  Element.prototype.scrollIntoView ??= () => {};
  await loadProjects();
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target.remove();
});

/** All a screen says, one text per line. */
function page(): string {
  const said = [...target.querySelectorAll('*')].flatMap((e) => [
    [...e.childNodes].filter((n) => n.nodeType === Node.TEXT_NODE).map((n) => n.textContent).join(''),
    ...['title', 'aria-label', 'placeholder'].map((a) => e.getAttribute(a) ?? ''),
  ]);
  return said.map((s) => s.replace(/\s+/g, ' ').trim()).filter(Boolean).join('\n');
}
/** Shows `screen` until it says all of `texts`: nothing it says is empty of what it does not know. */
async function opens(screen: Component<any>, hash: string, texts: string[], props: Json = {}) {
  if (component) await unmount(component);
  router.route = parseHash(hash);
  component = mount(screen, { target, props });
  await vi.waitFor(() => {
    flushSync();
    for (const text of texts) expect(page(), hash).toContain(text);
  }, { timeout: 4000, interval: 5 });
  await tick();
  expect(page().split('\n').filter((s) => /undefined|\[object|NaN|\bnull\b/.test(s)), hash).toEqual([]);
}
const FORMAT = 'Format absent de cet ordinateur';

it('opens a meeting', async () => {
  const id = (await api.listMeetings({})).find((m) => m.title === 'Daily CYGNE')!.id;
  // The call app, the AI, a reference and a document: by the word that came. What was imported: from a file.
  const said = [later('call app'), `Généré par ${later('summary provider')}`, later('reference'), later('document'), 'Importée du fichier point.vtt', FORMAT];
  await opens(MeetingDetail, `#/meetings/${id}`, said, { id });
  await opens(MeetingDetail, `#/meetings/${id}?tab=transcript`, ['Bonjour à tous, on commence le daily.'], { id });
});

it('opens a project', async () => {
  for (const tab of ['overview', 'meetings', 'actions', 'notes', 'settings']) {
    await opens(ProjectDetail, `#/projects/1?tab=${tab}`, ['CYGNE', `Langue : ${later('language')}`], { id: 1 });
  }
  await opens(ProjectDetail, '#/projects/1?tab=context', [FORMAT, 'cadrage-cygne.md', later('document')], { id: 1 });
});

it('opens a note and every list', async () => {
  await opens(Notes, '#/notes?id=2', ['Atelier du jeudi']);
  await opens(Notes, '#/notes', ['Atelier du jeudi']);
  await opens(Meetings, '#/meetings', ['Daily CYGNE', later('call app')]);
  await opens(Projects, '#/projects', ['CYGNE']);
  await opens(Actions, '#/actions', ["Rédiger l'ADR export Brindille"]);
  await opens(Today, '#/today', ['Daily CYGNE']);
  await opens(Search, '#/search?q=APP-1251', ['Daily CYGNE']);
  const [person] = await api.findPeople('a');
  await opens(Person, `#/people/${person.key}`, [person.name], { personKey: person.key });
});

it('has met every such word, and no error', () => {
  const words = ['call app', 'channel', 'document', 'language', 'line', 'note', 'origin', 'person', 'reference', 'summary provider', 'template', 'title source'];
  expect([...said].sort()).toEqual(words);
  expect(toasts.list).toEqual([]);
});
