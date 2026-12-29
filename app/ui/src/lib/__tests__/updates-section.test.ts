import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import UpdatesSection from '../../routes/settings/UpdatesSection.svelte';
import { setLang } from '../i18n.svelte';
import { defaultSettings } from '../mock-data';
import type { UpdateStatus } from '../types';
import { updates } from '../updates.svelte';

// Settings → Updates: what is said to someone who builds Khairan is not said to everyone.

vi.mock('../api', () => ({
  api: { getUpdateStatus: () => new Promise(() => {}) },
  onEvent: () => () => {},
}));

const STATUS: UpdateStatus = {
  current: '2.1.0', latest: '2.1.0', available: false, url: null, notes: null, published_at: null, checked_at: null,
  state: 'idle', message: null, source_dir: null, can_install: true, prebuilt_fallback: false, log_path: null,
};
let section: ReturnType<typeof mount>;
const target = document.body.appendChild(document.createElement('div'));

function intro(lang: 'fr' | 'en', sourceDir: string | null) {
  setLang(lang);
  updates.status = { ...STATUS, source_dir: sourceDir };
  flushSync();
  return target.querySelector('.intro')!.textContent!.replace(/\s+/g, ' ').trim();
}

beforeEach(() => {
  section = mount(UpdatesSection, { target, props: { settings: defaultSettings() } });
});
afterEach(async () => {
  await unmount(section);
  updates.status = null;
  setLang('fr');
});

describe('the introduction', () => {
  it('speaks of no source to someone who installed a package', () => {
    expect(intro('fr', null)).toBe('Khairan vérifie sur GitHub si une nouvelle version est publiée (aucune donnée n’est envoyée). Il vérifie son origine avant de l’installer. Vos données ne sont pas touchées.');
    expect(intro('en', null)).toBe('Khairan checks GitHub for new releases (no data is sent). It checks where a release comes from before installing it. Your data is not touched.');
  });

  it('gives the command to someone who built it', () => {
    expect(intro('fr', '/Users/camille/dev/khairan')).toContain('Compilé sur cet ordinateur, il se met à jour depuis vos sources : il récupère la version, puis lance make install. Vos données');
    expect(intro('en', '/Users/camille/dev/khairan')).toContain('Built on this computer, it updates from your sources: it fetches the release, then runs make install. Your data');
  });
});
