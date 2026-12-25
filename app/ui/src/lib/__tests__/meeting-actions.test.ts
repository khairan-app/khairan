import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { changeMeetingsProject, deleteMeeting, meetingDialogs, meetingMenu, moveMeetings, renameMeeting, toggleMeetingConfidential } from '../meetingActions.svelte';
import { projects } from '../projects.svelte';
import { router } from '../router.svelte';
import type { Meeting, MeetingContext, MeetingDetail, ProjectSummary } from '../types';
import { dialogs, toasts } from '../ui.svelte';

const meeting = (p: Partial<Meeting> = {}): Meeting => ({
  id: 'a', title: 'Revue Nova', title_source: 'user', started_at: '2026-11-24T10:00:00+01:00', ended_at: '2026-11-24T10:45:00+01:00', status: 'done',
  confidential: false, agent_provider: null, correlation: 'off', call_app: null, project_id: null, ...p,
});
const project = (id: number, name: string, p: Partial<ProjectSummary> = {}) => ({ id, name, archived: false, confidential: false, ...p }) as ProjectSummary;
const select = { selected: false, toggle: () => {} };
const labels = (m: Meeting, o?: Parameters<typeof meetingMenu>[1]) => meetingMenu(m, o).map((i) => i.label);
const entry = (m: Meeting, label: string) => meetingMenu(m).find((i) => i.label === label)!;
/** Answers the next dialog, and gives what it said. */
async function answer(v: string | boolean) {
  await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
  const d = dialogs.current!;
  dialogs.current = null;
  d.resolve(v);
  return d;
}
const at = (hash: string) => {
  location.hash = hash;
  router.route = { path: hash.slice(1), parts: hash.slice(2).split('/').filter(Boolean), query: {} };
};

beforeEach(() => {
  toasts.list = [];
  dialogs.current = null;
  meetingDialogs.tagging = null;
  projects.list = [project(1, 'Cygne'), project(2, 'Nova'), project(3, 'Phare', { confidential: true }), project(4, 'Ancien', { archived: true })];
  at('#/meetings');
});
afterEach(() => vi.restoreAllMocks());

describe('meetingMenu', () => {
  it('lists the meeting’s actions in order', () => {
    expect(labels(meeting(), { select })).toEqual([
      'Ouvrir', 'Sélectionner', 'Renommer…', 'Changer de projet…', 'Étiquettes…', 'Marquer confidentielle', 'Supprimer',
    ]);
    expect(labels(meeting({ confidential: true }))).toContain('Lever la confidentialité');
  });
  it('a live meeting cannot be deleted, and says why', () => {
    expect(entry(meeting({ status: 'live' }), 'Supprimer')).toMatchObject({ disabled: true, title: 'Arrêtez l’écoute pour supprimer cette réunion' });
    expect(entry(meeting(), 'Supprimer').disabled).toBeFalsy();
  });
  it('a planned meeting cannot be selected', () => {
    expect(labels(meeting({ status: 'planned' }), { select })).not.toContain('Sélectionner');
  });
  it('« Étiquettes… » opens on the tags the meeting has now', async () => {
    vi.spyOn(api, 'getMeeting').mockResolvedValue({ meeting: meeting(), tags: ['budget'] } as unknown as MeetingDetail);
    await entry(meeting(), 'Étiquettes…').action();
    expect(meetingDialogs.tagging).toEqual({ ids: ['a'], tags: ['budget'] });
  });
});

describe('renameMeeting', () => {
  it('saves the new title; a blank or unchanged one saves nothing', async () => {
    const save = vi.spyOn(api, 'renameMeeting').mockResolvedValue(null);
    for (const [typed, saved] of [[' Point Cygne ', true], ['  ', false], ['Revue Nova', false]] as const) {
      const done = renameMeeting(meeting());
      await answer(typed);
      expect(await done).toBe(saved);
    }
    expect(save).toHaveBeenCalledExactlyOnceWith('a', 'Point Cygne');
  });
});

