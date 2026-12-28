import { t } from '../lib/i18n.svelte';
import type { Page, SettingsPart, Tab } from './nav.svelte';

export const tabName = (tab: Tab): string =>
  ({ today: t('Aujourd’hui'), notes: t('Notes'), meetings: t('Réunions'), actions: t('Actions') })[tab];

/** What the way back to a page is called; `null`: the tab's own page. */
export function pageName(page: Page | null, tab: Tab): string {
  switch (page?.kind) {
    case undefined:
      return tabName(tab);
    case 'note':
    case 'history':
      return t('Note');
    case 'days':
      return t('Notes du jour');
    case 'action':
      return t('Action');
    case 'meeting':
    case 'example':
      return t('Réunion');
    case 'search':
      return t('Recherche');
    case 'trash':
      return t('Corbeille');
    case 'link':
    case 'linked':
    case 'sync':
    case 'device':
      return t('Synchronisation');
    case 'import':
      return t('Importer');
    case 'held':
      return t('Suppressions');
    case 'settings':
      return page.part ? partName(page.part) : t('Réglages');
  }
}

/** What a page is called beside another. */
export const paneName = (page: Page): string => pageName(page, 'today');

function partName(part: SettingsPart): string {
  const names: Record<SettingsPart, string> = {
    appearance: t('Apparence'),
    colours: t('Couleurs'),
    language: t('Langue'),
    calendar: t('Agenda'),
    mic: t('Micro'),
    transcription: t('Transcription vocale'),
    watch: t('Montre'),
    privacy: t('Confidentialité'),
    export: t('Exporter'),
    about: t('À propos'),
    licences: t('Licences'),
  };
  return names[part];
}
