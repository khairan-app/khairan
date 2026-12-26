import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import { Places, withFiles } from '../filePlace';

describe('where a file goes', () => {
  it('goes below its line, or where the caret was', () => {
    expect(withFiles('Trois salles\nBadges', 5, '![a](b)', true)).toBe('Trois salles\n![a](b)\n\nBadges');
    expect(withFiles('', 0, '![a](b)', true)).toBe('![a](b)\n');
    expect(withFiles('Plan : ', 7, '[a](b)', false)).toBe('Plan : [a](b)');
    // The text was shortened meanwhile.
    expect(withFiles('Court', 900, '![a](b)', true)).toBe('Court\n![a](b)\n');
  });

  it('follows the text written before it, and stays before what is written there', () => {
    const places = new Places();
    const view = new EditorView({ state: EditorState.create({ doc: 'Trois salles', extensions: places.extension }) });
    const place = places.follow(12);
    expect(place.still).toBe(true);
    view.dispatch({ changes: { from: 0, insert: 'Au deuxième : ' } });
    view.dispatch({ changes: { from: 26, insert: '\nBadges' } });
    expect(place).toEqual({ at: 26, still: false });
    places.forget(place);
    view.dispatch({ changes: { from: 0, to: 5 } });
    expect(place.at).toBe(26);
    view.destroy();
  });
});
