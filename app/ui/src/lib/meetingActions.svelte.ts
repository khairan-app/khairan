// What can be done to a meeting from its page, its row in a list or « Récents », and the entries of
// its right-click menu. Each action answers whether something was saved; the lists follow
// `steno://meetings`.
import { tick } from 'svelte';
import { api } from './api';
import { capabilities } from './capabilities.svelte';
import type { BulkTagRequest } from './components/BulkTagDialog.svelte';
import type { MenuItem } from './components/Menu.svelte';
import { t, tn } from './i18n.svelte';
import { selectItem, type RowSelect } from './contextMenu.svelte';
import { restoredMessage } from './meetingTrash';
import { loadProjects, pickable, projects, projectsReady } from './projects.svelte';
import { navigate, openedId } from './router.svelte';
import type { Meeting } from './types';
import { confirmDialog, promptDialog, selectDialog, toast, toastError } from './ui.svelte';

/** The tags window, hosted by the shell: opened from the meetings list and from « Récents ». */
export const meetingDialogs = $state<{ tagging: BulkTagRequest | null }>({ tagging: null });

export async function renameMeeting(m: Pick<Meeting, 'id' | 'title'>): Promise<boolean> {
  const title = (await promptDialog({ title: t('Renommer la réunion'), value: m.title ?? '', placeholder: t('Titre de la réunion') }))?.trim();
  if (!title || title === m.title) return false;
  try {
    await api.renameMeeting(m.id, title);
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** `hasReport`: whether it has a summary; read from the core when the caller does not know. */
export async function toggleMeetingConfidential(m: Pick<Meeting, 'id' | 'confidential'>, hasReport?: boolean): Promise<boolean> {
  const on = !m.confidential;
  try {
    if (on) {
      const report = hasReport ?? !!(await api.getMeeting(m.id)).report;
      const calls = !capabilities.confidential_summary
        ? t('Plus aucun appel à une IA qui quitte l’ordinateur pour cette réunion : ni compte rendu, ni vérification avec le code et les outils, ni demande.')
        : report
          ? t('Plus aucun appel à une IA qui quitte l’ordinateur pour cette réunion : ni vérification avec le code et les outils, ni demande. Le compte rendu existant, déjà rédigé par votre agent IA, reste consultable ; une nouvelle version ne pourra l’être que par l’IA locale.')
          : t('Plus aucun appel à une IA qui quitte l’ordinateur pour cette réunion : ni vérification avec le code et les outils, ni demande ; son compte rendu ne sera rédigé que par l’IA locale.');
      const ok = await confirmDialog({
        title: t('Marquer comme confidentielle ?'),
        message: `${calls} ${t('S’ils existent, son audio conservé, ses extraits et ses chapitres sont supprimés définitivement.')}`,
        confirm: t('Marquer confidentielle'),
      });
      if (!ok) return false;
    }
    await api.setConfidential(m.id, on);
    toast(on ? t('Réunion marquée confidentielle.') : t('La réunion n’est plus confidentielle.'));
    return true;
  } catch (e) {
    toastError(e);
    return false;
  }
}

const MIXED = 'mixed';

type MovedMeeting = Pick<Meeting, 'id' | 'project_id' | 'confidential'> & { correlated?: boolean };

/** Whether one of these meetings has a summary: the rows of a list do not say it, so they are read
 * until one has it. */
async function anySummary(ms: MovedMeeting[]): Promise<boolean> {
  if (ms.some((m) => m.correlated)) return true;
  for (const m of ms) if ((await api.getMeeting(m.id).catch(() => null))?.report) return true;
  return false;
}

/** « Changer de projet… » for one or several meetings; a confidential project is confirmed first. */
export async function changeMeetingsProject(ms: MovedMeeting[]): Promise<boolean> {
  if (!ms.length) return false;
  // Meetings of different projects: no project is chosen beforehand, « Sans projet » least of all.
  const mixed = ms.some((m) => (m.project_id ?? null) !== (ms[0].project_id ?? null));
  const shared = mixed ? null : (ms[0].project_id ?? null);
  const chosen = await selectDialog({
    title: tn(ms.length, 'Changer le projet de {n} réunion', 'Changer le projet de {n} réunions'),
    label: t('Projet'),
    options: [
      ...(mixed ? [{ value: MIXED, label: t('Projets différents'), disabled: true }] : []),
      { value: '', label: t('Sans projet') },
      ...pickable(await projectsReady(), shared).map((p) => ({ value: String(p.id), label: p.name })),
    ],
    value: mixed ? MIXED : shared === null ? '' : String(shared),
    confirm: t('Changer de projet'),
  });
  if (chosen === null || chosen === MIXED) return false;
  return moveMeetings(ms, chosen ? Number(chosen) : null);
}

/** Puts meetings in the project `to` (`null`: none), after the confirmation a confidential project
 * asks for. The message says when summaries already written were made without this change. */
export async function moveMeetings(ms: MovedMeeting[], to: number | null): Promise<boolean> {
  const exposed = ms.filter((m) => !m.confidential).length;
  // Not read yet, or made since: without it, the confirmation would be skipped.
  if (to !== null && !projects.list.some((p) => p.id === to)) await loadProjects();
  const target = to === null ? null : projects.list.find((p) => p.id === to);
  if (target === undefined) {
    toastError(t('Projet introuvable.'));
    return false;
  }
  if (exposed && target?.confidential) {
    const ok = await confirmDialog({
      title: t('Mettre dans un projet confidentiel ?'),
      message: tn(exposed, '{n} réunion deviendra confidentielle et le restera si elle en sort. S’ils existent, son audio conservé, ses extraits et ses chapitres sont supprimés définitivement.', '{n} réunions deviendront confidentielles et le resteront si elles en sortent. S’ils existent, leur audio conservé, leurs extraits et leurs chapitres sont supprimés définitivement.'),
      confirm: t('Changer de projet'),
    });
    if (!ok) return false;
  }
  try {
    const n = await api.setMeetingsProject(ms.map((m) => m.id), to);
    if (n) {
      const done = tn(n, 'Projet changé pour {n} réunion.', 'Projet changé pour {n} réunions.');
      const kept = await anySummary(ms.filter((m) => (m.project_id ?? null) !== to));
      toast(kept ? `${done} ${t('Les comptes rendus déjà rédigés gardent l’ancien contexte.')}` : done, 'ok');
    }
    return n > 0;
  } catch (e) {
    toastError(e);
    return false;
  }
}

/** What of this meeting's summary is waiting or being written: the trash drops it. */
async function summaryUnderWay(id: string): Promise<'report' | 'correlate' | null> {
  try {
    const c = await api.getMeetingContext(id);
    const kinds = [...(c?.in_progress ?? []), c?.quota?.kind, c?.report_at ? 'report' : null];
    return kinds.includes('report') ? 'report' : kinds.includes('correlate') ? 'correlate' : null;
  } catch {
    return null;
  }
}

/**
 * Moves a meeting to the trash, without a question: « Annuler » brings it back, to its page when
 * the user was on it and has not moved since, and asks again for the summary that was dropped.
 */
export async function deleteMeeting(m: Pick<Meeting, 'id' | 'project_id'>): Promise<boolean> {
  const writing = await summaryUnderWay(m.id);
  const page = openedId('meetings') === m.id ? location.hash : null;
  // The meeting's page is left first: still shown, it would read the meeting again while it goes and
  // say « introuvable ». `left`: where that leaves the user, the only place « Annuler » moves from.
  let left: string | null = null;
  if (openedId('meetings') === m.id) {
    navigate('/meetings');
    left = location.hash;
    await tick();
  }
  const back = () => {
    if (page && left && location.hash === left) navigate(page.slice(1));
  };
  let trashed: boolean;
  try {
    ({ trashed } = await api.trashMeeting(m.id));
  } catch (e) {
    back();
    toastError(e);
    return false;
  }
  if (!trashed) {
    toast(t('Réunion prévue vide supprimée.'));
    return true;
  }
  const undo = async () => {
    try {
      const restored = await api.restoreMeeting(m.id);
      back();
      const said = restoredMessage(restored, m.project_id != null);
      if (writing === 'report') {
        await api.regenerateReport(m.id);
        toast(`${said} ${t('Son compte rendu est relancé.')}`, 'ok');
      } else if (writing === 'correlate') {
        await api.correlate(m.id);
        toast(`${said} ${t('La vérification avec le code et les outils est relancée.')}`, 'ok');
      } else toast(said, 'ok');
    } catch (e) {
      toastError(e);
    }
  };
  const said =
    writing === 'report'
      ? t('Réunion déplacée dans la corbeille. Son compte rendu en cours est abandonné : « Annuler » le relance.')
      : writing === 'correlate'
        ? t('Réunion déplacée dans la corbeille. Sa vérification avec le code et les outils, en cours, est abandonnée : « Annuler » la relance.')
        : t('Réunion déplacée dans la corbeille.');
  toast(said, 'info', { action: { label: t('Annuler'), run: () => void undo() }, duration: 10_000 });
  return true;
}

/** The tags of one meeting, read first: the rows of planned meetings do not carry them. */
async function editTags(m: Pick<Meeting, 'id'>) {
  try {
    meetingDialogs.tagging = { ids: [m.id], tags: (await api.getMeeting(m.id)).tags ?? [] };
  } catch (e) {
    toastError(e);
  }
}

/** The menu of one meeting. `select`: where rows can be checked; a planned meeting never can. */
export function meetingMenu(m: Meeting, o: { select?: RowSelect } = {}): MenuItem[] {
  const isLive = m.status === 'live';
  return [
    { label: t('Ouvrir'), icon: 'meetings', action: () => navigate(`/meetings/${m.id}`) },
    ...(o.select && m.status !== 'planned' ? [selectItem(o.select)] : []),
    { label: t('Renommer…'), icon: 'pencil', action: () => void renameMeeting(m), separatorBefore: true },
    { label: t('Changer de projet…'), icon: 'project', action: () => void changeMeetingsProject([m]) },
    { label: t('Étiquettes…'), icon: 'tag', action: () => editTags(m) },
    { label: m.confidential ? t('Lever la confidentialité') : t('Marquer confidentielle'), icon: 'lock', action: () => void toggleMeetingConfidential(m) },
    {
      label: t('Supprimer'),
      icon: 'trash',
      action: () => void deleteMeeting(m),
      separatorBefore: true,
      danger: true,
      // Listening never stops on its own.
      disabled: isLive,
      title: isLive ? t('Arrêtez l’écoute pour supprimer cette réunion') : undefined,
    },
  ];
}
