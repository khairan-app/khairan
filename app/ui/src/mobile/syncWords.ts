// What the phone says of the sync: one line for its state, one for what waits here, one for what was deleted elsewhere.
import { shortDate } from '../lib/format';
import { locale, t } from '../lib/i18n.svelte';
import type { DeviceSyncDevice, DeviceSyncStatus, DeviceSyncWaiting } from '../lib/types';
import { count, time, tn, weight } from './numbers';

/** `on`: a filled dot, the phone and the computer are in touch. */
export type SyncLine = { text: string; on: boolean };

const RANK = { syncing: 0, up_to_date: 1, unreachable: 2, never: 3 } as const;
/** The device that speaks for all: a computer rather than a phone, the one in touch, then the last one seen. */
export function mainDevice(devices: readonly DeviceSyncDevice[]): DeviceSyncDevice | null {
  const order = (a: DeviceSyncDevice, b: DeviceSyncDevice) =>
    Number(a.type === 'phone') - Number(b.type === 'phone') || RANK[a.state] - RANK[b.state] || (b.last_at ?? '').localeCompare(a.last_at ?? '');
  return [...devices].sort(order)[0] ?? null;
}

/** A device is in touch, or about to be told all there is. */
export const inTouch = (s: DeviceSyncStatus | null): boolean => !!s && !s.paused && s.devices.some(isNear);

/** What each device was last heard of, when the user asked and none answered. */
export type Silent = ReadonlyMap<string, string | null>;
export const silentNow = (s: DeviceSyncStatus): Silent => new Map(s.devices.map((d) => [d.id, d.last_at]));
/** The core holds a device to be in touch for a few minutes after it was heard of: not here, once it has not answered. */
export const lessSilent = (s: DeviceSyncStatus, silent: Silent): DeviceSyncStatus =>
  s.devices.some((d) => d.state === 'up_to_date' && silent.get(d.id) === d.last_at)
    ? { ...s, devices: s.devices.map((d) => (d.state === 'up_to_date' && silent.get(d.id) === d.last_at ? { ...d, state: 'unreachable' as const } : d)) }
    : s;

export const isLinked = (s: DeviceSyncStatus | null): boolean => !!s && !s.paused && s.devices.length > 0;

/** Used on its own: no other device was ever linked, or none is any more. */
export const isAlone = (s: DeviceSyncStatus | null): boolean => !!s && !s.paused && !s.devices.length;

/** Linked, by a way that is on: what is written here goes to another device. */
export const isOn = (s: DeviceSyncStatus | null): boolean => isLinked(s) && (s!.direct.on || !!s!.space);

/** The computers what is written here goes to, and the one that speaks for them. */
export const computersOf = (s: DeviceSyncStatus | null): DeviceSyncDevice[] => (isOn(s) ? s!.devices.filter((d) => d.type !== 'phone') : []);
export const computerOf = (s: DeviceSyncStatus | null): DeviceSyncDevice | null => mainDevice(computersOf(s));

/** Those that may answer the questions put here: not one whose version of Khairan does not know them. */
export const answerersOf = (s: DeviceSyncStatus | null): DeviceSyncDevice[] => computersOf(s).filter((d) => d.answers);
/** The one that does: not one that is gone while another is there. */
export const answererOf = (s: DeviceSyncStatus | null): DeviceSyncDevice | null => mainDevice(answerersOf(s).filter(canAnswer)) ?? mainDevice(answerersOf(s));
export const isNear = (d: DeviceSyncDevice): boolean => d.state === 'syncing' || d.state === 'up_to_date';
/** In step a moment ago is not enough: a question goes to it now. */
export const canAnswer = (d: DeviceSyncDevice): boolean => isNear(d) && !d.silent;

/** Above the questions: whether that computer can answer now. */
export function answererLine(d: DeviceSyncDevice, looking: boolean): SyncLine {
  if (canAnswer(d)) return { text: t('{name} répond', { name: d.name }), on: true };
  return { text: looking ? t('Recherche de {name}…', { name: d.name }) : awayWords(d.name), on: false };
}

/** Under « Démarrer », for a meeting that is not confidential. */
export function whereItGoes(s: DeviceSyncStatus | null): string {
  if (!isOn(s)) return t('Le son reste sur ce téléphone, et le texte y est écrit.');
  return computerOf(s) ? t('Le son reste sur ce téléphone. Seul le texte va à votre ordinateur.') : t('Le son reste sur ce téléphone. Seul le texte va à vos autres appareils.');
}

