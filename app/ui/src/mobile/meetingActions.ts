// What a meeting's menu does on the phone. The screens follow `steno://meetings`.
import { api } from '../lib/api';
import { copyRich, plainText, reportHtml } from '../lib/exporting';
import { longDate } from '../lib/format';
import { i18n, t } from '../lib/i18n.svelte';
import { withoutTitle } from '../lib/report';
import type { Meeting, MeetingDetail } from '../lib/types';
import { confirmDialog, toast, toastError } from '../lib/ui.svelte';
import { sharePdf, shareText } from './native';
import { letOut, paper, textOrPdf } from './noteActions';
import { time } from './numbers';

export const meetingTitle = (m: Pick<Meeting, 'title'>) => m.title?.trim() || t('Réunion sans titre');
const dateOf = (m: Pick<Meeting, 'started_at'>) => t('{date} à {time}', { date: longDate(m.started_at), time: time(m.started_at) });
/** The summary as read: its corrected text when it was corrected. */
export const reportText = (d: MeetingDetail) => d.corrected_report || d.report?.markdown || '';
/** What leaves the app starts with the title and the date of the meeting. */
const sentReport = (d: MeetingDetail) => withoutTitle(reportText(d));

export async function shareReport(d: MeetingDetail): Promise<void> {
  const how = await textOrPdf('PDF');
  if (!how) return;
  try {
    if (!(await letOut(d.meeting.confidential, 'meeting'))) return;
    const title = meetingTitle(d.meeting);
    const date = dateOf(d.meeting);
    if (how === 'pdf') return await sharePdf(title, paper(i18n.lang, title, reportHtml(title, date, sentReport(d))));
    const done = await shareText(title, `${title} · ${date}\n\n${plainText(sentReport(d))}`);
    if (done === 'copied') toast(t('Compte rendu copié.'), 'ok');
  } catch (e) {
    toastError(e);
  }
}

export async function copyReport(d: MeetingDetail): Promise<void> {
  const title = meetingTitle(d.meeting);
  const date = dateOf(d.meeting);
  if (await copyRich(reportHtml(title, date, sentReport(d)), `${title} · ${date}\n\n${plainText(sentReport(d))}`)) toast(t('Compte rendu copié.'), 'ok');
  else toastError(t('Copie impossible.'));
}

export async function setMeetingConfidential(m: Pick<Meeting, 'id'>, on: boolean): Promise<boolean> {
  try {
    if (on) {
      const ok = await confirmDialog({
        title: t('Marquer comme confidentielle ?'),
        message: `${t('Verrouillée aussi sur vos autres appareils : plus jamais lue par une IA, ni synchronisée.')} ${t('S’ils existent, son audio conservé, ses extraits et ses chapitres sont supprimés définitivement.')}`,
        confirm: t('Marquer confidentielle'),
      });
      if (!ok) return false;
    }
    await api.setConfidential(m.id, on);
    toast(on ? t('Réunion marquée confidentielle.') : t('La réunion n’est plus confidentielle.'), 'ok');
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}
