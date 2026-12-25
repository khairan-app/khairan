// One « IA » menu on a note (#1323): it says which AI reads each group of actions, and keeps the
// unavailable ones visible, reachable and announced as disabled, with the reason.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { EditorView } from '@codemirror/view';
import type { Memo } from '../types';
import { capabilities } from '../capabilities.svelte';
import { projects } from '../projects.svelte';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  updateMemo: vi.fn(),
  getSettings: vi.fn(),
  detectAgents: vi.fn(),
  rewriteMemo: vi.fn(),
  assistMemo: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));

vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy(
    {},
    {
      get: (_, k: string) =>
        k in mocks && k !== 'handlers' ? mocks[k as keyof typeof mocks] : async () => (k === 'listMemoFiles' ? [] : null),
    },
  ),
  onEvent: (name: string, f: (p: unknown) => void) => {
    const set = mocks.handlers.get(name) ?? new Set();
    set.add(f);
    mocks.handlers.set(name, set);
    return () => set.delete(f);
  },
  onResync: () => () => {},
  openExternal: () => {},
}));

const AT = '2026-12-20T10:00:00Z';
const memo = (extra: Partial<Memo> = {}): Memo => ({
  id: 31,
  title: 'Point Phare',
  body: 'premiere phrase\nseconde phrase',
  project_id: null,
  confidential: false,
  source: 'typed',
  tags: [],
  created_at: AT,
  updated_at: AT,
  revision: 1,
  rewrite: null,
  rewrite_pending: false,
  assist: null,
  assist_pending: false,
  ...extra,
});
const tier = (agent = '') => ({ agent, model: '', effort: '' });
const settings = (quick = '') => ({ agent: { provider: 'claude-code', tiers: { search: tier(), summary: tier(), quick: tier(quick) } } });

