// The meetings that a computer listens to: who answers a question about one, which are shown on « Aujourd’hui », and what becomes of the
// screen of one that is gone.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DeviceSyncStatus } from '../../lib/types';

const phone = vi.hoisted(() => ({ said: [] as string[], status: null as unknown }));
vi.mock('../../lib/api', () => ({
  api: { deviceSyncStatus: () => Promise.resolve(phone.status), deviceSyncWaiting: () => Promise.resolve(null) },
  onEvent: () => () => {},
}));
vi.mock('../../lib/ui.svelte', () => ({ toast: (text: string) => phone.said.push(text), toastError: () => {} }));

import { awaited, elsewhere, followListening, listened, listening, mayAnswer, whereLine, whoAnswers } from '../listening.svelte';
import { putSync, readSync } from '../sync.svelte';
import { laptop, status, there } from './linked';

const NOW = new Date('2026-11-26T14:05:00.000Z');
const office = laptop({ id: 'bureau', name: 'Ordinateur du bureau', last_at: '2026-11-26T14:04:00' });
const titles = (all: { title: string }[]) => all.map((m) => m.title);
const tell = (...elsewhere: DeviceSyncStatus['elsewhere']) => putSync(status({ elsewhere }));

let stop = () => {};
beforeEach(() => {
  vi.useFakeTimers();
  phone.said = [];
  listening.open = null;
  putSync(status());
  stop = followListening();
});
afterEach(() => {
  stop();
  vi.useRealTimers();
});

describe('who answers', () => {
  it('is the computer that has the meeting, even when another one is nearer', () => {
    putSync(status({ devices: [office, laptop({ state: 'unreachable' })], elsewhere: [there('u1')] }));
    expect(whoAnswers('u1')).toMatchObject({ computer: { id: 'portable' }, away: false });
    expect(whoAnswers('daily-cygne')).toMatchObject({ computer: { id: 'bureau' }, away: false });
  });

  it('is any of them once the meeting is on this phone', () => {
    putSync(status({ devices: [office, laptop({ state: 'unreachable' })], elsewhere: [there('u1', { state: 'over', here: 'm1' })] }));
    expect(whoAnswers('u1').computer?.id).toBe('bureau');
    putSync(status({ devices: [] }));
    expect(whoAnswers('m1')).toEqual({ computer: null, away: false });
  });

  it('may be that computer alone, until the meeting is on this phone', () => {
    const may = (id: string) => mayAnswer(id).map((d) => d.id);
    const devices = [office, laptop({ state: 'unreachable' })];
    putSync(status({ devices, elsewhere: [there('u1')] }));
    expect(may('u1')).toEqual(['portable']);
    expect(may('daily-cygne')).toEqual(['bureau', 'portable']);
    putSync(status({ devices, elsewhere: [there('u1', { state: 'over', here: 'm1' })] }));
    expect(may('u1')).toEqual(['bureau', 'portable']);
    putSync(status({ devices: [] }));
    expect(may('u1')).toEqual([]);
  });

  it('is away with its computer, whether that one listens or not', () => {
    putSync(status({ devices: [laptop({ silent: true })], elsewhere: [there('u1', { state: 'away' })] }));
    expect(whoAnswers('u1').away).toBe(true);
    tell(there('u1', { state: 'paused' }));
    expect(whoAnswers('u1').away).toBe(false);
    tell(there('u1', { state: 'over' }));
    expect(whoAnswers('u1').away).toBe(false);
    putSync(status({ devices: [laptop({ silent: true })], elsewhere: [there('u1', { state: 'over' })] }));
    expect(whoAnswers('u1').away).toBe(true);
  });

  it('is not said to be out of reach when it was in touch a moment ago, and only has not been heard yet', () => {
    // The app was closed: it is back, and what the computer listens to comes in a moment.
    tell(there('u1', { state: 'away', asked: 1 }), there('u2', { state: 'away', heard_at: '2026-11-26T13:55:00.000Z' }));
    for (const id of ['u1', 'u2']) {
      expect(whoAnswers(id).away).toBe(false);
      expect(whereLine(elsewhere(id)!)).toEqual({ text: 'Recherche de MacBook de Camille…', on: false });
    }
    // Gone to, and it does not answer.
    putSync(status({ devices: [laptop({ silent: true })], elsewhere: [there('u1', { state: 'away', asked: 1 })] }));
    expect(whoAnswers('u1').away).toBe(true);
    expect(whereLine(elsewhere('u1')!)).toEqual({ text: 'MacBook de Camille est hors de portée', on: false });
  });

  it('is not away while it is being looked for', async () => {
    phone.status = status({ devices: [laptop({ state: 'unreachable' })], elsewhere: [there('u1', { state: 'away' })] });
    await readSync();
    expect(whoAnswers('u1').away).toBe(false);
    expect(whereLine(elsewhere('u1')!).text).toBe('Recherche de MacBook de Camille…');
    vi.advanceTimersByTime(6000);
    expect(whoAnswers('u1').away).toBe(true);
    expect(whereLine(elsewhere('u1')!)).toEqual({ text: 'MacBook de Camille est hors de portée', on: false });
  });
});

