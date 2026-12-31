import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { version } from '../../../package.json';
import { formatKeymap } from '../editor/format';
import { setLang } from '../i18n.svelte';
import { defaultSettings } from '../mock-data';
import { SETTINGS_SECTIONS } from '../sections';
import { SHORTCUT_IDS } from '../shortcuts';
import type { DoctorItem, Settings } from '../types';
import HelpSection, { NOTE_FORMAT_KEYS, helpLinks } from '../../routes/settings/HelpSection.svelte';
import SettingsScreen from '../../routes/Settings.svelte';
import CommandPalette from '../components/CommandPalette.svelte';
import { navigate } from '../router.svelte';

// Settings → Help (#1326): documentation, shortcuts, installation check, report a problem.

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  getPermissions: vi.fn(),
  getUpdateStatus: vi.fn(),
  localModelStatus: vi.fn(),
  doctor: vi.fn(),
  openExternal: vi.fn(),
  // The palette searches the notes a moment after the last key: a page of notes, not a list.
  listMemoSummaries: async () => ({ memos: [], next: null, total: 0 }),
}));
const system = vi.hoisted(() => ({ platform: 'macos' as 'macos' | 'linux' | 'windows' | 'other' }));
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get platform() { return system.platform; },
  get isMac() { return system.platform === 'macos'; },
  get isLinux() { return system.platform === 'linux'; },
  get isWindows() { return system.platform === 'windows'; },
  get modKey() { return system.platform === 'macos' ? '⌘' : 'Ctrl+'; },
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(list|detect)/.test(k) ? [] : null)) }),
  onEvent: () => () => {},
  onResync: () => () => {},
  openExternal: mocks.openExternal,
}));

let target: HTMLElement;
let components: ReturnType<typeof mount>[] = [];
let settings: Settings;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}
async function render() {
  components.push(mount(HelpSection, { target, props: { settings } }));
  await settle();
}
const text = () => target.textContent!.replace(/\s+/g, ' ');
const button = (name: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)!;
const link = (name: string) => [...target.querySelectorAll('a')].find((a) => a.textContent?.trim() === name)!;
async function click(el: HTMLElement) {
  el.click();
  await settle();
}
/** What the row of a shortcut shows as keys. */
const keysOf = (label: string) =>
  [...target.querySelectorAll('[data-shortcut]')]
    .find((r) => r.querySelector('dt')!.textContent!.trim() === label)
    ?.querySelector('dd')!.textContent!.trim();

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  // jsdom has no scrolling and no modal dialogs.
  Element.prototype.scrollIntoView = () => {};
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  setLang('fr');
  system.platform = 'macos';
  settings = defaultSettings();
  mocks.getSettings.mockReset().mockImplementation(async () => structuredClone(settings));
  mocks.getPermissions.mockReset().mockResolvedValue({ session: 'x11', global_shortcuts: true, app_command: '/usr/bin/khairan-app' });
  mocks.getUpdateStatus.mockReset().mockResolvedValue({ current: version, source_dir: null });
  mocks.localModelStatus.mockReset().mockResolvedValue({ machine: { apple_silicon: true } });
  mocks.doctor.mockReset();
  mocks.openExternal.mockReset();
});

afterEach(async () => {
  for (const c of components) await unmount(c);
  components = [];
  target.remove();
  setLang('fr');
});

/** The anchor GitHub gives a heading: lower case, no punctuation, spaces as hyphens. */
const slug = (heading: string) => heading.trim().toLowerCase().replace(/[^\p{L}\p{N} _-]/gu, '').replace(/ /g, '-');
const repo = (path: string) => readFileSync(join(__dirname, '../../../../..', path), 'utf8');

