// #1320: `settingsIndex.ts` describes every setting, for the search of Settings and ⌘K. Each section
// is opened, on each system, with every switch that shows more controls turned on: the test fails
// when a control on screen is not in the list, or when an entry of the list leads nowhere.
//
// A new setting: add an entry to `settingsIndex.ts`. A new section: its entries, nothing here.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { setLang, t } from '../i18n.svelte';
import { navigate } from '../router.svelte';
import { SETTINGS_SECTIONS } from '../sections';
import { locate, searchSettings, settingName, settingPlace, settingsHere, type Setting } from '../settingsIndex';
import SettingsScreen from '../../routes/Settings.svelte';

const system = vi.hoisted(() => {
  // Read once by the fake backend: the app installed from the .dmg offers its `khairan` command.
  window.history.replaceState(null, '', '/?bundledCli');
  return { platform: 'macos' as 'macos' | 'linux' | 'windows' };
});
vi.mock('../platform', async (orig) => ({
  ...(await orig<typeof import('../platform')>()),
  get platform() { return system.platform; },
  get isMac() { return system.platform === 'macos'; },
  get isLinux() { return system.platform === 'linux'; },
  get isWindows() { return system.platform === 'windows'; },
  get modKey() { return system.platform === 'macos' ? '⌘' : 'Ctrl+'; },
}));

/** Everything that holds a value. A set of radio buttons is one. */
const VALUES = 'input:not([type="hidden"]):not([type="file"]):not([type="radio"]), select, textarea:not([readonly]), [role="radiogroup"]';
const ACTIONS = 'button, a[href], summary';

beforeAll(async () => {
  Element.prototype.scrollIntoView = () => {};
  // Everything that only shows once something else is on.
  const s = await api.getSettings();
  s.agent.provider = 'custom';
  s.agent.custom_command = 'agent-demo --print';
  s.agent.quota_backup = 'codex';
  s.voice.strict = true;
  s.voice.feedback = 'system';
  s.privacy.auto_export_dir = '/home/demo/export';
  s.privacy.auto_export_vault = true;
  s.privacy.transcript_retention_days = 90;
  s.audio.shortcuts.dictate_here = 'Alt+Alt';
  await api.saveSettings(s);
});

const skillStatus = api.stenoSkillStatus.bind(api);
let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  document.body.innerHTML = '';
  setLang('fr');
});

async function settle() {
  for (let i = 0; i < 5; i++) {
    await new Promise((r) => setTimeout(r, 30));
    flushSync();
  }
  await tick();
}

/** The section as the screen shows it, once loaded. */
async function open(section: string): Promise<HTMLElement> {
  // The connectors listed are those of the chosen agent: none for a custom command.
  const s = await api.getSettings();
  s.agent.provider = section === 'connectors' ? 'claude-code' : 'custom';
  await api.saveSettings(s);
  // As the core: only macOS offers to link the `khairan` command.
  vi.spyOn(api, 'stenoSkillStatus').mockImplementation(async () => ({ ...(await skillStatus()), offer_cli_link: system.platform === 'macos' }));
  navigate(`/settings?section=${section}`);
  target = document.createElement('div');
  document.body.appendChild(target);
  component = mount(SettingsScreen, { target });
  await settle();
  await vi.waitFor(() => expect(target.querySelector('.skel')).toBeNull());
  await settle();
  return target.querySelector<HTMLElement>('[data-section-content]')!;
}

const name = (el: Element) =>
  (el.getAttribute('aria-label') || (el as HTMLInputElement).labels?.[0]?.textContent || el.textContent || el.outerHTML).replace(/\s+/g, ' ').trim().slice(0, 80);

/** All the text a person can read or be told on screen. */
const said = (root: Element) =>
  [root.textContent ?? '', ...[...root.querySelectorAll('[aria-label], [title], [placeholder]')].flatMap((el) => ['aria-label', 'title', 'placeholder'].map((a) => el.getAttribute(a) ?? ''))]
    .join(' ')
    .replace(/\s+/g, ' ');

/** The controls of the section that the list does not hold. */
function missing(root: HTMLElement, entries: Setting[]): string[] {
  const units = [...root.querySelectorAll(VALUES)];
  // Radio buttons outside a group of radio buttons count once per name.
  for (const radio of root.querySelectorAll<HTMLInputElement>('input[type="radio"]')) {
    if (!radio.closest('[role="radiogroup"]') && !units.some((u) => (u as HTMLInputElement).name === radio.name)) units.push(radio);
  }
  const found = entries.map((e) => ({ entry: e, at: locate(root, e) }));
  const listed = (unit: Element) =>
    found.some(({ entry, at }) =>
      at.some((el) => el === unit || (el.contains(unit) && (entry.group || units.filter((u) => el.contains(u)).length === 1))),
    );
  // A button is listed with the setting around it.
  const actions = [...root.querySelectorAll(ACTIONS)].filter((a) => !units.some((u) => u.contains(a)) && !a.closest('[data-advanced] > summary'));
  const unlisted = actions.filter((a) => !found.some(({ at }) => at.some((el) => el.contains(a))));
  return [...units.filter((u) => !listed(u)), ...unlisted].map(name);
}