describe('toggleMeetingConfidential', () => {
  it('asks first, and says what happens to the summary the meeting has', async () => {
    vi.spyOn(api, 'getMeeting').mockResolvedValue({ meeting: meeting(), report: {} } as unknown as MeetingDetail);
    const save = vi.spyOn(api, 'setConfidential').mockResolvedValue(null);
    const { capabilities } = await import('../capabilities.svelte');
    const before = capabilities.confidential_summary;
    capabilities.confidential_summary = true;
    const done = toggleMeetingConfidential(meeting());
    const { message } = await answer(false);
    expect(message).toContain('Le compte rendu existant');
    // What the core deletes with it, for good.
    expect(message).toContain('son audio conservé, ses extraits et ses chapitres sont supprimés définitivement');
    capabilities.confidential_summary = before;
    expect(await done).toBe(false);
    expect(save).not.toHaveBeenCalled();
  });
  it('lifts it without asking', async () => {
    const save = vi.spyOn(api, 'setConfidential').mockResolvedValue(null);
    expect(await toggleMeetingConfidential(meeting({ confidential: true }))).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith('a', false);
  });
});

describe('changeMeetingsProject', () => {
  it('moves several meetings in one call, archived projects left out', async () => {
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(2);
    const done = changeMeetingsProject([meeting({ project_id: 1 }), meeting({ id: 'b' })]);
    const d = await answer('2');
    expect(d.choices!.options.map((o) => o.label)).toEqual(['Projets différents', 'Sans projet', 'Cygne', 'Nova', 'Phare']);
    expect(await done).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith(['a', 'b'], 2);
  });
  it('starts on the project they share, and « Sans projet » takes them out of it', async () => {
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(2);
    const done = changeMeetingsProject([meeting({ project_id: 2 }), meeting({ id: 'b', project_id: 2 })]);
    expect((await answer('')).choices!.value).toBe('2');
    await done;
    expect(save).toHaveBeenCalledExactlyOnceWith(['a', 'b'], null);
  });
  it('meetings of different projects: says so, and confirming without a choice changes nothing', async () => {
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(2);
    const ms = [meeting({ project_id: 1 }), meeting({ id: 'b', project_id: 2 })];
    let done = changeMeetingsProject(ms);
    await vi.waitFor(() => expect(dialogs.current).not.toBeNull());
    const { value, options } = dialogs.current!.choices!;
    expect(options.find((o) => o.value === value)).toMatchObject({ label: 'Projets différents', disabled: true });
    await answer(value);
    expect(await done).toBe(false);
    expect(save).not.toHaveBeenCalled();
    done = changeMeetingsProject(ms);
    await answer('');
    expect(await done).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith(['a', 'b'], null);
  });
  it('asks before a confidential project, with how many meetings become confidential', async () => {
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(3);
    const done = changeMeetingsProject([meeting(), meeting({ id: 'b' }), meeting({ id: 'c', confidential: true })]);
    await answer('3');
    const d = await answer(false);
    expect(d.message).toContain('2 réunions');
    expect(d.message).toContain('leur audio conservé, leurs extraits et leurs chapitres sont supprimés définitivement');
    expect(await done).toBe(false);
    expect(save).not.toHaveBeenCalled();
  });
  // Right after the start, or after a read that failed: the window copies the list when it opens.
  it('waits for the projects when they are not read yet', async () => {
    projects.list = [];
    vi.spyOn(api, 'listProjects').mockResolvedValue([project(1, 'Cygne'), project(2, 'Nova')]);
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(1);
    const done = changeMeetingsProject([meeting({ project_id: 1 })]);
    const d = await answer('2');
    expect(d.choices!.options.map((o) => o.label)).toEqual(['Sans projet', 'Cygne', 'Nova']);
    expect(await done).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith(['a'], 2);
  });
  it('still asks before a confidential project when the projects are not read yet', async () => {
    projects.list = [];
    vi.spyOn(api, 'listProjects').mockResolvedValue([project(3, 'Phare', { confidential: true })]);
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(1);
    const done = moveMeetings([meeting()], 3);
    expect((await answer(false)).title).toBe('Mettre dans un projet confidentiel ?');
    expect(await done).toBe(false);
    expect(save).not.toHaveBeenCalled();
  });
  it('reads the projects again for one made since', async () => {
    vi.spyOn(api, 'listProjects').mockResolvedValue([project(1, 'Cygne'), project(9, 'Brindille', { confidential: true })]);
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(1);
    const done = moveMeetings([meeting()], 9);
    expect((await answer(true)).title).toBe('Mettre dans un projet confidentiel ?');
    expect(await done).toBe(true);
    expect(save).toHaveBeenCalledExactlyOnceWith(['a'], 9);
  });
  it('moves nothing to a project it knows nothing about: it could be confidential', async () => {
    projects.list = [];
    vi.spyOn(api, 'listProjects').mockRejectedValue(new Error('base occupée'));
    const save = vi.spyOn(api, 'setMeetingsProject').mockResolvedValue(1);
    expect(await moveMeetings([meeting()], 3)).toBe(false);
    expect(save).not.toHaveBeenCalled();
    expect(toasts.list.map((x) => x.kind)).toEqual(['err']);
  });
  it('says the error, and saves nothing twice', async () => {
    vi.spyOn(api, 'setMeetingsProject').mockRejectedValue(new Error('réunion introuvable'));
    const done = changeMeetingsProject([meeting()]);
    await answer('1');
    expect(await done).toBe(false);
    expect(toasts.list.map((x) => x.kind)).toEqual(['err']);
  });
});

