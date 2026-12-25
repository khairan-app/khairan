// « Réunion terminée » asks once whether summaries are written automatically (#1292), and folds
// the optional context, documents and format.
import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { MeetingContext, Settings } from '../types';
import ContextDialog from '../components/ContextDialog.svelte';
import ReportsSection from '../../routes/settings/ReportsSection.svelte';

const mocks = vi.hoisted(() => ({
  getMeetingContext: vi.fn(),
  getMeeting: vi.fn(),
  getSettings: vi.fn(),
  saveSettings: vi.fn(),
  detectAgents: vi.fn(),
  reportNow: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  // Every other call answers an empty list.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const settings = (report: Partial<Settings['report']> = {}, installed = true) => ({
  agent: { provider: installed ? 'codex' : 'claude-code', tiers: { search: { agent: '' }, summary: { agent: '' }, quick: { agent: '' } } },
  profile: { language: 'fr' },
  voice: { wake_word: 'Khairan', verbs: {} },
  audio: { shortcuts: {} },
  report: { default_template: 'standard', ask_context_on_stop: true, auto_summary: false, context_delay_s: 60, summary_choice_made: false, templates: [], ...report },
});
const agent = (id: string, name: string, installed: boolean) => ({ id, name, installed, error: null, capabilities: {}, efforts: [] });
const context = (extra: Partial<MeetingContext> = {}) =>
  ({ meeting_id: 'synthetic-nova', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null, ...extra }) as MeetingContext;

const QUESTION = 'Pour les prochaines réunions';
const NEVER = 'Ne plus proposer';
const INSTEAD = 'Les rédiger plutôt automatiquement';
const FOLDED = 'Ajouter du contexte, des documents ou choisir le format';

async function settle() {
  for (let i = 0; i < 12; i++) await tick();
  await new Promise((r) => setTimeout(r, 0));
  flushSync();
}
const text = () => document.body.textContent ?? '';
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)!;
const box = (name: string) =>
  [...document.querySelectorAll('label')].find((l) => l.textContent?.trim() === name)?.querySelector<HTMLInputElement>('input') ?? null;
const saved = () => mocks.saveSettings.mock.calls.map((c) => (c[0] as Settings).report);

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;
beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  Object.values(mocks).forEach((m) => m.mockReset().mockResolvedValue(null));
  mocks.getSettings.mockResolvedValue(settings());
  mocks.saveSettings.mockImplementation(async (s: Settings) => s);
  mocks.detectAgents.mockResolvedValue([agent('claude-code', 'Claude Code', false), agent('codex', 'Codex', true)]);
  mocks.getMeetingContext.mockResolvedValue(context());
  mocks.getMeeting.mockResolvedValue({ meeting: { id: 'synthetic-nova', project_id: null, confidential: false } });
});
afterEach(() => {
  if (app) unmount(app);
  app = null;
  target.remove();
});

async function show(mode: 'ended' | 'edit' = 'ended') {
  app = mount(ContextDialog, { target, props: { meetingId: 'synthetic-nova', mode, open: true } });
  await settle();
}

describe('the question about the next meetings', () => {
  it('is asked with nothing chosen beforehand, without « Ne plus proposer »', async () => {
    await show();
    expect(text()).toContain(QUESTION);
    expect(box('Toujours rédiger le compte rendu')!.checked).toBe(false);
    expect(box('Me demander à chaque fois')!.checked).toBe(false);
    expect(box(NEVER)).toBeNull();
    expect(text()).toContain('1 min après chaque réunion, sans cette fenêtre');
  });

  it('keeps the initial focus on « Plus tard », and saves nothing without an answer', async () => {
    await show();
    expect(button('Plus tard').hasAttribute('autofocus')).toBe(true);
    button('Plus tard').click();
    await settle();
    expect(mocks.saveSettings).not.toHaveBeenCalled();
    expect(mocks.reportNow).not.toHaveBeenCalled();
  });

  it('« Toujours » turns automatic writing on and the window off, without writing this meeting', async () => {
    await show();
    box('Toujours rédiger le compte rendu')!.click();
    button('Plus tard').click();
    await settle();
    expect(saved()).toMatchObject([{ auto_summary: true, ask_context_on_stop: false, summary_choice_made: true, context_delay_s: 60 }]);
    expect(mocks.reportNow).not.toHaveBeenCalled();
  });

  it('« Me demander » keeps today’s behaviour, and remembers the answer', async () => {
    await show();
    box('Me demander à chaque fois')!.click();
    button('Rédiger maintenant').click();
    await settle();
    expect(saved()).toMatchObject([{ auto_summary: false, ask_context_on_stop: true, summary_choice_made: true }]);
    expect(mocks.reportNow).toHaveBeenCalledWith('synthetic-nova');
  });

  for (const [why, given] of [
    ['once answered', settings({ summary_choice_made: true })],
    ['with automatic writing already on', settings({ auto_summary: true })],
    ['without the agent that would write them', settings({}, false)],
  ] as const) {
    it(`is not asked ${why}`, async () => {
      mocks.getSettings.mockResolvedValue(given);
      await show();
      expect(text()).not.toContain(QUESTION);
      expect(box(NEVER)).not.toBeNull();
    });
  }

  it('is shown before the agents are detected, and dropped with its answer if none can write', async () => {
    let detected!: (agents: unknown[]) => void;
    mocks.detectAgents.mockReturnValue(new Promise((r) => (detected = r)));
    mocks.getSettings.mockResolvedValue(settings({}, false));
    await show();
    expect(text()).toContain(QUESTION);
    expect(box(NEVER)).toBeNull();
    box('Toujours rédiger le compte rendu')!.click();
    detected([agent('claude-code', 'Claude Code', false)]);
    await settle();
    expect(text()).not.toContain(QUESTION);
    button('Plus tard').click();
    await settle();
    expect(mocks.saveSettings).not.toHaveBeenCalled();
  });

  it('is not part of the window opened during the meeting', async () => {
    await show('edit');
    expect(text()).not.toContain(QUESTION);
    expect(target.querySelector('details')).toBeNull();
    expect(target.querySelector('textarea')).not.toBeNull();
  });
});

