// « Associer à une réunion prévue… » (#1173), from a note's menus: asks which coming meeting, among
// the planned ones and the calendar's events, and cites the note at the top of its notes. The note
// itself is neither moved nor copied.
import { api } from './api';
import { time, upcomingDay } from './format';
import { t } from './i18n.svelte';
import { navigate } from './router.svelte';
import type { Upcoming } from './types';
import { selectDialog, toast, toastError } from './ui.svelte';

/** How far ahead the calendar is read: a meeting is prepared days before, not months. */
const DAYS = 14;

type Choice = { value: string; label: string; at: string };

/** The coming meetings a note can go to, soonest first: planned ones, then events not prepared yet. */
export function meetingChoices(up: Upcoming, now = Date.now()): Choice[] {
  const label = (title: string, at: string) => `${title} · ${upcomingDay(at)} ${time(at)}`;
  const planned = up.planned.map((m) => ({ value: `m:${m.id}`, label: label(m.title ?? t('Réunion sans titre'), m.started_at), at: m.started_at }));
  const events = up.events
    // An event whose meeting was already held, or is being listened to, has no notes to prepare.
    .filter((e) => !e.all_day && e.meeting_id === null && Date.parse(e.end) > now)
    .map((e) => ({ value: `e:${e.id}`, label: label(e.title || t('Sans titre'), e.start), at: e.start }));
  return [...planned, ...events].sort((a, b) => Date.parse(a.at) - Date.parse(b.at));
}

export async function attachToPlannedMeeting(memo: { id: number; confidential: boolean }): Promise<void> {
  try {
    const up = await api.upcoming(DAYS);
    const options = meetingChoices(up);
    if (!options.length) {
      toast(t('Aucune réunion à venir : prévoyez-en une dans Réunions, puis associez-lui cette note.'));
      return;
    }
    const chosen = await selectDialog({
      title: t('Associer à une réunion prévue'),
      message: memo.confidential
        ? t('La note sera citée en tête des notes de la réunion. Confidentielle, elle sera masquée dans le compte rendu, les exports et les partages.')
        : t('La note sera citée en tête des notes de la réunion. Elle n’est ni déplacée ni copiée.'),
      label: t('Réunion'),
      options,
      confirm: t('Associer'),
    });
    if (!chosen) return;
    let id = chosen.slice(2);
    if (chosen.startsWith('e:')) {
      const e = up.events.find((x) => x.id === id);
      if (!e) return;
      id = (await api.planMeeting(e.title, e.start, e.id)).id;
    }
    await api.attachMemoToMeeting(memo.id, id);
    toast(t('Note associée à la réunion.'), 'info', { action: { label: t('Voir'), run: () => navigate(`/meetings/${id}`) } });
  } catch (e) {
    toastError(e);
  }
}
