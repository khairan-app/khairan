// The meetings a search of the « Notes » list reads (#1297): every word in the title or the lines
// (the fake backend as the core), and as many rows as the notes' own search.
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createMeetingRows } from '../../routes/notes/meetingRows.svelte';
import { api } from '../api';
import type { MeetingStore } from '../mock-data';
import { meetingNotesPage } from '../mock-meeting-notes';

const meeting = (id: string, title: string, lines: string[], confidential = false) =>
  ({
    meeting: { id, title, started_at: '2026-03-10T09:00:00+01:00', confidential },
    notes: lines.map((text, i) => ({ id: i, text, ts: `2026-03-10T09:0${i}:00+01:00`, private: text === 'mystère' })),
  }) as unknown as MeetingStore;

const meetings = [
  meeting('daily', 'Daily Cygne | Étape 2', ['Budget à revoir', 'Pierre relance l’atelier', 'mystère']),
  meeting('other', 'Point projet', ['Budget seul, et le daily de demain']),
  meeting('empty', 'Daily sans notes', []),
  meeting('secret', 'Comité Héron', ['à garder pour nous'], true),
];
const search = (query: string) => meetingNotesPage(meetings, [], { filter: { query } }).meetings.map((m) => m.meeting_id);

describe('the fake backend’s search of meeting notes', () => {
  it('reads the title and all the lines together, the title’s words first', () => {
    expect(search('daily')).toEqual(['daily', 'other']);
    expect(search('cyg ETAP')).toEqual(['daily']);
    expect(search('budget pierre')).toEqual(['daily']);
    expect(search('cygne budget atelier')).toEqual(['daily']);
    expect(search('ygne')).toEqual([]);
    expect(search('cygne absent')).toEqual([]);
    expect(search('cygne mystère')).toEqual([]);
  });

  it('finds a confidential meeting by its title, without its text', () => {
    const { meetings: rows } = meetingNotesPage(meetings, [], { filter: { query: 'héron' } });
    expect(rows.map((m) => [m.meeting_id, m.first_line])).toEqual([['secret', '']]);
  });
});

describe('the meeting rows of a search', () => {
  afterEach(() => vi.restoreAllMocks());

  it('asks for 200 meetings, as the search of notes gives 200', async () => {
    const read = vi.spyOn(api, 'listMeetingNotes').mockResolvedValue({ meetings: [], next: null, total: 0 });
    await createMeetingRows().fetch({ query: 'point' });
    expect(read).toHaveBeenCalledWith({ query: 'point' }, undefined, 200);
    await createMeetingRows().fetch({ sort: 'updated' });
    expect(read).toHaveBeenLastCalledWith({ sort: 'updated' }, undefined, 50);
  });
});
