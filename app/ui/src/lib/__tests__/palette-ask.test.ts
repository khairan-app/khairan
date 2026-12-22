import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { router, navigate } from '../router.svelte';
import { i18n } from '../i18n.svelte';
import CommandPalette from '../components/CommandPalette.svelte';
import Search from '../../routes/Search.svelte';

const mocks = vi.hoisted(() => ({ search: vi.fn(), askHistory: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        k in mocks
          ? mocks[k as keyof typeof mocks]
          : async () => (k.startsWith('list') && k !== 'listMemoSummaries' ? [] : k === 'listMemoSummaries' ? { memos: [], next: null, total: 0 } : null),
    },
  ),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

let mounted: ReturnType<typeof mount>[] = [];
let target: HTMLElement;

async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const box = () => target.querySelector<HTMLInputElement>('input[role="combobox"]')!;
async function palette(query: string) {
  mounted.push(mount(CommandPalette, { target, props: { open: true } }));
  await settle();
  box().value = query;
  box().dispatchEvent(new Event('input', { bubbles: true }));
  await settle(200);
}
const option = (start: string) =>
  [...target.querySelectorAll<HTMLElement>('[role="option"]')].find((o) => o.textContent!.trim().startsWith(start))!;
const aiButton = () => [...target.querySelectorAll('button')].find((b) => b.textContent!.includes('Demander à l’IA'))!;
const field = () => target.querySelector<HTMLInputElement>('input[data-search]')!;

/** The screen as the shell shows it: « Recherche » mounted once the route is there. */
async function showSearch() {
  mounted.push(mount(Search, { target }));
  await settle(50);
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  Element.prototype.scrollIntoView = () => {};
  i18n.lang = 'fr';
  navigate('/today');
  mocks.search.mockReset().mockResolvedValue([]);
  mocks.askHistory.mockReset().mockResolvedValue(null);
});

afterEach(() => {
  mounted.forEach((c) => unmount(c));
  mounted = [];
  target.remove();
});

describe('⌘K outside a meeting: asking is not searching (#1312)', () => {
  it('selects the search first when nothing matches, so a plain Enter searches', async () => {
    await palette('zzzintrouvable');
    box().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await settle(50);
    expect(router.route.path).toBe('/search');
    expect(router.route.query).toEqual({ q: 'zzzintrouvable' });
  });

  it('opens « Recherche » with the question and the focus on « Demander à l’IA », asking nothing', async () => {
    await palette('budget');
    option('Demander à Khairan').click();
    await settle(50);
    await showSearch();
    expect(field().value).toBe('budget');
    expect(document.activeElement).toBe(aiButton());
    expect(mocks.askHistory).not.toHaveBeenCalled();
    // A later reload or Back does not take the focus again.
    expect(router.route.query.ask).toBeUndefined();

    aiButton().click();
    await settle();
    expect(mocks.askHistory).toHaveBeenCalledWith('budget', undefined);
  });

  it('also does it when « Recherche » is already open', async () => {
    navigate('/search?q=ancien');
    await showSearch();
    await palette('budget');
    option('Demander à Khairan').click();
    await settle(50);
    expect(field().value).toBe('budget');
    expect(document.activeElement).toBe(aiButton());
    expect(mocks.askHistory).not.toHaveBeenCalled();
  });

  it('a held Enter does not ask', async () => {
    navigate('/search?q=budget&ask=1');
    await showSearch();
    const held = new KeyboardEvent('keydown', { key: 'Enter', repeat: true, bubbles: true, cancelable: true });
    aiButton().dispatchEvent(held);
    expect(held.defaultPrevented).toBe(true);
    const pressed = new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true });
    aiButton().dispatchEvent(pressed);
    expect(pressed.defaultPrevented).toBe(false);
  });
});

const writeIn = async (text: string, ms: number) => {
  field().value = text;
  field().dispatchEvent(new Event('input', { bubbles: true }));
  await settle(ms);
};

describe('« Recherche » follows its address when already open', () => {
  it('« Rechercher » in ⌘K fills the field and searches everywhere, filters cleared', async () => {
    navigate('/search?q=ancien&project=3&tag=phare');
    await showSearch();
    await palette('budget');
    mocks.search.mockClear();
    option('Rechercher « budget »').click();
    await settle(50);
    expect(field().value).toBe('budget');
    expect(mocks.search.mock.calls).toEqual([['budget', undefined, undefined]]);
    expect(router.route.query).toEqual({ q: 'budget' });
  });

  it('typing quickly: its own writes to the address neither search again nor replace the field', async () => {
    navigate('/search');
    await showSearch();
    mocks.search.mockClear();
    await writeIn('bud', 50);
    await writeIn('budget ', 300);
    // `q` is written trimmed in the address: the field keeps what was typed.
    expect(router.route.query).toEqual({ q: 'budget' });
    expect(field().value).toBe('budget ');
    await writeIn('budget du', 50);
    expect(field().value).toBe('budget du');
    await settle(300);
    expect(field().value).toBe('budget du');
    expect(mocks.search.mock.calls.map((c) => c[0])).toEqual(['budget', 'budget du']);
  });

  it('Back and Forward show each search again, without adding entries', async () => {
    navigate('/search?q=ancien');
    await showSearch();
    await palette('budget');
    option('Rechercher « budget »').click();
    await settle(50);
    const entries = history.length;
    history.back();
    await settle(50);
    expect(field().value).toBe('ancien');
    history.forward();
    await settle(50);
    expect(field().value).toBe('budget');
    expect(history.length).toBe(entries);
  });
});
