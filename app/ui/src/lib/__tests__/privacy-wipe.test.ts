import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { consentReminder, dismissConsent } from '../consentReminder.svelte';
import { initDataDeleted } from '../dataDeleted';
import { homeDraft, homeDraftTyped, flushHomeDraft } from '../homeDraft.svelte';
import { dismissBanner } from '../liveBanners';
import { defaultSettings } from '../mock-data';
import { markOpened, opened } from '../opened.svelte';
import { hiddenSummaries, hideSummaries } from '../summaryMissing';
import { toasts } from '../ui.svelte';
import PrivacySection from '../../routes/settings/PrivacySection.svelte';

// Settings → Privacy → "Tout supprimer" also takes what the pages keep by themselves: the texts being typed, and the meetings
// remembered here and there (#427, #1292), whose ids hold the date and the title of meetings that are gone.

const heard = vi.hoisted(() => new Map<string, () => void>());
/**
 * What the app does: the core says that its data is gone, then the command answers, with an error when something else stays there.
 * On Windows, the engine of the pages erases in between the whole of what they keep. Served to a browser, its events may be lost.
 */
const does = { erases: true, told: true, refusal: '', engine: false };
const core = vi.hoisted(() => ({}) as typeof does);
const people = vi.hoisted(() => ({ names: [] as string[] }));
const mocks = vi.hoisted(() => ({
  deleteAllData: vi.fn(async () => {
    if (core.erases) people.names = [];
    if (core.erases && core.told) heard.get('steno://data-deleted')?.();
    if (core.engine) localStorage.clear();
    if (core.refusal) throw core.refusal;
    return null;
  }),
  listRememberedVoices: vi.fn(async () => people.names.map((name, id) => ({ id, name }))),
  deviceSyncStatus: vi.fn(async () => ({ devices: [] as unknown[] })),
}));
const confirm = vi.hoisted(() => vi.fn(async (_: { message: string }) => true));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: (name: string, cb: () => void) => {
    heard.set(name, cb);
    return () => heard.delete(name);
  },
  onResync: () => () => {},
  openExternal: () => {},
}));
vi.mock('../ui.svelte', async (orig) => ({ ...(await orig<typeof import('../ui.svelte')>()), confirmDialog: confirm }));

let component: ReturnType<typeof mount> | undefined;
let stop = () => {};
beforeEach(() => {
  localStorage.clear();
  opened.ids = [];
  consentReminder.dismissed = null;
  homeDraft.text = '';
  Object.assign(core, does);
  people.names = [];
  // As the main window does, whatever screen it shows.
  stop = initDataDeleted();
});
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  stop();
  document.body.innerHTML = '';
  toasts.list = [];
  mocks.deleteAllData.mockClear();
  mocks.listRememberedVoices.mockClear();
  confirm.mockClear();
});
async function wipe() {
  component = mount(PrivacySection, { target: document.body, props: { settings: defaultSettings() } });
  for (const name of people.names) await vi.waitFor(() => expect(document.body.textContent).toContain(name));
  flushSync();
  [...document.querySelectorAll('button')].find((b) => b.textContent?.includes('Tout supprimer'))?.click();
  return vi.waitFor(() => expect(mocks.deleteAllData).toHaveBeenCalled());
}

const MEETING = '2026-11-27-1630-entretien-annuel';
const typed = 'Chiffre sensible';
/** Everything that the pages may keep of the user's data. */
function use() {
  markOpened(MEETING);
  hideSummaries([MEETING]);
  dismissConsent(MEETING);
  dismissBanner('project', MEETING);
  homeDraft.text = typed;
  homeDraftTyped();
  flushHomeDraft();
  // The quick capture window may not exist (never opened, or destroyed once left hidden).
  localStorage.setItem('khairan.capture.draft', JSON.stringify({ text: typed, confidential: true, projectId: null }));
}
const kept = () => Object.keys(localStorage).filter((k) => /entretien-annuel|Chiffre sensible/.test(localStorage.getItem(k) ?? ''));

