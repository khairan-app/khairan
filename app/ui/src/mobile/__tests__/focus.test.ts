// The focus comes back to what had it, and the cursor to its place in the text.
import { beforeEach, expect, test } from 'vitest';
import { keepFocus } from '../focus';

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
  back();
  expect(document.activeElement).toBe(el('note'));
  expect(document.getSelection()!.anchorNode).toBe(el('note').firstChild);
  expect(document.getSelection()!.anchorOffset).toBe(8);
});

test('nothing is given to what has gone, nor when something else is above', () => {
  el('note').focus();
  const back = keepFocus();
  el('other').focus();
  back(() => false);
  expect(document.activeElement).toBe(el('other'));
  el('note').remove();
  back();
  expect(document.activeElement).toBe(el('other'));
});
