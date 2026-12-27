// What the user agreed to once, who is told, and what they take back.
import { beforeEach, expect, test, vi } from 'vitest';

const phone = vi.hoisted(() => ({ answer: true, asked: 0, told: [] as boolean[], fails: false }));
vi.mock('../../lib/ui.svelte', () => ({ confirmDialog: () => (phone.asked++, Promise.resolve(phone.answer)) }));
vi.mock('../native', () => ({
  agreeToAi: (yes: boolean) => (phone.fails ? Promise.reject(new Error('no room left')) : (phone.told.push(yes), Promise.resolve())),
}));

let page: typeof import('../aiAgreement.svelte');
/** The app is closed, then opened again. */
const opens = async () => {
  vi.resetModules();
  page = await import('../aiAgreement.svelte');
};
const ask = () => page.agree('L’IA lira cette réunion.', 'Poser la question');
beforeEach(async () => {
  localStorage.clear();
  Object.assign(phone, { answer: true, asked: 0, told: [], fails: false });
  await opens();
});

test('the user is asked once, and the app is told then and each time it opens', async () => {
  page.sayAgreed();
  expect([phone.told, page.hasAgreed()]).toEqual([[], false]);
  expect(await ask()).toBe(true);
  expect([phone.told, page.hasAgreed()]).toEqual([[true], true]);
  await opens();
  page.sayAgreed();
  expect([phone.told, page.hasAgreed()]).toEqual([[true, true], true]);
  expect(await ask()).toBe(true);
  expect(phone.asked).toBe(1);
});

test('a no, or no AI to speak of, is told to nobody', async () => {
  phone.answer = false;
  expect(await ask()).toBe(false);
  expect(await page.agree(undefined, 'Poser la question')).toBe(false);
  page.sayAgreed();
  expect([phone.asked, phone.told, page.hasAgreed()]).toEqual([1, [], false]);
});

test('a page that keeps nothing asks each time, and its yes is for that time only', async () => {
  const kept = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
    throw new Error('no storage');
  });
  expect([await ask(), await ask()]).toEqual([true, true]);
  kept.mockRestore();
  expect([phone.asked, phone.told, page.hasAgreed()]).toEqual([2, [], false]);
});

test('taken back, the app is told and the user is asked again, now and once it is opened again', async () => {
  await ask();
  await page.withdraw();
  expect([phone.told, page.hasAgreed()]).toEqual([[true, false], false]);
  page.sayAgreed();
  await opens();
  page.sayAgreed();
  expect([phone.told, page.hasAgreed()]).toEqual([[true, false], false]);
  phone.answer = false;
  expect([await ask(), phone.asked]).toEqual([false, 2]);
});

test('an app that could not take it back changes nothing: the page does not say otherwise', async () => {
  await ask();
  phone.fails = true;
  await expect(page.withdraw()).rejects.toThrow('no room left');
  expect(page.hasAgreed()).toBe(true);
  await opens();
  expect(page.hasAgreed()).toBe(true);
});
