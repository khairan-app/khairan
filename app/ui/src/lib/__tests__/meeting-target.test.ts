import { describe, expect, it } from 'vitest';
import { meetingTarget } from '../meetingTarget';

// The meeting page's old `?tab=` routes keep working: each opens a section of the document, or
// the transcript panel.
describe('meetingTarget', () => {
  it('opens the document at the top without a tab', () => {
    expect(meetingTarget({})).toEqual({ panel: false, section: null });
  });

  it('scrolls to the summary for tab=report', () => {
    expect(meetingTarget({ tab: 'report' })).toEqual({ panel: false, section: 'report' });
  });

  it('scrolls to the notes for tab=notes', () => {
    expect(meetingTarget({ tab: 'notes' })).toEqual({ panel: false, section: 'notes' });
  });

  it('scrolls to the notes for focus=notes, unless a tab says otherwise', () => {
    expect(meetingTarget({ focus: 'notes' })).toEqual({ panel: false, section: 'notes' });
    expect(meetingTarget({ tab: 'transcript', focus: 'notes' })).toEqual({ panel: true, section: null });
  });

  it('opens the transcript panel for tab=transcript, whatever the sentence and sources', () => {
    expect(meetingTarget({ tab: 'transcript', segment: '12', sources: '12,13' })).toEqual({ panel: true, section: null });
  });

  it('opens the transcript panel for a note time (tab=transcript&at=…)', () => {
    expect(meetingTarget({ tab: 'transcript', at: '2026-12-17T09:31:00+01:00' })).toEqual({ panel: true, section: null });
  });

  it('scrolls to the requests for tab=requests', () => {
    expect(meetingTarget({ tab: 'requests', request: 'r1' })).toEqual({ panel: false, section: 'requests' });
  });

  it('opens the document at the top for an unknown tab', () => {
    expect(meetingTarget({ tab: 'bogus' })).toEqual({ panel: false, section: null });
  });
});