describe('MemoEditor « IA » menu (#1323)', () => {
  let target: HTMLElement;
  let component: ReturnType<typeof mount> | undefined;

  async function settle() {
    for (let i = 0; i < 6; i++) {
      await vi.advanceTimersByTimeAsync(0);
      flushSync();
    }
    await tick();
  }
  const $ = <T extends HTMLElement = HTMLElement>(s: string) => target.querySelector<T>(s);
  const trigger = () => $<HTMLButtonElement>('[data-memo-ai-trigger]')!;
  const menu = () => $('[data-memo-ai-menu]')!;
  const items = () => Array.from(menu().querySelectorAll<HTMLButtonElement>('[role="menuitem"]'));
  const rewriteItem = () => $<HTMLButtonElement>('[data-memo-rewrite]')!;
  const fixItem = () => $<HTMLButtonElement>('[data-memo-assist-action="fix"]')!;
  const lines = () => Array.from(menu().querySelectorAll('[data-ai-line]'), (e) => e.textContent!.trim());
  const greyed = (el: HTMLElement) => el.getAttribute('aria-disabled') === 'true';
  const describedBy = (el: HTMLElement) => document.getElementById(el.getAttribute('aria-describedby')!)?.textContent?.trim();
  const press = (key: string) => {
    document.activeElement!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    flushSync();
  };

  async function open(extra: Partial<Memo> = {}) {
    mocks.getMemo.mockResolvedValue(memo(extra));
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();
    trigger().click();
    await settle();
  }

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.handlers.clear();
    Object.assign(capabilities, { local_only: false, agent_features: true, local_ready: false });
    projects.list = [];
    mocks.getMemo.mockReset();
    mocks.updateMemo.mockReset().mockImplementation(async () => memo({ revision: 2 }));
    mocks.getSettings.mockReset().mockResolvedValue(settings());
    mocks.detectAgents.mockReset().mockResolvedValue([{ id: 'claude-code', name: 'Claude Code', installed: true }]);
    mocks.rewriteMemo.mockReset().mockResolvedValue(memo({ rewrite_pending: true }));
    mocks.assistMemo.mockReset().mockResolvedValue(memo({ assist_pending: true }));
  });

  afterEach(async () => {
    if (component) await unmount(component);
    component = undefined;
    target.remove();
    projects.list = [];
    vi.useRealTimers();
  });

  it('has one button, and lists Rewrite first then the assistant actions', async () => {
    await open();
    expect(target.querySelectorAll('[data-memo-ai-trigger]')).toHaveLength(1);
    expect(trigger().textContent!.trim()).toBe('IA');
    expect(items().map((e) => e.textContent!.trim())).toEqual([
      'Reformuler',
      'Corriger l’orthographe',
      'Clarifier',
      'Raccourcir',
      'Développer',
      'Structurer',
      'Traduire en anglais',
      'Traduire en français',
      'Proposer des liens',
      'Extraire les actions',
    ]);
    expect(document.activeElement).toBe(rewriteItem());
  });

  it('names the one agent that reads both groups once, and says the text leaves the computer', async () => {
    await open();
    expect(lines()).toEqual(['Lu par Claude Code, votre agent IA : le texte quitte cet ordinateur.']);
    expect(describedBy(rewriteItem())).toBe(lines()[0]);
    expect(describedBy(fixItem())).toBe(lines()[0]);
  });

  it('keeps Rewrite on the whole note when a passage is selected, and says the others apply to it', async () => {
    mocks.getMemo.mockResolvedValue(memo());
    component = mount(MemoEditor, { target, props: { id: 31 } });
    await settle();
    EditorView.findFromDOM($('.cm-editor')!)!.dispatch({ selection: { anchor: 0, head: 8 } });
    trigger().click();
    await settle();
    const scopes = Array.from(menu().querySelectorAll('[data-ai-scope]'), (e) => e.textContent!.trim());
    expect(scopes).toEqual(['Sur toute la note', 'Sur la sélection']);
    fixItem().click();
    await settle();
    expect(mocks.assistMemo).toHaveBeenCalledWith(31, 'fix', { selection: 'premiere', targetLang: undefined });
  });

  it('greys the assistant on a confidential note, and names the local AI for Rewrite', async () => {
    capabilities.local_ready = true;
    await open({ confidential: true });
    const [rewrite, assist] = lines();
    expect(rewrite).toBe('Lu par l’IA locale, sur cet ordinateur.');
    expect(assist).toContain('confidentielle');
    expect(greyed(rewriteItem())).toBe(false);
    expect(greyed(fixItem())).toBe(true);
    expect(fixItem().disabled).toBe(false);
    expect(describedBy(fixItem())).toBe(assist);
    fixItem().click();
    await settle();
    expect(mocks.assistMemo).not.toHaveBeenCalled();
    expect(menu()).not.toBeNull();
  });

  it('greys both groups on a confidential note without the local model, each with its reason', async () => {
    await open({ confidential: true });
    expect(lines()).toHaveLength(2);
    expect(lines()[0]).toContain('modèle local');
    expect(items().every(greyed)).toBe(true);
    rewriteItem().click();
    await settle();
    expect(mocks.rewriteMemo).not.toHaveBeenCalled();
  });

  it('with the local AI only, rewrites locally and greys the assistant', async () => {
    Object.assign(capabilities, { local_only: true, local_ready: true });
    mocks.getSettings.mockResolvedValue(settings('local'));
    await open();
    expect(lines()[0]).toBe('Lu par l’IA locale, sur cet ordinateur.');
    expect(lines()[1]).toContain('IA locale');
    expect(greyed(rewriteItem())).toBe(false);
    expect(greyed(fixItem())).toBe(true);
  });

  it('greys what an agent that is not installed would read', async () => {
    mocks.detectAgents.mockResolvedValue([{ id: 'claude-code', name: 'Claude Code', installed: false }]);
    await open();
    expect(lines()).toEqual(['Claude Code n’est pas installé : choisissez un agent IA dans Réglages → Agent IA.']);
    expect(items().every(greyed)).toBe(true);
  });

  it('sends to the project’s settings when the project chose the agent that is not installed', async () => {
    projects.list = [{ id: 7, name: 'Phare', agent: { search: tier(), summary: tier(), quick: tier('opencode') } } as never];
    mocks.detectAgents.mockResolvedValue([{ id: 'opencode', name: 'OpenCode', installed: false }]);
    await open({ project_id: 7 });
    expect(lines()).toEqual(['OpenCode n’est pas installé : choisissez un autre agent IA dans les réglages du projet.']);
  });

  async function reopen() {
    press('Escape');
    trigger().click();
    await settle();
  }

  it('looks for the agents once, however many times the menu is opened', async () => {
    await open();
    await reopen();
    await reopen();
    expect(mocks.detectAgents).toHaveBeenCalledTimes(1);
  });

  it('looks again while the agent is not installed, so that installing it clears the message', async () => {
    mocks.detectAgents.mockResolvedValue([{ id: 'claude-code', name: 'Claude Code', installed: false }]);
    await open();
    mocks.detectAgents.mockResolvedValue([{ id: 'claude-code', name: 'Claude Code', installed: true }]);
    await reopen();
    expect(mocks.detectAgents).toHaveBeenCalledTimes(2);
    expect(greyed(fixItem())).toBe(false);
    await reopen();
    expect(mocks.detectAgents).toHaveBeenCalledTimes(2);
  });

  it('looks again when the note’s agent changed', async () => {
    const both = [{ id: 'claude-code', name: 'Claude Code', installed: true }, { id: 'codex', name: 'Codex', installed: true }];
    mocks.detectAgents.mockResolvedValue(both);
    await open();
    mocks.getSettings.mockResolvedValue(settings('codex'));
    await reopen();
    await reopen();
    expect(mocks.detectAgents).toHaveBeenCalledTimes(2);
  });

  it('says once that there is nothing to read in an empty note', async () => {
    await open({ body: '  ' });
    expect(trigger().disabled).toBe(false);
    expect(lines()).toEqual(['Écrivez du texte pour utiliser ces actions.']);
    expect(items().every(greyed)).toBe(true);
  });

  it('names the agent of the note’s project, and follows while open', async () => {
    projects.list = [{ id: 7, name: 'Phare', agent: { search: tier(), summary: tier(), quick: tier('codex') } } as never];
    mocks.detectAgents.mockResolvedValue([]);
    await open({ project_id: 7 });
    expect(lines()).toEqual(['Lu par Codex, votre agent IA : le texte quitte cet ordinateur.']);
    projects.list = [{ id: 7, name: 'Phare', confidential: true } as never];
    flushSync();
    expect(lines()[1]).toContain('confidentielle');
    expect(greyed(fixItem())).toBe(true);
  });

  it('is used with the keyboard only, greyed entries included', async () => {
    await open({ confidential: true });
    press('ArrowDown');
    expect(document.activeElement).toBe(fixItem());
    press('End');
    expect(document.activeElement).toBe(items().at(-1));
    press('Home');
    expect(document.activeElement).toBe(rewriteItem());
    press('Escape');
    expect($('[data-memo-ai-menu]')).toBeNull();
    expect(document.activeElement).toBe(trigger());
    trigger().click();
    await settle();
    press('Tab');
    expect($('[data-memo-ai-menu]')).toBeNull();
  });

  it('closes on a click outside', async () => {
    await open();
    document.body.click();
    flushSync();
    expect($('[data-memo-ai-menu]')).toBeNull();
  });

  it('shows which request runs, and is then not usable', async () => {
    await open();
    rewriteItem().click();
    await settle();
    expect(mocks.rewriteMemo).toHaveBeenCalledWith(31);
    expect(trigger().disabled).toBe(true);
    expect(trigger().textContent!.trim()).toBe('Reformulation…');
  });
});
