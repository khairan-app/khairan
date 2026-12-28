import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { i18n } from '../../lib/i18n.svelte';
import type { Action } from '../../lib/types';
import { readClock } from '../clock.svelte';
import ActionLine from '../components/ActionLine.svelte';

// « lundi » is the last one or the next one: an overdue action is told by more than the colour of its day (WCAG 1.4.1).

const action = (due: string | null, status: Action['status'] = 'open'): Action => ({
  id: 1, meeting_id: 'synthetic-a', owner: 'Moi', text: 'Envoyer le devis', due, status, meeting_title: 'Atelier Brindille',
});
let page: ReturnType<typeof mount> | undefined;

/** The second line of the action, as it is seen, and what a screen reader reads of the day. */
function shown(props: { action: Action; show?: 'all' | 'avatar' | 'meeting' }) {
  page = mount(ActionLine, { target: document.body, props });
  flushSync();
  const line = document.querySelector('.act small')!;
  return { mark: line.querySelector('em svg.icon'), said: line.querySelector('.sr-only')?.textContent?.trim(), day: line.querySelector('em')?.textContent?.trim() };
}

beforeEach(() => {
  // A Tuesday.
  vi.useFakeTimers({ now: new Date(2027, 0, 19, 14, 5) });
  readClock();
});
afterEach(async () => {
  if (page) await unmount(page);
  page = undefined;
  i18n.lang = 'fr';
  vi.useRealTimers();
});

it.each(['all', 'avatar', 'meeting'] as const)('an overdue action has a mark beside its day (%s)', (show) => {
  const { mark, said, day } = shown({ action: action('2027-01-15'), show });
  expect(mark).not.toBeNull();
  expect(said).toBe('En retard :');
  expect(day).toBe('vendredi');
});

it.each(['2027-01-22', '2027-01-19', 'vendredi', null])('one that is not late has none (%s)', (due) => {
  expect(shown({ action: action(due) })).toEqual({ mark: null, said: undefined, day: undefined });
});

it('nor one that is done', () => {
  expect(shown({ action: action('2027-01-15', 'done') }).mark).toBeNull();
});
