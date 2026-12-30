// What « Notes » finds again after a meeting opened from one of its rows (#1297).
import { describe, expect, it } from 'vitest';
import { leaveList, openList, type LeftList } from '../../routes/notes/listReturn';

const left: LeftList = {
  path: '/notes',
  query: '',
  place: { project: '2', folder: null },
  tag: '',
  origin: 'meeting',
  sort: 'updated',
  notes: 0,
  meetings: 60,
  days: 0,
  meetingId: 'm1',
  offset: 12,
  scroll: 340,
  pane: 0,
};
const visit = (over: Partial<Parameters<typeof openList>[0]> = {}) => openList({ path: '/notes', query: {}, place: { project: '2', folder: null }, ...over });
const fresh = { place: { project: 'all', folder: null }, left: null };

describe('the list left for a meeting', () => {
  it('comes back once', () => {
    leaveList(left);
    expect(visit()).toEqual({ place: left.place, left });
    expect(visit()).toEqual(fresh);
  });

  it('comes back on the note that was open', () => {
    leaveList({ ...left, path: '/notes/7' });
    expect(visit({ path: '/notes/7' }).left).not.toBeNull();
    leaveList(left);
    expect(visit({ path: '/notes/new' })).toEqual(fresh);
  });

  it('gives way to the group of the days', () => {
    leaveList(left);
    expect(visit({ query: { days: '1' } })).toEqual(fresh);
    expect(visit()).toEqual(fresh);
  });

  it('gives way to a folder or a project chosen from elsewhere', () => {
    leaveList(left);
    expect(visit({ place: { project: 'all', folder: 4 } })).toEqual({ place: { project: 'all', folder: 4 }, left: null });
    leaveList(left);
    expect(visit({ place: { project: 'none', folder: null } })).toEqual({ place: { project: 'none', folder: null }, left: null });
  });
});
