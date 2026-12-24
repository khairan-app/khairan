import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingContext, MeetingDetail } from '../types';
import ReportTab from '../../routes/meeting/ReportTab.svelte';

const mocks = vi.hoisted(() => ({
  getMeetingContext: vi.fn(),
  regenerateReport: vi.fn(),
  correlate: vi.fn(),
  editReport: vi.fn(),
  restoreReportVersion: vi.fn(),
  getReportVersion: vi.fn(),
  confirm: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  // Every other call answers an empty list: the tab only needs the ones above.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
}));
vi.mock('../ui.svelte', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../ui.svelte')>()),
  confirmDialog: mocks.confirm,
}));

const MD = '# Revue Nova\n\n## En bref\n- Planning à revoir\n';

function detail(): MeetingDetail {
  return {
    meeting: {
      id: 'synthetic-nova', title: 'Revue Nova', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
      ended_at: '2026-11-24T10:45:00+01:00', status: 'done', confidential: false, agent_provider: null,
      correlation: 'on_demand', call_app: null, project_id: null,
    },
    speakers: [], notes: [], requests: [], refs: [], decisions: [], actions: [], drafts: [],
    report: { meeting_id: 'synthetic-nova', markdown: MD, generated_at: '2026-11-24T10:50:00+01:00', provider: null, model: null, correlated: false, edited: false, version: 1 },
    report_versions: [{ version: 1, generated_at: '2026-11-24T10:50:00+01:00', correlated: false, edited: false }],
  };
}

function context(extra: Partial<MeetingContext> = {}): MeetingContext {
  return { meeting_id: 'synthetic-nova', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null, ...extra };
}

async function settle() {
  for (let i = 0; i < 6; i++) await tick();
  flushSync();
}

const button = (name: RegExp) =>
  [...document.querySelectorAll('button')].find((b) => name.test(b.textContent ?? '')) as HTMLButtonElement | undefined;