describe('« Ne plus proposer » once the question is answered', () => {
  beforeEach(() => mocks.getSettings.mockResolvedValue(settings({ summary_choice_made: true })));

  it('says what happens next, and offers automatic writing there', async () => {
    await show();
    expect(box(INSTEAD)).toBeNull();
    box(NEVER)!.click();
    await settle();
    expect(text()).toContain('aucun compte rendu ne sera rédigé tout seul');
    box(INSTEAD)!.click();
    button('Plus tard').click();
    await settle();
    expect(saved()).toMatchObject([{ auto_summary: true, ask_context_on_stop: false }]);
  });

  it('turns only the window off when the offer is left alone', async () => {
    await show();
    box(NEVER)!.click();
    button('Plus tard').click();
    await settle();
    expect(saved()).toMatchObject([{ auto_summary: false, ask_context_on_stop: false }]);
  });

  it('offers no automatic writing without the agent', async () => {
    mocks.getSettings.mockResolvedValue(settings({}, false));
    await show();
    box(NEVER)!.click();
    await settle();
    expect(text()).toContain('aucun compte rendu ne sera rédigé tout seul');
    expect(box(INSTEAD)).toBeNull();
  });
});

describe('context, documents and format', () => {
  it('are folded behind one line, and saved on close once unfolded', async () => {
    mocks.getMeetingContext.mockResolvedValue(context());
    const set = vi.fn(async () => context({ text: 'Point Nova' }));
    Object.assign(mocks, { setMeetingContext: set });
    await show();
    const details = target.querySelector('details')!;
    expect(details.open).toBe(false);
    expect(details.querySelector('summary')!.textContent?.trim()).toBe(FOLDED);
    details.open = true;
    const area = details.querySelector('textarea')!;
    area.value = 'Point Nova';
    area.dispatchEvent(new Event('input'));
    button('Plus tard').click();
    await settle();
    expect(set).toHaveBeenCalledWith('synthetic-nova', 'Point Nova', null);
    delete (mocks as Record<string, unknown>).setMeetingContext;
  });

  it('say so on that line when the meeting already has some', async () => {
    mocks.getMeetingContext.mockResolvedValue(context({ text: 'Point Nova' }));
    await show();
    expect(target.querySelector('summary')!.textContent).toContain('déjà renseigné');
  });
});

describe('Settings → Comptes rendus', () => {
  /** The section on these settings, and a choice in its delay list. */
  async function section(report: Partial<Settings['report']>) {
    const props = $state({ settings: settings(report) as unknown as Settings });
    app = mount(ReportsSection, { target, props });
    await settle();
    const choose = async (value: string) => {
      const select = target.querySelector<HTMLSelectElement>('#rep-delay')!;
      select.value = value;
      select.dispatchEvent(new Event('change'));
      await settle();
    };
    return { props, choose };
  }

  it('going back to « Me demander » turns the window on again', async () => {
    // As « Toujours » left them in the window after a stop.
    const { props, choose } = await section({ auto_summary: true, ask_context_on_stop: false });
    await choose('-1');
    expect(props.settings.report).toMatchObject({ auto_summary: false, ask_context_on_stop: true });
  });

  it('leaves off the window the user turned off, whatever else is chosen', async () => {
    const { props, choose } = await section({ ask_context_on_stop: false });
    await choose('-1');
    await choose('60');
    expect(props.settings.report).toMatchObject({ auto_summary: true, ask_context_on_stop: false });
  });

  it('a change of the writing there answers the question', async () => {
    const props = $state({ settings: settings() as unknown as Settings });
    app = mount(ReportsSection, { target, props });
    await settle();
    const select = target.querySelector<HTMLSelectElement>('#rep-delay')!;
    expect(select.options[0]?.textContent?.trim()).toBe('Me demander à chaque fois');
    select.value = '60';
    select.dispatchEvent(new Event('change'));
    await settle();
    expect(props.settings.report).toMatchObject({ auto_summary: true, summary_choice_made: true });
  });
});
