import { expect, test, type Locator } from '@playwright/test';
import { call, comesFromAnother, inSight, openPhone, recorder, ROOMS, setSync, setWaiting, setWatch, sheet, shown, startsRecording, tab } from './phone';

const cover = '[data-recording]';
type Live = { state: string; meeting: { id: string } | null };

test('only « Démarrer » records, and people are to be told each time', async ({ page }) => {
  await openPhone(page, { at: '2026-11-26T16:20:00+01:00' });
  await page.locator('nav .rec').tap();
  // The meeting of this hour is offered.
  await expect(sheet(page).getByRole('radio', { checked: true })).toContainText('16:30');
  await expect(sheet(page)).toContainText('Prévenez les personnes présentes');
  // Linked to nothing: no computer is spoken of.
  await expect(sheet(page)).toContainText('Le son reste sur ce téléphone, et le texte y est écrit.');
  await expect(sheet(page)).not.toContainText('ordinateur');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  expect((await call<Live>(page, 'live_state')).state).toBe('idle');
  await startsRecording(page);
  await expect(page.locator(cover)).toContainText('Enregistrement');
  await expect(page.locator('html')).toHaveAttribute('data-felt', '1');
});

// The phone wants its memory back while Khairan records, out of sight: the page goes, and the recording goes on without it.
test('the page of the recording is shown again when the phone had closed it, however long the meeting has gone on since', async ({ page }) => {
  await openPhone(page, { at: '2026-11-26T16:20:00+01:00' });
  await page.locator('nav .rec').tap();
  await expect(sheet(page).getByRole('radio', { checked: true })).toContainText('16:30');
  await sheet(page).locator('[data-start]').tap();
  await page.getByRole('tab', { name: 'En direct' }).tap();
  const { id } = (await call<Live>(page, 'live_state')).meeting!;
  await inSight(page, false);
  await page.clock.setSystemTime(new Date('2026-11-26T18:05:00+01:00'));
  // The core goes on, not the fake one, which is made again with the page.
  const goesOn = await page.addInitScript((planned) => {
    Object.defineProperty(window, '__stenoMock', {
      configurable: true,
      set(mock: { invokeNow: (cmd: string, args: unknown) => void }) {
        Object.defineProperty(window, '__stenoMock', { value: mock });
        mock.invokeNow('plan_meeting', { title: 'Atelier Brindille', scheduledAt: '2026-11-26T16:30:00+01:00' });
        mock.invokeNow('start_planned', { id: planned, inPerson: true });
      },
    });
  }, id);
  await page.reload();
  await expect(page.locator(cover)).toBeVisible();
  await expect(page.getByRole('tab', { name: 'En direct' })).toHaveAttribute('aria-selected', 'true');
  // It ended meanwhile: there is nothing to go back to, and the next recording does not open its page by itself.
  await inSight(page, false);
  await goesOn.dispose();
  await page.reload();
  await expect(shown(page).getByText('Daily CYGNE').first()).toBeVisible();
  // The fake core has said that nothing is recorded: started before that, the next recording would be the one to go back to.
  await page.clock.runFor(100);
  await call(page, 'plan_meeting', { title: 'Atelier Brindille', scheduledAt: '2026-11-26T16:30:00+01:00' });
  await call(page, 'start_planned', { id, inPerson: true });
  await expect(page.getByRole('button', { name: 'Voir l’enregistrement en cours' })).toBeVisible();
  await expect(page.locator(cover)).toHaveCount(0);
});

// What a shortcut of the phone opens (#1459): Siri and Shortcuts, the tile of the Quick Settings, a control.
test('opened from outside, « Avant » offers the meeting of this hour, or an empty one, and records nothing', async ({ page }) => {
  await openPhone(page, { at: '2026-11-26T16:20:00+01:00', plays: { open: 'before' } });
  await expect(sheet(page).getByRole('radio', { checked: true })).toContainText('16:30');
  expect((await call<Live>(page, 'live_state')).state).toBe('idle');
  // No meeting at this hour: it waits for a name.
  await page.clock.setSystemTime(new Date('2026-11-26T14:05:00+01:00'));
  await page.reload();
  await expect(sheet(page).getByLabel('Nom de la réunion')).toBeVisible();
  await expect(sheet(page).getByRole('radio')).toHaveCount(0);
  expect((await call<Live>(page, 'live_state')).state).toBe('idle');
});

