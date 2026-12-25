// Note agent assist UI (#1101): actions of the « IA » menu disabled on confidential/local-only notes,
// raw-Markdown tracked changes with per-hunk accept/reject, tickable links and actions,
// and single-step CodeMirror Undo after applying.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
import { EditorView } from '@codemirror/view';
import { undo } from '@codemirror/commands';
import type { Memo } from '../types';
import { capabilities } from '../capabilities.svelte';
import { dialogs } from '../ui.svelte';
import MemoEditor from '../../routes/notes/MemoEditor.svelte';
import { ICON_PATHS } from '../components/Icon.svelte';

const mocks = vi.hoisted(() => ({
  getMemo: vi.fn(),
  updateMemo: vi.fn(),
  listMemoFiles: vi.fn(),
  dictationState: vi.fn(),
  assistMemo: vi.fn(),
  dismissMemoAssist: vi.fn(),
  handlers: new Map<string, Set<(p: unknown) => void>>(),
}));

vi.mock('../api', () => ({
  isTauri: false,
  isHttp: false,
  api: new Proxy(
    {},
    {
      get(_t, k) {
        if (k === 'getMemo') return mocks.getMemo;
        if (k === 'updateMemo') return mocks.updateMemo;
        if (k === 'listMemoFiles') return mocks.listMemoFiles;
        if (k === 'dictationState') return mocks.dictationState;
        if (k === 'assistMemo') return mocks.assistMemo;
        if (k === 'dismissMemoAssist') return mocks.dismissMemoAssist;
        if (k === 'resolveLinks') return vi.fn().mockResolvedValue([]);
        if (k === 'backlinks') return vi.fn().mockResolvedValue({ items: [], total: 0 });
        if (k === 'listProjects') return vi.fn().mockResolvedValue([]);
        if (k === 'listTags') return vi.fn().mockResolvedValue([]);
        return vi.fn().mockResolvedValue(null);
      },
    },
  ),
  onEvent: (name: string, cb: (p: unknown) => void) => {
    let set = mocks.handlers.get(name);
    if (!set) mocks.handlers.set(name, (set = new Set()));
    set.add(cb);
    return () => set!.delete(cb);
  },
}));

const AT = '2026-12-20T10:00:00+01:00';

function baseMemo(overrides: Partial<Memo> = {}): Memo {
  return {
    id: 21,
    title: 'Point Phare',
    body: 'Ligne **un** a revoir\nLigne deux stable\nLigne trois a preciser',
    project_id: null,
    confidential: false,
    source: 'typed',
    tags: [],
    created_at: AT,
    updated_at: AT,
    revision: 4,
    rewrite: null,
    rewrite_pending: false,
    assist: null,
    assist_pending: false,
    ...overrides,
  };
}

