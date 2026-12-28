// Questions put from the phone to the AI of a linked computer, while recording and on the page of a meeting, on the fake backend.
import { expect, test, type Page } from '@playwright/test';
import { AI, answers, call, openPhone, resize, ROOMS, setAis, setSync, sheet, shown, startsRecording, tab } from './phone';
import { olderComputer } from './screens';

const cover = (page: Page) => page.locator('[data-recording]');
const part = (page: Page, name: 'notes' | 'text' | 'ask') => cover(page).locator(`[data-part=${name}]`);
const field = (page: Page) => page.locator('.ask textarea:visible');
const question = (page: Page, text: string) => page.locator('[data-question]').filter({ hasText: text });
const put = async (page: Page, text: string) => {
  await field(page).fill(text);
  await field(page).press('Enter');
};
const computer = (state: 'up_to_date' | 'unreachable', silent = state === 'unreachable') => ({
  devices: [{ id: 'portable', name: 'MacBook de Camille', type: 'computer', answers: true, silent, state, via: 'wifi', last_at: '2026-11-26T12:00:00Z', error: null, version: 'same', ai: { report: [AI], question: [AI] } }],
});
const daily = async (page: Page) => {
  await tab(page, 'meetings').tap();
  await shown(page).locator('.ln [data-meeting="daily-cygne"]').tap();
  await expect(shown(page).getByRole('heading', { name: 'Daily CYGNE' })).toBeVisible();
};
const asked = async (page: Page, id: string) => (await call<{ requests: { query: string; status: string }[] }>(page, 'get_meeting', { id })).requests.map((r) => [r.query, r.status]);

test('nothing is asked without a computer to answer, nor about a confidential meeting', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  await expect(cover(page).getByRole('tab')).toHaveText(['Notes', 'En direct']);
  await part(page, 'text').tap();
  await expect(field(page)).toHaveCount(0);
  // A computer is linked while it records.
  await setSync(page, { ...computer('up_to_date'), direct: { on: true, addresses: [], port: null } });
  await expect(cover(page).getByRole('tab')).toHaveText(['Notes', 'En direct', 'Demander']);
  await expect(field(page)).toHaveAttribute('placeholder', 'Demander à Khairan…');
  await part(page, 'ask').tap();
  await field(page).fill('Qui reprend');
  await page.getByRole('button', { name: 'À propos de cette réunion' }).tap();
  await sheet(page).getByRole('switch', { name: /^Confidentielle/ }).tap();
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(cover(page).getByRole('tab')).toHaveText(['Notes', 'En direct']);
  await expect(part(page, 'notes')).toHaveAttribute('aria-selected', 'true');
  await expect(field(page)).toHaveCount(0);
});

test('the page of a confidential meeting has nowhere to ask', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await daily(page);
  await expect(shown(page).getByRole('heading', { name: 'Demander à Khairan' })).toBeVisible();
  await call(page, 'set_confidential', { id: 'daily-cygne', on: true });
  await expect(shown(page)).toContainText('Confidentielle');
  await expect(shown(page).getByRole('heading', { name: 'Demander à Khairan' })).toHaveCount(0);
  await expect(field(page)).toHaveCount(0);
});

test('another AI chosen on the computer is told of before it reads a question, and one that stays there is not', async ({ page }) => {
  await openPhone(page, { sync: 'linked', agreed: [] });
  await daily(page);
  const said = page.getByRole('dialog', { name: 'Faire lire cette réunion par une IA ?' });
  const goes = async (text: string) => {
    await put(page, text);
    await expect(question(page, text)).toBeVisible();
    await expect(said).toHaveCount(0);
  };
  await setAis(page, []);
  await goes('Combien de points ?');
  await setAis(page, [AI, { name: 'Codex', company: 'OpenAI' }]);
  await put(page, 'Qui reprend le dossier ?');
  await expect(said).toContainText('Claude Code ou Codex lira vos questions');
  await expect(said).toContainText('à l’entreprise qui propose cette IA : Anthropic ou OpenAI.');
  await said.getByRole('button', { name: 'Poser la question' }).tap();
  await expect(question(page, 'Qui reprend le dossier ?')).toBeVisible();
  await setAis(page, [AI]);
  await goes('Quand livre-t-on ?');
  // A command of their own has no name.
  await setAis(page, [{}]);
  await put(page, 'Que reste-t-il ?');
  await expect(said).toContainText('l’IA choisie lira vos questions');
  await expect(said).toContainText('Ce qui est lu est envoyé à l’entreprise qui propose cette IA, sauf si c’est une IA locale.');
});