test('« Terminé » on the keyboard leaves the name of the meeting: nothing hides « Démarrer »', async ({ page }) => {
  await openPhone(page);
  await page.getByRole('button', { name: 'Enregistrer une réunion' }).tap();
  const name = sheet(page).getByLabel('Nom de la réunion');
  await name.tap();
  await name.fill('Atelier Brindille');
  await name.press('Enter');
  await expect(name).not.toBeFocused();
  await expect(name).toHaveValue('Atelier Brindille');
});

test('a note, a moment and a pause during a meeting, then its end', async ({ page }) => {
  await openPhone(page);
  const id = await startsRecording(page);
  await page.clock.runFor(4000);
  await page.locator(cover).getByRole('textbox').fill('Garder l’export en CSV');
  await page.keyboard.press('Enter');
  await expect(page.locator(cover)).toContainText('Garder l’export en CSV');
  await page.locator(cover).getByRole('button', { name: 'Marquer' }).tap();
  await expect(page.locator(cover)).toContainText('Moment marqué');

  await page.getByRole('button', { name: 'Pause', exact: true }).tap();
  await expect(page.locator(cover)).toContainText('En pause');
  const clock = page.getByRole('timer');
  const at = await clock.textContent();
  await page.clock.runFor(60_000);
  await expect(clock).toHaveText(at!);
  await page.getByRole('button', { name: 'Reprendre', exact: true }).tap();
  await page.clock.runFor(2000);
  await expect(clock).not.toHaveText(at!);

  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(page.locator(cover)).toHaveCount(0);
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await expect(shown(page)).toContainText('Garder l’export en CSV');
  // The same meeting goes on, on a tap.
  await shown(page).getByRole('button', { name: 'Reprendre l’enregistrement' }).tap();
  await expect(page.locator(cover)).toBeVisible();
  expect((await call<Live>(page, 'live_state')).meeting?.id).toBe(id);
});

test('what is typed is one of the notes once the page of the recording is reduced, with a button that takes no focus too', async ({ page }) => {
  await openPhone(page);
  const id = await startsRecording(page);
  const cover = page.locator('[data-recording]');
  await cover.getByRole('textbox').fill('Rappeler Karim');
  // An iPhone leaves the focus where it is when a button is touched, and says nothing of a field that goes away with its page.
  await page.evaluate(() => addEventListener('blur', (e) => e.stopImmediatePropagation(), true));
  await cover.getByRole('button', { name: 'Réduire l’enregistrement' }).evaluate((b) => (b as HTMLElement).click());
  await expect(cover).toHaveCount(0);
  await expect.poll(async () => (await call<{ notes: { text: string }[] }>(page, 'get_meeting', { id })).notes.map((n) => n.text)).toEqual(['Rappeler Karim']);
});

test('an interruption says why, and only the user goes on', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await recorder(page, { live: { state: 'paused', interrupted: { reason: 'call', at_s: 1458 }, recorded_s: 1458 } });
  await expect(page.locator(cover).getByRole('alert')).toContainText('Un appel a pris le micro à 24:18.');
  await page.clock.runFor(120_000);
  expect((await call<Live>(page, 'live_state')).state).toBe('paused');
});

test('the recording follows the user on the other pages', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await page.getByRole('button', { name: 'Réduire l’enregistrement' }).tap();
  await tab(page, 'notes').tap();
  await expect(page.locator('.bar')).toContainText(/\d\d:\d\d/);
  await page.getByRole('button', { name: 'Voir l’enregistrement en cours' }).last().tap();
  await expect(page.locator(cover)).toBeVisible();
});

