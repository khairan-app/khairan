// What another device wrote with a later version of Khairan (`laterWords.ts`): every screen opens on it. What it does not
// know is shown as it came, under the general name, or left out. The phone's: `src/mobile/__tests__/later-versions.test.ts`.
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
import { later, said, textOf } from './laterWords';

vi.mock('../mock', async (original) => (await import('./laterWords')).laterBackend(await original()));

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

const page = () => textOf(target);
/** Shows `screen` until it says all of `texts`: nothing it says is empty of what it does not know. */
async function opens(screen: Component<any>, hash: string, texts: string[], props: Record<string, unknown> = {}) {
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
