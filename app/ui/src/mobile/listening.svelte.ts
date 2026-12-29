// The meetings that the user's computers listen to, or listened to and that something was asked about: a card or a line on
// « Aujourd’hui » and a screen of their own (`ListeningCover.svelte`), from which the computer is asked. What is said there never comes
// to this phone before the meeting itself.
import { t } from '../lib/i18n.svelte';
import type { DeviceSyncDevice, DeviceSyncElsewhere } from '../lib/types';
import { toast } from '../lib/ui.svelte';
import { callAppName } from './calls';
import { onSync, sync } from './sync.svelte';
import { answerersOf, awayWords, canAnswer, type SyncLine } from './syncWords';
import { isRoom } from './toRecord';

/** `open`: the meeting whose screen is open, by what the user's devices call it. */
export const listening = $state<{ open: string | null }>({ open: null });

/** A meeting that `computer` has. */
export type There = DeviceSyncElsewhere & { computer: DeviceSyncDevice };
function all(): There[] {
  const { devices = [], elsewhere = [] } = sync.status ?? {};
  return elsewhere.flatMap((m) => {
    const computer = devices.find((d) => d.id === m.device);
    return computer ? [{ ...m, computer }] : [];
  });
}
/** The one that the devices call `meeting`. */
export const elsewhere = (meeting: string): There | null => all().find((m) => m.meeting === meeting) ?? null;

/** Its computer is not heard, or no longer answers. */
const isAway = (m: There): boolean => m.state === 'away' || (m.state === 'over' && !canAnswer(m.computer));
/** Nothing says yet that it is out of reach: the app has just come back, and what it listens to is heard a moment after it is found. */
const isSought = (m: There): boolean => sync.looking || (m.state === 'away' && canAnswer(m.computer));

/** Those that may answer what is asked about `meeting`, named as here or as the devices do: the one that has it and no other, until it
 * comes. */
export function mayAnswer(meeting: string): DeviceSyncDevice[] {
  const m = elsewhere(meeting);
  return m && !m.here ? [m.computer] : answerersOf(sync.status);
}
/** The one of them that does. `away`: a question would wait here for it. */
export function whoAnswers(meeting: string): { computer: DeviceSyncDevice | null; away: boolean } {
  const m = elsewhere(meeting);
  if (!m || m.here) return { computer: sync.answerer, away: sync.answererAway };
  return { computer: m.computer, away: isAway(m) && !isSought(m) };
}

/** Listened to now. */
export const listened = (): There[] => all().filter((m) => m.state === 'listening' || m.state === 'paused');

/** One that was on the screen does not go because its computer is not heard for a moment. */
const LOST_MS = 10 * 60_000;
/** Still to come: something was asked about it, or its computer was heard a moment ago. */
export const awaited = (now: Date): There[] =>
  all().filter((m) => !m.here && ((m.state === 'over' && m.asked > 0) || (m.state === 'away' && (m.asked > 0 || (!!m.heard_at && now.getTime() - Date.parse(m.heard_at) < LOST_MS)))));

/** Where it is listened to, or that its computer is not heard. */
export function whereLine(m: There): SyncLine {
  const { name } = m.computer;
  if (isAway(m)) return { text: isSought(m) ? t('Recherche de {name}…', { name }) : awayWords(name), on: false };
  const app = isRoom(m) ? null : callAppName(m.call_app);
  return { text: app ? t('Sur {name}, par {app}', { name, app }) : t('Sur {name}', { name }), on: true };
}

/** Closes the screen of a meeting that is gone: nothing more will come of it. */
export function followListening(): () => void {
  let before = all();
  return onSync(({ devices }) => {
    const { open } = listening;
    const gone = before.find((m) => m.meeting === open);
    before = all();
    if (!open || elsewhere(open)) return;
    listening.open = null;
    // Never shown, or its computer is one of the user's devices no longer: there is nothing to say.
    if (!gone || !devices.some((d) => d.id === gone.device)) return;
    const why = t('Cette réunion n’est plus à suivre ici : sur {name}, elle est vide, supprimée ou confidentielle.', { name: gone.computer.name });
    toast(gone.asked > 0 ? `${why} ${t('Vos questions à son sujet ne sont plus sur ce téléphone.')}` : why);
  });
}