test('a microphone refused, a phone that is full: nothing starts, and the sheet says what to do', async ({ page }) => {
  await openPhone(page, { plays: { mic: 'denied' } });
  await page.locator('nav .rec').tap();
  await sheet(page).locator('[data-start]').tap();
  await expect(sheet(page)).toContainText('Khairan n’a pas accès au micro');
  // Back from the settings, where the user allowed it: the meeting is ready, and still waits for its button.
  await page.evaluate(() => {
    const url = new URL(location.href);
    url.searchParams.delete('mic');
    history.replaceState(history.state, '', url);
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect(sheet(page).locator('[data-start]')).toBeEnabled();
  expect((await call<Live>(page, 'live_state')).state).toBe('idle');
  await openPhone(page, { plays: { room: '10' } });
  await page.locator('nav .rec').tap();
  await expect(sheet(page)).toContainText('Il n’y a plus de place sur ce téléphone.');
  await expect(sheet(page).locator('[data-start]')).toBeDisabled();
});

test('a text not written yet says that it waits for the end of the meeting being recorded', async ({ page }) => {
  await openPhone(page);
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await recorder(page, { here: { id, status: 'ended', text: 'waiting', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await expect(shown(page)).toContainText('Le texte sera écrit dès que ce téléphone peut le faire.');
  await call(page, 'start_meeting', { title: 'Atelier Brindille' });
  await expect(shown(page)).toContainText('Le texte sera écrit à la fin de l’enregistrement en cours.');
});

test('a report is asked for as soon as the meeting is stopped, and waits for its text', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await recorder(page, { here: { id, status: 'ended', text: 'writing', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await shown(page).getByRole('button', { name: 'Générer dès que possible' }).tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await expect(shown(page)).toContainText('La demande partira vers « MacBook de Camille » avec le texte.');
  // However long the text takes, nothing is written before it.
  await page.clock.runFor(8000);
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: false } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  await expect(shown(page)).toContainText('La demande part vers « MacBook de Camille ». Gardez Khairan ouvert un instant.');
  await page.clock.runFor(1200);
  await expect(shown(page)).toContainText('MacBook de Camille l’écrit avec son IA.');
  await page.clock.runFor(6000);
  await expect(shown(page)).toContainText('En bref');
});

test('the text is ticked as sent once the computer has it, not as soon as it is written', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  const step = (words: string) => shown(page).locator('.steps li').filter({ hasText: words });
  await setWaiting(page, { meetings: [id] });
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  // The computer is in reach, and has not been told of the meeting yet.
  await expect(step('Envoi du texte à votre ordinateur')).not.toHaveClass(/done/);
  await setWaiting(page, {});
  await setSync(page, {});
  await expect(step('Texte envoyé à votre ordinateur')).toHaveClass(/done/);
});

test('a computer out of reach, or that has had nothing yet, does not have the text', async ({ page }) => {
  await openPhone(page, { sync: 'away' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  const step = (words: string) => shown(page).locator('.steps li').filter({ hasText: words });
  await setWaiting(page, { meetings: [id] });
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  await expect(step('En attente de votre ordinateur')).not.toHaveClass(/done/);
  // Nothing was ever exchanged: the core has nothing to say to be waiting.
  const { devices } = await call<{ devices: Record<string, unknown>[] }>(page, 'device_sync_status');
  await setSync(page, { devices: devices.map((d) => ({ ...d, state: 'syncing', last_at: null })) });
  await setWaiting(page, {});
  await page.clock.runFor(1000);
  await expect(step('Envoi du texte à votre ordinateur')).not.toHaveClass(/done/);
  await expect(step('Texte envoyé à votre ordinateur')).toHaveCount(0);
});

test('a text that could not be written has no report to ask for yet', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await recorder(page, { here: { id, status: 'ended', text: 'failed', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  await expect(shown(page)).toContainText('Le texte n’a pas pu être écrit');
  await expect(shown(page).getByRole('button', { name: 'Générer dès que possible' })).toHaveCount(0);
});

test('a report the computer could not write is asked for again', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Compte rendu');
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  // The step of the text goes away and the button moves up: a finger down at that moment would miss it.
  await expect(shown(page).getByRole('button', { name: 'Lire la transcription' })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Générer dès que possible' }).tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await page.evaluate((m) => (window as unknown as { __stenoMock: { answerReport(id: string, state: string): void } }).__stenoMock.answerReport(m, 'failed'), id);
  await expect(shown(page)).toContainText('Le compte rendu n’a pas pu être écrit');
  await expect(shown(page)).toContainText('Ouvrez cette réunion sur « MacBook de Camille » pour savoir pourquoi.');
  await shown(page).getByRole('button', { name: 'Redemander' }).tap();
  await expect(shown(page)).toContainText('La demande part vers');
  await page.clock.runFor(8000);
  await expect(shown(page)).toContainText('En bref');
});

test('the report of a meeting of the computer is asked for too, once a computer is linked', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await call(page, 'import_transcript', { path: '/tmp/atelier.vtt', title: 'Atelier Brindille', startedAt: '2026-11-26T11:00:00+01:00' });
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Atelier Brindille').tap();
  await expect(shown(page)).toContainText('Pas encore de compte rendu');
  await shown(page).getByRole('button', { name: 'Générer dès que possible' }).tap();
  await expect(shown(page)).toContainText('La demande part vers « MacBook de Camille ».');
  await page.clock.runFor(1200);
  await expect(shown(page)).toContainText('Compte rendu en cours');
  await page.clock.runFor(6000);
  await expect(shown(page)).toContainText('En bref');
});

test('a meeting recorded around another device does not say that this phone did it', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const meeting = { path: '/tmp/atelier.vtt', title: 'Atelier Brindille', startedAt: '2026-11-26T11:00:00+01:00' };
  const { meeting_id: id } = await call<{ meeting_id: string }>(page, 'import_transcript', meeting);
  await comesFromAnother(page, id);
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Atelier Brindille').tap();
  await expect(shown(page)).toContainText('Pas encore de compte rendu');
  for (const words of ['Transcrite', 'Texte envoyé', 'sur ce téléphone']) await expect(shown(page)).not.toContainText(words);
  await shown(page).getByRole('button', { name: 'Transcription', exact: true }).tap();
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await shown(page).getByRole('button', { name: 'Générer dès que possible' }).tap();
  await expect(shown(page)).toContainText('La demande part vers « MacBook de Camille ».');
  // Made confidential here, no AI reads it any more.
  await call(page, 'set_confidential', { id, on: true });
  await call(page, 'rename_meeting', { id, title: 'Atelier Verger' });
  await expect(shown(page)).toContainText('Atelier Verger');
  await expect(shown(page)).toContainText('Cette réunion reste sur ce téléphone.');
  await expect(shown(page)).not.toContainText('Pas encore de compte rendu');
  await expect(shown(page).getByRole('button', { name: 'Générer dès que possible' })).toHaveCount(0);
});

test('a meeting recorded here never seems to come from another device, however long the phone takes to say so', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: false }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  const opens = async (ms: number | null) => {
    await page.evaluate((late) => {
      const mock = (window as unknown as { __stenoMock: { slow: (cmd: string, ms: number) => void; fail: (cmd: string) => void } }).__stenoMock;
      mock.slow('get_meeting_context', late ?? 0);
      if (late === null) mock.fail('get_meeting_context');
    }, ms);
    await shown(page).getByRole('button', { name: /^Retour/ }).tap();
    await tab(page, 'meetings').tap();
    await shown(page).getByText('Atelier Brindille').tap();
    await expect(shown(page).getByRole('heading', { name: 'Atelier Brindille' })).toBeVisible();
  };
  // Longer than any of these lines waits.
  await opens(60_000);
  await expect(shown(page)).not.toContainText('Pas encore de compte rendu');
  await expect(shown(page).getByRole('button', { name: 'Transcription', exact: true })).toHaveCount(0);
  await page.clock.runFor(60_000);
  await expect(shown(page)).toContainText('Transcrite sur ce téléphone');
  // Not known at all, the meeting can still be read and summarised.
  await opens(null);
  await expect(shown(page)).toContainText('Pas encore de compte rendu');
  await expect(shown(page).getByRole('button', { name: 'Transcription', exact: true })).toBeVisible();
});

test('before the first report, the user is told which AI reads the meeting and who receives it, and asked: only once', async ({ page }) => {
  await openPhone(page, { sync: 'linked', agreed: [] });
  const meetings = ['Atelier Brindille', 'Atelier Potager'];
  for (const title of meetings) await call(page, 'import_transcript', { path: '/tmp/atelier.vtt', title, startedAt: '2026-11-26T11:00:00+01:00' });
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Atelier Brindille').tap();
  const ask = () => shown(page).getByRole('button', { name: 'Générer dès que possible' });
  const said = page.getByRole('dialog', { name: 'Faire lire cette réunion par une IA ?' });
  // Left without an answer, nothing goes, and the question comes back.
  for (const leave of ['Annuler', 'Escape']) {
    await ask().tap();
    await expect(said).toContainText('Sur l’un de vos ordinateurs, Claude Code lira vos questions, le texte de cette réunion, vos notes et, si besoin, vos autres réunions');
    await expect(said).toContainText('Ce qui est lu est envoyé à l’entreprise qui propose cette IA : Anthropic.');
    await expect(said).toContainText('Le son et ce qui est confidentiel ne partent jamais.');
    if (leave === 'Escape') await page.keyboard.press('Escape');
    else await said.getByRole('button', { name: leave }).tap();
    await expect(said).toHaveCount(0);
    await expect(ask()).toBeFocused();
  }
  await expect(shown(page)).not.toContainText('Compte rendu demandé');
  await ask().tap();
  await said.getByRole('button', { name: 'Demander le compte rendu' }).tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await shown(page).getByRole('button', { name: 'Retour : Réunions' }).tap();
  await shown(page).getByText('Atelier Potager').tap();
  await ask().tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await expect(said).toHaveCount(0);
});

test('without a computer, a meeting without a report has nobody to ask', async ({ page }) => {
  await openPhone(page);
  await call(page, 'import_transcript', { path: '/tmp/atelier.vtt', title: 'Atelier Brindille', startedAt: '2026-11-26T11:00:00+01:00' });
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Atelier Brindille').tap();
  await expect(shown(page)).toContainText('Pas encore de compte rendu. Il est rédigé par l’agent IA de votre ordinateur.');
  await expect(shown(page).getByRole('button', { name: 'Générer dès que possible' })).toHaveCount(0);
});

test('a confidential meeting stays here: no report to ask for, nothing to listen to', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await page.locator('nav .rec').tap();
  await sheet(page).getByRole('switch', { name: /Confidentielle/ }).tap();
  await sheet(page).locator('[data-start]').tap();
  await page.locator(cover).waitFor();
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Cette réunion reste sur ce téléphone.');
  await page.clock.runFor(8000);
  await expect(shown(page)).toContainText('Transcrite sur ce téléphone');
  for (const name of ['Générer dès que possible', 'Écouter']) await expect(shown(page).getByRole('button', { name })).toHaveCount(0);
});

test('the text is written without the file that tells the voices apart, and says so', async ({ page }) => {
  await openPhone(page, { plays: { speech: 'failed', writes: '1' } });
  await page.locator('nav .rec').tap();
  await expect(sheet(page).locator('[data-start]')).toBeEnabled();
  await expect(sheet(page)).not.toContainText('modèle qui écrit le texte');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Enregistrée sur ce téléphone');
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: null, no_space: false, no_voices: true }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  await shown(page).getByRole('button', { name: 'Lire la transcription' }).tap();
  await expect(sheet(page)).toContainText('Les voix n’ont pas pu être distinguées dans cette réunion');
});

test('a tall sheet is above the head of the recording: its title and its handle show', async ({ page }) => {
  await openPhone(page);
  for (let i = 1; i <= 18; i++) await call(page, 'create_project', { name: `Chantier ${i}` });
  await startsRecording(page);
  await page.getByRole('button', { name: 'À propos de cette réunion' }).tap();
  await sheet(page).getByRole('button', { name: /^Projet/ }).tap();
  await expect(sheet(page).getByRole('radio', { name: 'Chantier 18' })).toBeAttached();
  // A touch passes over what is `inert`, the eye does not.
  const over = await sheet(page).evaluate((top) => {
    document.querySelectorAll('[inert]').forEach((e) => e.removeAttribute('inert'));
    return ['h2', '.grab'].map((what) => {
      const box = top.querySelector(what)!.getBoundingClientRect();
      return top.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2));
    });
  });
  expect(over).toEqual([true, true]);
});

test('while what is said is read, a moment is marked and an aside starts from the bar', async ({ page }) => {
  await openPhone(page);
  const id = await startsRecording(page);
  await page.clock.runFor(9000);
  const open = page.locator(cover);
  await expect(open.getByRole('tab')).toHaveText(['Notes', 'En direct']);
  await open.getByRole('tab', { name: 'En direct' }).tap();
  const bar = page.locator('.ends').getByRole('button');
  await expect(bar).toHaveText(['Marquer', 'Aparté', 'Pause', 'Arrêter']);
  await bar.getByText('Marquer').tap();
  await expect.poll(async () => (await call<{ notes: { kind: string }[] }>(page, 'get_meeting', { id })).notes.map((n) => n.kind)).toEqual(['mark']);
  await page.getByRole('button', { name: 'Aparté' }).tap();
  await expect(page.getByRole('button', { name: 'Aparté' })).toHaveAttribute('aria-pressed', 'true');
  expect((await call<{ aside: boolean }>(page, 'live_state')).aside).toBe(true);
  // With the notes they are under the field, once.
  await open.getByRole('tab', { name: 'Notes' }).tap();
  await expect(bar).toHaveText(['Pause', 'Arrêter']);
  await expect(open.getByRole('button', { name: 'Marquer' })).toBeVisible();
});

test('the end of a meeting that is missing is told above its report too', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(shown(page)).toContainText('Compte rendu');
  await recorder(page, { here: { id, status: 'done', text: 'written', error: null, cut_at_s: 1458, no_space: false, no_voices: false }, live: { writing: null } });
  await call(page, 'rename_meeting', { id, title: 'Atelier Brindille' });
  const cut = shown(page).getByText('L’app s’est arrêtée à 24:18 de l’enregistrement. Tout ce qui précède est gardé.');
  await expect(cut).toHaveCount(1);
  await shown(page).getByRole('button', { name: 'Générer dès que possible' }).tap();
  await expect(shown(page)).toContainText('Compte rendu demandé');
  await page.clock.runFor(8000);
  await expect(shown(page)).toContainText('En bref');
  await expect(cut).toHaveCount(1);
  await expect(cut).toBeInViewport({ ratio: 1 });
});

