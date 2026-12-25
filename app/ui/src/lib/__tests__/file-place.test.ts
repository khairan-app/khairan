import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { afterEach, describe, expect, it } from 'vitest';
import { fileChange, Places, withFilesLast, type Place } from '../editor/filePlace';
import { dropPoint } from '../memoDrop.svelte';

const IMG = '![salle](steno:file/1)';
let view: EditorView;
let places: Places;
function open(doc: string) {
  places = new Places();
  view = new EditorView({ state: EditorState.create({ doc, extensions: places.extension }) });
}
const type = (from: number, insert: string) => view.dispatch({ changes: { from, insert } });
const take = (at: number) => places.follow(view.state.doc, at);
/** The file has been stored: it is written where it was put. */
function store(place: Place, markdown = IMG, block = true) {
  const change = fileChange(view.state.doc, place, markdown, block);
  view.dispatch({ changes: change });
  places.filled(place, change.from + change.insert.length);
}
const text = () => view.state.doc.toString();
afterEach(() => view?.destroy());

describe('where a file put in a note goes', () => {
  it('goes where it was put when nothing is written meanwhile', () => {
    for (const [doc, at, want] of [
      ['Trois salles\nBadges', 12, `Trois salles\n${IMG}\n\nBadges`],
      ['Trois salles', 6, `Trois \n${IMG}\nsalles`],
      ['', 0, `${IMG}\n`],
    ] as const) {
      open(doc);
      store(take(at));
      expect(text()).toBe(want);
      view.destroy();
    }
  });

  it('follows what is written before it', () => {
    open('Trois salles\nBadges');
    const place = take(12);
    type(0, 'Au deuxième : ');
    type(view.state.doc.length, ' et plans');
    store(place);
    expect(text()).toBe(`Au deuxième : Trois salles\n${IMG}\n\nBadges et plans`);
  });

  it('does not cut the sentence that goes on where it was put', () => {
    open('Trois salles');
    const place = take(12);
    type(12, ' à visiter');
    type(22, '\nBadges');
    store(place);
    expect(text()).toBe(`Trois salles à visiter\n${IMG}\n\nBadges`);
  });

  it('stays above what is typed on the empty line it was put on', () => {
    open('Salles\n');
    const place = take(7);
    type(7, 'Badges');
    store(place);
    expect(text()).toBe(`Salles\n${IMG}\nBadges`);
  });

  it('puts a file that is no image in the line, where it was put', () => {
    open('Voir  avant mardi');
    const place = take(5);
    type(17, '.');
    store(place, '[plan.pdf](steno:file/2)', false);
    expect(text()).toBe('Voir [plan.pdf](steno:file/2) avant mardi.');
  });

  it('keeps the order of files put one after the other at one place, whichever is stored first', () => {
    for (const order of [[0, 1], [1, 0]]) {
      open('Salles');
      const taken = [take(6), take(6)];
      for (const i of order) store(taken[i], `![${i}](steno:file/${i})`);
      expect(text().split('\n').filter(Boolean)).toEqual(['Salles', '![0](steno:file/0)', '![1](steno:file/1)']);
      view.destroy();
    }
  });

  it('follows its place in the text of a note that was left, past the files written before it', () => {
    open('Trois salles\nBadges\nPlans');
    const [first, second, third] = [take(12), take(19), take(19)];
    let left = text();
    left = places.write(left, second, '![2](steno:file/2)', true);
    left = places.write(left, first, '![1](steno:file/1)', true);
    left = places.write(left, third, '![3](steno:file/3)', true);
    expect(left).toBe('Trois salles\n![1](steno:file/1)\n\nBadges\n![2](steno:file/2)\n![3](steno:file/3)\n\nPlans');
  });

  it('goes at the end of a text it has no place in', () => {
    expect(withFilesLast('Autre version', IMG)).toBe(`Autre version\n${IMG}\n`);
    expect(withFilesLast('Finie\n', IMG)).toBe(`Finie\n${IMG}\n`);
    expect(withFilesLast('', IMG)).toBe(`${IMG}\n`);
  });
});

describe('where files are dropped on the window', () => {
  it('is given in points on macOS, whose zoom is the page\'s own, and in pixels of the screen on Windows', () => {
    expect(dropPoint({ x: 300, y: 150 }, { platform: 'macos', pageZoom: 1.5, pixelRatio: 2 })).toEqual({ x: 200, y: 100 });
    expect(dropPoint({ x: 300, y: 150 }, { platform: 'windows', pageZoom: 1, pixelRatio: 1.5 })).toEqual({ x: 200, y: 100 });
    expect(dropPoint({ x: 300, y: 150 }, { platform: 'linux', pageZoom: 1, pixelRatio: 2 })).toEqual({ x: 300, y: 150 });
  });
});
