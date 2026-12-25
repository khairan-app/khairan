import { flushSync, mount, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import TranslationBar from '../../routes/meeting/TranslationBar.svelte';
import type { TranscriptTranslations } from '../types';

// The bar of a transcript's translation that failed (#1028).

vi.mock('../api', () => ({ isTauri: false, openExternal: async () => {}, api: {}, onEvent: () => () => {} }));

let app: ReturnType<typeof mount> | undefined;
afterEach(() => {
  if (app) void unmount(app);
  app = undefined;
  document.body.innerHTML = '';
});

function alertText(done: number): string {
  const transcript: TranscriptTranslations = {
    total: 478,
    list: done ? [{ language: 'en', done, agent: 'claude-code', created_at: '2026-11-24T11:00:00+01:00' }] : [],
    job: { language: 'en', error: 'la traduction reçue ne correspond pas aux phrases envoyées' },
  };
  app = mount(TranslationBar, {
    target: document.body,
    props: { meetingId: 'synthetic-nova', translation: { picked: null, shown: null, show: () => {} }, transcript, readOnly: false, reload: async () => {} },
  });
  flushSync();
  return document.querySelector('[role="alert"]')?.textContent ?? '';
}

describe('a failed translation of a transcript', () => {
  it('with nothing written, offers to try again and counts nothing', () => {
    const text = alertText(0);
    expect(text).toContain('Réessayer');
    expect(text).not.toContain('phrases sur');
  });

  it('with some sentences written, says how many and offers to go on', () => {
    const text = alertText(320);
    expect(text).toContain('320 phrases sur 478 traduites');
    expect(text).toContain('Continuer');
  });
});
