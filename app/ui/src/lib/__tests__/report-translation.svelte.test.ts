import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingDetail, ReportTranslations } from '../types';
import ReportTab from '../../routes/meeting/ReportTab.svelte';
import { plainText, reportHtml } from '../exporting';

// A meeting's summary in another language (#1028): asked from the tab, shown beside the original,
// read-only, and exported as shown.

const mocks = vi.hoisted(() => ({
  translateReport: vi.fn(),
  reportTranslation: vi.fn(),
  cancelReportTranslation: vi.fn(),
  deleteReportTranslation: vi.fn(),
  exportMeeting: vi.fn(),
  confirm: vi.fn(),
  copyText: vi.fn(),
  readOnly: vi.fn(),
}));
vi.mock('../readOnly', () => ({ isReadOnly: mocks.readOnly }));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  api: new Proxy({}, {
    get: (_, k: string) =>
      k in mocks ? mocks[k as keyof typeof mocks]
      : k === 'getMeetingContext' ? async () => ({ meeting_id: 'synthetic-nova', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null })
      : async () => [],
  }),
  onEvent: () => () => {},
}));
vi.mock('../ui.svelte', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../ui.svelte')>()),
  confirmDialog: mocks.confirm,
  copyText: mocks.copyText,
}));

const MD = '# Revue Nova\n\n## En bref\nLe planning est à revoir.\n\n## Actions\n- [ ] **Marie** — Relire le devis\n';
const EN = '# Nova review\n\n## Summary <!-- En bref -->\nThe schedule needs another look.\n\n## Actions\n- [ ] **Marie** — Review the quote\n';

function detail(translations: Partial<ReportTranslations> = {}): MeetingDetail {
  return {
    meeting: {
      id: 'synthetic-nova', title: 'Revue Nova', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
      ended_at: '2026-11-24T10:45:00+01:00', status: 'done', confidential: false, agent_provider: null,
      correlation: 'on_demand', call_app: null, project_id: null,
    },
    speakers: [], notes: [], requests: [], refs: [], decisions: [], drafts: [],
    actions: [{ id: 1, meeting_id: 'synthetic-nova', owner: 'Marie', text: 'Relire le devis', due: null, status: 'open' }],
    report: { meeting_id: 'synthetic-nova', markdown: MD, generated_at: '2026-11-24T10:50:00+01:00', provider: null, model: null, correlated: false, edited: false, version: 1 },
    report_versions: [{ version: 1, generated_at: '2026-11-24T10:50:00+01:00', correlated: false, edited: false }],
    translations: { source_language: 'fr', list: [], ...translations },
  };
}
const english = { language: 'en', agent: 'claude-code', created_at: '2026-11-24T11:00:00+01:00', outdated: false };