describe('Delete all data', () => {
  it('forgets what the pages keep', async () => {
    use();
    expect(kept()).toHaveLength(5);
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain('Toutes les données ont été supprimées.'));
    expect(kept()).toEqual([]);
    expect([opened.ids, [...hiddenSummaries()], consentReminder.dismissed, homeDraft.text]).toEqual([[], [], null, '']);
  });

  it('forgets it too when something else stays there, and says what', async () => {
    use();
    core.refusal = 'Vos données sont supprimées, sauf les adresses des pages ouvertes.';
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain(core.refusal));
    expect(kept()).toEqual([]);
  });

  it.each([
    ['has erased the whole of it', { engine: true }],
    ['says that something stays there', { engine: true, refusal: 'Vos données sont supprimées, sauf les adresses des pages ouvertes.' }],
    ['leaves it to the pages', {}],
  ])('keeps how the user likes their screens when the engine of the pages %s', async (_, engine) => {
    use();
    const choices = { 'steno.language': 'en', 'khairan.notes.sort': 'title' };
    for (const [key, choice] of Object.entries(choices)) localStorage.setItem(key, choice);
    Object.assign(core, engine);
    await wipe();
    await vi.waitFor(() => expect(toasts.list).toHaveLength(1));
    expect({ ...localStorage }).toEqual(choices);
  });

  it('keeps it too when the engine erases once the app no longer waits for it', async () => {
    use();
    const choices = { 'steno.theme': 'dark', 'khairan.notes.sort': 'title' };
    for (const [key, choice] of Object.entries(choices)) localStorage.setItem(key, choice);
    core.refusal = 'Vos données sont supprimées, sauf les adresses des pages ouvertes.';
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain(core.refusal));
    localStorage.clear();
    // What the engine tells the pages then.
    window.dispatchEvent(new StorageEvent('storage', { key: null }));
    expect({ ...localStorage }).toEqual(choices);
  });

  it('forgets it although the event of the deletion was lost', async () => {
    use();
    core.told = false;
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain('Toutes les données ont été supprimées.'));
    expect(kept()).toEqual([]);
    expect(homeDraft.text).toBe('');
  });

  it.each([
    ['no longer shows the voices that are gone when something else stays there', true, false],
    ['still shows them when nothing was deleted', false, true],
  ])('%s', async (_, erases, shown) => {
    people.names = ['Alma Vernier'];
    Object.assign(core, { erases, refusal: 'Un fichier est tenu par un autre programme.' });
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain(core.refusal));
    await vi.waitFor(() => expect(mocks.listRememberedVoices).toHaveBeenCalledTimes(2));
    await vi.waitFor(() => expect(document.body.textContent?.includes('Alma Vernier')).toBe(shown));
  });

  it('keeps it when nothing was deleted', async () => {
    use();
    Object.assign(core, { erases: false, refusal: 'Arrêtez l’écoute avant de tout supprimer.' });
    await wipe();
    await vi.waitFor(() => expect(toasts.list.map((x) => x.text)).toContain(core.refusal));
    expect(kept()).toHaveLength(5);
  });

  it('says that the other devices keep theirs, when there are some', async () => {
    const theirs = 'Vos autres appareils gardent leurs données';
    await wipe();
    expect(confirm.mock.calls[0][0].message).not.toContain(theirs);
    unmount(component!);
    component = undefined;
    mocks.deleteAllData.mockClear();
    mocks.deviceSyncStatus.mockResolvedValueOnce({ devices: [{}] });
    await wipe();
    expect(confirm.mock.calls[2][0].message).toContain(theirs);
    unmount(component!);
    component = undefined;
    mocks.deleteAllData.mockClear();
    // Its state cannot be read: the data can be deleted all the same.
    mocks.deviceSyncStatus.mockRejectedValueOnce(new Error('…'));
    await wipe();
  });
});