describe('ReportTab: summary and correlation in progress', () => {
  let target: HTMLElement;
  let app: ReturnType<typeof mount> | null = null;

  beforeEach(() => {
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.regenerateReport.mockResolvedValue(null);
    mocks.correlate.mockResolvedValue(null);
  });
  afterEach(() => {
    if (app) unmount(app);
    app = null;
    target.remove();
  });

  it('stops spinning and shows why when the regeneration fails', async () => {
    mocks.getMeetingContext.mockResolvedValue(context());
    // The meeting window reloads the detail on each core event: a new object each time.
    const props = $state({ detail: detail(), reload: async () => {} });
    app = mount(ReportTab, { target, props });
    await settle();

    mocks.getMeetingContext.mockResolvedValue(context({ in_progress: ['report'] }));
    button(/^Régénérer$/)!.click();
    await settle();
    expect(mocks.regenerateReport).toHaveBeenCalledWith('synthetic-nova');
    expect(button(/Régénération…/)?.disabled).toBe(true);
    expect(button(/^Vérifier avec le code/)?.disabled).toBe(true);
    // The current report stays readable (no fading, issue #285): the wait is said and announced.
    expect(target.querySelector('article.report[aria-busy="true"]')).not.toBeNull();
    expect(target.querySelector('article.report')?.classList.contains('stale')).toBe(false);
    expect(target.querySelector('[role="status"]')?.textContent).toContain('Nouvelle version du compte rendu en préparation.');

    // The agent fails: no new version, the core says the job failed and why.
    mocks.getMeetingContext.mockResolvedValue(context({ failure: { kind: 'report', error: 'Codex a échoué : jeton expiré' } }));
    props.detail = { ...detail(), meeting: { ...detail().meeting, status: 'error' } };
    await settle();
    expect(button(/Régénération…/)).toBeUndefined();
    expect(button(/^Régénérer$/)?.disabled).toBe(false);
    expect(target.querySelector('article.report[aria-busy="true"]')).toBeNull();
    expect(target.querySelector('[role="status"]')?.textContent?.trim()).toBe('');
    expect(target.textContent).toContain('La dernière régénération du compte rendu a échoué.');
    expect(target.textContent).toContain('Codex a échoué : jeton expiré');
  });

  it('shows a failed correlation and lets it start again', async () => {
    mocks.getMeetingContext.mockResolvedValue(context({ failure: { kind: 'correlate', error: 'dépôt illisible' } }));
    app = mount(ReportTab, { target, props: { detail: detail(), reload: async () => {} } });
    await settle();
    expect(target.textContent).toContain('La dernière vérification avec le code et les outils a échoué.');
    expect(target.textContent).toContain('dépôt illisible');
    expect(button(/^Vérifier avec le code$/)?.disabled).toBe(false);
  });

  it('keeps a running job in progress when the tab is opened again', async () => {
    // Coming back to the tab mounts it afresh: only the core knows the correlation still runs.
    mocks.getMeetingContext.mockResolvedValue(context({ in_progress: ['correlate'] }));
    app = mount(ReportTab, { target, props: { detail: detail(), reload: async () => {} } });
    await settle();
    expect(button(/^Vérification…$/)?.disabled).toBe(true);
    expect(button(/^Régénérer$/)?.disabled).toBe(true);
    expect(target.querySelector('article.report[aria-busy="true"]')).not.toBeNull();
    expect(target.querySelector('[role="status"]')?.textContent).toContain('Vérification avec le code et les outils en cours : une nouvelle version du compte rendu arrive.');
  });

  it('shows the summary failure where the summary would be', async () => {
    mocks.getMeetingContext.mockResolvedValue(context({ failure: { kind: 'report', error: 'Codex introuvable' } }));
    const d = { ...detail(), report: null, report_versions: [], meeting: { ...detail().meeting, status: 'error' as const } };
    app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
    await settle();
    expect(target.textContent).toContain('Le compte rendu n’a pas pu être rédigé');
    expect(target.textContent).toContain('Codex introuvable');
    expect(button(/Réessayer/)?.disabled).toBe(false);
  });
});

