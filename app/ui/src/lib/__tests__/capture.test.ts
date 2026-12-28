import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

// The quick capture window (#1179): its own draft, the home screen's choice, the live meeting's
// project and confidentiality, one save for two presses, and text kept when a save fails.

const KEY = 'khairan.capture.draft';
const meeting = (confidential = false, project_id: number | null = 7) => ({ confidential, project_id });

/** The module as a newly opened window loads it (it reads the stored draft once). */
async function fresh() {
  vi.resetModules();
  const mod = await import('../capture.svelte');
  const { api } = await import('../api');
  const line = vi.spyOn(api, 'addDayNoteLine').mockResolvedValue({} as never);
  const memo = vi.spyOn(api, 'createMemo').mockResolvedValue({} as never);
  return { ...mod, line, memo };
}

/** Types `text` as the user would. */
function type(d: Awaited<ReturnType<typeof fresh>>, text: string) {
  d.capture.text = text;
  d.captureTyped();
}

beforeEach(() => {
  localStorage.clear();
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
  localStorage.clear();
});

describe('quick capture draft', () => {
  it('has its own key, is written after a pause and comes back in a new window', async () => {
    localStorage.setItem('steno.home-draft', 'Brouillon de l’accueil');
    const d = await fresh();
    d.captureShown(null);
    expect([d.capture.text, d.capture.restored]).toEqual(['', false]);
    type(d, 'Idée CYGNE');
    expect(localStorage.getItem(KEY)).toBeNull();
    vi.advanceTimersByTime(d.CAPTURE_SAVE_AFTER_MS);
    expect(localStorage.getItem(KEY)).toContain('Idée CYGNE');
    expect(localStorage.getItem('steno.home-draft')).toBe('Brouillon de l’accueil');

    const again = await fresh();
    again.captureShown(null);
    expect([again.capture.text, again.capture.restored]).toEqual(['Idée CYGNE', true]);
  });

  it('is written at once when asked (closing, losing the focus)', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Avant de partir');
    d.flushCapture();
    expect(localStorage.getItem(KEY)).toContain('Avant de partir');
  });

  it('can be erased, then brought back before what was typed since', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Premier jet');
    d.eraseCapture();
    expect([d.capture.text, localStorage.getItem(KEY)]).toEqual(['', null]);
    type(d, 'suite');
    d.restoreCapture();
    expect(d.capture.text).toBe('Premier jet suite');
    expect(d.capture.erased).toBeNull();
  });

  it('is offered back for a short while only', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Premier jet');
    d.eraseCapture();
    vi.advanceTimersByTime(8000);
    expect(d.capture.erased).toBeNull();
  });

  it('too long: the field keeps it whole and says it is not all kept', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'a'.repeat(32_767) + '😀' + 'b');
    d.flushCapture();
    expect(d.captureTooLong()).toBe(true);
    expect(d.capture.text.length).toBe(32_770);
    expect(JSON.parse(localStorage.getItem(KEY)!).text.length).toBe(32_767);
  });

  it('lives as long as the window when storage is unavailable', async () => {
    vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('denied');
    });
    vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('denied');
    });
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Toujours là');
    d.flushCapture();
    d.captureShown(null);
    expect([d.capture.text, d.capture.mode]).toEqual(['Toujours là', 'day']);
  });

  it('ignores a stored value it cannot read', async () => {
    localStorage.setItem(KEY, 'not json');
    const d = await fresh();
    d.captureShown(null);
    expect(d.capture.text).toBe('');
  });
});

