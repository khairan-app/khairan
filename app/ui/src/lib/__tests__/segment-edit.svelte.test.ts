import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Meeting, MeetingDetail, Segment, Settings } from '../types';
import { toasts } from '../ui.svelte';
import TranscriptTab from '../../routes/meeting/TranscriptTab.svelte';

// Correcting a sentence by hand on the meeting page (issue #1025). Made-up data only.
const ended: Meeting = {
  id: 'synthetic-meeting', title: 'Synthetic meeting', title_source: 'user',
  started_at: '2026-01-01T00:00:00Z', ended_at: '2026-01-01T00:30:00Z', status: 'done', confidential: false,
  agent_provider: null, correlation: 'off', call_app: null, project_id: null,
};
const segment: Segment = {
  id: 7, meeting_id: ended.id, seq: 1, ts: ended.started_at, t0: 20, t1: 22,
  channel: 'them', speaker: 'Eux-1', text: 'Le devis de Brindyl arrive vendredi.', private: false,
  is_echo: false, request_id: null, original_text: null,
};

const backend = vi.hoisted(() => ({
  transcript: [] as Segment[],
  edits: [] as [number, string | null][],
  vocabulary: [] as string[],
  saved: [] as string[][],
  handlers: new Map<string, (p: unknown) => void>(),
}));
vi.mock('../api', () => ({
  api: {
    getTranscript: async () => backend.transcript.map((s) => ({ ...s })),
    listExtracts: async () => [],
    editSegment: async (id: number, text: string | null) => {
      backend.edits.push([id, text]);
      const s = backend.transcript.find((x) => x.id === id)!;
      const original = s.original_text ?? s.text;
      const next = text === null || text === original ? { ...s, text: original, original_text: null } : { ...s, text, original_text: original };
      backend.transcript = backend.transcript.map((x) => (x.id === id ? next : x));
      return next;
    },
    getSettings: async () => ({ audio: { vocabulary: [...backend.vocabulary] } }) as unknown as Settings,
    saveSettings: async (s: Settings) => {
      backend.saved.push(s.audio.vocabulary);
      backend.vocabulary = s.audio.vocabulary;
      return s;
    },
  },
  onEvent: (name: string, fn: (p: unknown) => void) => {
    backend.handlers.set(name, fn);
    return () => backend.handlers.delete(name);
  },
  onResync: () => () => {},
}));

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  vi.stubGlobal('matchMedia', () => ({ matches: true, addEventListener: () => {}, removeEventListener: () => {} }));
  backend.transcript = [{ ...segment }];
  backend.edits = [];
  backend.vocabulary = [];
  backend.saved = [];
  toasts.list.length = 0;
});
afterEach(async () => {
  if (component) await unmount(component);
  component = undefined;
  target?.remove();
  vi.unstubAllGlobals();
});

async function settle() {
  flushSync();
  for (let i = 0; i < 6; i++) await tick();
}

async function open(meeting: Meeting = ended) {
  target = document.createElement('div');
  document.body.appendChild(target);
  const detail: MeetingDetail = $state({ meeting, speakers: [], requests: [], report: null, report_versions: [], refs: [],
    notes: [], actions: [], decisions: [], drafts: [] });
  component = mount(TranscriptTab, { target, props: { detail } });
  await settle();
  expect(target.querySelector(`[data-segment="${segment.id}"]`)).not.toBeNull();
}

async function correct(text: string, key = 'Enter'): Promise<void> {
  target.querySelector<HTMLButtonElement>(`[data-fix="${segment.id}"]`)!.click();
  await settle();
  const field = target.querySelector<HTMLTextAreaElement>('textarea.fix-input');
  expect(field).not.toBeNull();
  expect(document.activeElement).toBe(field);
  field!.value = text;
  field!.dispatchEvent(new Event('input', { bubbles: true }));
  field!.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  await settle();
}

