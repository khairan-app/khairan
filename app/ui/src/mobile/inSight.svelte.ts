// The meeting the screen shows: an answer that comes there needs no other word, and what the phone had told of it leaves the list of
// its notifications.
import { meetingSeen } from './native';
import { topEntry } from './nav.svelte';
import { parts, rec } from './recording.svelte';
import { layout } from './room.svelte';

/** The one whose page is open, or the one being recorded when its questions are what is looked at. */
export function inSight(): string | undefined {
  if (rec.open) return (layout.two ? parts.beside : parts.one) === 'ask' ? rec.meeting?.id : undefined;
  const top = topEntry()?.page;
  return top?.kind === 'meeting' ? top.id : undefined;
}

export function followSight(): () => void {
  const look = () => {
    const meeting = inSight();
    if (meeting && document.visibilityState === 'visible') void meetingSeen(meeting).catch(() => {});
  };
  const stop = $effect.root(() => {
    $effect(look);
  });
  document.addEventListener('visibilitychange', look);
  return () => {
    stop();
    document.removeEventListener('visibilitychange', look);
  };
}