test('a question is put under what is said, once the user agreed, and its answer opens where it was said', async ({ page }) => {
  await openPhone(page, { sync: 'linked', agreed: [] });
  const id = await startsRecording(page);
  await page.clock.runFor(12_000);
  await part(page, 'text').tap();
  await put(page, 'Combien de points ?');
  await expect(sheet(page)).toContainText('Faire lire cette réunion par une IA ?');
  await expect(sheet(page)).toContainText('Sur l’un de vos ordinateurs, Claude Code lira vos questions, le texte de cette réunion, vos notes et, si besoin, vos autres réunions');
  await sheet(page).getByRole('button', { name: 'Annuler' }).tap();
  // Nothing left, and nothing is lost.
  expect(await asked(page, id)).toEqual([]);
  await expect(field(page)).toHaveValue('Combien de points ?');
  await field(page).press('Enter');
  await sheet(page).getByRole('button', { name: 'Poser la question' }).tap();
  await expect(part(page, 'ask')).toHaveAttribute('aria-selected', 'true');
  await expect(question(page, 'Combien de points')).toContainText('Khairan cherche dans vos réunions…');
  await expect(field(page)).toHaveValue('');
  await page.clock.runFor(4000);
  const answer = question(page, 'Combien de points');
  await expect(answer).toContainText('Trois points, à condition de réutiliser la table de référence des modèles de vélos.');
  await expect(answer).not.toContainText('TL;DR');
  await expect(answer).not.toContainText('Sources');
  // Everyone still has the same name: the hour alone.
  await expect(answer.locator('.from button').first()).toHaveText(/^\d\d:\d\d$/);
  await answer.locator('.from button').first().tap();
  await expect(sheet(page).getByRole('heading', { name: 'Transcription' })).toBeVisible();
  await expect(sheet(page).locator('[data-segment].hit')).toBeInViewport();
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(sheet(page).getByRole('heading', { name: 'Transcription' })).toHaveCount(0);
  // The next one leaves at once.
  await put(page, 'Et pour les vélos cargo ?');
  await expect(question(page, 'Et pour les vélos cargo')).toContainText('Khairan cherche dans vos réunions…');
  expect((await asked(page, id)).map(([query]) => query)).toEqual(['Combien de points ?', 'Et pour les vélos cargo ?']);
});

test('an answer that comes while something else is read is told by a dot, until it is looked at', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await startsRecording(page);
  await part(page, 'ask').tap();
  await put(page, 'Combien de points ?');
  await question(page, 'Combien de points').waitFor();
  await part(page, 'notes').tap();
  await expect(part(page, 'ask')).toHaveAccessibleName('Demander');
  await page.clock.runFor(4000);
  await expect(part(page, 'ask')).toHaveAccessibleName(/^Demander\s*Réponse prête$/);
  await part(page, 'ask').tap();
  await expect(question(page, 'Combien de points')).toContainText('Trois points');
  await expect(part(page, 'ask')).toHaveAccessibleName('Demander');
});

test('out of reach, a question waits and says so, then leaves by itself', async ({ page }) => {
  await openPhone(page, { sync: 'away' });
  await startsRecording(page);
  await page.clock.runFor(7000);
  await part(page, 'ask').tap();
  await expect(cover(page)).toContainText('MacBook de Camille est hors de portée');
  await expect(cover(page)).toContainText('Les réponses viennent de votre ordinateur');
  await expect(field(page)).toHaveAttribute('placeholder', 'Préparer une question…');
  await put(page, 'Qui reprend les doublons ?');
  await expect(question(page, 'Qui reprend les doublons')).toContainText(/Posée à \d\d:\d\d, pas encore partie/);
  await page.clock.runFor(30_000);
  await expect(question(page, 'Qui reprend les doublons')).toContainText('pas encore partie');
  await setSync(page, computer('up_to_date'));
  await expect(cover(page)).toContainText('MacBook de Camille répond');
  await page.clock.runFor(1000);
  await expect(question(page, 'Qui reprend les doublons')).toContainText('Khairan cherche dans vos réunions…');
  // Switched off with the question: the two were in step a moment ago, and nothing answers.
  await setSync(page, computer('up_to_date', true));
  await expect(cover(page)).toContainText('MacBook de Camille est hors de portée');
  await expect(question(page, 'Qui reprend les doublons')).toContainText('Votre ordinateur a votre question. La réponse arrivera dès qu’il sera à portée.');
  await setSync(page, computer('up_to_date'));
  await page.clock.runFor(4000);
  await expect(question(page, 'Qui reprend les doublons')).toContainText('Trois points');
});

