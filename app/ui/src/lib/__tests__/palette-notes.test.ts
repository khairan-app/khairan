import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MemoPage, MemoSummary } from '../types';
import { router } from '../router.svelte';
import { i18n } from '../i18n.svelte';
import CommandPalette from '../components/CommandPalette.svelte';

const mocks = vi.hoisted(() => ({ listMeetings: vi.fn(), listMemoSummaries: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  fileBase64: async () => '',
  // Every other call answers nothing: the palette only needs the ones above.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const memo = (id: number, over: Partial<MemoSummary> = {}): MemoSummary => ({
  id, title: '', first_line: '', excerpt: '', project_id: null, confidential: false, source: 'typed', tags: [],
  created_at: '2026-11-24T10:00:00+01:00', updated_at: '2026-11-24T10:00:00+01:00', revision: 1, ...over,
} as MemoSummary);
const page = (...memos: MemoSummary[]): MemoPage => ({ memos, next: null, total: memos.length });

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle(ms = 0) {
  if (ms) await new Promise((r) => setTimeout(r, ms));
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

async function openWith(query: string) {
  component = mount(CommandPalette, { target, props: { open: true } });
  await settle();
  await typeIn(query);
}
async function typeIn(text: string) {
  const box = target.querySelector<HTMLInputElement>('input[role="combobox"]')!;
  box.value = text;
  box.dispatchEvent(new Event('input', { bubbles: true }));
  await settle(200);
}
const group = (label: string) =>
  [...target.querySelectorAll('[role="group"]')].find((g) => g.querySelector('.glabel')?.textContent === label);
const options = (label: string) => [...(group(label)?.querySelectorAll<HTMLElement>('[role="option"]') ?? [])];
const said = () => target.querySelector('[role="status"]')!.textContent!.trim();

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  // jsdom has no modal dialogs nor scrollIntoView.
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  Element.prototype.scrollIntoView = () => {};
  i18n.lang = 'fr';
  location.hash = '#/today';
  router.route = { path: '/today', parts: ['today'], query: {} };
  mocks.listMeetings.mockReset().mockResolvedValue([]);
  mocks.listMemoSummaries.mockReset().mockResolvedValue(page());
});

afterEach(() => {
  if (component) unmount(component);
  component = null;
  target.remove();
});

describe('⌘K finds notes (#1311)', () => {
  it('lists the notes found in their own group and opens the one chosen', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page(memo(7, { first_line: 'Penser à demander le budget à Camille' })));
    await openWith('budget');
    expect(mocks.listMemoSummaries).toHaveBeenCalledWith({ query: 'budget', ranked: true });
    const [opt] = options('Notes');
    expect(opt.textContent).toContain('Penser à demander le budget à Camille');
    opt.click();
    await settle(50);
    expect(router.route.path).toBe('/notes/7');
  });

  it('shows five notes at most', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page(...Array.from({ length: 30 }, (_, i) => memo(i + 1, { title: `Budget ${i}` }))));
    await openWith('budget');
    expect(options('Notes')).toHaveLength(5);
  });

  it('never shows the text of a confidential note', async () => {
    mocks.listMemoSummaries.mockResolvedValue(
      page(
        memo(1, { confidential: true, first_line: 'budget secret', excerpt: 'suite secrète' }),
        memo(2, { confidential: true, title: 'Plan', first_line: 'budget caché' }),
      ),
    );
    await openWith('budget');
    const [untitled, titled] = options('Notes');
    expect(untitled.querySelector('.otitle')!.textContent).toBe('Note confidentielle');
    expect(titled.querySelector('.otitle')!.textContent).toBe('Plan');
    expect(group('Notes')!.textContent).not.toMatch(/secret|secrète|caché/);
  });

  it('keeps the newer answer when an older, slower one arrives after it', async () => {
    let slow!: (p: MemoPage) => void;
    mocks.listMemoSummaries
      .mockReturnValueOnce(new Promise<MemoPage>((r) => (slow = r)))
      .mockResolvedValueOnce(page(memo(2, { title: 'Budget du phare' })));
    await openWith('bud');
    await typeIn('budget');
    slow(page(memo(1, { title: 'Ancienne réponse budget' })));
    await settle();
    expect(options('Notes').map((o) => o.querySelector('.otitle')!.textContent)).toEqual(['Budget du phare']);
  });

  it('does not say « no results » when only a note matches', async () => {
    mocks.listMemoSummaries.mockResolvedValue(page(memo(7, { title: 'Budget' })));
    await openWith('budget');
    await settle(700);
    expect(said()).toBe('1 résultat');
  });

  it('says that the search entry covers meetings and notes', async () => {
    await openWith('budget');
    expect(target.textContent).toContain('Rechercher « budget » dans les réunions et les notes');
  });
});
