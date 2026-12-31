import { describe, expect, it } from 'vitest';
import type { Action } from '../../lib/types';
import { daysUntil, dueChoices, dueDay, dueWord, groupByDue } from '../due';

/** A Tuesday. */
const today = new Date(2027, 0, 19, 14, 5);
const action = (id: number, due: string | null, status: Action['status'] = 'open'): Action => ({ id, meeting_id: 'm', owner: 'Moi', text: `A${id}`, due, status });

describe('due dates on the phone', () => {
  it('says the near days by their name', () => {
    expect(dueWord('2027-01-16', today)).toBe('samedi');
    expect(dueWord('2027-01-18', today)).toBe('hier');
    expect(dueWord('2027-01-19', today)).toBe('aujourd’hui');
    expect(dueWord('2027-01-20', today)).toBe('demain');
    expect(dueWord('2027-01-22', today)).toBe('vendredi');
    expect(dueWord('2027-02-12', today)).toMatch(/^12 févr\./);
    expect(dueWord('avant l’été', today)).toBe('avant l’été');
    expect(dueDay('2027-01-22')).toBe('Vendredi 22 janvier');
    expect(dueDay('2027-02-01')).toBe('Lundi 1er février');
  });
  it('counts whole days, whatever the hour and the change of season', () => {
    expect(daysUntil('2027-01-20', new Date(2027, 0, 19, 23, 59))).toBe(1);
    expect(daysUntil('2027-03-29', new Date(2027, 2, 27, 12))).toBe(2);
    expect(daysUntil('2027-02-31', today)).toBeNull();
  });
  it('groups the actions as the list shows them', () => {
    const list = [action(1, null), action(2, '2027-01-22'), action(3, '2027-01-18'), action(4, '2027-01-21'), action(5, '2027-03-01'), action(6, 'vendredi'), action(7, '2027-01-18', 'done')];
    expect(groupByDue(list, today).map((g) => [g.key, g.items.map((a) => a.id)])).toEqual([
      ['late', [3]],
      ['week', [7, 4, 2]],
      ['other', [5, 6]],
      ['none', [1]],
    ]);
  });
  it('offers today, tomorrow and the next Monday', () => {
    expect(dueChoices(today).map((c) => c.due)).toEqual(['2027-01-19', '2027-01-20', '2027-01-25']);
    expect(dueChoices(new Date(2027, 0, 18)).map((c) => c.due).at(-1)).toBe('2027-01-25');
    expect(dueChoices(new Date(2027, 0, 24)).map((c) => c.due)).toEqual(['2027-01-24', '2027-01-25']);
  });
});