test('a computer whose Khairan is too old for questions says which one to update', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await olderComputer(page);
  await daily(page);
  await expect(shown(page)).toContainText('Mettez à jour Khairan sur « MacBook de Camille ». Sa version ne répond pas encore aux questions posées d’un autre appareil.');
  await expect(field(page)).toHaveCount(0);
  await startsRecording(page);
  await part(page, 'ask').tap();
  await expect(cover(page)).toContainText('Mettez à jour Khairan sur « MacBook de Camille »');
  await expect(field(page)).toHaveCount(0);
});

test('a question is taken back, and one that failed is put again', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const id = await startsRecording(page);
  await part(page, 'ask').tap();
  await put(page, 'Une question de trop');
  await question(page, 'Une question de trop').getByRole('button', { name: 'Annuler la question' }).tap();
  await expect(question(page, 'Une question de trop')).toHaveCount(0);
  await put(page, 'Qui suit la migration ?');
  await question(page, 'Qui suit la migration').waitFor();
  await answers(page, { status: 'error', error: 'l’agent n’a rien répondu' });
  await expect(question(page, 'Qui suit la migration')).toContainText('L’agent n’a rien répondu.');
  await question(page, 'Qui suit la migration').getByRole('button', { name: 'Réessayer' }).tap();
  // The same question: the one that failed goes.
  await expect(question(page, 'Qui suit la migration')).toHaveCount(1);
  await expect(question(page, 'Qui suit la migration')).toContainText('Khairan cherche dans vos réunions…');
  await page.clock.runFor(4000);
  await expect(question(page, 'Qui suit la migration')).toContainText('Trois points');
  expect((await asked(page, id)).map(([, status]) => status)).toEqual(['cancelled', 'error', 'done']);
});

