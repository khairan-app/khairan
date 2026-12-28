// The focus comes back to what had it, and the cursor to its place in the text.
import { beforeEach, describe, expect, test, vi } from 'vitest';
import { isGivenBack, keepFocus, toPage } from '../focus';

const el = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
beforeEach(() => {
  document.body.innerHTML = '<div id="note" contenteditable="true" tabindex="0">Rappeler Karim</div><button id="other">Fermer</button>';
  // Not known by jsdom.
  Object.defineProperty(el('note'), 'isContentEditable', { value: true });
});

test('a note takes its cursor back where it was', () => {
  el('note').focus();
  document.getSelection()!.collapse(el('note').firstChild, 8);
  const back = keepFocus();
  el('other').focus();
  document.getSelection()!.removeAllRanges();
  el('other').remove();
  back();
  expect(document.activeElement).toBe(el('note'));
  expect(document.getSelection()!.anchorNode).toBe(el('note').firstChild);
  expect(document.getSelection()!.anchorOffset).toBe(8);
});

test('what something else has by now stays there', () => {
  el('note').focus();
  const back = keepFocus();
  el('other').focus();
  back();
  expect(document.activeElement).toBe(el('other'));
});

test('what is given back is told from what the user reaches', () => {
  const given: boolean[] = [];
  const heard = () => given.push(isGivenBack());
  document.addEventListener('focusin', heard);
  el('note').focus();
  const back = keepFocus();
  el('note').blur();
  back();
  el('other').focus();
  document.removeEventListener('focusin', heard);
  expect(given).toEqual([false, true, false]);
});

describe('the sheet in front', () => {
  beforeEach(() => document.body.insertAdjacentHTML('beforeend', '<div class="pane"><p data-page inert></p></div><div id="layers"><div><h2 data-told id="title"></h2><button id="line"></button></div></div>'));

  test('has it where it was last, when the sheet that was open between the two has gone', () => {
    el('line').focus();
    el('other').focus();
    const back = keepFocus();
    el('other').remove();
    back();
    expect(document.activeElement).toBe(el('line'));
  });

  test('has it on its title when that has gone too, or is a field: the keyboard would come with it', () => {
    el('line').insertAdjacentHTML('afterend', '<textarea id="field"></textarea>');
    for (const [was, gone] of [['line', 'line'], ['field', 'other']]) {
      el(was).focus();
      el('note').focus();
      const back = keepFocus();
      el('note').blur();
      el(gone).remove();
      back(() => false);
      expect(document.activeElement, was).toBe(el('title'));
    }
  });
});

describe('the page shown', () => {
  beforeEach(() =>
    document.body.insertAdjacentHTML('beforeend', '<div class="pane off"><p data-page></p></div><div class="pane"><p data-page inert></p><p data-page id="page"></p></div>'),
  );
  const page = () => el('page');

  test('has it when what had it has gone, cannot have it, or had none', () => {
    const none = keepFocus();
    el('note').focus();
    const back = keepFocus();
    el('note').blur();
    back(() => false);
    expect(document.activeElement).toBe(page());
    page().blur();
    el('note').remove();
    back();
    expect(document.activeElement).toBe(page());
    page().blur();
    none();
    expect(document.activeElement).toBe(page());
  });

  test('can have it for that time only', () => {
    toPage(page());
    expect(document.activeElement).toBe(page());
    page().blur();
    expect(page().hasAttribute('tabindex')).toBe(false);
  });

  test('that cannot have it is left as it was', () => {
    page().hidden = true;
    const refuse = vi.spyOn(page(), 'focus').mockImplementation(() => {});
    toPage(page());
    expect(refuse).toHaveBeenCalled();
    expect(page().hasAttribute('tabindex')).toBe(false);
  });
});