describe('deleteMeeting', () => {
  const context = (c: Partial<MeetingContext> = {}) =>
    vi.spyOn(api, 'getMeetingContext').mockResolvedValue({ meeting_id: 'a', text: '', template: null, files: [], ...c });
  const spies = (back: Partial<Meeting> = {}) => ({
    trash: vi.spyOn(api, 'trashMeeting').mockResolvedValue({ trashed: true }),
    restore: vi.spyOn(api, 'restoreMeeting').mockResolvedValue(meeting(back)),
    report: vi.spyOn(api, 'regenerateReport').mockResolvedValue(null),
    correlate: vi.spyOn(api, 'correlate').mockResolvedValue(null),
    purge: vi.spyOn(api, 'deleteMeeting').mockResolvedValue(null),
  });
  const said = () => toasts.list.map((x) => x.text);
  const undo = async () => {
    toasts.list.find((x) => x.action)!.action!.run();
    await vi.waitFor(() => expect(said().length).toBeGreaterThan(1));
  };

  it('moves the meeting to the trash without a question, and goes back to the list only when it was shown', async () => {
    context();
    const s = spies();
    for (const [shown, after] of [['#/meetings/b', '#/meetings/b'], ['#/meetings/a', '#/meetings']]) {
      at(shown);
      expect(await deleteMeeting(meeting())).toBe(true);
      expect(dialogs.current).toBeNull();
      expect(location.hash).toBe(after);
    }
    expect(s.trash).toHaveBeenCalledWith('a');
    expect(s.purge).not.toHaveBeenCalled();
    expect(said()[0]).toBe('Réunion déplacée dans la corbeille.');
  });

  it('« Annuler » asks again for the summary that was dropped, and says so before and after', async () => {
    for (const c of [{ in_progress: ['report' as const] }, { report_at: '2026-11-24T10:50:00Z' }, { quota: { kind: 'report' as const, agent: 'Claude Code', until: '2026-11-24T12:00:00Z' } }]) {
      toasts.list = [];
      context(c);
      const s = spies();
      await deleteMeeting(meeting());
      expect(said()[0]).toContain('compte rendu en cours est abandonné');
      await undo();
      expect(s.restore).toHaveBeenCalledWith('a');
      expect(s.report).toHaveBeenCalledWith('a');
      expect(said().at(-1)).toBe('Réunion restaurée. Son compte rendu est relancé.');
      vi.restoreAllMocks();
    }
  });

  it('asks for nothing when nothing was being written, and says when the project was deleted meanwhile', async () => {
    context();
    const s = spies({ project_id: null });
    await deleteMeeting(meeting({ project_id: 2 }));
    await undo();
    expect(s.report).not.toHaveBeenCalled();
    expect(s.correlate).not.toHaveBeenCalled();
    expect(said().at(-1)).toBe('Réunion restaurée, sans projet : le sien a été supprimé.');
  });

  it('offers no « Annuler » for a blank planned meeting, deleted at once', async () => {
    context();
    spies().trash.mockResolvedValue({ trashed: false });
    await deleteMeeting(meeting({ status: 'planned' }));
    expect(toasts.list.some((x) => x.action)).toBe(false);
  });
});