test('what is said shows its last sentence, under the name of the meeting, until the user goes up in it', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await page.clock.runFor(120_000);
  const open = page.locator(cover);
  const live = open.locator('.live');
  const last = live.locator('li').last();
  const left = () => live.evaluate((e) => Math.round(e.scrollHeight - e.scrollTop - e.clientHeight));
  const shows = async () => {
    await expect(last).toBeInViewport({ ratio: 1 });
    for (const what of [open.getByRole('heading', { level: 1 }), open.getByRole('timer'), open.getByRole('tab', { name: 'Notes' }), page.getByRole('button', { name: 'Arrêter' })]) await expect(what).toBeInViewport({ ratio: 1 });
  };
  await open.getByRole('tab', { name: 'En direct' }).tap();
  await shows();
  // It follows.
  const said = (await last.textContent())!;
  await page.clock.runFor(30_000);
  await expect(last).not.toHaveText(said);
  await shows();
  // Nor does it lose the end once the oldest sentences go. Not while an earlier one is being read: that one stays in place.
  await page.clock.runFor(300_000);
  await expect.poll(left).toBeLessThan(2);
  await live.evaluate((e) => new Promise((seen) => (e.addEventListener('scroll', seen, { once: true }), (e.scrollTop -= 700))));
  const read = await live.evaluate((e) => {
    const line = [...e.querySelectorAll('li')].find((x) => x.getBoundingClientRect().top > e.getBoundingClientRect().top)!;
    line.id = 'read';
    return line.getBoundingClientRect().top;
  });
  await page.clock.runFor(30_000);
  expect(await left()).toBeGreaterThan(700);
  expect(await page.locator('#read').evaluate((e) => e.getBoundingClientRect().top)).toBe(read);
});