describe('documentation links', () => {
  it('open the README and its FAQ in the interface language', async () => {
    await render();
    await click(link('Documentation'));
    await click(link('Questions fréquentes'));
    expect(mocks.openExternal.mock.calls).toEqual([
      ['https://github.com/khairan-app/khairan/blob/main/README.fr.md'],
      ['https://github.com/khairan-app/khairan/blob/main/README.fr.md#faq'],
    ]);
  });

  it('open the English README in English', async () => {
    setLang('en');
    await render();
    await click(link('Documentation'));
    await click(link('Frequently asked questions'));
    expect(mocks.openExternal.mock.calls).toEqual([
      ['https://github.com/khairan-app/khairan'],
      ['https://github.com/khairan-app/khairan#faq'],
    ]);
  });

  it.each([
    ['fr', 'README.fr.md'],
    ['en', 'README.md'],
  ] as const)('point to headings that exist (%s)', (lang, file) => {
    const anchors = [...repo(file).matchAll(/^#{1,6} (.+)$/gm)].map((m) => slug(m[1]));
    const links = helpLinks(lang);
    const wanted = Object.values(links).flatMap((url) => (url.includes('#') ? [url.split('#')[1]] : []));
    expect(wanted.length).toBeGreaterThan(0);
    for (const anchor of wanted) expect(anchors).toContain(anchor);
  });
});

describe('shortcuts', () => {
  it('shows the user’s own global shortcuts, and a link to change them', async () => {
    settings.audio.shortcuts.toggle = 'Ctrl+Alt+G';
    settings.audio.shortcuts.mark = '';
    await render();
    for (const s of SHORTCUT_IDS) expect(keysOf(s.label)).toBeTruthy();
    expect(keysOf('Démarrer / arrêter l’écoute')).toBe('⌃⌥G');
    expect(keysOf('Marquer ce moment')).toBe('Désactivé');
    expect(link('Modifier les raccourcis').getAttribute('href')).toBe('#/settings?section=audio');
  });

  it('lists the interface’s shortcuts with the Mac keys', async () => {
    await render();
    expect(keysOf('Palette de commandes')).toBe('⌘K');
    expect(keysOf('Aujourd’hui, Notes, Réunions, Projets, Décisions & actions, En direct, Réglages')).toBe('⌘1 – ⌘7');
    expect(keysOf('Nouvelle note (hors d’un champ de saisie)')).toBe('⌘N');
    expect(keysOf('Marquer ce moment (pendant l’écoute)')).toBe('⌘⇧M');
    expect(keysOf('Rechercher dans la note, remplacer')).toBe('⌘F, ⌥⌘F');
  });

  it('uses Ctrl labels on Windows', async () => {
    system.platform = 'windows';
    await render();
    expect(keysOf('Palette de commandes')).toBe('Ctrl+K');
    expect(keysOf('Démarrer / arrêter l’écoute')).toBe('Ctrl+Alt+S');
    expect(keysOf('Marquer ce moment (pendant l’écoute)')).toBe('Ctrl+Maj+M');
    expect(keysOf('Rechercher dans la note, remplacer')).toBe('Ctrl+F, Ctrl+H');
    expect(text()).not.toContain('⌘');
  });

  it('says on Linux what the app already says under Wayland', async () => {
    system.platform = 'linux';
    mocks.getPermissions.mockResolvedValue({ session: 'wayland', global_shortcuts: false, app_command: '/usr/bin/khairan-app' });
    await render();
    expect(text()).toContain('Session Wayland : les raccourcis globaux de Khairan ne fonctionnent pas.');
    expect(text()).toContain('/usr/bin/khairan-app --toggle');
  });

  it('lists every formatting shortcut of the note editor', () => {
    expect([...NOTE_FORMAT_KEYS].sort()).toEqual(formatKeymap.map((k) => k.key).sort());
  });

  it('leaves out the « / » search key when it is turned off', async () => {
    settings.profile.slash_search = false;
    await render();
    expect(keysOf('Recherche (hors d’un champ de saisie)')).toBeUndefined();
  });
});

describe('installation check', () => {
  const items: DoctorItem[] = [
    { name: 'Micro', status: 'ok', message: 'Autorisé.', fix: null },
    { name: 'Audio du système', status: 'warn', message: 'Pas encore demandé.', fix: 'Démarrez une réunion.' },
    { name: 'Accessibilité', status: 'error', message: 'Refusée.', fix: 'Réglages Système.' },
  ];
  const rows = () => [...target.querySelectorAll('[data-check]')].map((li) => li.textContent!.replace(/\s+/g, ' ').trim());

  it('runs only on the button, says so, then shows each line with its state in words', async () => {
    let done!: (v: DoctorItem[]) => void;
    mocks.doctor.mockImplementation(() => new Promise((r) => (done = r)));
    await render();
    expect(mocks.doctor).not.toHaveBeenCalled();
    await click(button('Vérifier l’installation'));
    expect(target.querySelector('[role="status"]')!.textContent).toContain('Vérification en cours…');
    expect(button('Vérifier l’installation').disabled).toBe(true);
    done(items);
    await settle();
    expect(rows()).toEqual([
      'OK Micro Autorisé.',
      'À vérifier Audio du système Pas encore demandé. À faire : Démarrez une réunion.',
      'Erreur Accessibilité Refusée. À faire : Réglages Système.',
    ]);
    expect(target.querySelector('[role="status"]')!.textContent!.trim()).toBe('Vérification terminée : 1 erreur, 1 point à vérifier.');
    expect(button('Vérifier l’installation').disabled).toBe(false);
  });

  it('says in English that all is well', async () => {
    setLang('en');
    mocks.doctor.mockResolvedValue([items[0]]);
    await render();
    await click(button('Check the installation'));
    expect(rows()).toEqual(['OK Micro Autorisé.']);
    expect(target.querySelector('[role="status"]')!.textContent!.trim()).toBe('Check complete: everything is fine.');
  });

  it('shows the error when the check fails', async () => {
    mocks.doctor.mockRejectedValue(new Error('cœur injoignable'));
    await render();
    await click(button('Vérifier l’installation'));
    expect(target.querySelector('[role="alert"]')!.textContent).toContain('cœur injoignable');
    expect(rows()).toEqual([]);
    expect(button('Vérifier l’installation').disabled).toBe(false);
  });
});

describe('report a problem', () => {
  const form = 'https://github.com/khairan-app/khairan/issues/new?template=bug_report.yml';
  const report = async (name = 'Signaler un problème') => {
    await render();
    await click(button(name));
    expect(mocks.openExternal).toHaveBeenCalledTimes(1);
    return mocks.openExternal.mock.calls[0][0] as string;
  };

  it('warns that the page is public before the button', async () => {
    await render();
    expect(text()).toContain('page publique');
    expect(text()).toContain('Khairan n’envoie rien de lui-même');
    expect(text()).toContain('aucun contenu d’une vraie réunion');
  });

  it('prefills only the version and the platform on a Mac, whatever the check found', async () => {
    mocks.doctor.mockResolvedValue([{ name: 'Modèles audio', status: 'error', message: '/tmp/x', fix: null }]);
    await render();
    await click(button('Vérifier l’installation'));
    await click(button('Signaler un problème'));
    expect(mocks.openExternal.mock.calls).toEqual([[`${form}&version=${version}&platform=macOS+%28Apple+Silicon%29`]]);
  });

  it('leaves the platform empty on an Intel Mac', async () => {
    mocks.localModelStatus.mockResolvedValue({ machine: { apple_silicon: false } });
    expect(await report()).toBe(`${form}&version=${version}`);
  });

  it('leaves the platform empty when the processor is not known', async () => {
    mocks.localModelStatus.mockRejectedValue(new Error('no'));
    expect(await report()).toBe(`${form}&version=${version}`);
  });

  it('tells the Linux package from a build from source', async () => {
    system.platform = 'linux';
    expect(await report()).toBe(`${form}&version=${version}&platform=Linux+%28Debian+or+Ubuntu%2C+.deb+package%29`);
  });

  it('says a build from source', async () => {
    system.platform = 'linux';
    mocks.getUpdateStatus.mockResolvedValue({ current: version, source_dir: '/tmp/sources' });
    expect(await report()).toBe(`${form}&version=${version}&platform=Linux+%28built+from+source%29`);
  });

  it('leaves the platform empty when it is not known', async () => {
    system.platform = 'linux';
    mocks.getUpdateStatus.mockRejectedValue(new Error('no'));
    expect(await report()).toBe(`${form}&version=${version}`);
  });

  it('says Windows, in English too', async () => {
    setLang('en');
    system.platform = 'windows';
    expect(await report('Report a problem')).toBe(`${form}&version=${version}&platform=Windows`);
  });

  // « Other » is what the app says on Windows up to version 2.1.1.
  it('uses field ids and platform options the bug form has', () => {
    const yml = repo('.github/ISSUE_TEMPLATE/bug_report.yml');
    for (const id of ['version', 'platform']) expect(yml).toContain(`id: ${id}\n`);
    for (const option of ['macOS (Apple Silicon)', 'Windows', 'Linux (Debian or Ubuntu, .deb package)', 'Linux (built from source)', 'Other'])
      expect(yml).toContain(`- ${option}\n`);
  });
});

describe('reaching the section', () => {
  it('is the last section of the settings, without a save button', async () => {
    expect(SETTINGS_SECTIONS.at(-1)).toMatchObject({ id: 'help', label: 'Aide' });
    navigate('/settings?section=help', { replace: true });
    components.push(mount(SettingsScreen, { target }));
    await settle();
    expect(target.querySelector('h1')!.textContent).toBe('Aide');
    expect(button('Vérifier l’installation')).toBeTruthy();
    expect(button('Enregistrer')).toBeUndefined();
  });

  it.each(['Aide', 'Raccourcis clavier', 'Vérifier l’installation', "Vérifier l'installation", 'Signaler un problème'])(
    'is found in the palette by « %s »',
    async (query) => {
      const palette = mount(CommandPalette, { target, props: { open: true } });
      components.push(palette);
      await settle();
      const field = target.querySelector<HTMLInputElement>('input[role="combobox"]')!;
      field.value = query;
      field.dispatchEvent(new Event('input', { bubbles: true }));
      await settle();
      const titles = [...target.querySelectorAll('[role="option"] .otitle')].map((e) => e.textContent!.trim());
      expect(titles).toContain('Réglages › Aide');
    },
  );
});

describe('the old words still find their screens (#1287)', () => {
  it.each([
    ['fr', 'corrélation', 'Réglages › Vérification du code'],
    ['fr', 'budget', 'Réglages › Vérification du code'],
    ['fr', 'cli', 'Réglages › Agent IA'],
    ['en', 'correlation', 'Settings › Check against the code'],
    ['en', 'budget', 'Settings › Check against the code'],
    ['en', 'cli', 'Settings › AI agent'],
  ] as const)('in the palette (%s): « %s »', async (lang, query, title) => {
    setLang(lang);
    const palette = mount(CommandPalette, { target, props: { open: true } });
    components.push(palette);
    await settle();
    const field = target.querySelector<HTMLInputElement>('input[role="combobox"]')!;
    field.value = query;
    field.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    expect([...target.querySelectorAll('[role="option"] .otitle')].map((e) => e.textContent!.trim())).toContain(title);
  });
});
