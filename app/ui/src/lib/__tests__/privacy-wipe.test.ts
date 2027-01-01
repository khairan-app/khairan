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
/** What the core does: it says that its data is gone, then the command answers, with an error when something else stays there. */
const core = vi.hoisted(() => ({ erases: true, refusal: '' }));
const mocks = vi.hoisted(() => ({
  deleteAllData: vi.fn(async () => {
    if (core.erases) heard.get('steno://data-deleted')?.();
    if (core.refusal) throw core.refusal;
    return null;
  }),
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
  // As the main window does, whatever screen it shows.
  stop = initDataDeleted();
});
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  stop();
  document.body.innerHTML = '';
  toasts.list = [];
  Object.assign(core, { erases: true, refusal: '' });
  mocks.deleteAllData.mockClear();
  confirm.mockClear();
});
function wipe() {
  component = mount(PrivacySection, { target: document.body, props: { settings: defaultSettings() } });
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
