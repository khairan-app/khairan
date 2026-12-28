// On Windows, the app's window is a page of Edge's engine: its keys and its menu that only a browser has a use for do nothing.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { initBrowserKeys } from '../browserKeys';

let stop: () => void;
beforeEach(() => {
  document.body.innerHTML = `
    <nav>Sections</nav>
    <p id="text">The booking screen is ready</p>
    <input type="search"><input type="checkbox"><textarea></textarea>
    <div contenteditable="true"><span id="written">A note</span><span contenteditable="false"><b id="chip">A chip</b><img alt="" id="inside"></span></div>
    <img alt="" id="picture">`;
  stop = initBrowserKeys();
});
afterEach(() => {
  stop();
  getSelection()?.removeAllRanges();
  document.body.innerHTML = '';
});

/** Does the browser still answer to it? */
const pressed = (key: string, modifiers: KeyboardEventInit = {}) =>
  document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...modifiers }));
const menuOn = (selector: string, clientX = 0, clientY = 0) =>
  document.querySelector(selector)!.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX, clientY }));

describe('the keys of a browser, on Windows', () => {
  it('neither load the page again, nor print the window, nor open the downloads', () => {
    for (const modifiers of [{}, { ctrlKey: true }, { shiftKey: true }]) expect(pressed('F5', modifiers)).toBe(false);
    for (const key of ['r', 'p', 'j']) {
      expect(pressed(key, { ctrlKey: true }), key).toBe(false);
      expect(pressed(key.toUpperCase(), { ctrlKey: true, shiftKey: true }), key).toBe(false);
    }
  });

  it('leave the search, the zoom, the text and the characters typed with AltGr alone', () => {
    for (const key of ['f', 'g', '+', '-', '0', 'a', 'c', 'v', 'x', 'z', 'k', 'n', 's']) expect(pressed(key, { ctrlKey: true }), key).toBe(true);
    for (const key of ['r', 'p', 'j', 'F3', 'Enter']) expect(pressed(key), key).toBe(true);
    for (const key of ['r', 'p', 'j']) expect(pressed(key, { ctrlKey: true, altKey: true }), key).toBe(true);
  });
});

describe('the menu of a browser, on Windows', () => {
  it('does not open where it would only offer to load the page again or to print it', () => {
    for (const at of ['nav', '#text', 'input[type="checkbox"]', '#chip']) expect(menuOn(at), at).toBe(false);
  });

  it('stays where something is written, and on a picture', () => {
    for (const at of ['input[type="search"]', 'textarea', '#written', '#inside', '#picture']) expect(menuOn(at), at).toBe(true);
  });

  it('stays on the text that is selected, to copy it', () => {
    // jsdom draws nothing: where the selected words would be.
    const words = { left: 50, right: 150, top: 200, bottom: 220 } as DOMRect;
    vi.spyOn(Range.prototype, 'getClientRects').mockReturnValue([words] as unknown as DOMRectList);
    expect(menuOn('#text', 100, 210), 'nothing is selected').toBe(false);
    getSelection()!.collapse(document.querySelector('#text')!.firstChild, 4);
    expect(menuOn('#text', 100, 210), 'a click leaves an empty selection').toBe(false);
    getSelection()!.selectAllChildren(document.querySelector('#text')!);
    expect(menuOn('#text', 100, 210)).toBe(true);
    expect(menuOn('#text', 300, 210), 'beside it').toBe(false);
    expect(menuOn('#text', 100, 250), 'below it').toBe(false);
  });
});

it('stops when asked to', () => {
  stop();
  expect(pressed('F5')).toBe(true);
  expect(menuOn('nav')).toBe(true);
});