for (const scale of [1, 1.29, 2])
  test(`in the lowest window, text at ${scale * 100} %, the page goes down to what is said, under its two tabs`, async ({ page }) => {
    await openPhone(page, { os: 'android', room: ROOMS.window, scale });
    await startsRecording(page);
    await page.clock.runFor(9000);
    await page.getByRole('tab', { name: 'En direct' }).tap();
    const edges = async (l: Locator) => {
      const b = (await l.boundingBox())!;
      return { top: b.y, bottom: b.y + b.height };
    };
    await expect(async () => {
      const head = await edges(page.locator('.cover .head'));
      for (const one of await page.locator('.cover').getByRole('tab').all()) expect((await edges(one)).top).toBeGreaterThanOrEqual(head.bottom);
      const buttons = await edges(page.locator('.ends'));
      expect(Math.abs((await edges(page.locator('.cover .live'))).bottom - buttons.top)).toBeLessThan(1);
    }).toPass({ timeout: 3000 });
  });

test('« Terminé » with nothing typed puts the keyboard away: « Arrêter » is there again', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  const field = page.locator(cover).getByRole('textbox');
  await field.tap();
  await field.fill('Relire le plan');
  await field.press('Enter');
  // One more may follow.
  await expect(field).toHaveValue('');
  await expect(field).toBeFocused();
  await field.press('Enter');
  await expect(field).not.toBeFocused();
  await expect(page.locator(cover).locator('.mine .ln')).toHaveCount(1);
});