/** Linked, and none of the devices was read whole yet. */
export const isFirst = (s: DeviceSyncStatus | null): boolean => isLinked(s) && s!.devices.every((d) => d.last_at === null);

/** « 340 sur 1 200 ». */
export function progressLabel(p: { done: number; total: number }): string {
  return t('{done} sur {total}', { done: count(p.done), total: count(p.total) });
}

type Files = NonNullable<DeviceSyncStatus['files']>;
/** The images and files stopped coming: too little room is left for them. */
const isFull = (f: Files | null): boolean => !!f?.left && f.waits === 'room';
const fullWords = () => t('Plus assez de place pour vos images et fichiers');

/** Under « Images et fichiers en Wi-Fi seulement »: how many are still to come, and what they wait for. */
export function filesWords(f: Files): { text: string; full: boolean } | null {
  if (!f.left) return null;
  const what =
    f.waits === 'network' ? tn(f.left, '{n} attend le Wi-Fi', '{n} attendent le Wi-Fi')
    : f.waits === 'room' ? tn(f.left, '{n} attend de la place', '{n} attendent de la place')
    : t('Encore {n} à recevoir', { n: count(f.left) });
  return { text: [what, f.bytes ? weight(f.bytes) : ''].filter(Boolean).join(' · '), full: isFull(f) };
}

/** The first exchange is over: the texts are there, and their images and files may be long to come. */
export function arrivedWords(f: Files | null): string {
  if (!f?.left) return t('Tout est arrivé sur ce téléphone.');
  const rest =
    f.waits === 'network' ? t('Vos images et fichiers viendront en Wi-Fi.')
    : f.waits === 'room' ? t('Vos images et fichiers attendent de la place.')
    : t('Vos images et fichiers suivent.');
  return `${t('Vos textes sont arrivés.')} ${rest}`;
}

/** A file that is not here yet was touched, and asked for: what becomes of it. */
export function awaitedWords(s: DeviceSyncStatus | null, away: boolean): string {
  const then =
    s && !isOn(s) ? t('Il arrivera quand ce téléphone sera de nouveau synchronisé.')
    : away ? t('Il arrivera dès que cet appareil sera à portée.')
    : isFull(s?.files ?? null) ? t('S’il n’arrive pas, libérez de la place sur ce téléphone.')
    : t('Khairan va le chercher.');
  return `${t('Ce fichier est encore sur un autre de vos appareils.')} ${then}`;
}

/** Under « Aujourd’hui ». `looking`: the phone has just opened or was asked, and nobody has answered yet. */
export function syncLine(s: DeviceSyncStatus | null, looking: boolean): SyncLine | null {
  if (!s) return null;
  if (s.paused === 'removed') return { text: t('Ce téléphone a été retiré depuis un autre appareil'), on: false };
  if (s.paused) return { text: t('La synchronisation est arrêtée'), on: false };
  const d = mainDevice(s.devices);
  if (!d) return { text: t('Ce téléphone n’est relié à aucun ordinateur'), on: false };
  if (!s.direct.on && !s.space) return { text: t('La synchronisation est coupée'), on: false };
  const { name } = d;
  if (isFirst(s) && inTouch(s)) return { text: s.progress ? t('Première synchronisation : {progress}', { progress: progressLabel(s.progress) }) : t('Première synchronisation'), on: true };
  if (d.state === 'syncing') return { text: t('Synchronisation avec {name}…', { name }), on: true };
  if (d.state === 'up_to_date') return isFull(s.files) ? { text: fullWords(), on: false } : { text: t('À jour avec {name}', { name }), on: true };
  if (looking) return { text: t('Recherche de {name}…', { name }), on: false };
  // It answers, and the two cannot go on: its own line says why.
  if (d.error) return { text: t('La synchronisation avec {name} n’aboutit pas', { name }), on: false };
  return { text: awayWords(name), on: false };
}
export const awayWords = (name: string) => t('{name} est hors de portée', { name });

/** In the settings, under « Synchronisation ». */
export function settingsLine(s: DeviceSyncStatus | null, looking: boolean): string {
  const d = s && !s.paused ? mainDevice(s.devices) : null;
  if (s && !s.paused && !d) return t('Aucun ordinateur relié');
  if (d?.state === 'up_to_date' && (s?.direct.on || s?.space)) return isFull(s.files) ? fullWords() : t('{name}, à jour', { name: d.name });
  return syncLine(s, looking)?.text ?? '';
}

