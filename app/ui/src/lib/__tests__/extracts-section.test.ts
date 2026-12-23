// The « Extraits » section of the meeting document: the extracts and the suggested ones (#1030),
// which the user keeps or dismisses (nothing saved before), and no section when there is neither.
// Invented data only.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Extract, ExtractSuggestion, Meeting, MeetingDetail, Segment } from '../types';
import { closeContextMenu, contextMenu } from '../contextMenu.svelte';
import { extractMenu } from '../extracts';
import { toasts } from '../ui.svelte';
import ExtractsSection from '../../routes/meeting/ExtractsSection.svelte';

const meeting: Meeting = {
  id: 'atelier-lutins', title: 'Atelier des lutins', title_source: 'user',
  started_at: '2026-11-24T10:00:00Z', ended_at: '2026-11-24T10:30:00Z', status: 'done', confidential: false,
  agent_provider: null, correlation: 'off', call_app: null, project_id: null,
};
const seg = (id: number, t0: number, text: string): Segment => ({
  id, meeting_id: meeting.id, seq: id, ts: meeting.started_at, t0, t1: t0 + 3, channel: 'them', speaker: 'Eux-1',
  text, private: false, is_echo: false, request_id: null, original_text: null,
});
const segments = [seg(1, 5, 'Bonjour à tous.'), seg(2, 70, 'La forge est prête.'), seg(3, 130, 'On livre les parapluies lundi.')];
const suggestion = (id: number, title: string, s: Segment): ExtractSuggestion => ({
  id, meeting_id: meeting.id, title, t0: s.t0, t1: s.t1,
  sentences: [{ segment_id: s.id, ts: s.ts, t0: s.t0, t1: s.t1, speaker: s.speaker, display_name: null, text: s.text }],
});

const backend = vi.hoisted(() => ({
  suggestions: [] as ExtractSuggestion[],
  extracts: [] as Extract[],
  kept: [] as number[],
  dismissed: [] as number[],
}));
vi.mock('../api', () => ({
  isHttp: false,
  isTauri: false,
  api: {
    listExtracts: async () => backend.extracts,
    listExtractSuggestions: async () => backend.suggestions,
    keepExtractSuggestion: async (id: number) => {
      const x = backend.suggestions.find((y) => y.id === id)!;
      backend.kept.push(id);
      backend.suggestions = backend.suggestions.filter((y) => y.id !== id);
      const e: Extract = {
        id: 9, meeting_id: meeting.id, meeting_title: meeting.title, meeting_started_at: meeting.started_at, project_id: null,
        t0: x.t0, t1: x.t1, title: x.title, created_at: meeting.started_at, updated_at: meeting.started_at, sentences: x.sentences,
      };
      backend.extracts = [e];
      return e;
    },
    dismissExtractSuggestion: async (id: number) => {
      backend.dismissed.push(id);
      backend.suggestions = backend.suggestions.filter((y) => y.id !== id);
      return null;
    },
  },
  onEvent: () => () => {},
  onResync: () => () => {},
}));

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  backend.suggestions = [suggestion(4, 'Livrer lundi', segments[2]), suggestion(5, 'Préparer la forge', segments[1])];
  backend.extracts = [];
  backend.kept = [];
  backend.dismissed = [];
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target?.remove();
  toasts.list = [];
});

async function settle() {
  flushSync();
  for (let i = 0; i < 6; i++) await tick();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}

async function open() {
  target = document.createElement('div');
  document.body.appendChild(target);
  const detail: MeetingDetail = { meeting, speakers: [], requests: [], report: null, report_versions: [], refs: [],
    notes: [], actions: [], decisions: [], drafts: [] };
  component = mount(ExtractsSection, { target, props: { detail } });
  await settle();
}

const button = (text: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === text);

describe('the Extraits section', () => {
  it('keeps or dismisses a suggestion only when asked', async () => {
    await open();
    expect(target.querySelector('section#extracts h2')?.textContent).toBe('Extraits');
    expect(target.textContent).toContain('Extraits suggérés');
    expect(target.querySelectorAll('li.suggestion')).toHaveLength(2);
    expect(backend.kept).toEqual([]);

    target.querySelector<HTMLButtonElement>('li[data-suggestion="4"] button.primary')!.click();
    await settle();
    expect(backend.kept).toEqual([4]);
    expect(toasts.list.map((t) => t.text)).toContain('Extrait enregistré : Livrer lundi');
    expect(target.querySelectorAll('li.suggestion')).toHaveLength(1);
    expect(target.querySelectorAll('li.extract')).toHaveLength(1);

    button('Écarter')!.click();
    await settle();
    expect(backend.dismissed).toEqual([5]);
    expect(target.textContent).not.toContain('Extraits suggérés');
    expect(backend.kept, 'dismissing saves nothing').toEqual([4]);
    expect(target.querySelectorAll('li.extract')).toHaveLength(1);
  });

  it('a suggestion links to its first sentence in the transcript', async () => {
    await open();
    expect(target.querySelector('li[data-suggestion="4"] a.sugg-open')?.getAttribute('href')).toBe('#/meetings/atelier-lutins?tab=transcript&segment=3');
  });

  it('is left out when there is nothing to show', async () => {
    backend.suggestions = [];
    await open();
    expect(target.querySelector('section')).toBeNull();
    expect(target.textContent).toBe('');
  });

  it('right-click on an extract’s title opens its « … » entries; its sentences keep the system menu', async () => {
    const e: Extract = {
      id: 9, meeting_id: meeting.id, meeting_title: meeting.title, meeting_started_at: meeting.started_at, project_id: null,
      t0: 70, t1: 73, title: 'Préparer la forge', created_at: meeting.started_at, updated_at: meeting.started_at,
      sentences: suggestion(5, 'Préparer la forge', segments[1]).sentences,
    };
    backend.extracts = [e];
    await open();
    const rightClick = (selector: string) => {
      const ev = new MouseEvent('contextmenu', { clientX: 30, clientY: 30, bubbles: true, cancelable: true });
      target.querySelector(`[data-extract="9"] ${selector}`)!.dispatchEvent(ev);
      return ev.defaultPrevented;
    };
    expect(rightClick('blockquote p')).toBe(false);
    expect(contextMenu.current).toBeNull();
    expect(rightClick('a.title')).toBe(true);
    expect(contextMenu.current!.items.map((i) => i.label)).toEqual(extractMenu(e, () => {}, meeting).map((i) => i.label));
    closeContextMenu();
  });
});
