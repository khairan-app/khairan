import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, ActionFilter, Person, ProjectDetail } from '../types';
import { projects } from '../projects.svelte';
import { router } from '../router.svelte';
import { runToastAction, toasts } from '../ui.svelte';
import Actions from '../../routes/Actions.svelte';
import PersonPage from '../../routes/Person.svelte';
import ProjectPage from '../../routes/ProjectDetail.svelte';
import Today from '../../routes/Today.svelte';

// Ticking an action says so in a message with « Annuler », which puts the action back as it was
// (#1257). Like the real core, this fake one sends no event when a status changes: the screen has
// to reload by itself.

const store = vi.hoisted(() => ({
  actions: [] as Action[],
  calls: [] as [number, string][],
  /** While set, `setActionStatus` answers only once it resolves. */
  gate: null as Promise<void> | null,
}));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  openExternal: () => {},
  api: new Proxy({}, {
    get: (_, k: string) => async (...args: unknown[]) => {
      const copies = (list: Action[]) => list.map((a) => ({ ...a }));
      if (k === 'listActions') {
        const f = (args[0] ?? {}) as ActionFilter;
        return copies(store.actions.filter((a) => !f.status || a.status === f.status));
      }
      if (k === 'setActionStatus') {
        store.calls.push([args[0] as number, args[1] as string]);
        if (store.gate) await store.gate;
        const a = store.actions.find((x) => x.id === args[0]);
        if (a) a.status = args[1] as Action['status'];
        return null;
      }
      if (k === 'getPerson') return { ...person, open_actions: copies(store.actions.filter((a) => a.status === 'open')) };
      if (k === 'getProject') return project;
      if (k === 'upcoming') return { planned: [], with_notes: [], events: [], calendar: 'granted' };
      if (k === 'listMemoSummaries') return { memos: [], next: null, total: 0 };
      if (k === 'getSettings') return {};
      if (k === 'projectBrief' || k === 'liveState') return null;
      return [];
    },
  }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const person = { key: 'lea martin', name: 'Léa Martin', spellings: [], meetings: [], decisions: [] } as unknown as Person;
const project = {
  id: 7, name: 'Synthetic Nova', context: '', template: null, archived: false, created_at: '2026-11-01T09:00:00Z', updated_at: null,
  files: [], doc_chars: 0, doc_limit: 100_000, status: null, status_job: null, check_job: null,
} as unknown as ProjectDetail;
const action = (id: number, text: string): Action => ({
  id, meeting_id: 'm-synthetic', owner: null, text, due: null, status: 'open', meeting_title: 'Point Cygne', meeting_started_at: '2026-11-30T09:00:00+01:00',
});
const TEXTS = ['Relancer le fournisseur', 'Mettre à jour la maquette', 'Envoyer le devis', 'Réserver la salle'];

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle(ms = 0) {
  await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const ticks = () => [...target.querySelectorAll<HTMLInputElement>('input.tick')];
const labels = () => ticks().map((b) => b.getAttribute('aria-label')!.replace('Fait : ', ''));
const box = (text: string) => ticks().find((b) => b.getAttribute('aria-label') === `Fait : ${text}`)!;
const spoken = () => [...target.querySelectorAll('[role="status"]')].map((e) => e.textContent?.trim()).filter(Boolean);
const messages = () => toasts.list.map((m) => m.text);
const done = (text: string) => `Action marquée comme faite. « ${text} »`;

/** Ticks a checkbox the way a keyboard user does: focused, then Space. */
function tickBox(b: HTMLInputElement) {
  b.focus();
  b.click();
}
function undo(text: string) {
  const message = toasts.list.find((m) => m.text.includes(text))!;
  expect(message.action?.label).toBe('Annuler');
  runToastAction(message.id);
}
function choose(value: string) {
  const select = target.querySelector<HTMLSelectElement>('select[aria-label="Statut"]')!;
  select.value = value;
  select.dispatchEvent(new Event('change', { bubbles: true }));
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  store.actions = TEXTS.map((text, i) => action(i + 1, text));
  store.calls = [];
  store.gate = null;
  toasts.list.length = 0;
  projects.list = [];
  projects.loaded = true;
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

const screens = {
  'the home screen': {
    mount: () => {
      router.route = { path: '/today', parts: ['today'], query: {} };
      return mount(Today, { target });
    },
    wait: 0,
  },
  'the Decisions & actions page': { mount: () => mount(Actions, { target }), wait: 700 },
  'a project’s Actions tab': {
    mount: () => {
      router.route = { path: '/projects/7', parts: ['projects', '7'], query: { tab: 'actions' } };
      return mount(ProjectPage, { target, props: { id: 7 } });
    },
    wait: 0,
  },
  'a person’s page': {
    mount: () => {
      router.route = { path: '/people/lea martin', parts: ['people', 'lea martin'], query: {} };
      return mount(PersonPage, { target, props: { personKey: 'lea martin' } });
    },
    wait: 0,
  },
};

for (const [name, screen] of Object.entries(screens)) {
  describe(`« Annuler » after ticking an action on ${name}`, () => {
    async function open() {
      component = screen.mount();
      await settle();
    }

    it('says it once, in a message, and puts the action back in its place', async () => {
      await open();

      tickBox(box(TEXTS[1]));
      await settle(screen.wait);
      expect(messages()).toEqual([done(TEXTS[1])]);
      expect(spoken()).toEqual([]);

      (document.activeElement as HTMLElement).blur(); // the message's button goes away with the focus
      undo(TEXTS[1]);
      await settle();

      expect(store.calls).toEqual([[2, 'done'], [2, 'open']]);
      expect(labels()).toEqual(TEXTS);
      expect(box(TEXTS[1]).checked).toBe(false);
      expect(document.activeElement).toBe(box(TEXTS[1]));
    });

    it('acts on its own action when several were ticked', async () => {
      await open();
      tickBox(box(TEXTS[0]));
      await settle(screen.wait);
      tickBox(box(TEXTS[2]));
      await settle(screen.wait);
      expect(messages()).toEqual([done(TEXTS[0]), done(TEXTS[2])]);

      undo(TEXTS[0]);
      await settle();

      expect(store.actions.map((a) => a.status)).toEqual(['open', 'open', 'done', 'open']);
      expect(messages()).toEqual([done(TEXTS[2])]);
      expect(box(TEXTS[0]).checked).toBe(false);
    });

    it('still works once the screen is left', async () => {
      await open();
      tickBox(box(TEXTS[0]));
      await settle(screen.wait);
      await unmount(component!);
      component = null;

      undo(TEXTS[0]);
      await settle();

      expect(store.actions[0].status).toBe('open');
      expect(messages()).toEqual([]);
    });
  });
}

describe('messages for ticked actions', () => {
  async function open(value = 'open') {
    component = mount(Actions, { target });
    await settle();
    if (value !== 'open') {
      choose(value);
      await settle();
    }
  }

  it('keeps only the three latest', async () => {
    await open('all');
    for (const text of TEXTS) {
      tickBox(box(text));
      await settle();
    }
    expect(messages()).toEqual(TEXTS.slice(1).map(done));
  });

  it('shortens a long action', async () => {
    store.actions = [action(1, 'Préparer '.repeat(20))];
    await open();
    tickBox(ticks()[0]);
    await settle();
    expect(messages()[0]).toBe(done(`${'Préparer '.repeat(20).slice(0, 60).trimEnd()}…`));
  });

  it('drops the message of an action reopened in the list', async () => {
    await open('all');
    tickBox(box(TEXTS[0]));
    await settle();
    tickBox(box(TEXTS[0]));
    await settle();

    expect(messages()).toEqual([]);
    expect(spoken()).toEqual(['Action rouverte.']);
  });

  it('says nothing about a tick already undone by hand when the core answers late', async () => {
    await open('all');
    let answer!: () => void;
    store.gate = new Promise((r) => (answer = r));
    tickBox(box(TEXTS[0]));
    await settle();
    tickBox(box(TEXTS[0]));
    answer();
    await settle();

    expect(messages()).toEqual([]);
  });

  it('offers « Annuler » when reopening takes the row out of the list', async () => {
    store.actions[0].status = 'done';
    await open('done');
    tickBox(box(TEXTS[0]));
    await settle(700);
    expect(messages()).toEqual([`Action rouverte. « ${TEXTS[0]} »`]);
    expect(spoken()).toEqual([]);

    undo(TEXTS[0]);
    await settle();

    expect(store.actions[0].status).toBe('done');
    expect(box(TEXTS[0]).checked).toBe(true);
  });

  it('brings the agent’s suggestion back with an action marked as done from it', async () => {
    store.actions[0].check = { status: 'done', evidence: 'Devis reçu', url: null, checked_at: '2026-11-30T10:00:00Z' } as Action['check'];
    component = screens['a project’s Actions tab'].mount();
    await settle();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Marquer faite')!.click();
    await settle();

    undo(TEXTS[0]);
    await settle();

    expect(target.textContent).toContain('Devis reçu');
  });

  it('writes only the status, and nothing for an action that is gone', async () => {
    await open();
    tickBox(box(TEXTS[0]));
    await settle(700);
    store.actions = store.actions.filter((a) => a.id !== 1); // its meeting was deleted

    undo(TEXTS[0]);
    await settle();

    expect(store.calls).toEqual([[1, 'done'], [1, 'open']]);
    expect(messages()).toEqual([]);
  });
});
