// The summary of a meeting asked of the computer from this phone: where it stands, and its words.
import { t } from '../lib/i18n.svelte';
import { toastError } from '../lib/ui.svelte';
import { agree } from './aiAgreement.svelte';
import { askedReports, askReport, type AskedReport } from './native';
import { sync } from './sync.svelte';

function words({ computer: name, state }: AskedReport, writing: boolean): { title: string; text: string } {
  if (state === 'failed') return { title: t('Le compte rendu n’a pas pu être écrit'), text: t('Ouvrez cette réunion sur « {name} » pour savoir pourquoi.', { name }) };
  if (state === 'writing') return { title: t('Compte rendu en cours'), text: t('{name} l’écrit avec son IA. Vous pouvez quitter Khairan : vous le trouverez ici en revenant.', { name }) };
  const text = sync.away
    ? t('{name} est hors de portée. La demande partira dès qu’il revient, avec Khairan ouvert ici.', { name })
    : writing
      ? t('La demande partira vers « {name} » avec le texte.', { name })
      : t('La demande part vers « {name} ». Gardez Khairan ouvert un instant.', { name });
  return { title: t('Compte rendu demandé'), text };
}

/** For the meeting `id()`, asked for again each time it is read. Made as its component is. `writing`: its text is still
 * being written here. */
export function summaryAsked(id: () => string, writing: () => boolean = () => false) {
  let asked = $state.raw<AskedReport | null>(null);
  let asking = $state(false);
  let turns = 0;
  /** Asked twice, the first answer may come last. */
  const read = (of: string) => {
    const my = ++turns;
    return askedReports().then((all) => void (my === turns && of === id() && (asked = all.find((a) => a.meeting_id === of) ?? null)), () => {});
  };
  // What becomes of it is told with the meetings, which are read again then.
  $effect(() => void read(id()));
  return {
    /** `null`: it was not asked for. */
    get state() {
      return asked?.state ?? null;
    },
    get words() {
      return asked && words(asked, writing());
    },
    /** The question is on its way: not twice. */
    get asking() {
      return asking;
    },
    async ask(): Promise<void> {
      const name = sync.computer?.name;
      const message = name && t('L’IA choisie sur « {name} » lira le texte de cette réunion et les notes que vous y avez prises. Ils sont envoyés à l’entreprise qui propose cette IA, sauf si c’est une IA locale. Le son n’est jamais envoyé. Khairan ne vous le demandera qu’une fois.', { name });
      if (!(await agree(message, t('Demander le compte rendu')))) return;
      asking = true;
      try {
        await askReport(id());
        await read(id());
      } catch (e) {
        toastError(e);
      } finally {
        asking = false;
      }
    },
  };
}