describe('MemoEditor remote agent assist (#1101)', () => {
  let target: HTMLElement;
  let component: Record<string, unknown> | undefined;

  beforeEach(() => {
    vi.useFakeTimers();
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.handlers.clear();
    mocks.getMemo.mockReset();
    mocks.updateMemo.mockReset().mockImplementation(async (_id: number, patch: { body?: string }) => ({
      ...baseMemo(),
      body: patch.body ?? baseMemo().body,
      revision: 5,
    }));
    mocks.listMemoFiles.mockReset().mockResolvedValue([]);
    mocks.dictationState.mockReset().mockResolvedValue({
      id: null,
      state: 'idle',
      memo_id: null,
      text: null,
      confidential: false,
      error: null,
      level: null,
    });
    mocks.assistMemo.mockReset();
    mocks.dismissMemoAssist.mockReset().mockResolvedValue(baseMemo());
    capabilities.local_only = false;
    capabilities.agent_features = true;
  });

  afterEach(async () => {
    if (component) await unmount(component);
    component = undefined;
    target.remove();
    dialogs.current = null;
    vi.useRealTimers();
  });

  async function settle() {
    for (let i = 0; i < 6; i++) {
      await vi.advanceTimersByTimeAsync(0);
      flushSync();
    }
    await tick();
  }

  function bodyView(): EditorView {
    const cm = target.querySelector<HTMLElement>('.cm-editor');
    expect(cm).not.toBeNull();
    const v = EditorView.findFromDOM(cm!);
    expect(v).not.toBeNull();
    return v!;
  }

  it('disables the assistant’s actions with a reason on confidential notes', async () => {
    mocks.getMemo.mockResolvedValue(baseMemo({ confidential: true }));
    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    target.querySelector<HTMLButtonElement>('[data-memo-ai-trigger]')!.click();
    await settle();
    const fix = target.querySelector<HTMLButtonElement>('[data-memo-assist-action="fix"]')!;
    expect(fix.getAttribute('aria-disabled')).toBe('true');
    expect(document.getElementById(fix.getAttribute('aria-describedby')!)!.textContent).toContain('confidentielle');
  });

  it('draws the running assistant with the agent icon, told apart from a rewrite without the labels (#1288)', async () => {
    const icon = (selector: string) => target.querySelector(`${selector} svg.icon path`)?.getAttribute('d');
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        assist_pending: true,
        assist: { action: 'clarify', selection: null, original: 'a', text: 'b', links: [], actions: [], base_revision: 4, agent: 'claude-code', created_at: AT },
      }),
    );
    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    const agent = ICON_PATHS.agent;
    expect(icon('[data-memo-ai-trigger]')).toBe(agent);
    expect(icon('[data-memo-assist-pending]')).toBe(agent);
    expect(icon('[data-memo-assist-panel] .assist-head')).toBe(agent);
    expect(target.textContent).not.toContain('✨');
  });

  it('names the agent of a proposal as the menu does', async () => {
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        assist: { action: 'shorten', selection: null, original: 'a', text: 'b', links: [], actions: [], base_revision: 4, agent: 'claude-code', created_at: AT },
      }),
    );
    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();
    const head = target.querySelector('[data-memo-assist-panel] .assist-head')!;
    expect(head.textContent).toContain('Claude Code');
    expect(head.textContent).not.toContain('claude-code');
  });

  it('shows raw Markdown tracked changes, lets the user accept/reject per hunk, and applies as one undoable edit', async () => {
    const original = baseMemo().body;
    const proposed = 'Ligne **un** à revoir.\nLigne deux stable\nLigne trois à préciser avec [Phare](steno:project/3).';
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        assist: {
          action: 'clarify',
          selection: null,
          original,
          text: proposed,
          links: [],
          actions: [],
          base_revision: 4,
          agent: 'claude-code',
          created_at: AT,
        },
      }),
    );

    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    const panel = target.querySelector('[data-memo-assist-panel]')!;
    expect(panel).not.toBeNull();
    // Raw Markdown syntax (`**` and `steno:` reference) is shown verbatim in the diff.
    expect(panel.textContent).toContain('**un**');
    expect(panel.textContent).toContain('[Phare](steno:project/3)');

    // Reject the first change hunk, keep the second change hunk accepted.
    const hunks = panel.querySelectorAll<HTMLElement>('[data-assist-hunk]');
    expect(hunks).toHaveLength(2);
    hunks[0].querySelector<HTMLButtonElement>('[data-assist-hunk-reject]')!.click();
    await settle();

    panel.querySelector<HTMLButtonElement>('[data-assist-apply]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe(
      'Ligne **un** a revoir\nLigne deux stable\nLigne trois à préciser avec [Phare](steno:project/3).',
    );
    expect(mocks.dismissMemoAssist).toHaveBeenCalledWith(21);
    expect(target.querySelector('[data-memo-assist-panel]')).toBeNull();

    // One Undo step reverts the whole applied assist.
    undo(bodyView());
    expect(bodyView().state.doc.toString()).toBe(original);
  });

  it('inserts only ticked link suggestions as one undoable edit', async () => {
    const body = 'On avance sur Projet Phare avec Claire Moreau.';
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        body,
        assist: {
          action: 'link',
          selection: null,
          original: body,
          text: null,
          links: [
            { quote: 'Projet Phare', kind: 'project', target: '7', title: 'Projet Phare' },
            { quote: 'Claire Moreau', kind: 'person', target: 'claire moreau', title: 'Claire Moreau' },
          ],
          actions: [],
          base_revision: 4,
          agent: 'claude-code',
          created_at: AT,
        },
      }),
    );

    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    const panel = target.querySelector('[data-memo-assist-panel]')!;
    const secondCheck = panel.querySelector<HTMLInputElement>('[data-assist-link-check="1"]')!;
    secondCheck.click();
    await settle();

    panel.querySelector<HTMLButtonElement>('[data-assist-apply]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe('On avance sur [Projet Phare](steno:project/7) avec Claire Moreau.');
    expect(mocks.dismissMemoAssist).toHaveBeenCalledWith(21);
    undo(bodyView());
    expect(bodyView().state.doc.toString()).toBe(body);
  });

  it('inserts only ticked extracted actions as one undoable edit', async () => {
    const body = 'Décisions prises ce matin.';
    mocks.getMemo.mockResolvedValue(
      baseMemo({
        body,
        assist: {
          action: 'extract_actions',
          selection: null,
          original: body,
          text: null,
          links: [],
          actions: [
            { text: 'Envoyer le devis', owner: 'Claire', due: '2026-12-22' },
            { text: 'Relire le contrat', owner: null, due: null },
          ],
          base_revision: 4,
          agent: 'claude-code',
          created_at: AT,
        },
      }),
    );

    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    const panel = target.querySelector('[data-memo-assist-panel]')!;
    panel.querySelector<HTMLInputElement>('[data-assist-action-check="0"]')!.click();
    await settle();

    panel.querySelector<HTMLButtonElement>('[data-assist-apply]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe('Décisions prises ce matin.\n\n- [ ] Relire le contrat\n');
    expect(mocks.dismissMemoAssist).toHaveBeenCalledWith(21);
    undo(bodyView());
    expect(bodyView().state.doc.toString()).toBe(body);
  });

  it('changes the selected occurrence of a passage that appears twice, not the first one', async () => {
    const body = 'À faire. Relire le devis.\nÀ faire. Envoyer le devis.';
    mocks.getMemo.mockResolvedValue(baseMemo({ body }));
    const proposal = {
      action: 'clarify' as const,
      selection: 'À faire.',
      original: 'À faire.',
      text: 'Reste à faire :',
      links: [],
      actions: [],
      base_revision: 4,
      agent: 'claude-code',
      created_at: AT,
    };
    mocks.assistMemo.mockResolvedValue(baseMemo({ body, assist: proposal }));

    component = mount(MemoEditor, { target, props: { id: 21 } });
    await settle();

    // The second « À faire. », with a space before it in the selection (the core trims it).
    const at = body.lastIndexOf('À faire.');
    bodyView().dispatch({ selection: { anchor: at - 1, head: at + 'À faire.'.length } });
    flushSync();
    target.querySelector<HTMLButtonElement>('[data-memo-ai-trigger]')!.click();
    await settle();
    target.querySelector<HTMLButtonElement>('[data-memo-assist-action="clarify"]')!.click();
    await settle();
    expect(mocks.assistMemo).toHaveBeenCalledWith(21, 'clarify', expect.objectContaining({ selection: '\nÀ faire.' }));

    target.querySelector('[data-memo-assist-panel]')!.querySelector<HTMLButtonElement>('[data-assist-apply]')!.click();
    await settle();

    expect(bodyView().state.doc.toString()).toBe('À faire. Relire le devis.\nReste à faire : Envoyer le devis.');
  });
});
