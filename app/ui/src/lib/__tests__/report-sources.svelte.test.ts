// The Summary tab's source controls (#1099): ▶ plays the passage a decision or an action comes from
// (audio kept), « Voir dans la transcription » opens the transcript at its sentences. Made-up data.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Action, Decision, MeetingDetail, Report } from '../types';
import { player } from '../audioPlayer.svelte';
import { parseHash, router } from '../router.svelte';
import ReportTab from '../../routes/meeting/ReportTab.svelte';

const ID = 'synthetic-heron';

const MD = `# Point Héron

## Décisions
- Le batch passe en **pagination par 500**, avec reprise.
- Garder Postgres (remplace : passer à SQLite)

## Actions
- Préparer la démo du tableau de bord
`;

const report = (version: number): Report => ({
  meeting_id: ID, markdown: MD, generated_at: '2026-11-24T10:35:00+01:00', provider: null, model: null, correlated: false, edited: false, version,
});

const mocks = vi.hoisted(() => ({
  getMeetingContext: vi.fn(async () => ({
    meeting_id: 'synthetic-heron', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null,
  })),
  getReportVersion: vi.fn(async (_id: string, _v: number): Promise<unknown> => null),
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  // Every other call answers an empty list: the tab only needs the ones above.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
}));

const decision = (id: number, text: string, source?: Decision['source']): Decision => ({
  id, meeting_id: ID, text, created_at: '2026-11-24T10:35:00+01:00', ...(source ? { source } : {}),
});
const action = (source?: Action['source']): Action => ({
  id: 7, meeting_id: ID, owner: null, text: 'Préparer la démo du tableau de bord', due: null, status: 'open', ...(source ? { source } : {}),
});

function detail(opts: { sources?: boolean; versions?: number } = {}): MeetingDetail {
  const sources = opts.sources ?? true;
  const versions = opts.versions ?? 1;
  return {
    meeting: {
      id: ID, title: 'Point Héron', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00',
      ended_at: '2026-11-24T10:30:00+01:00', status: 'done', confidential: false, agent_provider: null,
      correlation: 'on_demand', call_app: null, project_id: null,
    },
    speakers: [], notes: [], requests: [], refs: [], drafts: [],
    decisions: [
      decision(1, 'Le batch passe en pagination par 500, avec reprise.', sources ? { segment_ids: [8, 9], t0: 40, t1: 52 } : undefined),
      // The summary reworded this one (« … (remplace : …) »): no exact match, so no controls.
      decision(2, 'Garder Postgres', sources ? { segment_ids: [11], t0: 60, t1: 64 } : undefined),
    ],
    actions: [action(sources ? { segment_ids: [3, 4], t0: 12.5, t1: 20 } : undefined)],
    report: report(versions),
    report_versions: Array.from({ length: versions }, (_, i) => ({ version: i + 1, generated_at: '2026-11-24T10:35:00+01:00', correlated: false, edited: false })),
  };
}

async function settle() {
  for (let i = 0; i < 6; i++) await tick();
  flushSync();
}

