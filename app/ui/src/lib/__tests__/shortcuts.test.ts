import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import type { Settings } from '../types';
import { createMockBackend } from '../mock';
import { setLang, t } from '../i18n.svelte';
import { checkShortcut, onSidecar, SHORTCUT_IDS, shortcutTakenBy, SHORTCUT_REFUSAL } from '../shortcuts';

type Case = { text: string; kind?: string; canonical?: string; error?: boolean };
const cases: Case[] = JSON.parse(readFileSync(join(__dirname, '../../../../../fixtures/shortcuts/rules.json'), 'utf8'));

afterEach(() => setLang('fr'));

describe('the quick note shortcut is named for what it does (#1296)', () => {
  // It opens the menu bar panel's request field: what is typed there is sent to the agent.
  it('is named "Demande rapide", "Quick request" in English', () => {
    const label = SHORTCUT_IDS.find((s) => s.id === 'quick_note')!.label;
    expect(label).toBe('Demande rapide');
    setLang('en');
    expect(t(label)).toBe('Quick request');
  });
});

describe('shortcut rules', () => {
  it('rules match the shared fixture', () => {
    expect(cases.length).toBeGreaterThan(20);
    for (const c of cases) {
      const got = checkShortcut(c.text);
      if (c.error) expect(got, c.text).toEqual({ error: true });
      else expect(got, c.text).toEqual({ kind: c.kind, canonical: c.canonical });
    }
  });

  it('only a double press goes to the sidecar', () => {
    expect(onSidecar('Alt+Alt')).toBe(true);
    expect(onSidecar('Ctrl+Alt+Space')).toBe(false);
    expect(onSidecar('')).toBe(false);
    expect(onSidecar('F5')).toBe(false);
  });

  it('finds the shortcut that already holds a value', () => {
    const all = { toggle: 'Ctrl+Alt+S', aside: 'Alt+Alt', quick_note: '', mark: 'Ctrl+Alt+M', dictate: 'Ctrl+Alt+D', dictate_here: 'Cmd+Cmd', new_note: 'Ctrl+Alt+J', capture: 'Ctrl+Alt+C' };
    expect(shortcutTakenBy('alt+ctrl+s', 'mark', all)).toBe('toggle');
    expect(shortcutTakenBy('Alt+Alt', 'toggle', all)).toBe('aside');
    expect(shortcutTakenBy('Alt+Alt', 'aside', all)).toBeNull();
    expect(shortcutTakenBy('', 'mark', all)).toBeNull();
    expect(shortcutTakenBy('ctrl+alt+d', 'mark', all)).toBe('dictate');
    expect(shortcutTakenBy('Cmd+Cmd', 'mark', all)).toBe('dictate_here');
  });
});

describe('the fake backend refuses shortcuts like the core', () => {
  const save = async (change: (s: Settings) => void) => {
    const backend = createMockBackend();
    const s = await backend.invoke<Settings>('get_settings');
    change(s);
    return backend.invoke<Settings>('save_settings', { settings: s });
  };

  it('refuses a changed invalid value', async () => {
    await expect(save((s) => (s.audio.shortcuts.mark = 'F5'))).rejects.toBe(SHORTCUT_REFUSAL);
  });

  it('refuses a value another shortcut holds', async () => {
    await expect(save((s) => (s.audio.shortcuts.mark = 'alt+ctrl+s'))).rejects.toBe('Ce raccourci est déjà utilisé par « Démarrer / arrêter l’écoute »');
    await expect(save((s) => (s.audio.shortcuts.toggle = 'Ctrl+Alt+M'))).rejects.toBe('Ce raccourci est déjà utilisé par « Marquer ce moment »');
    // Both changed: the earlier one is named.
    await expect(
      save((s) => {
        s.audio.shortcuts.toggle = 'Ctrl+K';
        s.audio.shortcuts.mark = 'ctrl+k';
      }),
    ).rejects.toBe('Ce raccourci est déjà utilisé par « Démarrer / arrêter l’écoute »');
  });

  it('accepts a double press and the off value', async () => {
    const saved = await save((s) => {
      s.audio.shortcuts.aside = 'Alt+Alt';
      s.audio.shortcuts.mark = '';
    });
    expect(saved.audio.shortcuts.aside).toBe('Alt+Alt');
  });
});
