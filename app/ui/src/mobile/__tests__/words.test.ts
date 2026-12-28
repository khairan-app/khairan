import { EditorSelection, EditorState } from '@codemirror/state';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { i18n, setLang } from '../../lib/i18n.svelte';
import type { Action, SearchHit } from '../../lib/types';
import { ticked } from '../actionChanges';
import { blockHere } from '../blockHere';
import { callName } from '../calls';
import { readClock } from '../clock.svelte';
import { dayName, grouped, nearDay, period, whenAlone, whenIn } from '../days';
import { paper } from '../noteActions';
import { actionsWith, passage, resultsOf } from '../results';
import { boundedScale, detectOs } from '../system.svelte';
import { count, time, tn, wideClock } from '../numbers';

const NOW = new Date(2026, 10, 26, 14, 5);
beforeEach(() => {
  vi.useFakeTimers({ now: NOW });
  readClock();
});
afterEach(() => vi.useRealTimers());
const at = (day: number, month = 10, year = 2026) => new Date(year, month, day, 10, 12).toISOString();

describe('numbers and hours', () => {
  const system = (...tags: string[]) => vi.spyOn(navigator, 'languages', 'get').mockReturnValue(tags);
  afterEach(() => {
    vi.restoreAllMocks();
    setLang('fr');
  });
  it('sets the thousands apart, in both languages', () => {
    expect([count(42), count(1300), tn(1300, '{n} note', '{n} notes')]).toEqual(['42', '1\u202f300', '1\u202f300 notes']);
    setLang('en');
    expect(i18n.lang).toBe('en');
    expect([count(1300), tn(1300, '{n} note', '{n} notes'), tn(1, '{n} note', '{n} notes')]).toEqual(['1,300', '1,300 notes', '1 note']);
  });
  it('writes the hour as the language and the region do', () => {
    const [early, late] = [new Date(2026, 10, 26, 9, 5).toISOString(), new Date(2026, 10, 26, 15, 15).toISOString()];
    system('fr-FR');
    expect([time(early), time(late), wideClock()]).toEqual(['09:05', '15:15', false]);
    setLang('en');
    system('en-US');
    // The space before AM and PM depends on the browser.
    expect([time(early), time(late), nearDay(early)].map((x) => x.replace(/\s/, ' '))).toEqual(['9:05 AM', '3:15 PM', '9:05 AM']);
    expect([wideClock(), nearDay(at(25))]).toEqual([true, 'Yesterday']);
    system('en-GB');
    expect([time(early), time(late), wideClock()]).toEqual(['09:05', '15:15', false]);
    expect(time('vendredi')).toBe('vendredi');
    expect(time(null)).toBe('');
  });
});

describe('the groups of a list', () => {
  it('names two days, then the week, then the months', () => {
    expect([26, 25, 21, 20, 2].map((d) => period(at(d), NOW))).toEqual(['Aujourd’hui', 'Hier', 'Ces sept derniers jours', 'Ces sept derniers jours', 'Novembre']);
    expect(period(at(3, 11, 2025), NOW)).toBe('Décembre 2025');
    expect(dayName(at(24), NOW)).toBe('Mardi 24 novembre');
  });
  it('gives the hour of a recent note, the date of another', () => {
    expect(whenIn(at(25), NOW)).toBe('10:12');
    expect(whenIn(at(12), NOW)).toMatch(/^12 nov/);
  });
  it('gives an hour only of today where the group does not say the day', () => {
    expect([whenAlone(at(26), NOW), whenAlone(at(25), NOW)]).toEqual(['10:12', 'Hier']);
    expect(whenAlone(at(24), NOW)).toMatch(/^24 nov/);
  });
  it('cuts a sorted list where the name changes', () => {
    expect(grouped([1, 1, 2, 1], String)).toEqual([
      { name: '1', items: [1, 1] },
      { name: '2', items: [2] },
      { name: '1', items: [1] },
    ]);
  });
});