for (const platform of ['macos', 'linux', 'windows'] as const) {
  describe(`the list of settings (${platform})`, () => {
    for (const section of SETTINGS_SECTIONS) {
      it(`« ${section.id} »: every control is listed and every entry leads somewhere`, async () => {
        system.platform = platform;
        const root = await open(section.id);
        const entries = settingsHere().filter((e) => e.section === section.id);
        expect(entries.length).toBeGreaterThan(0);

        expect(missing(root, entries), 'controls missing from settingsIndex.ts').toEqual([]);
        expect(entries.filter((e) => !locate(root, e).length).map((e) => e.id), 'entries that lead nowhere').toEqual([]);

        // « Avancé » is said of what is folded, and only of it.
        const folded = (e: Setting) => !!locate(root, e)[0]?.closest('[data-advanced]');
        expect(entries.filter((e) => folded(e) !== !!e.advanced).map((e) => e.id), '`advanced` does not match the screen').toEqual([]);

        // The place of a result is given in full: the row, else the group heading, it sits under.
        const squash = (x?: string | null) => (x ?? '').replace(/\s+/g, ' ').trim();
        const titleAbove = (e: Setting) => {
          const el = locate(root, e)[0];
          const row = squash(el.closest('.field')?.querySelector('.field-label > :first-child')?.textContent);
          const headings = [...root.querySelectorAll('h2, h3')].filter((h) => h === el || el.compareDocumentPosition(h) & Node.DOCUMENT_POSITION_PRECEDING);
          // A folded setting follows the last heading without belonging to it.
          // A whole block that bears its own title sits under no other.
          const own = squash(root.querySelector(`#${el.getAttribute('aria-labelledby') || 'none'}`)?.textContent);
          const title = own || row || (e.advanced ? '' : squash(headings.at(-1)?.textContent));
          return title === settingName(e) ? '' : title;
        };
        const unplaced = entries.filter((e) => titleAbove(e) && squash(e.under && t(e.under)) !== titleAbove(e)).map((e) => `${e.id}: ${titleAbove(e)}`);
        expect(unplaced, '`under` is not the title the setting sits under').toEqual([]);

        // Never a second wording: each name and description is what the screen says.
        // A list, or a whole card, may bear the section's title.
        // The Linux title of the permissions section: `sections.ts` picks it once, when loaded.
        const text = `${target.querySelector('h1')!.textContent} ${platform === 'linux' ? t('Son et raccourcis') : ''} ${said(root)}`;
        const elsewhere = entries.flatMap((e) => [e.name, ...(e.desc ?? []), ...(e.under ? [e.under] : [])]).filter((key) => !text.includes(t(key)));
        expect(elsewhere, 'texts that are not on screen').toEqual([]);
      });
    }
  });
}

it('every entry has an id of its own, and falls back on an entry of its section', () => {
  system.platform = 'macos';
  const all = settingsHere();
  const ids = all.map((e) => `${e.section}/${e.id}`);
  expect(new Set(all.map((e) => e.id)).size, ids.join(' ')).toBe(all.length);
  for (const e of all.filter((x) => x.or)) expect(all.find((x) => x.id === e.or)?.section, e.id).toBe(e.section);
});

const ids = (found: Setting[]) => found.map((s) => s.id);

it('a place in full: the section, « Avancé » when folded, then the title on screen', () => {
  system.platform = 'macos';
  const place = (id: string) => settingPlace(settingsHere().find((s) => s.id === id)!);
  expect(place('tier-summary')).toBe('Agent IA › Modèles et réflexion');
  expect(place('shortcut-new_note')).toBe('Audio & transcription › Raccourcis globaux');
  expect(place('prefixes')).toBe('Voix › Mode strict');
  expect(place('export-wikilinks')).toBe('Confidentialité › Export automatique');
  expect(place('max-parallel')).toBe('Agent IA › Avancé › Limites');
  expect(place('name')).toBe('Profil');
});

it('in ⌘K, a setting is found by its name or its other words, not by its description or section', () => {
  system.platform = 'macos';
  // « réunion » is in many descriptions, « audio » in the name of a section.
  for (const query of ['réunion', 'note', 'audio']) {
    const short = searchSettings(query, { short: true });
    expect(short.length, query).toBeLessThan(searchSettings(query).length);
    for (const s of short) expect(`${settingName(s)} ${s.words ? t(s.words) : ''}`.toLowerCase(), s.id).toContain(query);
  }
  expect(ids(searchSettings('sombre', { short: true }))).toContain('appearance');
  expect(ids(searchSettings('silence', { short: true }))).toContain('silence');
});