describe('quick capture choice', () => {
  it('is the home screen’s, read again at each showing', async () => {
    const d = await fresh();
    d.captureShown(null);
    expect(d.capture.mode).toBe('day');
    localStorage.setItem('khairan.home.capture', 'new');
    d.captureShown(null);
    expect(d.capture.mode).toBe('new');
    d.chooseMode('day');
    expect(localStorage.getItem('khairan.home.capture')).toBe('day');
  });

  it('a new note takes the meeting’s project and confidentiality', async () => {
    const d = await fresh();
    d.captureShown(meeting());
    expect([d.capture.mode, d.capture.projectId, d.capture.confidential]).toEqual(['day', 7, false]);
  });

  it('during a confidential meeting it starts on a confidential new note, saved choice untouched', async () => {
    const d = await fresh();
    d.captureShown(meeting(true));
    expect([d.capture.mode, d.capture.confidential, d.captureReason()]).toEqual(['new', true, 'meeting']);
    expect(localStorage.getItem('khairan.home.capture')).toBeNull();
    d.chooseMode('day'); // still possible, by choosing it
    d.meetingChanged(meeting(true));
    expect(d.capture.mode).toBe('day');
  });

  it('a meeting that turns confidential while open applies, unless the user chose by hand', async () => {
    const d = await fresh();
    d.captureShown(meeting(false));
    d.meetingChanged(meeting(true));
    expect([d.capture.mode, d.capture.confidential]).toEqual(['new', true]);

    d.captureShown(null);
    d.chooseMode('day');
    d.meetingChanged(meeting(true));
    expect(d.capture.mode).toBe('day');

    d.captureShown(null);
    d.chooseMode('new');
    d.chooseConfidential(false);
    d.meetingChanged(meeting(true));
    expect([d.capture.mode, d.capture.confidential]).toEqual(['new', false]);
  });

  it('keeps the project chosen by hand, in the draft too', async () => {
    const d = await fresh();
    d.captureShown(meeting());
    d.chooseProject(3);
    d.meetingChanged(meeting());
    expect(d.capture.projectId).toBe(3);
    type(d, 'Pour Brindille');
    d.flushCapture();
    const again = await fresh();
    again.captureShown(null);
    expect(again.capture.projectId).toBe(3);
  });

  it('a draft typed as confidential comes back confidential after the meeting', async () => {
    const d = await fresh();
    d.captureShown(meeting(true));
    type(d, 'Chiffre sensible');
    d.flushCapture();
    const again = await fresh();
    again.captureShown(null);
    expect([again.capture.mode, again.capture.confidential, again.captureReason()]).toEqual(['new', true, 'draft']);
    await again.saveCapture();
    expect(again.memo).toHaveBeenCalledWith({ body: 'Chiffre sensible', projectId: null, confidential: true });
    expect(again.line).not.toHaveBeenCalled();
  });

  it('text typed before the meeting turned confidential is confidential too', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Commencé avant');
    d.meetingChanged(meeting(true));
    d.flushCapture();
    expect(JSON.parse(localStorage.getItem(KEY)!).confidential).toBe(true);
  });
});

describe('quick capture closed', () => {
  it('a confidential meeting that starts meanwhile leaves an ordinary draft ordinary', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, 'Idée sans lien');
    d.captureClosed();
    d.meetingChanged(meeting(true));
    d.meetingChanged(null);
    d.captureShown(null);
    expect([d.capture.mode, d.capture.confidential]).toEqual(['day', false]);
  });

  it('shown again during the confidential meeting, it applies', async () => {
    const d = await fresh();
    d.captureShown(null);
    d.captureClosed();
    d.meetingChanged(meeting(true));
    d.captureShown(meeting(true));
    expect([d.capture.mode, d.capture.confidential]).toEqual(['new', true]);
  });
});

describe('quick capture save', () => {
  it('adds a line to the note of the day, once for two presses', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, '  Rappeler le fournisseur  ');
    const [first, second] = await Promise.all([d.saveCapture(), d.saveCapture()]);
    expect([first, second]).toEqual([true, false]);
    expect(d.line).toHaveBeenCalledTimes(1);
    expect(d.line).toHaveBeenCalledWith('Rappeler le fournisseur');
    expect([d.capture.text, localStorage.getItem(KEY)]).toEqual(['', null]);
  });

  it('creates a note with its project and confidentiality', async () => {
    const d = await fresh();
    d.captureShown(null);
    d.chooseMode('new');
    d.chooseProject(2);
    d.chooseConfidential(true);
    type(d, 'Plan\n- un');
    expect(await d.saveCapture()).toBe(true);
    expect(d.memo).toHaveBeenCalledWith({ body: 'Plan\n- un', projectId: 2, confidential: true });
  });

  it('saves nothing when there is nothing to save', async () => {
    const d = await fresh();
    d.captureShown(null);
    type(d, '   \n ');
    expect(await d.saveCapture()).toBe(false);
    expect(d.line).not.toHaveBeenCalled();
  });

  it('keeps the text and says why when the save fails', async () => {
    const d = await fresh();
    d.line.mockRejectedValue(new Error('Ce projet est archivé.'));
    d.captureShown(null);
    type(d, 'À garder');
    expect(await d.saveCapture()).toBe(false);
    expect([d.capture.text, d.capture.error, d.capture.saving]).toEqual(['À garder', 'Ce projet est archivé.', false]);
    d.flushCapture();
    expect(localStorage.getItem(KEY)).toContain('À garder');
  });
});