describe('the results of a search', () => {
  const hit = (more: Partial<SearchHit>): SearchHit => ({ meeting_id: 'a', title: 'Revue', started_at: at(25), kind: 'report', snippet: 'l’export attend', ts: null, segment_id: null, ...more });
  it('says where a passage comes from', () => {
    expect(passage(hit({}))).toBe('Compte rendu : l’export attend');
    expect(passage(hit({ kind: 'segment', ts: at(25), snippet: 'On garde l’export' }))).toBe('10:12 : « On garde l’export »');
    expect(passage(hit({ kind: 'memo' }))).toBe('l’export attend');
    expect(passage(hit({ kind: 'memo_file', file_name: 'plan.pdf' }))).toBe('plan.pdf : l’export attend');
  });
  it('shows a meeting or a note once, with its best passage', () => {
    const memo = { kind: 'memo' as const, meeting_id: '', memo_id: 4, title: 'Fiche' };
    const { meetings, notes } = resultsOf([hit({ snippet: 'premier' }), hit(memo), hit({ snippet: 'second' }), hit({ meeting_id: 'b' }), hit({ ...memo, kind: 'memo_file' })], 'fr');
    expect(meetings.map((r) => [r.key, r.text])).toEqual([['a', 'Compte rendu : premier'], ['b', 'Compte rendu : l’export attend']]);
    expect(notes.map((r) => r.key)).toEqual(['4']);
  });
  it('keeps the place of a meeting found by its title, and shows under it what was said there', () => {
    const titled = (id: string) => hit({ kind: 'title', meeting_id: id, snippet: 'Revue' });
    const { meetings } = resultsOf([titled('a'), titled('b'), hit({ meeting_id: 'c' }), hit({ snippet: 'premier' }), hit({ snippet: 'second' })], 'fr');
    expect(meetings.map((r) => [r.key, r.text, r.hit.kind])).toEqual([
      ['a', 'Compte rendu : premier', 'report'],
      ['b', '', 'title'],
      ['c', 'Compte rendu : l’export attend', 'report'],
    ]);
  });
  it('finds the actions by the start of their words, whatever the accents', () => {
    const list = ['Rédiger la fiche de l’export', 'Prévenir le support'].map((text, id) => ({ id, text }) as Action);
    expect(actionsWith(list, 'redig EXP').map((a) => a.id)).toEqual([0]);
    expect(actionsWith(list, 'port')).toEqual([]);
    expect(actionsWith(list, ' ? ')).toEqual([]);
  });
});

it('a ticked action stays in its place, anything else is read again', () => {
  const list = [{ id: 1, status: 'open' }, { id: 2, status: 'open' }] as Action[];
  expect(ticked(list, 2, 'done')?.map((a) => a.status)).toEqual(['open', 'done']);
  expect(ticked(list, 2, 'changed')).toBeNull();
  expect(ticked(list, 9, 'done')).toBeNull();
});

it('knows a call by its link', () => {
  expect(callName('https://teams.microsoft.com/l/meetup-join/x')).toBe('Teams');
  expect(callName('https://eu01.zoom.us/j/1')).toBe('Zoom');
  for (const other of ['https://zoom.us.example.com/', 'https://example.com/?u=meet.google.com', 'salle 3', '', null]) expect(callName(other)).toBeNull();
});

it('knows what the line of the caret is', () => {
  const lines = { task: '- [ ] Prévenir', bullet: '* un', ordered: '2. deux', quote: '> dit', h2: '## Suite', paragraph: '#Suite' };
  for (const [kind, line] of Object.entries(lines)) {
    const state = EditorState.create({ doc: `avant\n${line}`, selection: EditorSelection.cursor(6 + line.length) });
    expect(blockHere(state)).toBe(kind);
  }
});

it('keeps the size of the text between the usual one and twice as much', () => {
  expect([0.8, 1, 1.35, 3.1, Number.NaN].map(boundedScale)).toEqual([1, 1, 1.35, 2, 1]);
});
it('knows the phone it runs on', () => {
  expect(detectOs('Mozilla/5.0 (Linux; Android 16; Pixel 10)')).toBe('android');
  expect(detectOs('Mozilla/5.0 (iPhone; CPU iPhone OS 26_0 like Mac OS X)')).toBe('ios');
  expect(detectOs('Mozilla/5.0 (iPhone)', 'android')).toBe('android');
});

it('a page made for a PDF loads nothing from outside, and its title is a text', () => {
  const page = paper('fr', 'A <b> & B', '<p>texte</p>');
  expect(page).toContain("default-src 'none'; img-src data:");
  expect(page).toContain('<title>A &lt;b> &amp; B</title>');
});
