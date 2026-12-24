// What a save would do that cannot be taken back by putting the control where it was: the text of
// meetings goes to another agent, or something is kept less long (#1268).

import type { Settings } from '../../lib/types';

/** What receives the text for one use: an agent's id, a custom command's program, or nothing yet. */
type Destination = string | null;
export type Destinations = Record<string, Destination>;

const TIERS = ['search', 'summary', 'quick'] as const;

/** The program of a custom command: its first word, without its quotes. */
export function program(command: string): string {
  const m = /^\s*(?:"([^"]*)"|'([^']*)'|(\S+))/.exec(command);
  return m?.[1] ?? m?.[2] ?? m?.[3] ?? '';
}

export function destinations(s: Settings): Destinations {
  const to = (agent: string): Destination => {
    if (!agent || agent === 'local') return agent || null;
    if (agent !== 'custom') return agent;
    const p = program(s.agent.custom_command ?? '');
    return p ? `custom:${p}` : null;
  };
  const out: Destinations = { main: to(s.agent.provider), backup: to(s.agent.quota_backup ?? '') };
  for (const tier of TIERS) out[tier] = to(s.agent.tiers[tier].agent.trim() || s.agent.provider);
  return out;
}

/**
 * The agents that would newly receive the text: `before` holds what last received it for each use
 * (kept while a use has no destination). Never the local AI.
 */
export function newDestinations(before: Destinations, after: Settings): string[] {
  const out = Object.entries(destinations(after))
    .filter(([use, to]) => to && to !== 'local' && to !== before[use])
    .map(([, to]) => to!);
  return [...new Set(out)];
}

const days = (v: number | null | undefined) => (v === null || v === undefined || v <= 0 ? Infinity : v);

/** Whether the transcripts would be kept less long (`null`: for ever). */
export const shortensTranscripts = (before: Settings, after: Settings) =>
  days(after.privacy.transcript_retention_days) < days(before.privacy.transcript_retention_days);

/** Whether the temporary audio files would be kept less long (0: deleted once processed). */
export const shortensAudio = (before: Settings, after: Settings) => after.privacy.audio_retention_days < before.privacy.audio_retention_days;
