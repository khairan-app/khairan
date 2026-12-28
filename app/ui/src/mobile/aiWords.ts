// The AIs that read what this phone asks of a computer: how they are named before the user agrees, and once they did.
import { locale, t } from '../lib/i18n.svelte';
import type { DeviceSyncAi, DeviceSyncDevice } from '../lib/types';

const listed = (parts: string[], type: 'conjunction' | 'disjunction') => new Intl.ListFormat(locale(), { type }).format(new Set(parts));
/** « Claude Code (Anthropic) ». One the user set up may have no company, and a command of theirs has no name. */
const named = ({ name, company }: DeviceSyncAi, unnamed: string) => (name && company ? `${name} (${company})` : (name ?? unnamed));

/** Before the first time: which of `ais` would read what, on which computer, and where that goes. One line for each. */
export function askWords(ais: readonly DeviceSyncAi[], computers: readonly DeviceSyncDevice[]): string {
  const companies = ais.flatMap((a) => (a.name && a.company ? [a.company] : []));
  const told = companies.length === ais.length;
  const unnamed = ais.some((a) => a.name) ? t('une autre IA') : t('l’IA choisie');
  const who = listed(ais.map((a) => (told ? a.name! : named(a, unnamed))), 'disjunction');
  return [
    computers.length === 1
      ? t('Sur « {name} », {ais} lira vos questions, le texte de cette réunion, vos notes et, si besoin, vos autres réunions et ce que vous lui laissez lire sur cet ordinateur.', { name: computers[0].name, ais: who })
      : t('Sur l’un de vos ordinateurs, {ais} lira vos questions, le texte de cette réunion, vos notes et, si besoin, vos autres réunions et ce que vous lui laissez lire sur cet ordinateur.', { ais: who }),
    told
      ? t('Ce qui est lu est envoyé à l’entreprise qui propose cette IA : {companies}.', { companies: listed(companies, 'disjunction') })
      : t('Ce qui est lu est envoyé à l’entreprise qui propose cette IA, sauf si c’est une IA locale.'),
    `${t('Le son et ce qui est confidentiel ne partent jamais.')} ${t('Khairan ne vous le redemandera que pour une autre IA.')}`,
  ].join('\n');
}

/** Those the user agreed to, in « Confidentialité ». */
export const agreedWords = (ais: readonly DeviceSyncAi[]): string => listed(ais.map((a) => named(a, t('l’IA choisie sur votre ordinateur'))), 'conjunction');