describe('correcting a sentence by hand', () => {
  it('saves the new text, marks the sentence corrected and offers the new word for the vocabulary', async () => {
    await open();
    await correct('Le devis de Brindille arrive vendredi.');
    expect(backend.edits).toEqual([[segment.id, 'Le devis de Brindille arrive vendredi.']]);
    expect(target.textContent).toContain('Le devis de Brindille arrive vendredi.');
    expect(target.querySelector('.edited')?.getAttribute('title')).toBe('Texte transcrit : « Le devis de Brindyl arrive vendredi. »');
    // Focus back on the sentence's correct button.
    expect(document.activeElement).toBe(target.querySelector(`[data-fix="${segment.id}"]`));

    const offer = toasts.list.find((x) => x.action);
    expect(offer?.action?.label).toBe('Ajouter « Brindille » au vocabulaire');
    offer!.action!.run();
    await settle();
    expect(backend.saved).toEqual([['Brindille']]);
  });

  it('restores the transcribed text', async () => {
    backend.transcript = [{ ...segment, text: 'Le devis de Brindille arrive vendredi.', original_text: segment.text }];
    await open();
    target.querySelector<HTMLButtonElement>('button.restore')!.click();
    await settle();
    expect(backend.edits).toEqual([[segment.id, null]]);
    expect(target.querySelector('.edited')).toBeNull();
    expect(target.textContent).toContain(segment.text);
  });

  it('Escape leaves the sentence as it was', async () => {
    await open();
    await correct('Autre chose.', 'Escape');
    expect(backend.edits).toEqual([]);
    expect(target.querySelector('textarea.fix-input')).toBeNull();
    expect(target.textContent).toContain(segment.text);
  });

  it('is not offered while the meeting is being listened to', async () => {
    backend.transcript = [{ ...segment, text: 'Le devis de Brindille arrive vendredi.', original_text: segment.text }];
    target = document.createElement('div');
    document.body.appendChild(target);
    const detail: MeetingDetail = $state({ meeting: { ...ended, status: 'live', ended_at: null }, speakers: [], requests: [], report: null,
      report_versions: [], refs: [], notes: [], actions: [], decisions: [], drafts: [] });
    component = mount(TranscriptTab, { target, props: { detail } });
    await settle();
    expect(target.querySelector('[data-fix]')).toBeNull();
    expect(target.querySelector('button.restore')).toBeNull();
    expect(target.querySelector('.edited')).not.toBeNull();
  });
});

describe('sentences changed on another of the user’s devices', () => {
  const elsewhere = async (meeting_id: string, ...transcript: Segment[]) => {
    backend.transcript = transcript;
    backend.handlers.get('steno://transcript')!({ meeting_id });
    await settle();
  };
  const corrected = { ...segment, text: 'Le devis de Brindille arrive vendredi.', original_text: segment.text };

  it('shows them, and only those of this meeting', async () => {
    await open();
    await elsewhere('another', corrected);
    expect(target.textContent).toContain(segment.text);
    await elsewhere(ended.id, corrected, { ...segment, id: 8, seq: 2, t0: 24, t1: 26, text: 'On relit lundi.' });
    expect(target.textContent).toContain('Le devis de Brindille arrive vendredi.');
    expect(target.textContent).toContain('On relit lundi.');
    expect(target.querySelector('.edited')).not.toBeNull();
    await elsewhere(ended.id, corrected);
    expect(target.textContent).not.toContain('On relit lundi.');
  });

  it('leaves the correction being typed', async () => {
    await open();
    target.querySelector<HTMLButtonElement>(`[data-fix="${segment.id}"]`)!.click();
    await settle();
    const field = target.querySelector<HTMLTextAreaElement>('textarea.fix-input')!;
    field.value = 'Le devis de Brindille arrive jeudi.';
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await elsewhere(ended.id, corrected);
    expect(target.querySelector('textarea.fix-input')).toBe(field);
    expect(document.activeElement).toBe(field);
    expect(field.value).toBe('Le devis de Brindille arrive jeudi.');
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    await settle();
    expect(backend.edits).toEqual([[segment.id, 'Le devis de Brindille arrive jeudi.']]);
  });
});