describe('ReportTab: summary edited by hand', () => {
  let target: HTMLElement;
  let app: ReturnType<typeof mount> | null = null;

  const V1 = { meeting_id: 'synthetic-nova', markdown: MD, generated_at: '2026-11-24T10:50:00+01:00', provider: 'claude-code', model: null, correlated: false, edited: false, version: 1 };
  const EDITED = MD.replace('Planning à revoir', 'Planning validé');

  beforeEach(() => {
    target = document.createElement('div');
    document.body.appendChild(target);
    mocks.getMeetingContext.mockResolvedValue(context());
    mocks.regenerateReport.mockReset().mockResolvedValue(null);
    mocks.editReport.mockReset();
    mocks.restoreReportVersion.mockReset();
    mocks.getReportVersion.mockReset();
    mocks.confirm.mockReset();
  });
  afterEach(() => {
    if (app) unmount(app);
    app = null;
    target.remove();
  });

  it('saves the text as a new version, which the page then says was edited by hand', async () => {
    const props = $state({ detail: detail(), reload: async () => {} });
    props.reload = async () => {
      props.detail = {
        ...detail(),
        report: { ...V1, markdown: EDITED, generated_at: '2026-11-24T11:05:00+01:00', edited: true, version: 2 },
        report_versions: [
          { version: 2, generated_at: '2026-11-24T11:05:00+01:00', correlated: false, edited: true },
          { version: 1, generated_at: '2026-11-24T10:50:00+01:00', correlated: false, edited: false },
        ],
      };
    };
    app = mount(ReportTab, { target, props });
    await settle();

    button(/^Modifier$/)!.click();
    await settle();
    // The context editor above the report has a textarea too: the editor is found by its id.
    const area = target.querySelector('#rp-edit') as HTMLTextAreaElement;
    expect(area.value).toBe(MD);
    area.value = EDITED;
    area.dispatchEvent(new Event('input', { bubbles: true }));
    mocks.editReport.mockResolvedValue({ ...V1, markdown: EDITED, version: 2, edited: true });
    button(/Enregistrer la modification/)!.click();
    await settle();

    expect(mocks.editReport).toHaveBeenCalledWith('synthetic-nova', EDITED);
    expect(target.querySelector('#rp-edit')).toBeNull();
    expect(target.querySelector('.gen')?.textContent).toContain('Modifié à la main à');
    expect(target.textContent).toContain('Planning validé');
  });

  it('asks before saving over a version written while editing, and keeps the draft if refused', async () => {
    const props = $state({ detail: detail(), reload: async () => {} });
    app = mount(ReportTab, { target, props });
    await settle();

    button(/^Modifier$/)!.click();
    await settle();
    const area = target.querySelector('#rp-edit') as HTMLTextAreaElement;
    area.value = EDITED;
    area.dispatchEvent(new Event('input', { bubbles: true }));
    // A regeneration started elsewhere ends while the editor is open.
    props.detail = { ...detail(), report: { ...V1, version: 2, generated_at: '2026-11-24T11:00:00+01:00' } };
    await settle();

    mocks.confirm.mockResolvedValue(false);
    button(/Enregistrer la modification/)!.click();
    await settle();
    expect(mocks.confirm).toHaveBeenCalledOnce();
    expect(mocks.editReport).not.toHaveBeenCalled();
    expect((target.querySelector('#rp-edit') as HTMLTextAreaElement).value).toBe(EDITED);

    area.value = '   ';
    area.dispatchEvent(new Event('input', { bubbles: true }));
    await settle();
    expect(button(/Enregistrer la modification/)!.disabled).toBe(true);
  });

  it('asks before a regeneration would replace the hand edits, and does nothing if refused', async () => {
    const d = { ...detail(), report: { ...V1, edited: true }, report_versions: [{ version: 1, generated_at: V1.generated_at, correlated: false, edited: true }] };
    app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
    await settle();

    mocks.confirm.mockResolvedValue(false);
    button(/^Régénérer$/)!.click();
    await settle();
    expect(mocks.confirm).toHaveBeenCalledWith(expect.objectContaining({ title: 'Régénérer et remplacer vos modifications ?' }));
    expect(mocks.regenerateReport).not.toHaveBeenCalled();

    mocks.confirm.mockResolvedValue(true);
    button(/^Régénérer$/)!.click();
    await settle();
    expect(mocks.regenerateReport).toHaveBeenCalledWith('synthetic-nova');
  });

  it('restores an older version as the current one, and offers no edit on it', async () => {
    const v2 = { ...V1, markdown: EDITED, generated_at: '2026-11-24T11:05:00+01:00', edited: true, version: 2 };
    mocks.getReportVersion.mockResolvedValue(V1);
    mocks.restoreReportVersion.mockResolvedValue({ ...V1, version: 3 });
    const reload = vi.fn(async () => {});
    const d = {
      ...detail(),
      report: v2,
      report_versions: [
        { version: 2, generated_at: v2.generated_at, correlated: false, edited: true },
        { version: 1, generated_at: V1.generated_at, correlated: false, edited: false },
      ],
    };
    app = mount(ReportTab, { target, props: { detail: d, reload } });
    await settle();

    const select = target.querySelector('select[aria-label="Version du compte rendu"]') as HTMLSelectElement;
    select.value = '1';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(mocks.getReportVersion).toHaveBeenCalledWith('synthetic-nova', 1);
    expect(button(/^Modifier$/)).toBeUndefined();

    button(/Restaurer cette version/)!.click();
    await settle();
    expect(mocks.restoreReportVersion).toHaveBeenCalledWith('synthetic-nova', 1);
    expect(reload).toHaveBeenCalled();
  });

  it('asks before a correlation would write over the hand edits', async () => {
    mocks.correlate.mockReset().mockResolvedValue(null);
    mocks.confirm.mockResolvedValue(false);
    const d = { ...detail(), report: { ...V1, edited: true }, report_versions: [{ version: 1, generated_at: V1.generated_at, correlated: false, edited: true }] };
    app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
    await settle();

    button(/^Vérifier avec le code$/)!.click();
    await settle();
    expect(mocks.confirm).toHaveBeenCalledWith(expect.objectContaining({ title: 'Vérifier avec le code et les outils, et remplacer vos modifications ?' }));
    expect(mocks.correlate).not.toHaveBeenCalled();
  });

  it('marks a stale correlation and offers to rerun it (#1191)', async () => {
    mocks.correlate.mockReset().mockResolvedValue(null);
    const d = {
      ...detail(),
      report: { ...V1, correlated: true, correlation_stale: true },
      report_versions: [{ version: 1, generated_at: V1.generated_at, correlated: true, edited: false }],
    };
    app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
    await settle();

    const banner = target.querySelector('[data-correlation-stale]');
    expect(banner?.textContent).toContain('note devenue confidentielle');
    button(/^Relancer la vérification avec le code$/)!.click();
    await settle();
    expect(mocks.correlate).toHaveBeenCalledWith('synthetic-nova');
  });
});

