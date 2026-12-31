import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Settings } from '../types';
import { defaultSettings } from '../mock-data';
import { setLang } from '../i18n.svelte';
import { formatShortcut } from '../listening';
import { setShortcutPermissions } from '../prefs.svelte';
import VoiceSection from '../../routes/settings/VoiceSection.svelte';

// Settings → Voice, « Aparté »: the shortcut is named as everywhere else (« ⌃⌥ Espace », « Ctrl+Alt+Espace »).

vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => async () => (k === 'listAudioDevices' ? { inputs: [], outputs: [] } : null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: () => {},
}));

let target: HTMLElement | null = null;
let screen: ReturnType<typeof mount> | null = null;

afterEach(async () => {
  if (screen) await unmount(screen);
  screen = null;
  target?.remove();
  target = null;
  setShortcutPermissions(null);
  setLang('fr');
});

/** What the row says, and the key it names. */
async function aside(lang: 'fr' | 'en', shortcut: string): Promise<{ said: string; key: string | undefined }> {
  setLang(lang);
  const settings: Settings = defaultSettings();
  settings.audio.shortcuts.aside = shortcut;
  target = document.createElement('div');
  document.body.appendChild(target);
  screen = mount(VoiceSection, { target, props: { settings, ensureSaved: async () => {} } });
  await tick();
  flushSync();
  const name = lang === 'fr' ? 'Coupez votre micro' : 'Mute your microphone';
  const said = [...target.querySelectorAll('p')].find((p) => p.textContent?.startsWith(name));
  return { said: said?.textContent ?? '', key: said?.querySelector('kbd')?.textContent ?? undefined };
}

describe('Voice settings: the shortcut of an aside', () => {
  it('is named in the language of the interface, as the other shortcuts are', async () => {
    const { key } = await aside('fr', 'Ctrl+Alt+Space');
    expect(key).toBe(formatShortcut('Ctrl+Alt+Space'));
    expect(key).toMatch(/Espace$/);
  });

  it('is named in English too', async () => {
    expect((await aside('en', 'Ctrl+Alt+Space')).key).toMatch(/Space$/);
  });

  it('gives way to the button of the Live screen when there is none, or when it does nothing', async () => {
    const none = await aside('fr', '');
    expect(none.key).toBeUndefined();
    expect(none.said).toContain('maintenez le bouton « Maintenir pour un aparté » de l’écran « En direct » en parlant');
    await unmount(screen!);
    screen = null;
    target?.remove();
    setShortcutPermissions({ session: 'wayland', global_shortcuts: false });
    expect((await aside('fr', 'Ctrl+Alt+Space')).key).toBeUndefined();
  });
});
