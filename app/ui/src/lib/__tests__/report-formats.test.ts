import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { MeetingContext, ProjectDetail, ReportTemplate } from '../types';
import ContextEditor from '../components/ContextEditor.svelte';
import ProjectContext from '../../routes/project/ProjectContext.svelte';
import { isUnknownFormat } from '../reportFormats';

// A project or a meeting that comes from another computer (sync) may name a summary format made there:
// the list says so instead of showing an empty choice, and what is written here is saved with it.

const mocks = vi.hoisted(() => ({ getMeetingContext: vi.fn(), setMeetingContext: vi.fn(), listReportTemplates: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  openExternal: async () => {},
  fileBase64: async () => '',
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => []) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const FORMATS: ReportTemplate[] = [
  { id: 'standard', name: 'Standard', description: 'Pour tout', instructions: '', builtin: true },
  { id: 'perso-cygne', name: 'Note Cygne', description: '', instructions: 'Trois puces', builtin: false },
];
const context = (extra: Partial<MeetingContext> = {}): MeetingContext =>
  ({ meeting_id: 'm1', text: '', template: null, files: [], report_at: null, quota: null, in_progress: [], failure: null, ...extra });

let target: HTMLElement;
let app: ReturnType<typeof mount> | null = null;

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.listReportTemplates.mockResolvedValue(FORMATS);
  mocks.setMeetingContext.mockImplementation(async (_id: string, text: string, template: string | null) => context({ text, template }));
});
afterEach(async () => {
  if (app) await unmount(app);
  app = null;
  target.remove();
});

async function settle() {
  for (let i = 0; i < 10; i++) await tick();
  flushSync();
}
/** What the list of formats shows as chosen. */
const chosen = () => target.querySelector<HTMLSelectElement>('select.tpl')!.selectedOptions[0]?.textContent?.trim();
const HINT = 'Un compte rendu écrit sur cet ordinateur suit le format « Standard ».';

it('tells a format of this computer from one it does not have', () => {
  expect(isUnknownFormat('perso-hublot', FORMATS)).toBe(true);
  for (const known of ['standard', 'perso-cygne', null, undefined, '']) expect(isUnknownFormat(known, FORMATS), String(known)).toBe(false);
  // Not read yet: nothing is said.
  expect(isUnknownFormat('perso-hublot', [])).toBe(false);
});

it('shows the format of a meeting this computer does not have, and keeps it when the context is written', async () => {
  mocks.getMeetingContext.mockResolvedValue(context({ template: 'perso-hublot' }));
  app = mount(ContextEditor, { target, props: { meetingId: 'm1' } });
  await settle();
  expect(chosen()).toBe('Format absent de cet ordinateur');
  expect(target.textContent).toContain(HINT);

  const field = target.querySelector('textarea')!;
  field.value = 'Recette lundi';
  field.dispatchEvent(new Event('input', { bubbles: true }));
  field.dispatchEvent(new Event('blur'));
  await settle();
  expect(mocks.setMeetingContext).toHaveBeenCalledWith('m1', 'Recette lundi', 'perso-hublot');
});

it('says nothing more of a meeting whose format is here', async () => {
  mocks.getMeetingContext.mockResolvedValue(context({ template: 'perso-cygne' }));
  app = mount(ContextEditor, { target, props: { meetingId: 'm1' } });
  await settle();
  expect(chosen()).toBe('Note Cygne');
  expect(target.textContent).not.toContain('Format absent');
  expect(target.textContent).not.toContain(HINT);
});

it('shows the format of a project this computer does not have', async () => {
  const project = {
    id: 7, name: 'Hublot', context: '', template: 'perso-hublot', archived: false, created_at: '2026-11-02T09:00:00+01:00',
    updated_at: null, language: null, files: [], doc_chars: 0, doc_limit: 100000, status: null,
  } as unknown as ProjectDetail;
  const nothing = () => {};
  app = mount(ProjectContext, {
    target,
    props: {
      id: 7, project, contextText: '', guide: {}, guideOpen: false, noContext: false, templates: FORMATS, templateName: () => 'Standard', uploading: 0,
      contextInput: nothing, save: nothing, applyGuide: nothing, onclosequestions: nothing, addFiles: nothing, removeFile: nothing,
    } as never,
  });
  await settle();
  expect(chosen()).toBe('Format absent de cet ordinateur');
  expect(target.textContent).toContain(HINT);
});
