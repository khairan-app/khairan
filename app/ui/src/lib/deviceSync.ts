// Sync between the user's own devices (Settings › « Synchronisation »): pure helpers over the state the
// core gives (`device_sync_status`): what the lines say, which addresses a code carries, its time left.
import { dayLabel, sinceDay, time } from './format';
import { locale, t, tk, tn } from './i18n.svelte';
import type { DeviceSyncAddress, DeviceSyncDevice, DeviceSyncService, DeviceSyncSpaceChoice, DeviceSyncStatus } from './types';

/** The phone app does not exist yet. `true` shows its steps and the QR code above the code to copy (`SyncCode.svelte`). */
export const PHONE_APP: boolean = false;

/** The line under a device's name. */
export function deviceLine(d: DeviceSyncDevice): string {
  if (d.error) return d.error;
  switch (d.state) {
    case 'syncing':
      return t('Synchronisation en cours…');
    case 'never':
      return t('Jamais relié depuis son ajout');
    case 'unreachable': {
      if (!d.last_at) return t('Hors de portée');
      const when = sinceDay(d.last_at);
      // A phone is in touch only while Khairan is open on it: away is where it usually is, and nothing to look into.
      return d.type === 'phone' ? t('Dernière synchronisation : {when}', { when }) : t('Hors de portée depuis {when}', { when });
    }
  }
  switch (d.via) {
    case 'wifi':
      return t('Relié par le Wi-Fi, à jour');
    case 'tailscale':
      return t('Relié par Tailscale, à jour');
    case 'space':
      return t('Par votre espace en ligne, à jour');
    default:
      return t('À jour');
  }
}

/** What to update when a device has another version of Khairan; not next to an error, which comes first. */
export function versionLine(d: DeviceSyncDevice): string | null {
  if (d.error || d.version === 'same') return null;
  return d.version === 'older'
    ? t('Sa version de Khairan est plus ancienne. Mettez-la à jour pour qu’il reçoive tout.')
    : t('Sa version de Khairan est plus récente. Mettez à jour Khairan sur cet ordinateur pour tout recevoir.');
}

/** A way another device can join this computer by, as `device_sync_new_code` names them. */
export type CodeWay = DeviceSyncAddress['kind'];
export type CodeWays = Record<CodeWay, boolean>;

const WAYS: { kind: CodeWay; label: string }[] = [
  { kind: 'wifi', label: 'Wi-Fi' },
  { kind: 'tailscale', label: 'Tailscale' },
];

/** One checkbox per way the computer has an address for, with it (or them: a cable and the Wi-Fi). */
export function addressRows(addresses: DeviceSyncAddress[]): { kind: CodeWay; label: string; value: string }[] {
  return WAYS.map((w) => ({ ...w, value: addresses.filter((a) => a.kind === w.kind).map((a) => a.value).join(', ') })).filter((r) => r.value);
}

/** What is ticked: every way there is, but those the user unticked; all of them again if none would be left. */
export function codeWays(addresses: DeviceSyncAddress[], unticked: CodeWay[]): CodeWays {
  const given = (kind: CodeWay) => addresses.some((a) => a.kind === kind);
  const ways = { wifi: given('wifi') && !unticked.includes('wifi'), tailscale: given('tailscale') && !unticked.includes('tailscale') };
  return ways.wifi || ways.tailscale ? ways : { wifi: given('wifi'), tailscale: given('tailscale') };
}

/** Whether `kind` is the last way ticked, which stays so: a code without an address leads nowhere. */
export function onlyWay(ways: CodeWays, kind: CodeWay): boolean {
  return ways[kind] && !(ways.wifi && ways.tailscale);
}

/** Whole seconds a code is still good for; 0 once it is over. */
export function secondsLeft(expiresAt: string, now: number): number {
  const s = Math.ceil((Date.parse(expiresAt) - now) / 1000);
  return s > 0 ? s : 0;
}

/** « 340 sur 1 200 ». */
export function progressLabel(p: { done: number; total: number }): string {
  const n = (x: number) => x.toLocaleString(locale());
  return t('{done} sur {total}', { done: n(p.done), total: n(p.total) });
}

/** What the deletion guard holds: « 25 notes et 3 réunions ont été supprimées sur un autre appareil. » */
export function heldLabel({ notes, meetings, projects, folders }: NonNullable<DeviceSyncStatus['held']>): string {
  const counted = [
    notes ? tn(notes, '{n} note', '{n} notes') : '',
    meetings ? tn(meetings, '{n} réunion', '{n} réunions') : '',
    projects ? tn(projects, '{n} projet', '{n} projets') : '',
    folders ? tn(folders, '{n} dossier', '{n} dossiers') : '',
  ].filter(Boolean);
  const what = new Intl.ListFormat(locale(), { type: 'conjunction' }).format(counted);
  const n = notes + meetings + projects + folders;
  // In French a note and a meeting are feminine; one project or one folder makes the whole masculine.
  return projects || folders
    ? tn(n, '{what} a été supprimé sur un autre appareil.', '{what} ont été supprimés sur un autre appareil.', { what })
    : tn(n, '{what} a été supprimée sur un autre appareil.', '{what} ont été supprimées sur un autre appareil.', { what });
}

const SERVICES: Record<DeviceSyncService, string> = {
  icloud: 'iCloud',
  google_drive: 'Google Drive',
  onedrive: 'OneDrive',
  dropbox: 'Dropbox',
  nextcloud: 'Nextcloud',
  folder: tk('Dossier'),
};
export function serviceName(service: DeviceSyncService): string {
  return t(SERVICES[service] ?? SERVICES.folder);
}

/** The online spaces to choose from, with their folder when a service is there twice (two accounts). */
export function spaceOptions(choices: DeviceSyncSpaceChoice[]): { value: string; label: string }[] {
  const twice = (s: DeviceSyncService) => choices.filter((c) => c.service === s).length > 1;
  return choices.map((c) => ({ value: c.dir, label: twice(c.service) ? `${serviceName(c.service)} (${c.dir})` : serviceName(c.service) }));
}

/** How the online space goes, in one line. */
export function spaceLine(s: NonNullable<DeviceSyncStatus['space']>): string {
  if (s.state === 'missing') return s.error ?? t('Dossier introuvable. La synchronisation reprend quand il revient.');
  if (s.state === 'error') return s.error ?? t('Khairan n’arrive pas à utiliser ce dossier.');
  return s.last_at ? t('Dernière synchronisation : {when}', { when: `${dayLabel(s.last_at)} · ${time(s.last_at)}` }) : t('Pas encore synchronisé');
}
