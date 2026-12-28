// What the phone says of the sync.
import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n.svelte';
import type { DeviceSyncDevice, DeviceSyncStatus } from '../../lib/types';
import { FirstExchange } from '../firstExchange';
import { answererLine, answererOf, arrivedWords, awaitedWords, deviceLine, filesWords, heldWords, isFirst, isLinked, lessSilent, mainDevice, progressLabel, settingsLine, silentNow, sinceDay, syncLine, versionLine, waitingWords, whereItGoes } from '../syncWords';

const NOW = new Date('2026-11-26T14:05:00');
const laptop = (o: Partial<DeviceSyncDevice> = {}): DeviceSyncDevice => ({ id: 'portable', name: 'MacBook de Camille', type: 'computer', state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T14:00:00', error: null, version: 'same', answers: true, silent: false, ai: { report: [], question: [] }, ...o });
const office = laptop({ id: 'bureau', name: 'Ordinateur du bureau', state: 'unreachable', via: 'tailscale', last_at: '2026-11-25T18:30:00' });
type Files = NonNullable<DeviceSyncStatus['files']>;
const files = (o: Partial<Files> = {}): Files => ({ left: 0, bytes: 0, waits: null, any_network: false, ...o });
const status = (o: Partial<DeviceSyncStatus> = {}): DeviceSyncStatus => ({
  name: 'iPhone de Camille',
  direct: { on: true, port: 47810, addresses: [], error: null },
  space: null,
  devices: [laptop()],
  progress: null,
  held: null,
  code: null,
  paused: null,
  files: files(),
  ...o,
});
const said = (s: DeviceSyncStatus, looking = false) => syncLine(s, looking)!;
afterEach(() => setLang('fr'));

describe('where the text of a meeting goes', () => {
  it('names the computer only when there is one it goes to', () => {
    const here = 'Le son reste sur ce téléphone, et le texte y est écrit.';
    for (const alone of [null, status({ devices: [] }), status({ paused: 'removed' }), status({ direct: { on: false, port: 47810, addresses: [], error: null } })]) expect(whereItGoes(alone)).toBe(here);
    expect(whereItGoes(status())).toBe('Le son reste sur ce téléphone. Seul le texte va à votre ordinateur.');
    expect(whereItGoes(status({ devices: [laptop({ type: 'phone' })] }))).toBe('Le son reste sur ce téléphone. Seul le texte va à vos autres appareils.');
  });
});

describe('a device with another version of Khairan', () => {
  it('says which of the two is to be updated, and nothing next to an error', () => {
    expect(versionLine(laptop())).toBeNull();
    expect(versionLine(laptop({ version: 'older' }))).toBe('Sa version de Khairan est plus ancienne. Mettez-la à jour pour qu’il reçoive tout.');
    expect(versionLine(laptop({ version: 'newer', state: 'unreachable' }))).toBe('Sa version de Khairan est plus récente. Mettez à jour Khairan sur ce téléphone pour tout recevoir.');
    expect(versionLine(laptop({ version: 'newer', error: 'Le code a changé.' }))).toBeNull();
    setLang('en');
    expect(versionLine(laptop({ version: 'newer' }))).toMatch(/Update Khairan on this phone/);
  });
});

describe('the computer that answers questions', () => {
  it('is one whose Khairan knows them, even when another is nearer', () => {
    expect(answererOf(status())?.id).toBe('portable');
    expect(answererOf(status({ devices: [laptop({ answers: false }), office] }))?.id).toBe('bureau');
    expect(answererOf(status({ devices: [laptop({ answers: false })] }))).toBeNull();
    expect(answererOf(status({ devices: [laptop({ id: 'tablette', type: 'phone', answers: false })] }))).toBeNull();
  });
  it('is not one that is gone while another is there', () => {
    const gone = laptop({ silent: true });
    expect(answererOf(status({ devices: [gone, laptop({ id: 'bureau', last_at: '2026-11-26T13:00:00' })] }))?.id).toBe('bureau');
    expect(answererOf(status({ devices: [gone, office] }))?.id).toBe('portable');
  });
  it('is none when nothing goes to it', () => {
    for (const cut of [null, status({ devices: [] }), status({ paused: 'removed' }), status({ direct: { on: false, port: 47810, addresses: [], error: null } })]) expect(answererOf(cut)).toBeNull();
  });
  it('is said to answer while it is near, even in the middle of an exchange', () => {
    const near = { text: 'MacBook de Camille répond', on: true };
    expect(answererLine(laptop(), false)).toEqual(near);
    expect(answererLine(laptop({ state: 'syncing' }), true)).toEqual(near);
    expect(answererLine(laptop({ state: 'unreachable' }), true)).toEqual({ text: 'Recherche de MacBook de Camille…', on: false });
    expect(answererLine(laptop({ state: 'unreachable' }), false)).toEqual({ text: 'MacBook de Camille est hors de portée', on: false });
    // Switched off a moment ago: the two are still in step.
    expect(answererLine(laptop({ silent: true }), false)).toEqual({ text: 'MacBook de Camille est hors de portée', on: false });
    setLang('en');
    expect(answererLine(laptop(), false).text).toBe('Answered by MacBook de Camille');
  });
});

describe('the line of the state', () => {
  it('follows it', () => {
    expect(syncLine(null, false)).toBeNull();
    expect(said(status({ devices: [] }))).toEqual({ text: 'Ce téléphone n’est relié à aucun ordinateur', on: false });
    expect(said(status())).toEqual({ text: 'À jour avec MacBook de Camille', on: true });
    expect(said(status({ devices: [laptop({ state: 'syncing' })] }))).toEqual({ text: 'Synchronisation avec MacBook de Camille…', on: true });
    const away = status({ devices: [laptop({ state: 'unreachable' })] });
    expect(said(away, true)).toEqual({ text: 'Recherche de MacBook de Camille…', on: false });
    expect(said(away)).toEqual({ text: 'MacBook de Camille est hors de portée', on: false });
    const failing = status({ devices: [laptop({ state: 'unreachable', error: 'La version est trop ancienne.' })] });
    expect(said(failing)).toEqual({ text: 'La synchronisation avec MacBook de Camille n’aboutit pas', on: false });
  });

  it('counts the first exchange, and only that one', () => {
    const coming = { progress: { done: 340, total: 1200 }, devices: [laptop({ state: 'syncing', last_at: null }), laptop({ ...office, state: 'never', last_at: null })] };
    expect(said(status(coming))).toEqual({ text: 'Première synchronisation : 340 sur 1\u202f200', on: true });
    expect(isFirst(status(coming))).toBe(true);
    // Cut: the computer is what to speak of.
    expect(said(status({ ...coming, devices: [laptop({ state: 'never', last_at: null })] })).text).toBe('MacBook de Camille est hors de portée');
    // One computer was read whole: another one met later is no first exchange.
    expect(isFirst(status({ devices: [laptop(), laptop({ ...office, last_at: null })] }))).toBe(false);
    expect(isFirst(status({ devices: [] }))).toBe(false);
  });

  it('says that nothing is synced any more, whatever is linked', () => {
    expect(said(status({ direct: { on: false, port: null, addresses: [], error: null } })).text).toBe('La synchronisation est coupée');
    expect(said(status({ paused: 'removed' })).text).toBe('Ce téléphone a été retiré depuis un autre appareil');
    expect(said(status({ paused: 'copied' })).text).toBe('La synchronisation est arrêtée');
    expect(isLinked(status({ paused: 'removed' }))).toBe(false);
  });

  it('speaks of the computer that answers, else of the last one seen', () => {
    expect(mainDevice([office, laptop()])?.id).toBe('portable');
    expect(mainDevice([office, laptop({ state: 'unreachable' })])?.id).toBe('portable');
    expect(mainDevice([office, laptop({ state: 'never', last_at: null })])?.id).toBe('bureau');
    expect(mainDevice([laptop({ id: 'autre', type: 'phone' }), office])?.id).toBe('bureau');
    expect(mainDevice([])).toBeNull();
  });

  it('is out of reach as soon as it did not answer, until it is heard of again', () => {
    const silent = silentNow(status());
    expect(said(lessSilent(status(), silent)).text).toBe('MacBook de Camille est hors de portée');
    expect(said(lessSilent(status({ devices: [laptop({ last_at: '2026-11-26T14:04:00' })] }), silent)).text).toBe('À jour avec MacBook de Camille');
    expect(said(lessSilent(status({ devices: [laptop({ state: 'syncing' })] }), silent)).text).toBe('Synchronisation avec MacBook de Camille…');
  });

  it('is shorter in the settings', () => {
    expect(settingsLine(status({ devices: [] }), false)).toBe('Aucun ordinateur relié');
    expect(settingsLine(status(), false)).toBe('MacBook de Camille, à jour');
    expect(settingsLine(status({ devices: [office] }), false)).toBe('Ordinateur du bureau est hors de portée');
    expect(settingsLine(null, false)).toBe('');
  });
});

describe('a device', () => {
  it('says since when it does not answer', () => {
    expect(deviceLine(laptop(), false, NOW)).toBe('Relié par le Wi-Fi, à jour');
    expect(deviceLine(office, false, NOW)).toBe('Hors de portée depuis hier');
    expect(deviceLine(office, true, NOW)).toBe('Recherche…');
    expect(deviceLine(laptop({ state: 'never', last_at: null }), false, NOW)).toBe('Jamais relié depuis son ajout');
    expect(deviceLine(laptop({ state: 'unreachable', error: 'La version est trop ancienne.' }), false, NOW)).toBe('La version est trop ancienne.');
  });
  it('names the day', () => {
    expect(sinceDay('2026-11-26T09:05:00', NOW)).toBe('09:05');
    expect(sinceDay('2026-11-23T09:05:00', NOW)).toBe('lundi');
    expect(sinceDay('2026-11-10T09:05:00', NOW)).toMatch(/^le 10 nov/);
  });
});

describe('the images and files still to come', () => {
  const words = (o: Partial<Files>) => filesWords(files({ left: 12, bytes: 34_200_000, ...o }));
  it('are counted, with what they wait for', () => {
    expect(filesWords(files())).toBeNull();
    // Of an exchange before this one.
    expect(filesWords(files({ waits: 'network' }))).toBeNull();
    expect(words({})).toEqual({ text: 'Encore 12 à recevoir · 34 Mo', full: false });
    expect(words({ waits: 'network' })).toEqual({ text: '12 attendent le Wi-Fi · 34 Mo', full: false });
    expect(words({ waits: 'network', left: 1, bytes: 340_000 })).toEqual({ text: '1 attend le Wi-Fi · 340 Ko', full: false });
    expect(words({ waits: 'room', left: 1300, bytes: 2_400_000_000 })).toEqual({ text: '1\u202f300 attendent de la place · 2,4 Go', full: true });
    // Their sizes are not summed yet.
    expect(words({ bytes: 0 })).toEqual({ text: 'Encore 12 à recevoir', full: false });
    setLang('en');
    expect(words({ waits: 'room', left: 1, bytes: 2_400_000_000 })).toEqual({ text: '1 waiting for space · 2.4 GB', full: true });
  });

  it('are spoken of before « up to date » once the phone has no more room for them', () => {
    const full = status({ files: files({ left: 12, bytes: 34_200_000, waits: 'room' }) });
    expect(said(full)).toEqual({ text: 'Plus assez de place pour vos images et fichiers', on: false });
    expect(settingsLine(full, false)).toBe('Plus assez de place pour vos images et fichiers');
    // Nothing comes at all: that is said first.
    expect(said({ ...full, devices: [laptop({ state: 'unreachable' })] }).text).toBe('MacBook de Camille est hors de portée');
    // Those that wait for the Wi-Fi are no trouble.
    const mobile = status({ files: files({ left: 12, bytes: 34_200_000, waits: 'network' }) });
    expect(said(mobile)).toEqual({ text: 'À jour avec MacBook de Camille', on: true });
    expect(settingsLine(mobile, false)).toBe('MacBook de Camille, à jour');
    expect(said(status({ files: files({ waits: 'room' }) })).text).toBe('À jour avec MacBook de Camille');
  });

  it('say what becomes of the one that was touched', () => {
    const there = 'Ce fichier est encore sur un autre de vos appareils. ';
    const wait = (waits: Files['waits']) => status({ files: files({ left: 12, bytes: 34_200_000, waits }) });
    expect(awaitedWords(wait(null), false)).toBe(`${there}Khairan va le chercher.`);
    // What the user asks for comes by any network.
    expect(awaitedWords(wait('network'), false)).toBe(`${there}Khairan va le chercher.`);
    expect(awaitedWords(wait('room'), false)).toBe(`${there}S’il n’arrive pas, libérez de la place sur ce téléphone.`);
    expect(awaitedWords(wait(null), true)).toBe(`${there}Il arrivera dès que cet appareil sera à portée.`);
    for (const off of [status({ devices: [], files: null }), status({ paused: 'removed', files: null }), status({ direct: { on: false, port: null, addresses: [], error: null } })])
      expect(awaitedWords(off, false)).toBe(`${there}Il arrivera quand ce téléphone sera de nouveau synchronisé.`);
    // The core has not answered yet.
    expect(awaitedWords(null, false)).toBe(`${there}Khairan va le chercher.`);
  });
});

describe('what waits here', () => {
  const words = (...w: [number[], string[], number[]]) => {
    const { before, what, after } = waitingWords({ notes: w[0], meetings: w[1], actions: w[2] });
    return before + what + after;
  };
  it('is counted, in the right number', () => {
    expect(waitingWords({ notes: [1], meetings: ['a'], actions: [3] })).toEqual({ before: 'Continuez normalement : ', what: '1 note, 1 action et 1 réunion', after: ' partiront dès qu’il revient.' });
    expect(words([1], [], [])).toBe('Continuez normalement : 1 note partira dès qu’il revient.');
    expect(words([1, 2], [], [])).toBe('Continuez normalement : 2 notes partiront dès qu’il revient.');
    expect(words([], [], [])).toBe('Continuez normalement : ce que vous changez ici partira dès qu’il revient.');
  });
  it('is said in English too', () => {
    setLang('en');
    expect(words([1], ['a', 'b'], [])).toBe('Carry on as usual: 1 note and 2 meetings will leave as soon as it is back.');
  });
});

describe('what was deleted elsewhere', () => {
  const held = (o: Partial<{ notes: number; meetings: number; projects: number; folders: number }>) => heldWords({ notes: 0, meetings: 0, projects: 0, folders: 0, ...o }, [laptop()]);
  it('agrees with what it is', () => {
    expect(held({ notes: 42 })).toEqual({ title: '42 notes supprimées sur l’ordinateur', text: 'Elles sont encore sur ce téléphone. Rien n’est supprimé ici sans votre accord.', see: 'Voir les 42 notes' });
    expect(held({ folders: 12 }).title).toBe('12 dossiers supprimés sur l’ordinateur');
    expect(held({ notes: 25, meetings: 3 }).title).toBe('25 notes et 3 réunions supprimées sur l’ordinateur');
    expect(held({ notes: 25, projects: 1 })).toEqual({ title: '25 notes et 1 projet supprimés sur l’ordinateur', text: 'Ils sont encore sur ce téléphone. Rien n’est supprimé ici sans votre accord.', see: 'Voir la liste' });
    expect(held({ notes: 1300 })).toMatchObject({ title: '1\u202f300 notes supprimées sur l’ordinateur', see: 'Voir les 1\u202f300 notes' });
    const many = { notes: 42, meetings: 0, projects: 0, folders: 0 };
    expect(heldWords(many, [laptop(), office]).title).toBe('42 notes supprimées sur un ordinateur');
    expect(heldWords(many, [laptop(), laptop({ type: 'phone' })]).title).toBe('42 notes supprimées sur un autre appareil');
  });
});

describe('the first exchange', () => {
  const kept = () => {
    const m = new Map<string, string>();
    return { getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => void m.set(k, v), removeItem: (k: string) => void m.delete(k) };
  };
  it('is written with the thousands apart', () => expect(progressLabel({ done: 340, total: 1200 })).toBe('340 sur 1\u202f200'));
  it('is over once the texts are there, whatever the images and files do', () => {
    const there = 'Vos textes sont arrivés. ';
    expect([null, files(), files({ waits: 'network' })].map(arrivedWords)).toEqual(Array(3).fill('Tout est arrivé sur ce téléphone.'));
    expect(arrivedWords(files({ left: 3 }))).toBe(`${there}Vos images et fichiers suivent.`);
    expect(arrivedWords(files({ left: 3, waits: 'network' }))).toBe(`${there}Vos images et fichiers viendront en Wi-Fi.`);
    expect(arrivedWords(files({ left: 3, waits: 'room' }))).toBe(`${there}Vos images et fichiers attendent de la place.`);
  });
  it('stays where it was while it is cut, even when the app was closed in the middle', () => {
    const store = kept();
    const a = new FirstExchange(store);
    // Not counted yet.
    expect(a.shown(null, true)).toBeNull();
    expect(a.shown({ done: 0, total: 0 }, true)).toBeNull();
    expect(a.shown({ done: 0, total: 1200 }, true)).toEqual({ done: 0, total: 1200 });
    expect(a.shown({ done: 400, total: 1200 }, true)).toEqual({ done: 400, total: 1200 });
    expect(a.shown(null, true)).toEqual({ done: 400, total: 1200 });
    // Taken up again: the core counts what is left, from the start of the page that was cut.
    const b = new FirstExchange(store);
    expect(b.shown({ done: 0, total: 900 }, true)).toEqual({ done: 400, total: 1200 });
    expect(b.shown({ done: 200, total: 900 }, true)).toEqual({ done: 500, total: 1200 });
    expect(b.shown({ done: 900, total: 900 }, true)).toEqual({ done: 1200, total: 1200 });
    expect(b.shown(null, false)).toBeNull();
    // Another computer, another day.
    expect(b.shown({ done: 1, total: 30 }, true)).toEqual({ done: 1, total: 30 });
  });
});
