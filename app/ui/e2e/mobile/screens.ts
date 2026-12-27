// Every screen of the phone app, and how a finger gets there. The checks go through all of them.
import { expect, type Page } from '@playwright/test';
import { answers, awaitFiles, call, callBecomes, CODE, longPress, recorder, setAis, setSync, setWaiting, setWatch, sheet, showCode, shown, startsRecording, tab, type Phone } from './phone';

export type Screen = { name: string; phone?: Phone; /** Never seen on Android. */ iphone?: true; go: (page: Page) => Promise<void> };

const note = async (page: Page) => {
  await tab(page, 'notes').tap();
  await shown(page).locator('[data-note]').filter({ hasText: 'reprise sur erreur' }).first().tap();
  await shown(page).locator('.cm-content').waitFor();
};
const writing = async (page: Page) => {
  await note(page);
  await shown(page).locator('.cm-content').tap();
  await page.locator('#strip button').first().waitFor();
};
/** Its photo and its file are still on another device. */
export const PLAN = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f', name: 'plan-du-stand.png', mime: 'image/png', size: 1_258_291 };
export const QUOTE = { uid: '0191e0a0-7c1e-7cc3-98c4-dc0c0c073990', name: 'devis-atelier-brindille.pdf', mime: 'application/pdf', size: 402_100 };
export const awaitedNote = async (page: Page) => {
  const body = `Le stand fait six mètres sur trois.\n\n![Plan du stand](steno:file/~${PLAN.uid})\n\nVoir aussi le [${QUOTE.name}](steno:file/~${QUOTE.uid}) avant jeudi.`;
  const { id } = await call<{ id: number }>(page, 'create_memo', { title: 'Salon de Lyon', body });
  await awaitFiles(page, id, [PLAN, QUOTE]);
  await tab(page, 'notes').tap();
  await shown(page).locator(`[data-note="${id}"]`).tap();
  await shown(page).locator('.cm-file-awaited').waitFor();
  return id;
};
/** At the top of the day, or among the tabs. */
const settings = async (page: Page) => page.locator('[data-go="settings"]').tap();
const privacy = async (page: Page) => {
  await settings(page);
  await shown(page).locator('.cd').nth(3).locator('.rw').first().tap();
};
const about = async (page: Page) => {
  await settings(page);
  await shown(page).locator('.cd').nth(3).locator('.rw').nth(1).tap();
};
const meeting = async (page: Page) => {
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  await shown(page).locator('[data-meeting-menu]').waitFor();
};

const sync = async (page: Page) => {
  await settings(page);
  await shown(page).locator('.rw').first().tap();
};
/** Looked for, and not found. */
const away = async (page: Page) => {
  await setWaiting(page, { notes: [4], meetings: ['daily-cygne'], actions: [1] });
  await page.clock.runFor(7000);
};

/** As many as a computer may name, or nearly. */
const AIS = [{ name: 'Claude Code', company: 'Anthropic' }, { name: 'Codex', company: 'OpenAI' }, { name: 'Gemini CLI', company: 'Google' }, { name: 'Grok Build', company: 'SpaceXAI' }, { name: 'OpenCode' }, {}];