async function settle() {
  for (let i = 0; i < 8; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const button = (name: RegExp) =>
  [...document.querySelectorAll('button')].find((b) => name.test((b.textContent ?? '').trim())) as HTMLButtonElement | undefined;
const menuItems = () => [...document.querySelectorAll('[role="menuitem"]')].map((el) => el.textContent!.replace(/\s+/g, ' ').trim());
const article = () => document.querySelector('article.report') as HTMLElement;

describe('ReportTab: translation of the summary', () => {
  let target: HTMLElement;
  let app: ReturnType<typeof mount> | null = null;
  let props: { detail: MeetingDetail; reload: () => Promise<void> };

  async function show(d: MeetingDetail) {
    const state = $state({ detail: d, reload: async () => {} });
    props = state;
    app = mount(ReportTab, { target, props: state });
    await settle();
  }

  beforeEach(() => {
    target = document.createElement('div');
    document.body.appendChild(target);
    for (const m of Object.values(mocks)) m.mockReset();
    mocks.reportTranslation.mockResolvedValue(EN);
    mocks.confirm.mockResolvedValue(true);
    mocks.copyText.mockResolvedValue(true);
    mocks.exportMeeting.mockResolvedValue('# x');
  });
  afterEach(async () => {
    if (app) await unmount(app);
    app = null;
    target.remove();
  });

  it('offers every language but the summary’s own, and asks for the one picked', async () => {
    mocks.translateReport.mockResolvedValue(null);
    await show(detail());
    button(/^Traduire…$/)!.click();
    await settle();
    expect(menuItems()).toEqual(['Anglais', 'Espagnol', 'Allemand', 'Italien', 'Portugais', 'Néerlandais']);
    button(/^Anglais$/)!.click();
    await settle();
    expect(mocks.translateReport).toHaveBeenCalledWith('synthetic-nova', 'en');
    // No switch before a translation exists.
    expect(document.querySelector('.seg-ctl')).toBeNull();
  });

  it('opens on the original, then shows the translation read-only and back', async () => {
    await show(detail({ list: [english] }));
    expect(article().textContent).toContain('Le planning est à revoir.');
    expect(button(/^Original$/)!.getAttribute('aria-pressed')).toBe('true');
    expect(mocks.reportTranslation).not.toHaveBeenCalled();

    button(/^Anglais$/)!.click();
    await settle();
    expect(mocks.reportTranslation).toHaveBeenCalledWith('synthetic-nova', 'en');
    expect(article().textContent).toContain('The schedule needs another look.');
    expect(article().textContent).toContain('Review the quote');
    expect(article().textContent).not.toContain('Relire le devis');
    expect(article().getAttribute('lang')).toBe('en');
    // Nothing to tick nor to edit in a translation, and it says so.
    expect(article().querySelector('input.tick')).toBeNull();
    expect(button(/^Modifier$/)).toBeUndefined();
    expect(target.textContent).toContain('Lecture seule');
    expect(target.textContent).toContain('Traduction par Claude Code');

    button(/^Original$/)!.click();
    await settle();
    expect(article().textContent).toContain('Le planning est à revoir.');
    expect(button(/^Modifier$/)).toBeDefined();
  });

  it('copies and saves what is shown, the menu naming the language', async () => {
    await show(detail({ list: [english] }));
    button(/^Anglais$/)!.click();
    await settle();
    const exportButton = document.querySelector<HTMLButtonElement>('[aria-label="Exporter"]')!;
    exportButton.click();
    await settle();
    expect(menuItems().filter((i) => i.includes('Anglais'))).toHaveLength(5);
    button(/^Copier le markdown/)!.click();
    await settle();
    expect(mocks.copyText).toHaveBeenCalledWith(EN);

    URL.createObjectURL = () => 'blob:x';
    URL.revokeObjectURL = () => {};
    exportButton.click();
    await settle();
    button(/^Enregistrer en Markdown…/)!.click();
    await settle();
    expect(mocks.exportMeeting).toHaveBeenLastCalledWith('synthetic-nova', 'markdown', 'en');
    // The transcript is not translated.
    exportButton.click();
    await settle();
    button(/^Transcription en texte…/)!.click();
    await settle();
    expect(mocks.exportMeeting).toHaveBeenLastCalledWith('synthetic-nova', 'txt', undefined);
  });

  it('marks a translation of an earlier text and translates it again', async () => {
    mocks.translateReport.mockResolvedValue(null);
    await show(detail({ list: [{ ...english, outdated: true }] }));
    button(/^Anglais$/)!.click();
    await settle();
    expect(target.textContent).toContain('Traduction d’une version précédente');
    button(/^Traduire à nouveau$/)!.click();
    await settle();
    expect(mocks.translateReport).toHaveBeenCalledWith('synthetic-nova', 'en');
  });

  it('says it is being written, with « Annuler », the original staying readable', async () => {
    mocks.cancelReportTranslation.mockResolvedValue(null);
    await show(detail({ job: { language: 'de' } }));
    expect(target.textContent).toContain('Traduction en cours : Allemand.');
    expect(article().textContent).toContain('Le planning est à revoir.');
    expect(button(/^Traduire…$/)!.disabled).toBe(true);
    button(/^Annuler$/)!.click();
    await settle();
    expect(mocks.cancelReportTranslation).toHaveBeenCalledWith('synthetic-nova');
  });

  it('says why a translation failed, and why none can be asked', async () => {
    await show(detail({ job: { language: 'de', error: 'jeton expiré' }, unavailable: 'installez un modèle local' }));
    expect(target.textContent).toContain('La traduction a échoué : Allemand.');
    expect(target.textContent).toContain('Jeton expiré');
    expect(button(/^Traduire…$/)!.disabled).toBe(true);
    expect(target.querySelector('[role="tooltip"]')!.textContent).toBe('installez un modèle local');
  });

  it('shows the translated actions without the empty boxes of an older summary', async () => {
    await show(detail({ list: [english] }));
    button(/^Anglais$/)!.click();
    await settle();
    expect(article().textContent).toContain('Review the quote');
    // `.md-actions` draws an empty box before each item, which would read as « not done ».
    expect(article().querySelector('.md-actions')).toBeNull();
  });

  it('offers to try a failed translation again, or to close the failure', async () => {
    mocks.translateReport.mockResolvedValue(null);
    mocks.cancelReportTranslation.mockResolvedValue(null);
    await show(detail({ job: { language: 'de', error: 'la traduction a abîmé la mise en forme' } }));
    const alert = () => target.querySelector('[role="alert"]')!;
    expect(alert().textContent).toContain('La traduction a abîmé la mise en forme');
    button(/^Réessayer$/)!.click();
    await settle();
    expect(mocks.translateReport).toHaveBeenCalledWith('synthetic-nova', 'de');
    document.querySelector<HTMLButtonElement>('[aria-label="Fermer"]')!.click();
    await settle();
    expect(mocks.cancelReportTranslation).toHaveBeenCalledWith('synthetic-nova');
  });

  it('does not offer to try again when the summary cannot be translated any more', async () => {
    await show(detail({ job: { language: 'de', error: 'jeton expiré' }, unavailable: 'installez un modèle local' }));
    expect(button(/^Réessayer$/)).toBeUndefined();
    expect(document.querySelector('[aria-label="Fermer"]')).not.toBeNull();
  });

  it('shows a failure to a reader without any button', async () => {
    mocks.readOnly.mockReturnValue(true);
    await show(detail({ job: { language: 'de', error: 'jeton expiré' } }));
    expect(target.querySelector('[role="alert"]')!.textContent).toContain('Jeton expiré');
    expect(target.querySelector('[role="alert"] button')).toBeNull();
  });

  it('keeps the marks of the headings out of the copy, on screen and in print', async () => {
    const marked = '## In brief <!-- Summary -->\n- x\n## Links with the code and tools <!-- Links to code and tools -->\n- y\n';
    expect(plainText(marked)).toBe('In brief\n- x\nLinks with the code and tools\n- y\n');
    expect(reportHtml('t', 'd', marked)).not.toContain('<!--');
  });

  it('deletes the translation after a confirmation and goes back to the original', async () => {
    mocks.deleteReportTranslation.mockResolvedValue(null);
    await show(detail({ list: [english] }));
    button(/^Anglais$/)!.click();
    await settle();
    button(/^Supprimer la traduction$/)!.click();
    await settle();
    expect(mocks.confirm).toHaveBeenCalled();
    expect(mocks.deleteReportTranslation).toHaveBeenCalledWith('synthetic-nova', 'en');
    props.detail = detail();
    await settle();
    expect(article().textContent).toContain('Le planning est à revoir.');
    expect(document.querySelector('.seg-ctl')).toBeNull();
  });
});
