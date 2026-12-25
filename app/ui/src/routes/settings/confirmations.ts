// The two questions of the Settings screen (#1268).

import { api } from '../../lib/api';
import { agentName } from '../../lib/agents';
import { t, tn } from '../../lib/i18n.svelte';
import type { Settings } from '../../lib/types';
import { confirmDialog } from '../../lib/ui.svelte';
import { shortensAudio, shortensTranscripts } from './risks';

export function confirmAgents(destinations: string[]): Promise<boolean> {
  const names = destinations.map((d) => (d.startsWith('custom:') ? d.slice('custom:'.length) : agentName(d, []))).join(', ');
  return confirmDialog({
    title: t('Envoyer le texte à {agent} ?', { agent: names }),
    message: t('À partir de maintenant, du texte de vos réunions part vers {agent}. Les réunions et projets confidentiels ne sont pas concernés.', { agent: names }),
    confirm: t('Envoyer à cet agent'),
  });
}

/** Above this, the dialog says « plus de ». */
const COUNTED = 100;

/** Meetings whose transcripts the new retention would delete; `null` when it cannot be told. */
async function expiring(before: number | null, after: number): Promise<number | null> {
  const ago = (days: number) => new Date(Date.now() - days * 86_400_000).toISOString();
  try {
    const list = await api.listMeetings({ to: ago(after), ...(before ? { from: ago(before) } : {}), planned: false, limit: COUNTED + 1 });
    return list.length;
  } catch {
    return null;
  }
}

export async function confirmShorter(from: Settings, to: Settings): Promise<boolean> {
  const lines: string[] = [];
  if (shortensTranscripts(from, to)) {
    const days = to.privacy.transcript_retention_days!;
    lines.push(tn(days, 'Les transcriptions et l’audio conservé des réunions de plus de {n} jour seront supprimés au prochain nettoyage (dans les 6 heures au plus).', 'Les transcriptions et l’audio conservé des réunions de plus de {n} jours seront supprimés au prochain nettoyage (dans les 6 heures au plus).'));
    const n = await expiring(from.privacy.transcript_retention_days, days);
    if (n && n > COUNTED) lines.push(t('Plus de {n} réunions sont concernées.', { n: COUNTED }));
    else if (n) lines.push(tn(n, '{n} réunion est concernée.', '{n} réunions sont concernées.'));
  }
  if (shortensAudio(from, to)) {
    const days = to.privacy.audio_retention_days;
    lines.push(
      days === 0
        ? t('Les fichiers audio temporaires des réunions déjà traitées seront supprimés.')
        : tn(days, 'Les fichiers audio temporaires de plus de {n} jour seront supprimés.', 'Les fichiers audio temporaires de plus de {n} jours seront supprimés.'),
    );
  }
  lines.push(t('Cette suppression est irréversible.'));
  return confirmDialog({ title: t('Conserver moins longtemps ?'), message: lines.join(' '), confirm: t('Raccourcir'), danger: true });
}
