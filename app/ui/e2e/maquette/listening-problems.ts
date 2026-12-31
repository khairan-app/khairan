// What the core says when listening has a problem (`capture_notice`, `last_error`), put in the fake backend: made-up and
// long, with a path that has no space to break at, as a system error can give.
import type { Page } from '@playwright/test';

export const NOTICE =
  'Windows ne laisse pas Khairan écouter Microsoft Teams seul : tout ce que joue la même sortie audio est transcrit, notifications et autres apps comprises.';
export const FAILURE =
  'Khairan ne peut pas écouter. Réinstallez Khairan, puis relancez-le (/opt/exemple/khairan/composants/programme-qui-ecoute-la-reunion-introuvable).';

export async function tellProblems(page: Page, live: { capture_notice: string | null; last_error: string | null } = { capture_notice: NOTICE, last_error: FAILURE }) {
  await page.evaluate(
    (l) => (window as unknown as { __stenoMock: { recorder(o: { live: unknown }): void } }).__stenoMock.recorder({ live: l }),
    live,
  );
}

// The longest that the core really sends in each language. Both at once: nobody of the call is heard yet, and the
// computer is behind, with the longest list of apps that a message holds (72 characters). Alone: the program that listens stops opening during a meeting, which clears the notice.
export const LONGEST = {
  fr: {
    both: {
      capture_notice:
        'Seul votre micro est transcrit pour l’instant : aucun son ne vient de Microsoft Teams, Slack, Zoom, Webex, Discord, Signal, WhatsApp, Telegram. Les autres participants le seront dès qu’on les entendra. Appel dans une autre app (un navigateur…) ? Cochez-la dans Réglages → Audio & transcription.',
      last_error:
        'La transcription a 120 s de retard : cet ordinateur ne transcrit pas aussi vite que la réunion avance. Les phrases arrivent en retard ; fermer d’autres applications peut aider.',
    },
    short: { capture_notice: null, last_error: 'Le micro choisi n’est pas branché : micro par défaut utilisé.' },
    alone: {
      capture_notice: null,
      last_error:
        'Khairan ne peut pas écouter. Windows ne trouve pas son programme khairan-audio.exe ou refuse de l’ouvrir, sans doute à cause d’un antivirus. Autorisez ce programme, réinstallez Khairan s’il a été supprimé, puis réessayez. (Le fichier spécifié est introuvable. (os error 2))',
    },
  },
  en: {
    both: {
      capture_notice:
        'Only your microphone is transcribed for now: no sound comes from Microsoft Teams, Slack, Zoom, Webex, Discord, Signal, WhatsApp, Telegram. The other participants will be too, as soon as they are heard. Call in another app (a browser…)? Tick it in Settings → Audio & transcription.',
      last_error:
        'Transcription is 120 s behind: this computer cannot transcribe as fast as the meeting goes. Sentences arrive late; closing other applications may help.',
    },
    short: { capture_notice: null, last_error: 'The chosen microphone is not plugged in: using the default microphone.' },
    alone: {
      capture_notice: null,
      last_error:
        'Khairan cannot listen. Windows does not find its program khairan-audio.exe or refuses to open it, probably because of an antivirus. Allow this program, reinstall Khairan if it was deleted, then try again. (The system cannot find the file specified. (os error 2))',
    },
  },
};
