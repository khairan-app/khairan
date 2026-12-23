import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { changeMeetingsProject, deleteMeeting, meetingDialogs, meetingMenu, renameMeeting, toggleMeetingConfidential } from '../meetingActions.svelte';
import { projects } from '../projects.svelte';
import { router } from '../router.svelte';
import type { Meeting, MeetingDetail, ProjectSummary } from '../types';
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
      'Ouvrir', 'Sélectionner', 'Renommer…', 'Changer de projet…', 'Étiquettes…', 'Marquer confidentielle', 'Supprimer…',
    ]);
    expect(labels(meeting({ confidential: true }))).toContain('Lever la confidentialité');
  });
  it('a live meeting cannot be deleted, and says why', () => {
    expect(entry(meeting({ status: 'live' }), 'Supprimer…')).toMatchObject({ disabled: true, title: 'Arrêtez l’écoute pour supprimer cette réunion' });
    expect(entry(meeting(), 'Supprimer…').disabled).toBeFalsy();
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
  it('says the error, and saves nothing twice', async () => {
    vi.spyOn(api, 'setMeetingsProject').mockRejectedValue(new Error('réunion introuvable'));
    const done = changeMeetingsProject([meeting()]);
    await answer('1');
    expect(await done).toBe(false);
    expect(toasts.list.map((x) => x.kind)).toEqual(['err']);
  });
});

describe('deleteMeeting', () => {
  it('goes back to the list only when it was the meeting shown', async () => {
    vi.spyOn(api, 'deleteMeeting').mockResolvedValue(null);
    for (const [shown, after] of [['#/meetings/b', '#/meetings/b'], ['#/meetings/a', '#/meetings']]) {
      at(shown);
      const done = deleteMeeting(meeting());
      await answer(true);
      expect(await done).toBe(true);
      expect(location.hash).toBe(after);
    }
  });
});
