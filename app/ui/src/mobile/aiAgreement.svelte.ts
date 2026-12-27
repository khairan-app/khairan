// Which AIs may read what the user asks about their meetings: each is named before the first time it would, and all are taken back in
// « Confidentialité ».
import { t } from '../lib/i18n.svelte';
import type { DeviceSyncAi, DeviceSyncDevice } from '../lib/types';
import { confirmDialog } from '../lib/ui.svelte';
import { askWords } from './aiWords';
import { agreeToAi } from './native';
import { sync } from './sync.svelte';
import { answerersOf, computersOf } from './syncWords';

const AGREED = 'khairan.phone.ai.agreed';
/** An earlier version kept `1`, whichever AI it was: the user is asked again. */
function kept(): readonly DeviceSyncAi[] {
  try {
    const ais: unknown = JSON.parse(localStorage.getItem(AGREED) ?? '');
    return Array.isArray(ais) ? ais : [];
  } catch {
    // None yet, or storage unavailable: asked each time.
    return [];
  }
}
let agreed = $state.raw(kept());
export const agreedAis = () => agreed;

const among = (all: readonly DeviceSyncAi[], a: DeviceSyncAi) => all.some((b) => a.name === b.name && a.company === b.company);

/** The user is told which AIs would read, what, and which companies that goes to, then says so, once for each. The App Store and Google
 * Play ask for it, and closing the question is no. Nothing to agree to: what is read stays on the computer, or there is none, and the core
 * says so. */
export async function agree(use: keyof DeviceSyncDevice['ai'], confirm: string): Promise<boolean> {
  if (!sync.status) return false;
  const computers = (use === 'question' ? answerersOf : computersOf)(sync.status).filter((d) => d.ai[use].length);
  const ais = computers.flatMap((d) => d.ai[use]).reduce<DeviceSyncAi[]>((all, a) => (among(all, a) ? all : [...all, a]), []);
  const others = ais.filter((a) => !among(agreed, a));
  if (!others.length) return true;
  if (!(await confirmDialog({ title: t('Faire lire cette réunion par une IA ?'), message: askWords(ais, computers), confirm }))) return false;
  try {
    const all = [...agreed, ...others];
    localStorage.setItem(AGREED, JSON.stringify(all));
    agreed = all;
  } catch {
    // As above.
  }
  sayAgreed();
  return true;
}

/** The app keeps them too, for the watch: nothing is asked of another AI from there (`app/mobile/src/wrist.rs`). */
export function sayAgreed(): void {
  if (agreed.length) void agreeToAi(agreed).catch(() => {});
}

/** The user takes it back. The app comes first: it gives up what was asked and is not done, and the watch asks no more. */
export async function withdraw(): Promise<void> {
  await agreeToAi([]);
  localStorage.removeItem(AGREED);
  agreed = [];
}
