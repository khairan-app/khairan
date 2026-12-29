import { afterEach, expect, it } from 'vitest';
import { keepNothing } from '../storage';

const real = { local: Object.getOwnPropertyDescriptor(window, 'localStorage')!, session: Object.getOwnPropertyDescriptor(window, 'sessionStorage')! };
afterEach(() => {
  Object.defineProperty(window, 'localStorage', real.local);
  Object.defineProperty(window, 'sessionStorage', real.session);
});

it('keeps in memory what the interface remembers, and nothing in the browser', () => {
  const [local, session] = [window.localStorage, window.sessionStorage];
  const before = [local.length, session.length];
  keepNothing('en');
  localStorage.setItem('steno.home.firstDay.hidden', '1');
  sessionStorage.setItem('draft', 'Milk');
  expect(localStorage.getItem('steno.home.firstDay.hidden')).toBe('1');
  expect(sessionStorage.getItem('draft')).toBe('Milk');
  expect([local.length, session.length]).toEqual(before);
  expect(local.getItem('steno.home.firstDay.hidden')).toBeNull();
});

it('starts the interface in the language of the page', () => {
  keepNothing('en');
  expect(localStorage.getItem('steno.language')).toBe('en');
  keepNothing('fr');
  expect(localStorage.getItem('steno.language')).toBe('fr');
});

it('does what a storage does', () => {
  keepNothing('fr');
  localStorage.clear();
  localStorage.setItem('a', '1');
  localStorage.setItem('b', '2');
  expect(localStorage.length).toBe(2);
  expect(localStorage.key(0)).toBe('a');
  expect(localStorage.key(5)).toBeNull();
  localStorage.removeItem('a');
  expect(localStorage.getItem('a')).toBeNull();
});