describe('ReportTab: what is about the making of the summary comes after it (#1252)', () => {
  let target: HTMLElement;
  let app: ReturnType<typeof mount> | null = null;

  beforeEach(() => {
    target = document.createElement('div');
    document.body.appendChild(target);
  });
  afterEach(() => {
    if (app) unmount(app);
    app = null;
    target.remove();
  });

  const find = (selector: string) => target.querySelector(selector)!;
  const precedes = (a: string, b: string) => !!(find(a).compareDocumentPosition(find(b)) & Node.DOCUMENT_POSITION_FOLLOWING);
  const withRest = (): MeetingDetail => {
    const d = detail();
    d.report!.correlation_stale = true;
    d.report_versions = [{ version: 2, generated_at: d.report!.generated_at, correlated: false, edited: false }, ...d.report_versions];
    d.refs = [{ id: 1, kind: 'jira', ref: 'NOVA-1', title: null, url: null, note: null, verified: true }] as MeetingDetail['refs'];
    return d;
  };

  it('puts « Généré… » and « Contexte, documents et format » after the content, the version selector and buttons above', async () => {
    mocks.getMeetingContext.mockResolvedValue(context());
    app = mount(ReportTab, { target, props: { detail: withRest(), reload: async () => {} } });
    await settle();
    expect(precedes('select.ver', 'article.report')).toBe(true);
    expect(precedes('.toolbar', 'article.report')).toBe(true);
    expect(precedes('article.report', '.gen')).toBe(true);
    expect(precedes('.refs', '.gen')).toBe(true);
    expect(precedes('.gen', 'details.ctxbox')).toBe(true);
    expect(find('.gen').textContent).toContain('Généré à');
    expect(find('details.ctxbox summary').textContent).toContain('Contexte, documents et format');
  });

  it('keeps what the user must act on above the summary', async () => {
    mocks.getMeetingContext.mockResolvedValue(context({
      quota: { kind: 'report', agent: 'Codex', until: '2026-11-24T12:00:00+01:00' },
      failure: { kind: 'correlate', error: 'dépôt illisible' },
    }));
    app = mount(ReportTab, { target, props: { detail: withRest(), reload: async () => {} } });
    await settle();
    for (const notice of ['[data-correlation-stale]', '.quota:not([data-correlation-stale])', '.failed']) {
      expect(precedes(notice, 'article.report'), notice).toBe(true);
    }
  });

  it('says a new version is being written above the summary', async () => {
    mocks.getMeetingContext.mockResolvedValue(context({ in_progress: ['report'] }));
    app = mount(ReportTab, { target, props: { detail: detail(), reload: async () => {} } });
    await settle();
    expect(precedes('.preparing', 'article.report')).toBe(true);
  });
});
