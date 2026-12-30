// « Dicter ici » (#1085): which systems offer its shortcut, and those that Windows cannot use.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { setLang } from '../i18n.svelte';
import { offeredShortcuts, unusableHere } from '../shortcuts';

const system = vi.hoisted(() => ({ platform: 'macos' as 'macos' | 'linux' | 'windows' }));
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get platform() { return system.platform; },
  get isMac() { return system.platform === 'macos'; },
  get isLinux() { return system.platform === 'linux'; },
  get isWindows() { return system.platform === 'windows'; },
}));

afterEach(() => setLang('fr'));

it.each([['macos', true], ['windows', true], ['linux', false]] as const)('on %s, « Dicter ici » is offered: %s', (platform, offered) => {
  system.platform = platform;
  expect(offeredShortcuts().some((s) => s.id === 'dictate_here')).toBe(offered);
  // The others are everywhere.
  expect(offeredShortcuts().filter((s) => s.id !== 'dictate_here')).toHaveLength(7);
});

describe('Alt twice and Win twice on Windows', () => {
  // Pressed alone, each opens a menu, of the app in front or of Windows: the text would go there.
  it.each([
    ['Alt+Alt', /Alt.*menu.*Ctrl/], ['alt+alt', /Alt.*menu.*Ctrl/], ['Option+Option', /Alt.*menu.*Ctrl/],
    ['Super+Super', /Win.*(Démarrer|Start).*Ctrl/], ['Cmd+Cmd', /Win.*(Démarrer|Start).*Ctrl/],
  ])('are not for « Dicter ici »: %s', (text, why) => {
    system.platform = 'windows';
    expect(unusableHere('dictate_here', text)).toMatch(why);
    setLang('en');
    expect(unusableHere('dictate_here', text)).toMatch(why);
    expect(unusableHere('dictate_here', text)).not.toMatch(/Choisissez/);
  });

  it.each(['Ctrl+Ctrl', 'Shift+Shift', 'Super+Shift+H', 'Super+H', 'Ctrl+Alt+H', 'Alt+H', '', 'F5'])('leaves "%s" to the other rules', (text) => {
    system.platform = 'windows';
    expect(unusableHere('dictate_here', text)).toBeNull();
  });

  it('stay for the shortcuts that write nothing, and on a Mac', () => {
    for (const twice of ['Alt+Alt', 'Super+Super']) {
      system.platform = 'windows';
      expect(unusableHere('aside', twice)).toBeNull();
      expect(unusableHere('dictate', twice)).toBeNull();
      system.platform = 'macos';
      expect(unusableHere('dictate_here', twice)).toBeNull();
    }
  });
});