describe('ReportTab: sources of decisions and actions', () => {
  let target: HTMLElement;
  let app: ReturnType<typeof mount> | null = null;

  const open = (d: MeetingDetail) => {
    app = mount(ReportTab, { target, props: { detail: d, reload: async () => {} } });
    flushSync();
  };
  const play = (text: string) => target.querySelector<HTMLButtonElement>(`button[aria-label="Écouter le passage : ${text}"]`);
  const show = (text: string) => target.querySelector<HTMLButtonElement>(`button[aria-label="Voir dans la transcription : ${text}"]`);
  const ACTION = 'Préparer la démo du tableau de bord';
  const DECISION = 'Le batch passe en pagination par 500, avec reprise.';

  beforeEach(() => {
    target = document.createElement('div');
    document.body.appendChild(target);
    history.replaceState(null, '', `#/meetings/${ID}?tab=report`);
    router.route = parseHash(location.hash);
    player.audio = { meeting_id: ID, state: 'kept', bytes: 1000, duration_s: 600, mime: 'audio/mp4', cuts: [], error: null, no_audio: [] };
    player.ask = null;
  });
  afterEach(() => {
    if (app) unmount(app);
    app = null;
    target.remove();
    player.audio = null;
    player.ask = null;
  });

  it('shows ▶ and « Voir dans la transcription » on a sourced action and on a decision whose text matches a row', () => {
    open(detail());
    expect(play(ACTION)).not.toBeNull();
    expect(show(ACTION)?.textContent?.trim()).toBe('Voir dans la transcription');
    expect(play(ACTION)?.title).toBe('Écouter le passage');
    // Outside the checkbox's label: a click on them must not tick the action.
    expect(show(ACTION)?.closest('label')).toBeNull();
    expect(play(ACTION)?.closest('label')).toBeNull();

    const items = [...target.querySelectorAll('.dec ul.dec-items > li')];
    expect(items).toHaveLength(2);
    expect(items[0].textContent).toContain('pagination par 500');
    expect(items[0].querySelector('strong')?.textContent, 'the item keeps its Markdown').toBe('pagination par 500');
    expect(play(DECISION)).not.toBeNull();
    expect(show(DECISION)).not.toBeNull();
    expect(items[0].contains(show(DECISION))).toBe(true);
  });

  it('plays from the first source sentence', () => {
    open(detail());
    play(ACTION)!.click();
    expect(player.ask?.t).toBe(12.5);
    play(DECISION)!.click();
    expect(player.ask?.t).toBe(40);
  });

  it('opens the transcript at the sources', async () => {
    open(detail());
    show(ACTION)!.click();
    await settle();
    expect(router.route.query).toEqual({ tab: 'transcript', segment: '3', sources: '3,4' });
    expect(target.querySelector<HTMLInputElement>('ul.actions input[type="checkbox"]')!.checked).toBe(false);
  });

  it('offers no ▶ without kept audio, the transcript link stays', () => {
    player.audio = null;
    open(detail());
    expect(target.querySelector('button[aria-label^="Écouter le passage"]')).toBeNull();
    expect(show(ACTION)).not.toBeNull();
    expect(show(DECISION)).not.toBeNull();
  });

  it('a reworded decision has no controls, and without sources a decision only has its pencil', () => {
    open(detail());
    const reworded = [...target.querySelectorAll('.dec ul.dec-items > li')][1];
    expect(reworded.textContent).toContain('Garder Postgres (remplace : passer à SQLite)');
    expect(reworded.querySelector('button, a')).toBeNull();
    unmount(app!);

    // Listed item by item so that each decision that matches a row can be corrected (#1290).
    open(detail({ sources: false }));
    const items = [...target.querySelectorAll('.dec ul.dec-items > li')];
    expect(items).toHaveLength(2);
    expect(items[0].querySelector('strong')?.textContent).toBe('pagination par 500');
    expect(items[0].querySelectorAll('button, a')).toHaveLength(1);
    expect(items[0].querySelector('button[data-edit^="decision-"]')).not.toBeNull();
    expect(target.querySelector('button[aria-label^="Écouter le passage"], button[aria-label^="Voir dans la transcription"]')).toBeNull();
  });

  it('an older version shows no source controls', async () => {
    mocks.getReportVersion.mockResolvedValueOnce(report(1));
    open(detail({ versions: 2 }));
    expect(show(DECISION)).not.toBeNull();
    const select = target.querySelector<HTMLSelectElement>('select.ver')!;
    select.value = '1';
    select.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    expect(mocks.getReportVersion).toHaveBeenCalledWith(ID, 1);
    expect(target.querySelector('.dec ul.dec-items')).toBeNull();
    expect(target.querySelector('.dec .rc-body > .md')).not.toBeNull();
    expect(target.querySelector('button[aria-label^="Écouter le passage"], button[aria-label^="Voir dans la transcription"], a[aria-label^="Voir dans la transcription"]')).toBeNull();
  });
});