describe('« Aujourd’hui »', () => {
  it('has a card for each that is listened to, paused or not, also one that came already', () => {
    tell(there('u1', { title: 'Une' }), there('u2', { title: 'Deux', state: 'paused' }), there('u3', { title: 'Trois', here: 'm3' }), there('u4', { title: 'Quatre', state: 'over' }), there('u5', { title: 'Cinq', state: 'away' }));
    expect(titles(listened())).toEqual(['Une', 'Deux', 'Trois']);
  });

  it('has a line for each that something was asked about, until it is on this phone', () => {
    tell(
      there('u1', { title: 'Une', state: 'over', asked: 1 }),
      there('u2', { title: 'Deux', state: 'over' }),
      there('u3', { title: 'Trois', state: 'over', here: 'm3' }),
      there('u4', { title: 'Quatre', state: 'away', asked: 2, started_at: '2026-11-20T09:00:00.000Z' }),
      there('u5', { title: 'Cinq', asked: 3 }),
    );
    expect(titles(awaited(NOW))).toEqual(['Une', 'Quatre']);
  });

  it('has a line for ten minutes for one whose computer is not heard any more', () => {
    tell(there('u1', { state: 'away', heard_at: '2026-11-26T14:00:00.000Z' }));
    expect(awaited(NOW)).toHaveLength(1);
    expect(awaited(new Date('2026-11-26T14:09:59.000Z'))).toHaveLength(1);
    expect(awaited(new Date('2026-11-26T14:10:00.000Z'))).toHaveLength(0);
    // Not heard since the app opened, or told by a clock that makes no sense: nothing to say of it.
    tell(there('u1', { state: 'away' }));
    expect(awaited(NOW)).toHaveLength(0);
    tell(there('u1', { state: 'away', heard_at: 'hier' }));
    expect(awaited(NOW)).toHaveLength(0);
  });

  it('shows none whose computer is not known', () => {
    tell(there('u1', { device: 'autre' }), there('u2', { device: 'autre', state: 'over', asked: 1 }));
    expect([...listened(), ...awaited(NOW)]).toEqual([]);
    expect(whoAnswers('u1').computer?.id).toBe('portable');
  });

  it('says where it is, and in which app', () => {
    tell(there('u1'), there('u2', { call_app: null }), there('u3', { call_app: 'room' }), there('u4', { call_app: 'Jitsi' }));
    expect(listened().map((m) => whereLine(m))).toEqual([
      { text: 'Sur MacBook de Camille, par Teams', on: true },
      { text: 'Sur MacBook de Camille', on: true },
      { text: 'Sur MacBook de Camille', on: true },
      { text: 'Sur MacBook de Camille, par Jitsi', on: true },
    ]);
  });
});

describe('the screen of one', () => {
  beforeEach(() => {
    tell(there('u1', { asked: 1 }), there('u2'));
    listening.open = 'u1';
  });

  it('stays when its computer is away, when it is over and once it came', () => {
    tell(there('u1', { state: 'away' }));
    tell(there('u1', { state: 'over' }));
    tell(there('u1', { state: 'over', here: 'm1' }));
    expect(listening.open).toBe('u1');
    expect(phone.said).toEqual([]);
  });

  it('closes when the meeting is gone, and says so without its name', () => {
    tell(there('u2'));
    expect(listening.open).toBeNull();
    expect(phone.said).toEqual(['Cette réunion n’est plus à suivre ici : sur MacBook de Camille, elle est vide, supprimée ou confidentielle. Vos questions à son sujet ne sont plus sur ce téléphone.']);
    tell();
    expect(phone.said, 'its screen was not open').toHaveLength(1);
  });

  it('does not speak of questions when there were none', () => {
    listening.open = 'u2';
    tell(there('u1'));
    expect(phone.said).toEqual(['Cette réunion n’est plus à suivre ici : sur MacBook de Camille, elle est vide, supprimée ou confidentielle.']);
  });

  it('closes without a word when its computer is no longer one of the user’s', () => {
    putSync(status({ devices: [office] }));
    expect(listening.open).toBeNull();
    putSync(status({ devices: [], paused: 'removed' }));
    expect(phone.said).toEqual([]);
  });

  it('opened by a notification, it waits for the first state, and does not open later by itself', () => {
    listening.open = 'u7';
    tell(there('u2'));
    expect(listening.open).toBeNull();
    expect(phone.said).toEqual([]);
  });
});