test('a question being typed stays, whatever is opened, and when the phone is folded', async ({ page }) => {
  await openPhone(page, { os: 'android', sync: 'linked', room: ROOMS.foldClosed });
  await startsRecording(page);
  await part(page, 'text').tap();
  await field(page).fill('Est-ce que la reprise');
  await part(page, 'notes').tap();
  await expect(field(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Réduire l’enregistrement' }).tap();
  await page.getByRole('button', { name: 'Voir l’enregistrement en cours' }).last().tap();
  await part(page, 'ask').tap();
  await expect(field(page)).toHaveValue('Est-ce que la reprise');
  await resize(page, ROOMS.foldOpen);
  await expect(cover(page).getByRole('tab')).toHaveText(['Notes', 'Demander']);
  await expect(cover(page).getByRole('region', { name: 'En direct' })).toBeVisible();
  await part(page, 'ask').tap();
  await expect(field(page)).toHaveValue('Est-ce que la reprise');
  await resize(page, ROOMS.foldClosed);
  await part(page, 'ask').tap();
  await expect(field(page)).toHaveValue('Est-ce que la reprise');
});

test('a long answer is read from its first line, and what comes next does not move what is being read', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await startsRecording(page);
  await part(page, 'ask').tap();
  const asks = cover(page).getByRole('region', { name: 'Demander' });
  /** How far below the top of the part this question starts. */
  const under = async (text: string) => (await question(page, text).boundingBox())!.y - (await asks.boundingBox())!.y;
  const points = Array.from({ length: 24 }, (_, i) => `- Point ${i + 1} : le groupe attend l’analyse des doublons.`).join('\n');
  await put(page, 'Quels points ?');
  await question(page, 'Quels points').waitFor();
  await answers(page, { status: 'done', answer_md: `Il en reste vingt-quatre.\n\n${points}` });
  await put(page, 'Et depuis hier ?');
  await question(page, 'Et depuis hier').waitFor();
  await answers(page, { status: 'done', answer_md: `Les mêmes.\n\n${points}` });
  await question(page, 'Et depuis hier').getByRole('button', { name: 'Lire la suite' }).tap();
  await expect(question(page, 'Et depuis hier')).toContainText('Point 24');
  await expect.poll(() => under('Et depuis hier')).toBeLessThan(20);
  expect(await under('Et depuis hier')).toBeGreaterThanOrEqual(0);
  await put(page, 'Qui s’en charge ?');
  await expect(question(page, 'Qui s’en charge')).toBeInViewport({ ratio: 1 });
  // Read again, while the answer comes.
  await asks.evaluate((e) => e.scrollTo({ top: 0 }));
  await expect(question(page, 'Quels points')).toBeInViewport();
  await answers(page, { status: 'done', answer_md: 'Camille, dès lundi.\n\nThomas relit le mardi, puis Inès prévient le support et le partenaire logistique.' });
  await expect(question(page, 'Qui s’en charge')).toContainText('Camille, dès lundi.');
  // The page is drawn again: what follows its size has moved.
  await asks.evaluate((e) => new Promise<void>((done) => new ResizeObserver((_, o) => (o.disconnect(), done())).observe(e)));
  expect(await asks.evaluate((e) => e.scrollTop)).toBe(0);
  // Another question: the user looks at it.
  await put(page, 'Et l’équipe Atelier ?');
  await expect(question(page, 'Et l’équipe Atelier')).toBeInViewport({ ratio: 1 });
});

test('after a while, what may be worth asking is one touch away', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await startsRecording(page);
  await part(page, 'ask').tap();
  const suggested = cover(page).getByRole('group', { name: 'Questions proposées' }).getByRole('button');
  await page.clock.runFor(60_000);
  await expect(suggested).toHaveCount(0);
  await page.clock.runFor(245_000);
  await expect(suggested).toHaveText(['Résumer les 5 dernières minutes', 'Ce qui reste à trancher', 'Ce qui me concerne']);
  await suggested.nth(1).tap();
  await expect(question(page, 'Qu’est-ce qui reste à trancher')).toBeVisible();
  // Not twice at the same time.
  await expect(suggested.nth(1)).toBeDisabled();
  await page.clock.runFor(4000);
  await expect(suggested.nth(1)).toBeEnabled();
});

test('a question is put on the page of a meeting, and its answer is found there from anywhere', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await daily(page);
  await put(page, 'Quand passe le batch en production ?');
  await expect(shown(page).getByRole('heading', { name: /^Demandes à Khairan\s*1$/ })).toBeVisible();
  await expect(question(page, 'Quand passe le batch')).toContainText('Khairan cherche dans vos réunions…');
  await tab(page, 'notes').tap();
  await page.clock.runFor(4000);
  const told = page.getByRole('status').filter({ hasText: 'Réponse prête' });
  await expect(told).toBeVisible();
  await told.getByRole('button', { name: 'Voir' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Daily CYGNE' })).toBeAttached();
  const answer = shown(page).locator('[data-question]');
  await expect(answer).toContainText('Trois points');
  await expect(answer).toBeInViewport({ ratio: 1 });
  // The voices have their names here.
  await expect(answer.locator('.from button').first()).toHaveText(/^\d\d:\d\d \S/);
  await answer.locator('.from button').first().tap();
  await expect(sheet(page).locator('[data-segment].hit').first()).toBeInViewport();
});

test('a question that failed says so until it is closed', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await daily(page);
  await put(page, 'Quand passe le batch en production ?');
  await question(page, 'Quand passe le batch').waitFor();
  await tab(page, 'notes').tap();
  await answers(page, { status: 'error', error: 'l’agent n’a rien répondu' });
  const told = page.getByRole('alert').filter({ hasText: 'Question restée sans réponse' });
  await page.clock.runFor(30_000);
  await expect(told.getByRole('button', { name: 'Voir' })).toBeVisible();
  await told.getByRole('button', { name: 'Fermer le message' }).tap();
  await expect(told).toHaveCount(0);
});
