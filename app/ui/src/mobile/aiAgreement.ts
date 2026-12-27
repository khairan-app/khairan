// Whether an AI may read a meeting of this phone. Asked once, before the first time one would.
import { t } from '../lib/i18n.svelte';
import { confirmDialog } from '../lib/ui.svelte';
import { agreedToAi } from './native';

const AGREED = 'khairan.phone.ai.agreed';
function agreed(): boolean {
  try {
    return localStorage.getItem(AGREED) !== null;
  } catch {
    // Storage unavailable: asked each time.
    return false;
  }
}

/** The user is told by `message` which AI it is, what it reads and where that goes, then says so, once for all they will ask. The
 * App Store and Google Play ask for it, and closing the question is no. No message: there is no AI to speak of. */
export async function agree(message: string | undefined, confirm: string): Promise<boolean> {
  if (agreed()) return true;
  if (!message || !(await confirmDialog({ title: t('Faire lire cette réunion par une IA ?'), message, confirm }))) return false;
  try {
    localStorage.setItem(AGREED, '1');
  } catch {
    // As above.
  }
  sayAgreed();
  return true;
}

/** The app keeps it too, for the watch: nothing is asked of an AI from there before (`app/mobile/src/wrist.rs`). */
export function sayAgreed(): void {
  if (agreed()) void agreedToAi().catch(() => {});
}