const record = (page: Page) => page.locator('nav .rec').tap();
/** What is said has no tab on a wide screen, which always shows it. */
const part = async (page: Page, name: 'text' | 'ask') => {
  const tab = page.locator(`[data-recording] [data-part=${name}]`);
  if (name === 'ask' || (await tab.count())) await tab.tap();
};
/** Puts a question where it can be written: the page of a meeting, or the recording. */
const put = async (page: Page, question: string) => {
  const field = page.locator('.ask textarea:visible');
  await field.fill(question);
  await field.press('Enter');
  await page.locator('[data-question]').filter({ hasText: question.replace(' ?', '') }).waitFor();
};
/** The meeting that the computer listens to, on its own screen, with these questions and their answers. */
const listening = async (page: Page, ...questions: string[]) => {
  await shown(page).locator('.listened .bt').first().tap();
  for (const question of questions) {
    await put(page, question);
    await page.clock.runFor(4000);
  }
};
const back = (page: Page) => page.locator('[data-listening] .head button').tap();
/** Its computer is closed. */
const closes = async (page: Page) => {
  const { devices } = await call<{ devices: Record<string, unknown>[] }>(page, 'device_sync_status');
  await setSync(page, { devices: devices.map((d) => ({ ...d, state: 'unreachable', silent: true })) });
  await callBecomes(page, { state: 'away', heard_at: '2026-11-26T14:05:00+01:00' });
  await page.clock.runFor(7000);
};
/** The computer has a version of Khairan from before the questions. */
export const olderComputer = (page: Page) =>
  setSync(page, { devices: [{ id: 'portable', name: 'MacBook de Camille', type: 'computer', answers: false, silent: false, state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T13:05:00Z', error: null, version: 'older' }] });
/** A meeting that was just stopped, whose text stands so. */
const stopped = async (page: Page, here: Record<string, unknown>, live: Record<string, unknown> = {}) => {
  const id = await startsRecording(page);
  // Two people speak.
  await page.clock.runFor(6000);
  await page.locator('.ends .red').tap();
  await shown(page).locator('.steps').waitFor();
  await page.waitForFunction(() => !document.documentElement.classList.contains('on-air'));
  const status = here.text === 'written' ? 'done' : 'ended';
  await recorder(page, { here: { text: 'waiting', error: null, cut_at_s: null, no_space: false, no_voices: false, id, status, ...here }, live: { writing: null, ...live } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  // What is under the title moves when it comes: a finger waits for it.
  await shown(page).getByRole('heading', { name: 'Atelier Brindille' }).waitFor();
  return id;
};
/** A summary is asked for: which AI reads the meeting is said first. */
const firstTime = async (page: Page) => {
  await stopped(page, { text: 'written' });
  // That the computer has the text is known last. It is then said in bold, on two lines where one no longer holds it, and what is
  // under it moves: a finger waits for it.
  await expect(shown(page).locator('.steps .done')).toHaveCount(2);
  await shown(page).locator('.steps li').last().getByRole('button').tap();
  await sheet(page).waitFor();
};
const sound = async (page: Page) => {
  await settings(page);
  await shown(page).locator('.cd').nth(2).locator('.rw').nth(2).tap();
};

const importPage = async (page: Page) => {
  await settings(page);
  await shown(page).getByRole('button', { name: /^(Importer des notes|Import notes)/ }).tap();
};
const given = (name: string, body: string) => ({ name, mimeType: 'text/plain', buffer: Buffer.from(body) });
const importPreview = async (page: Page) => {
  await importPage(page);
  await shown(page).locator('[data-pick="notes"]').setInputFiles([given('Compte rendu de la visite du chantier.txt', 'Six mètres.'), given('export.zip', 'made up'), given('devis-atelier-brindille.docx', 'x')]);
  await shown(page).locator('[data-unreadable]').waitFor();
};
const importDone = async (page: Page) => {
  await importPreview(page);
  await shown(page).getByRole('button', { name: /^(Importer \d|Import \d)/ }).tap();
  await shown(page).getByRole('button', { name: /^(Voir les notes|Show the notes)$/ }).waitFor();
};

/** A note of the day with its lines, one long enough to wrap, and two earlier days. */
const dayLines = async (page: Page) => {
  await page.evaluate(() => {
    const mock = (window as unknown as { __stenoMock: { seedDayNote: (day: string, title: string, body: string) => number } }).__stenoMock;
    mock.seedDayNote('2026-10-30', 'Vendredi 30 octobre 2026', '- **17:40** Bilan de la semaine');
    mock.seedDayNote('2026-11-25', 'Mercredi 25 novembre 2026', '- **18:05** Rappeler Karim au sujet du devis');
  });
  for (const text of ['Commander les badges pour jeudi', 'Le loueur confirme la salle, avec l’écran et les chaises, à partir de huit heures et demie', 'Prévenir Camille']) await call(page, 'add_day_note_line', { text });
  await page.clock.runFor(1000);
};
const dayLine = async (page: Page) => {
  await shown(page).locator('[data-add-line]').tap();
  await sheet(page).getByRole('textbox').fill('Voir avec Camille pour le stand : il manque les affiches.');
};
const dayNotes = async (page: Page) => {
  await dayLines(page);
  await tab(page, 'notes').tap();
  await shown(page).locator('[data-day-group]').waitFor();
};

export const SCREENS: Screen[] = [
  { name: 'today-day-note', go: dayLines },
  {
    name: 'today-day-note-confidential',
    go: async (p) => {
      await dayLines(p);
      const note = await call<{ id: number }>(p, 'get_day_note');
      await call(p, 'update_memo', { id: note.id, confidential: true });
      await p.clock.runFor(1000);
    },
  },
  {
    name: 'day-line',
    go: async (p) => {
      await dayLines(p);
      await dayLine(p);
    },
  },
  { name: 'notes-days', go: dayNotes },
  {
    name: 'days',
    go: async (p) => {
      await dayNotes(p);
      await shown(p).locator('[data-day-group] button').tap();
      await shown(p).locator('[data-note]').first().waitFor();
    },
  },
  { name: 'import', go: importPage },
  { name: 'import-preview', go: importPreview },
  { name: 'import-done', go: importDone },
  { name: 'today', go: async () => {} },
  { name: 'first-day', phone: { empty: true }, go: async () => {} },
  { name: 'could-not-open', phone: { closed: "vos notes et vos réunions ne s'ouvrent pas (Error code 14: unable to open database file)" }, go: async () => {} },
  { name: 'record', go: record },
  { name: 'record-planned', phone: { at: '2026-11-26T16:20:00+01:00' }, go: record },
  { name: 'record-little-space', phone: { plays: { room: '900' } }, go: record },
  { name: 'record-no-space', phone: { plays: { room: '10' } }, go: record },
  { name: 'record-no-model', phone: { plays: { speech: 'missing' } }, go: record },
  { name: 'record-unsupported', phone: { plays: { speech: 'unsupported' } }, go: record },
  {
    name: 'record-refused',
    phone: { plays: { mic: 'denied' } },
    go: async (p) => {
      await record(p);
      await sheet(p).locator('[data-start]').tap();
      await sheet(p).locator('.notice').waitFor();
    },
  },
  { name: 'recording', go: async (p) => void (await startsRecording(p)) },
  {
    name: 'recording-text',
    go: async (p) => {
      await startsRecording(p);
      await p.clock.runFor(9000);
      await part(p, 'text');
    },
  },
  {
    name: 'recording-text-later',
    go: async (p) => {
      await startsRecording(p);
      await p.clock.runFor(120_000);
      await part(p, 'text');
    },
  },
  {
    name: 'recording-text-paused',
    go: async (p) => {
      await startsRecording(p);
      await p.clock.runFor(9000);
      await p.locator('.ends .bt').first().tap();
      await part(p, 'text');
    },
  },
  {
    name: 'recording-ask-first',
    phone: { sync: 'linked' },
    go: async (p) => {
      await startsRecording(p);
      await part(p, 'ask');
    },
  },
  {
    name: 'recording-ask',
    phone: { sync: 'linked' },
    go: async (p) => {
      await startsRecording(p);
      await part(p, 'ask');
      await p.clock.runFor(120_000);
      await put(p, 'Qu’est-ce qui reste à trancher ?');
      await p.clock.runFor(200_000);
      await put(p, 'Combien de points pour la validation des numéros de cadre ?');
    },
  },
  {
    name: 'recording-ask-away',
    phone: { sync: 'away' },
    go: async (p) => {
      await startsRecording(p);
      await p.clock.runFor(7000);
      await part(p, 'ask');
      await put(p, 'Qui reprend les doublons de comptes ?');
    },
  },
  {
    name: 'recording-ask-older',
    phone: { sync: 'linked' },
    go: async (p) => {
      await startsRecording(p);
      await olderComputer(p);
      await part(p, 'ask');
    },
  },
  {
    name: 'recording-about',
    go: async (p) => {
      await startsRecording(p);
      await p.locator('[data-recording] .of').tap();
    },
  },
  {
    name: 'recording-cut',
    go: async (p) => {
      await startsRecording(p);
      await recorder(p, { live: { state: 'paused', interrupted: { reason: 'call', at_s: 1458 }, recorded_s: 1458 } });
    },
  },
  {
    name: 'recording-little-space',
    go: async (p) => {
      await startsRecording(p);
      await recorder(p, { live: { space_left_s: 720 } });
    },
  },
  {
    name: 'recording-elsewhere',
    go: async (p) => {
      await startsRecording(p);
      await p.locator('[data-recording] .head button').first().tap();
      await tab(p, 'notes').tap();
    },
  },
  { name: 'stopped-writing', go: async (p) => void (await stopped(p, { text: 'writing' })) },
  { name: 'stopped-no-model', phone: { plays: { speech: 'missing' } }, go: async (p) => void (await stopped(p, {})) },
  {
    name: 'stopped-on-watch',
    go: async (p) => {
      const meeting = await stopped(p, {});
      await setWatch(p, { waiting: [{ meeting, left_s: 720, going_on: false }], recorded: [meeting] });
    },
  },
  {
    name: 'today-on-watch',
    go: async (p) => {
      const meeting = await stopped(p, {});
      await setWatch(p, { waiting: [{ meeting, left_s: 720, going_on: true }], notes: 2 });
      await tab(p, 'today').tap();
    },
  },
  { name: 'stopped-failed', go: async (p) => void (await stopped(p, { text: 'failed', error: 'ce téléphone n’a pas pu télécharger la langue de cette réunion : connectez-le à Internet, puis réessayez' })) },
  { name: 'stopped-cut', phone: { sync: 'linked' }, go: async (p) => void (await stopped(p, { text: 'written', cut_at_s: 1458, no_space: true })) },
  { name: 'ai-first-time', phone: { sync: 'linked', agreed: [] }, go: firstTime },
  { name: 'ai-many', phone: { sync: 'linked', agreed: [] }, go: async (p) => (await setAis(p, AIS), await firstTime(p)) },
  { name: 'stopped-listen', go: async (p) => {
      await stopped(p, {});
      await shown(p).getByRole('button', { name: /Écouter|Listen/ }).tap();
      await shown(p).locator('.player').waitFor();
    } },
  { name: 'transcription-missing', phone: { plays: { speech: 'missing' } }, go: sound },
  { name: 'transcription-fetching', phone: { plays: { speech: 'fetching' } }, go: sound },
  { name: 'transcription-voiceless', iphone: true, phone: { plays: { speech: 'failed', writes: '1' } }, go: sound },
  { name: 'stopped-voiceless', iphone: true, phone: { plays: { speech: 'failed', writes: '1' } }, go: async (p) => {
      await stopped(p, { text: 'written', no_voices: true });
      await shown(p).locator('[data-transcript]').tap();
      await sheet(p).locator('.voices').waitFor();
    } },
  { name: 'transcription-failed', phone: { plays: { speech: 'failed', why: 'damaged' } }, go: sound },
  { name: 'transcription-ready', go: sound },
  { name: 'notes', go: (p) => tab(p, 'notes').tap() },
  { name: 'notes-empty', phone: { empty: true }, go: (p) => tab(p, 'notes').tap() },
  {
    name: 'folders',
    go: async (p) => {
      await tab(p, 'notes').tap();
      await shown(p).locator('.rbs button').first().tap();
    },
  },
  { name: 'note', go: note },
  { name: 'note-writing', go: writing },
  { name: 'note-awaited', go: async (p) => void (await awaitedNote(p)) },
  {
    name: 'note-shapes',
    go: async (p) => {
      await writing(p);
      await p.locator('#strip .strip button').nth(3).tap();
    },
  },
  {
    name: 'note-menu',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
    },
  },
  {
    name: 'note-menu-confidential',
    go: async (p) => {
      await tab(p, 'notes').tap();
      await longPress(p, shown(p).locator('[data-note]').filter({ hasText: 'Préparer mon point individuel' }));
    },
  },
  {
    name: 'tags',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
      await sheet(p).locator('.rw').nth(4).tap();
    },
  },
  {
    name: 'history',
    go: async (p) => {
      await note(p);
      await shown(p).locator('[data-note-menu]').tap();
      await sheet(p).locator('.rw').nth(6).tap();
    },
  },
  {
    name: 'trash',
    go: async (p) => {
      const { memos } = await call<{ memos: { id: number }[] }>(p, 'list_memo_summaries', { filter: { limit: 3 } });
      await call(p, 'delete_memos', { ids: memos.map((m) => m.id) });
      await tab(p, 'notes').tap();
      await shown(p).locator('.rbs button').first().tap();
      await sheet(p).locator('.bin button').tap();
    },
  },
  { name: 'meetings', go: (p) => tab(p, 'meetings').tap() },
  { name: 'meetings-empty', phone: { empty: true }, go: (p) => tab(p, 'meetings').tap() },
  { name: 'meeting', go: meeting },
  {
    name: 'meeting-asked',
    phone: { sync: 'linked' },
    go: async (p) => {
      await meeting(p);
      await put(p, 'Qu’est-ce qui reste à trancher ?');
      await p.clock.runFor(4000);
      await put(p, 'Qui suit la migration ?');
      await answers(p, { status: 'error', error: 'l’agent n’a rien répondu' });
      await put(p, 'Quand passe le batch de stations en production ?');
    },
  },
  {
    name: 'meeting-ask-older',
    phone: { sync: 'linked' },
    go: async (p) => {
      await olderComputer(p);
      await meeting(p);
      await shown(p).getByText(/^(Demander à|Ask) Khairan$/).scrollIntoViewIfNeeded();
    },
  },
  {
    name: 'meeting-menu',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-meeting-menu]').tap();
    },
  },
  {
    name: 'transcript',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-transcript]').tap();
    },
  },
  {
    name: 'transcript-speaker',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-transcript]').tap();
      await sheet(p).locator('[data-speaker]').first().tap();
      await sheet(p).getByRole('textbox').fill('');
      await sheet(p).getByRole('textbox').fill('a');
      await sheet(p).locator('[data-name]').first().waitFor();
    },
  },
  {
    name: 'transcript-sentence',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-transcript]').tap();
      await sheet(p).locator('[data-more]').first().tap();
      await sheet(p).locator('.rw').first().waitFor();
    },
  },
  {
    name: 'transcript-correct',
    go: async (p) => {
      await meeting(p);
      await shown(p).locator('[data-transcript]').tap();
      await sheet(p).locator('[data-more]').first().tap();
      await sheet(p).locator('.rw').first().tap();
      await sheet(p).getByRole('textbox').waitFor();
    },
  },
  { name: 'actions', go: (p) => tab(p, 'actions').tap() },
  { name: 'actions-empty', phone: { empty: true }, go: (p) => tab(p, 'actions').tap() },
  {
    name: 'decisions',
    go: async (p) => {
      await tab(p, 'actions').tap();
      await shown(p).getByRole('tab').nth(1).tap();
    },
  },
  {
    name: 'action',
    go: async (p) => {
      await tab(p, 'actions').tap();
      await shown(p).locator('.act .main').first().tap();
    },
  },
  {
    name: 'search',
    go: async (p) => {
      await shown(p).locator('.rbs button').first().tap();
      await p.keyboard.type('export');
      await p.clock.runFor(400);
      await shown(p).locator('mark').first().waitFor();
    },
  },
  { name: 'settings', go: settings },
  { name: 'settings-linked', phone: { sync: 'linked' }, go: settings },
  {
    name: 'settings-export',
    go: async (p) => {
      await settings(p);
      await shown(p).getByRole('button', { name: /^(Exporter mes notes|Export my notes)/ }).tap();
      await shown(p).getByRole('switch').waitFor();
    },
  },
  {
    name: 'settings-watch',
    phone: { plays: { watch: 'near' } },
    go: async (p) => {
      await settings(p);
      await shown(p).getByRole('button', { name: /^(Montre|Watch)/ }).tap();
      await shown(p).getByRole('switch').first().waitFor();
    },
  },
  {
    name: 'appearance',
    go: async (p) => {
      await settings(p);
      await shown(p).locator('.cd').nth(1).locator('.rw').first().tap();
      await sheet(p).getByRole('radio', { checked: true }).waitFor();
    },
  },
  {
    name: 'colours',
    go: async (p) => {
      await settings(p);
      await shown(p).locator('.cd').nth(1).locator('.rw').nth(1).tap();
    },
  },
  { name: 'privacy', go: privacy },
  { name: 'privacy-ai-many', phone: { agreed: AIS }, go: privacy },
  { name: 'about', go: (p) => about(p) },
  {
    name: 'licences',
    go: async (p) => {
      await about(p);
      await shown(p).getByRole('button', { name: /^Licences/ }).tap();
      await shown(p).getByRole('button', { name: /^ONNX Runtime/ }).waitFor();
    },
  },
  {
    name: 'licence',
    go: async (p) => {
      await about(p);
      await shown(p).getByRole('button', { name: /^Licences/ }).tap();
      await shown(p).getByRole('button', { name: /^3D-Speaker/ }).tap();
      await sheet(p).waitFor();
    },
  },
  {
    name: 'example',
    phone: { empty: true },
    go: async (p) => {
      await shown(p).locator('.rw').last().tap();
    },
  },
  { name: 'welcome', phone: { first: true }, go: async () => {} },
  { name: 'link', phone: { first: true }, go: (p) => shown(p).locator('.first').tap() },
  {
    name: 'link-refused',
    phone: { first: true, camera: 'denied' },
    go: (p) => shown(p).locator('.first').tap(),
  },
  {
    name: 'link-wrong-code',
    phone: { first: true },
    go: async (p) => {
      await shown(p).locator('.first').tap();
      await shown(p).locator('.aim svg').waitFor();
      await showCode(p, 'khairan://link#expire');
      await shown(p).locator('.bad').waitFor();
    },
  },
  {
    name: 'linked',
    phone: { first: true },
    go: async (p) => {
      await shown(p).locator('.first').tap();
      await shown(p).locator('.aim svg').waitFor();
      await showCode(p, CODE);
      await shown(p).locator('.linked').waitFor();
    },
  },
  { name: 'sync', phone: { sync: 'linked' }, go: sync },
  { name: 'sync-alone', go: sync },
  { name: 'sync-removed', phone: { sync: 'removed' }, go: sync },
  { name: 'sync-mobile-data', phone: { sync: 'mobile' }, go: sync },
  { name: 'sync-no-room', phone: { sync: 'full' }, go: sync },
  {
    name: 'sync-away',
    phone: { sync: 'away' },
    go: async (p) => {
      await away(p);
      await sync(p);
    },
  },
  {
    name: 'sync-another',
    phone: { sync: 'linked' },
    go: async (p) => {
      await sync(p);
      await shown(p).locator('.rw.more').tap();
    },
  },
  {
    name: 'sync-device',
    phone: { sync: 'linked' },
    go: async (p) => {
      await sync(p);
      await shown(p).locator('[data-device]').last().tap();
    },
  },
  {
    name: 'sync-versions',
    phone: { sync: 'linked' },
    go: async (p) => {
      await sync(p);
      const computer = { type: 'computer', state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T14:00:00+01:00', error: null, answers: true, silent: false };
      await setSync(p, { devices: [{ ...computer, id: 'portable', name: 'MacBook de Camille', version: 'newer' }, { ...computer, id: 'bureau', name: 'Ordinateur du bureau', version: 'older', answers: false }] });
    },
  },
  { name: 'today-away', phone: { sync: 'away' }, go: away },
  {
    name: 'today-listening',
    phone: { sync: 'listening' },
    go: async (p) => {
      const { devices, elsewhere } = await call<{ devices: Record<string, unknown>[]; elsewhere: Record<string, unknown>[] }>(p, 'device_sync_status');
      const other = { ...elsewhere[0], meeting: 'atelier', device: 'bureau', title: 'Atelier Verger : reprise des relevés et calendrier des livraisons', call_app: 'room', state: 'paused' };
      await setSync(p, { devices: [devices[0], { ...devices[0], id: 'bureau', name: 'Ordinateur du bureau' }], elsewhere: [other, elsewhere[0]] });
      await listening(p);
      await put(p, 'Qui vient jeudi ?');
      await back(p);
      await answers(p, { status: 'error', error: 'l’agent n’a rien répondu' });
      await shown(p).locator('.listened .bt').nth(1).tap();
      await put(p, 'Quel prix avait-on annoncé ?');
      await back(p);
      await p.clock.runFor(4000);
    },
  },
  {
    name: 'today-listening-over',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p, 'Quel prix avait-on annoncé ?');
      await back(p);
      await callBecomes(p, { state: 'over' });
    },
  },
  { name: 'listening-first', phone: { sync: 'listening' }, go: listening },
  {
    name: 'listening-asked',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p, 'Quel prix avait-on annoncé en janvier ?');
      await put(p, 'Combien de sites ont-ils ?');
    },
  },
  {
    name: 'listening-paused',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p);
      await callBecomes(p, { state: 'paused' });
    },
  },
  {
    name: 'listening-away',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p);
      await closes(p);
      await put(p, 'Quel prix avait-on annoncé en janvier ?');
    },
  },
  {
    name: 'listening-over',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p, 'Quel prix avait-on annoncé en janvier ?');
      await callBecomes(p, { state: 'over' });
    },
  },
  {
    name: 'listening-here',
    phone: { sync: 'listening' },
    go: async (p) => {
      await listening(p, 'Quel prix avait-on annoncé en janvier ?');
      await callBecomes(p, { state: 'over' });
      await callBecomes(p, 'here');
    },
  },
  { name: 'today-deletions', phone: { sync: 'emptied' }, go: async () => {} },
  { name: 'deletions', phone: { sync: 'held' }, go: (p) => shown(p).locator('.held .see').tap() },
];