test('the bar that reduces the recording stays above a long list of notes', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  const field = page.locator(cover).getByRole('textbox');
  for (let i = 1; i <= 16; i++) {
    await field.fill(`Point ${i}`);
    await field.press('Enter');
    await expect(field).toHaveValue('');
  }
  await expect(page.locator(cover).locator('.mine .ln')).toHaveCount(16);
  await page.locator(cover).evaluate((e) => (e.scrollTop = e.scrollHeight));
  await expect(page.getByRole('button', { name: 'Réduire l’enregistrement' })).toBeInViewport({ ratio: 1 });
  await expect(field).toBeInViewport({ ratio: 1 });
});

test('a server that does not answer is not said to be a missing Wi-Fi, and the download may still be stopped', async ({ page }) => {
  await openPhone(page, { plays: { speech: 'retrying' } });
  await page.getByRole('button', { name: 'Réglages', exact: true }).tap();
  await shown(page).getByRole('button', { name: /^Transcription/ }).tap();
  await expect(shown(page)).toContainText('Le serveur ne répond pas pour l’instant. Le téléchargement reprendra tout seul.');
  await expect(shown(page).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '41');
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page)).toContainText('Pas encore sur ce téléphone.');
});

test('while the model is missing, the page of the recording says the text comes later', async ({ page }) => {
  await openPhone(page, { plays: { speech: 'missing' } });
  await startsRecording(page);
  await page.locator(cover).getByRole('tab', { name: 'En direct' }).tap();
  await expect(page.locator(cover)).toContainText('Le texte sera écrit dès que ce téléphone sera prêt.');
});

