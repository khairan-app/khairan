import { describe, expect, it } from 'vitest';
import { layoutOf, type Room } from '../room.svelte';

const room = (width: number, height: number, o: Partial<Room> = {}) => layoutOf({ width, height, scale: 1, left: 0, right: 0, shape: { fold: null, taken: [] }, ...o });
const brief = (width: number, height: number, o?: Partial<Room>) => {
  const { side, two, table } = room(width, height, o);
  return `${side} ${two ? 'two' : 'one'}${table ? ' table' : ''}`;
};

describe('how the screen is shared out', () => {
  it('a phone has one page and its tabs at the bottom', () => {
    for (const [w, h] of [[320, 700], [393, 852], [412, 915], [475, 751], [599, 900]]) expect(brief(w, h), `${w}`).toBe('none one');
  });

  it('from 600 points, the tabs are on a side and a list is next to its page', () => {
    for (const [w, h] of [[600, 960], [933, 704], [704, 933], [859, 954], [954, 859], [1280, 800]]) expect(brief(w, h), `${w}`).toBe('left two');
  });

  it('a strip kept by the phone for its clock holds the tabs, under what it shows', () => {
    const taken = [{ x: 399, y: 29, width: 37, height: 37 }, { x: 382, y: 0, width: 84, height: 174 }];
    expect(room(466, 678, { right: 84, shape: { fold: null, taken } })).toMatchObject({ side: 'right', rail: 84, from: 174, two: false });
    expect(brief(951, 669, { right: 84 })).toBe('right two');
  });

  it('open flat, an iPhone Duo has the list on the left and the wider page next to it, across the fold', () => {
    const shape = { fold: { x: 475, y: 0, width: 0, height: 669, half: false }, taken: [{ x: 867, y: 0, width: 84, height: 124 }] };
    const l = room(951, 669, { right: 84, shape });
    expect(l).toMatchObject({ side: 'right', strip: true, rail: 84, from: 124, below: 0, two: true, gap: 0 });
    expect(951 - l.rail - l.list).toBeGreaterThan(l.list * 1.5);
  });

  it('closed and held sideways, its camera is at the bottom of the strip, or at the top of one on the left', () => {
    const shape = (x: number, y: number) => ({ fold: null, taken: [{ x: x + 17, y: y + 15, width: 37, height: 37 }, { x, y, width: 84, height: 82 }] });
    expect(room(678, 466, { right: 84, shape: shape(594, 384) })).toMatchObject({ side: 'right', strip: true, rail: 84, from: 0, below: 82, two: true });
    // No room there for the settings either.
    expect(room(678, 466, { left: 84, shape: shape(0, 0) })).toMatchObject({ side: 'left', strip: true, rail: 84, from: 82, below: 0, settings: false });
    expect(room(933, 704)).toMatchObject({ side: 'left', strip: false });
  });

  it('the settings are under the tabs on the side when there is room for them, and at the top of the day otherwise', () => {
    const settings = (width: number, height: number, o?: Partial<Room>) => room(width, height, o).settings;
    expect(settings(933, 704)).toBe(true);
    expect(settings(412, 915)).toBe(false);
    // An ordinary phone held sideways, or half of a screen cut across.
    expect(settings(915, 380)).toBe(false);
    // Under its clock, an iPhone Duo has room for the tabs and the microphone only.
    expect(settings(466, 678, { right: 84 })).toBe(false);
    // On a table, they have the lower half.
    const table = (y: number) => ({ shape: { fold: { x: 0, y, width: 669, height: 20, half: true }, taken: [] } });
    expect(settings(669, 951, table(466))).toBe(true);
    expect(settings(669, 800, table(400))).toBe(false);
  });

  it('a large text gives one page rather than two narrow ones', () => {
    expect(brief(933, 704, { scale: 1.5 })).toBe('left two');
    expect(brief(859, 954, { scale: 1.5 })).toBe('left two');
    expect(brief(933, 704, { scale: 2 })).toBe('left one');
    expect(brief(704, 933, { scale: 1.5 })).toBe('left one');
    expect(brief(1280, 800, { scale: 2 })).toBe('left two');
  });

  it('lines are stacked where they would be cut: a large text, or a narrow part of the screen', () => {
    const stacked = (width: number, scale: number) => room(width, 900, { scale }).stacked;
    for (const [w, scale] of [[360, 1], [360, 1.15], [393, 1.29], [320, 1]]) expect(stacked(w!, scale!), `${w} × ${scale}`).toEqual({ all: false, list: false, page: false });
    for (const [w, scale] of [[320, 1.15], [360, 1.3], [933, 1.3], [859, 2]]) expect(stacked(w!, scale!), `${w} × ${scale}`).toEqual({ all: true, list: true, page: true });
    // Open, with a text a little larger: the list is narrower than any phone, the page is not.
    expect(stacked(933, 1.2)).toEqual({ all: false, list: true, page: false });
    expect(stacked(933, 1)).toEqual({ all: false, list: false, page: false });
  });

  it('neither page is ever too narrow', () => {
    for (let w = 600; w <= 1400; w += 20)
      for (const scale of [1, 1.15, 1.3, 1.5, 2]) {
        const l = room(w, 800, { scale });
        if (!l.two) continue;
        expect(l.list / scale, `${w} × ${scale}`).toBeGreaterThanOrEqual(200);
        expect((w - l.rail - l.list) / scale, `${w} × ${scale}`).toBeGreaterThanOrEqual(250);
        expect(w - l.rail - l.list, `${w} × ${scale}, the page is what is read`).toBeGreaterThanOrEqual(l.list);
      }
  });

  it('half folded with the fold across, one is above it and the other below', () => {
    const fold = { x: 0, y: 475, width: 669, height: 0, half: true };
    expect(room(669, 951, { shape: { fold, taken: [] } })).toMatchObject({ two: true, table: { top: 475, bottom: 475 } });
    // A narrow phone that folds on a table too.
    expect(brief(412, 960, { shape: { fold: { ...fold, width: 412, y: 480 }, taken: [] } })).toBe('none two table');
    // Flat, it is an open phone like another.
    expect(brief(669, 951, { shape: { fold: { ...fold, half: false }, taken: [] } })).toBe('left two');
    // A small window whose half would hold nothing.
    expect(brief(669, 500, { shape: { fold: { ...fold, y: 100 }, taken: [] } })).toBe('left two');
  });

  it('held like a book, the two pages are on each side of the fold', () => {
    const shape = (half: boolean, width = 0) => ({ fold: { x: 466, y: 0, width, height: 704, half }, taken: [] });
    expect(room(933, 704, { shape: shape(true) })).toMatchObject({ two: true, list: 466 - 88, gap: 0, table: null });
    // A hinge that hides a part of the screen, even flat.
    expect(room(933, 704, { shape: shape(false, 20) })).toMatchObject({ list: 466 - 88, gap: 20 });
    expect(room(933, 704, { shape: shape(false) }).list).toBeLessThan(330);
  });
});
