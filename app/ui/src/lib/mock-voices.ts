// Remembered voices in the fake backend (#1029). `?voices` turns the switch on, with one person
// already remembered; in the daily meeting, « Eux-1 » can be remembered and « Eux-2 » sounds like
// that person. Made-up data only.

import type { MeetingVoice, RememberedVoice, Settings, Speaker } from './types';
import { personKey } from './voiceNames';

const MEETING = 'daily-cygne';
const LABELS = ['Eux-1', 'Eux-2'];
const PROPOSED = 'Léa Martin';

export function createMockVoices(settings: () => Settings, speakers: (meetingId: string) => Speaker[], confidential: (meetingId: string) => boolean) {
  const demo = typeof location !== 'undefined' && new URLSearchParams(location.search).has('voices');
  let people: RememberedVoice[] = demo ? [{ id: 'voice-1', name: PROPOSED, last_meeting: '2026-01-08T09:30:00+01:00', meetings: 2 }] : [];
  const refused = new Set<string>();
  const known = (name: string) => people.find((p) => personKey(p.name) === personKey(name));
  const usable = (meetingId: string, label: string) =>
    demo && settings().privacy.remember_voices && meetingId === MEETING && LABELS.includes(label) && !confidential(meetingId);
  return {
    demo,
    meetingVoices(meetingId: string): MeetingVoice[] {
      if (!settings().privacy.remember_voices || confidential(meetingId)) return [];
      const names = speakers(meetingId);
      return names.flatMap(({ label, display_name }) => {
        const can_remember = usable(meetingId, label);
        const remembered = !!display_name && !!known(display_name);
        const free = !names.some((s) => s.display_name && personKey(s.display_name) === personKey(PROPOSED));
        const proposed = can_remember && label === 'Eux-2' && !display_name && free && !refused.has(meetingId) && known(PROPOSED);
        return can_remember || remembered ? [{ label, can_remember, remembered, proposed_name: proposed ? PROPOSED : null }] : [];
      });
    },
    named(meetingId: string, label: string, name: string, remember: boolean) {
      if (remember && name && usable(meetingId, label) && !known(name)) {
        people = [...people, { id: `voice-${people.length + 2}`, name, last_meeting: new Date().toISOString(), meetings: 1 }];
      }
    },
    refuse(meetingId: string) {
      refused.add(meetingId);
    },
    list: () => [...people].sort((a, b) => a.name.localeCompare(b.name)),
    forget(id: string) {
      people = people.filter((p) => p.id !== id);
    },
    forgetAll() {
      people = [];
    },
  };
}