test('a meeting that is still on the watch says so, and the user may go without the rest', async ({ page }) => {
  await openPhone(page);
  const meeting = await startsRecording(page);
  await page.clock.runFor(3000);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await setWatch(page, { waiting: [{ meeting, left_s: 65, going_on: true }], recorded: [meeting] });
  await expect(shown(page)).toContainText('En cours sur votre montre');
  await expect(shown(page).getByRole('button', { name: 'Faire sans la suite' })).toHaveCount(0);
  await setWatch(page, { waiting: [{ meeting, left_s: 4210, going_on: false }] });
  await expect(shown(page)).toContainText('Sur votre montre, 1 h 10 à recevoir');
  await expect(shown(page)).not.toContainText('Transcription');
  await setWatch(page, { full: true });
  await expect(shown(page)).toContainText('Libérez-en pour recevoir la suite');
  await setWatch(page, { full: false });
  await tab(page, 'meetings').tap();
  await expect(shown(page).locator(`.ln [data-meeting="${meeting}"]`)).toContainText('Sur votre montre, 1 h 10 à recevoir');
  await shown(page).locator(`.ln [data-meeting="${meeting}"]`).tap();
  await shown(page).getByRole('button', { name: 'Faire sans la suite' }).tap();
  await expect(sheet(page)).toContainText('sera effacé de votre montre');
  await sheet(page).getByRole('button', { name: 'Faire sans la suite' }).tap();
  await expect(shown(page)).toContainText('Enregistrée avec votre montre');
  await expect(shown(page)).toContainText('Transcription');
});
