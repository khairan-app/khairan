import { expect, test } from '@playwright/test';
import { call, openPhone, recorder, setSync, setWaiting, setWatch, sheet, shown, startsRecording, tab } from './phone';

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