/** A past instant after « depuis »: « 14:32 » today, « hier », « lundi » within the week, « le 12 déc. » beyond. */
export function sinceDay(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (!Number.isFinite(d.getTime())) return iso;
  const day = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  const days = Math.round((day(now) - day(d)) / 86_400_000);
  if (days <= 0) return time(iso);
  if (days === 1) return t('hier');
  if (days < 7) return new Intl.DateTimeFormat(locale(), { weekday: 'long' }).format(d);
  return t('le {date}', { date: shortDate(iso) });
}

/** Under the name of a device, as on the computer (`lib/deviceSync.ts` there). */
export function deviceLine(d: DeviceSyncDevice, looking: boolean, now = new Date()): string {
  if (d.error) return d.error;
  if (d.state === 'syncing') return t('Synchronisation en cours…');
  if (d.state !== 'up_to_date' && looking) return t('Recherche…');
  if (d.state === 'never') return t('Jamais relié depuis son ajout');
  if (d.state === 'unreachable') return d.last_at ? t('Hors de portée depuis {when}', { when: sinceDay(d.last_at, now) }) : t('Hors de portée');
  if (d.via === 'wifi') return t('Relié par le Wi-Fi, à jour');
  if (d.via === 'tailscale') return t('Relié par Tailscale, à jour');
  return t('À jour');
}

/** What to update when a device has another version of Khairan, as on the computer; not next to an error, which comes first. */
export function versionLine(d: DeviceSyncDevice): string | null {
  if (d.error || d.version === 'same') return null;
  return d.version === 'older'
    ? t('Sa version de Khairan est plus ancienne. Mettez-la à jour pour qu’il reçoive tout.')
    : t('Sa version de Khairan est plus récente. Mettez à jour Khairan sur ce téléphone pour tout recevoir.');
}

const list = (parts: string[]) => new Intl.ListFormat(locale(), { type: 'conjunction' }).format(parts);

/** What was written here and waits for a computer: the words before the count, the count, the words after. */
export function waitingWords(w: DeviceSyncWaiting): { before: string; what: string; after: string } {
  const [notes, actions, meetings] = [w.notes.length, w.actions.length, w.meetings.length];
  const parts = [
    notes ? tn(notes, '{n} note', '{n} notes') : '',
    actions ? tn(actions, '{n} action', '{n} actions') : '',
    meetings ? tn(meetings, '{n} réunion', '{n} réunions') : '',
  ].filter(Boolean);
  if (!parts.length) return { before: t('Continuez normalement : ce que vous changez ici partira dès qu’il revient.'), what: '', after: '' };
  const HERE = '\u0001';
  const said = tn(notes + actions + meetings, 'Continuez normalement : {what} partira dès qu’il revient.', 'Continuez normalement : {what} partiront dès qu’il revient.', { what: HERE });
  const [before, after = ''] = said.split(HERE);
  return { before, what: list(parts), after };
}

export type HeldWords = { title: string; text: string; see: string };
/** What other devices deleted, and that waits for an answer here. The core does not say which one did. */
export function heldWords(held: NonNullable<DeviceSyncStatus['held']>, devices: readonly DeviceSyncDevice[]): HeldWords {
  const parts = [
    held.notes ? tn(held.notes, '{n} note', '{n} notes') : '',
    held.meetings ? tn(held.meetings, '{n} réunion', '{n} réunions') : '',
    held.projects ? tn(held.projects, '{n} projet', '{n} projets') : '',
    held.folders ? tn(held.folders, '{n} dossier', '{n} dossiers') : '',
  ].filter(Boolean);
  const n = held.notes + held.meetings + held.projects + held.folders;
  const what = list(parts);
  const feminine = !held.projects && !held.folders;
  const where = devices.some((d) => d.type === 'phone') ? t('sur un autre appareil') : devices.length > 1 ? t('sur un ordinateur') : t('sur l’ordinateur');
  const title = feminine
    ? tn(n, '{what} supprimée {where}', '{what} supprimées {where}', { what, where })
    : tn(n, '{what} supprimé {where}', '{what} supprimés {where}', { what, where });
  const still = feminine
    ? tn(n, 'Elle est encore sur ce téléphone.', 'Elles sont encore sur ce téléphone.')
    : tn(n, 'Il est encore sur ce téléphone.', 'Ils sont encore sur ce téléphone.');
  const see = parts.length === 1 && n > 1 ? t('Voir les {what}', { what }) : t('Voir la liste');
  return { title, text: `${still} ${t('Rien n’est supprimé ici sans votre accord.')}`, see };
}
