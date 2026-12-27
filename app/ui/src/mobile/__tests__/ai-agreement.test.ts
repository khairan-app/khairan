// What the user agreed to once, and who is told.
import { beforeEach, expect, test, vi } from 'vitest';

const phone = vi.hoisted(() => ({ answer: true, asked: 0, told: 0 }));
vi.mock('../../lib/ui.svelte', () => ({ confirmDialog: () => (phone.asked++, Promise.resolve(phone.answer)) }));
vi.mock('../native', () => ({ agreedToAi: () => (phone.told++, Promise.resolve()) }));
import { agree, sayAgreed } from '../aiAgreement';

const ask = () => agree('L’IA lira cette réunion.', 'Poser la question');
beforeEach(() => {
  localStorage.clear();
  Object.assign(phone, { answer: true, asked: 0, told: 0 });
});

test('the user is asked once, and the app is told then and each time it opens', async () => {
  sayAgreed();
  expect(phone.told).toBe(0);
  expect(await ask()).toBe(true);
  expect(phone.told).toBe(1);
  sayAgreed();
  expect(phone.told).toBe(2);
  expect(await ask()).toBe(true);
  expect(phone.asked).toBe(1);
});

test('a no, or no AI to speak of, is told to nobody', async () => {
  phone.answer = false;
  expect(await ask()).toBe(false);
  expect(await agree(undefined, 'Poser la question')).toBe(false);
  sayAgreed();
  expect(phone).toEqual({ answer: false, asked: 1, told: 0 });
});

test('a page that keeps nothing asks each time, and its yes is for that time only', async () => {
  const kept = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('no storage');
  });
  expect([await ask(), await ask()]).toEqual([true, true]);
  kept.mockRestore();
  expect(phone).toEqual({ answer: true, asked: 2, told: 0 });
});
