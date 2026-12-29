// A meeting that a linked computer listens to, on « Aujourd’hui » and on its own screen, from which that computer is asked, on the
// fake backend.
import { expect, test, type Page } from '@playwright/test';
import { AI, answers, call, callBecomes, openPhone, resize, ROOMS, setSync, sheet, shown, startsRecording, tab } from './phone';

const NAME = 'Point client Hublot';
const card = (page: Page, name = NAME) => shown(page).getByRole('region', { name });
/** Those that are over, or no longer heard. */
const line = (page: Page) => shown(page).getByRole('button', { name: new RegExp(NAME) });
const screen = (page: Page) => page.locator('[data-listening]');
const field = (page: Page) => screen(page).locator('.ask textarea');
const question = (page: Page, text: string) => page.locator('[data-question]').filter({ hasText: text });
const put = async (page: Page, text: string) => {
  await field(page).fill(text);
  await field(page).press('Enter');
};
const opened = async (page: Page) => {
  await card(page).getByRole('button', { name: 'Demander' }).tap();
  await expect(screen(page)).toBeVisible();
};
const laptop = (state: 'up_to_date' | 'unreachable') => ({ id: 'portable', name: 'MacBook de Camille', type: 'computer', answers: true, silent: state === 'unreachable', state, via: 'wifi', last_at: '2026-11-26T12:00:00Z', error: null, version: 'same', ai: { report: [AI], question: [AI] } });

test('what a computer listens to is on « Aujourd’hui », and that computer is asked from there', async ({ page }) => {
  await openPhone(page, { sync: 'listening', agreed: [] });
  await expect(card(page)).toContainText(/Écoute · 12:0\d/);
  await expect(card(page)).toContainText('Sur MacBook de Camille, par Teams');
  // A finger anywhere on it.
  await card(page).getByRole('heading').tap({ force: true });
  await expect(screen(page)).toHaveAccessibleName(NAME);
  await expect(screen(page)).toContainText('Une question sur ce qui se dit ?');
  await expect(screen(page)).toContainText('Vos questions ne s’affichent que sur ce téléphone, même si vous partagez l’écran de l’ordinateur.');
  // Nothing of what is said is here to be read.
  await expect(screen(page).getByRole('tab')).toHaveCount(0);
  const clock = screen(page).locator('.clock');
  const was = await clock.textContent();
  await page.clock.runFor(1500);
  await expect(clock).not.toHaveText(was!);
  await put(page, 'Quel prix avait-on annoncé ?');
  await expect(sheet(page)).toContainText('Sur « MacBook de Camille », Claude Code lira vos questions');
  await sheet(page).getByRole('button', { name: 'Poser la question' }).tap();
  await expect(question(page, 'Quel prix')).toContainText('Khairan cherche dans vos réunions…');
  await page.clock.runFor(4000);
  await expect(question(page, 'Quel prix')).toContainText('1 200 € par site et par an, avec les trois premiers mois offerts.');
  // Where it was said is told, and opens nothing: it was said there.
  await expect(question(page, 'Quel prix').locator('.from > *')).toHaveText(['10:52 Karim', '11:36 Sophie']);
  await expect(question(page, 'Quel prix').locator('.from button')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(screen(page)).toHaveCount(0);
  await expect(card(page)).toBeVisible();
  await expect(card(page)).not.toContainText('Réponse prête');
});

test('an answer that comes while something else is read is told, on its card too, until it is looked at', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await opened(page);
  await put(page, 'Quel prix avait-on annoncé ?');
  await question(page, 'Quel prix').waitFor();
  await screen(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(card(page)).not.toContainText('Réponse prête');
  await tab(page, 'notes').tap();
  await page.clock.runFor(4000);
  const told = page.getByRole('status').filter({ hasText: 'Réponse prête' });
  await expect(told.getByRole('button', { name: 'Voir' })).toBeVisible();
  await tab(page, 'today').tap();
  await expect(card(page)).toContainText('Réponse prête');
  await told.getByRole('button', { name: 'Voir' }).tap();
  await expect(question(page, 'Quel prix')).toContainText('1 200 €');
  await screen(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(card(page)).toBeVisible();
  await expect(card(page)).not.toContainText('Réponse prête');
});

test('a question left without an answer is told as such, and no longer above its own screen', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await opened(page);
  await put(page, 'Quel prix avait-on annoncé ?');
  await question(page, 'Quel prix').waitFor();
  await screen(page).getByRole('button', { name: 'Fermer' }).tap();
  await answers(page, { status: 'error', error: 'l’agent n’a rien répondu' });
  const told = page.getByRole('alert').filter({ hasText: 'Question restée sans réponse' });
  await expect(told).toBeVisible();
  await expect(card(page)).toContainText('Question restée sans réponse');
  await expect(card(page)).not.toContainText('Réponse prête');
  // By its card, and not by the message.
  await opened(page);
  await expect(question(page, 'Quel prix')).toContainText('L’agent n’a rien répondu.');
  await expect(told).toHaveCount(0);
  await question(page, 'Quel prix').getByRole('button', { name: 'Réessayer' }).tap();
  await page.clock.runFor(4000);
  await expect(question(page, 'Quel prix')).toContainText('1 200 €');
});

for (const [where, phone] of [['in the largest text', { scale: 2 }], ['in the smallest window', { os: 'android', room: ROOMS.window }]] as const)
  test(`a very long title leaves the way back and the field in sight, ${where}`, async ({ page }) => {
    await openPhone(page, { sync: 'listening', ...phone });
    const title = 'Atelier Verger : reprise des relevés, budget de janvier et calendrier des livraisons';
    await callBecomes(page, { title });
    await card(page, title).getByRole('button', { name: 'Demander' }).tap();
    await expect(screen(page)).toHaveAccessibleName(title);
    await expect(field(page)).toBeInViewport({ ratio: 1 });
    await expect(screen(page).getByRole('button', { name: 'Fermer' })).toBeInViewport({ ratio: 1 });
  });

for (const [where, phone] of [['on a phone', {}], ['in the largest text', { scale: 2 }], ['in the smallest window', { os: 'android', room: ROOMS.window }], ['on a table', { room: ROOMS.duoTable }]] as const)
  test(`it is paused, ends, then comes with what was asked, ${where}`, async ({ page }) => {
    await openPhone(page, { sync: 'listening', ...phone });
    await opened(page);
    for (const text of ['Quel prix avait-on annoncé ?', 'Combien de sites ont-ils ?']) {
      await put(page, text);
      await question(page, text).waitFor();
      await page.clock.runFor(4000);
      await expect(question(page, text)).toContainText('1 200 €');
    }
    await callBecomes(page, { state: 'paused' });
    await expect(screen(page)).toContainText('En pause');
    await expect(screen(page).locator('.clock')).toHaveCount(0);
    await callBecomes(page, { state: 'over' });
    await expect(screen(page)).toContainText('Réunion terminée');
    await expect(screen(page)).toContainText('La réunion est finie. Elle arrivera ici dès qu’elle sera prête.');
    await expect(screen(page)).not.toContainText('même si vous partagez l’écran');
    // It is still on the computer, which still answers.
    await expect(field(page)).toBeVisible();
    await screen(page).getByRole('button', { name: 'Fermer' }).tap();
    await expect(card(page)).toHaveCount(0);
    await line(page).tap();
    const open = screen(page).getByRole('button', { name: 'Ouvrir la réunion' });
    await expect(open).toHaveCount(0);
    await callBecomes(page, 'here');
    await expect(screen(page)).toContainText('La réunion est arrivée sur ce téléphone, avec vos questions.');
    // Whatever is asked, and however little room there is.
    await expect(open).toBeInViewport({ ratio: 1 });
    await expect(question(page, 'Combien de sites')).toContainText('1 200 €');
    await open.tap();
    await expect(screen(page)).toHaveCount(0);
    await expect(shown(page).getByRole('heading', { name: NAME })).toBeAttached();
    await expect(shown(page).getByRole('heading', { name: /^Demandes à Khairan\s*2$/ })).toBeAttached();
    await expect(shown(page).locator('[data-question]')).toHaveCount(2);
    await tab(page, 'today').tap();
    await expect(card(page)).toHaveCount(0);
  });

test('what is read again is not moved by the end of the meeting, nor by an answer', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await opened(page);
  const asks = screen(page).getByRole('region', { name: 'Demander' });
  /** The page is drawn again: what follows its size has moved. */
  const drawn = () => asks.evaluate((e) => new Promise<void>((done) => new ResizeObserver((_, o) => (o.disconnect(), done())).observe(e)));
  const points = Array.from({ length: 24 }, (_, i) => `- Point ${i + 1} : le client attend la grille des prix.`).join('\n');
  await put(page, 'Quels points ?');
  await question(page, 'Quels points').waitFor();
  await answers(page, { status: 'done', answer_md: `Il en reste vingt-quatre.\n\n${points}` });
  await question(page, 'Quels points').getByRole('button', { name: 'Lire la suite' }).tap();
  await expect(question(page, 'Quels points')).toContainText('Point 24');
  await put(page, 'Qui s’en charge ?');
  await expect(question(page, 'Qui s’en charge')).toBeInViewport({ ratio: 1 });
  await callBecomes(page, { state: 'over' });
  await expect(screen(page)).toContainText('La réunion est finie. Elle arrivera ici dès qu’elle sera prête.');
  await drawn();
  await expect(question(page, 'Qui s’en charge')).toBeInViewport({ ratio: 1 });
  await asks.evaluate((e) => e.scrollTo({ top: 0 }));
  await expect(question(page, 'Quels points')).toBeInViewport();
  await answers(page, { status: 'done', answer_md: 'Karim, dès lundi.\n\nSophie relit le mardi, puis Inès prévient le client et le partenaire logistique.' });
  await expect(question(page, 'Qui s’en charge')).toContainText('Karim, dès lundi.');
  await drawn();
  expect(await asks.evaluate((e) => e.scrollTop)).toBe(0);
});

test('one that will not come closes its screen, and says why', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await opened(page);
  await put(page, 'Quel prix avait-on annoncé ?');
  await question(page, 'Quel prix').waitFor();
  await callBecomes(page, null);
  await expect(screen(page)).toHaveCount(0);
  await expect(card(page)).toHaveCount(0);
  await expect(page.getByRole('status').filter({ hasText: 'elle est vide, supprimée ou confidentielle' })).toContainText('Cette réunion n’est plus à suivre ici : sur MacBook de Camille, elle est vide, supprimée ou confidentielle. Vos questions à son sujet ne sont plus sur ce téléphone.');
});

test('out of reach, a question waits for the computer that has the meeting, and no other', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await opened(page);
  const other = { ...laptop('up_to_date'), id: 'bureau', name: 'Ordinateur du bureau' };
  await setSync(page, { devices: [laptop('unreachable'), other] });
  await callBecomes(page, { state: 'away', heard_at: '2026-11-26T14:05:00+01:00' });
  await page.clock.runFor(7000);
  await expect(screen(page)).toContainText('MacBook de Camille est hors de portée');
  await expect(screen(page).locator('.clock')).toHaveCount(0);
  await expect(field(page)).toHaveAttribute('placeholder', 'Préparer une question…');
  await put(page, 'Quel prix avait-on annoncé ?');
  await expect(question(page, 'Quel prix')).toContainText(/Posée à \d\d:\d\d, pas encore partie/);
  await expect(screen(page)).toContainText('Vos questions partiront dès qu’il revient.');
  await page.clock.runFor(30_000);
  await expect(question(page, 'Quel prix')).toContainText('pas encore partie');
  await screen(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(card(page)).toHaveCount(0);
  await expect(line(page)).toContainText('MacBook de Camille est hors de portée');
  await setSync(page, { devices: [laptop('up_to_date'), other] });
  await callBecomes(page, { state: 'listening' });
  await page.clock.runFor(4000);
  await expect(card(page)).toContainText('Réponse prête');
});

test('two computers listen: each has its card, and answers for its own', async ({ page }) => {
  await openPhone(page, { sync: 'listening', agreed: [] });
  const { elsewhere } = await call<{ elsewhere: Record<string, unknown>[] }>(page, 'device_sync_status');
  await setSync(page, {
    devices: [laptop('up_to_date'), { ...laptop('up_to_date'), id: 'bureau', name: 'Ordinateur du bureau', ai: { report: [AI], question: [{ name: 'Codex', company: 'OpenAI' }] } }],
    elsewhere: [...elsewhere, { ...elsewhere[0], meeting: 'atelier', device: 'bureau', title: 'Atelier Verger', call_app: 'room', started_at: '2026-11-26T14:01:00+01:00' }],
  });
  await expect(shown(page).locator('.listened')).toHaveCount(2);
  await expect(card(page, 'Atelier Verger')).toContainText('Sur Ordinateur du bureau');
  await expect(card(page, 'Atelier Verger')).not.toContainText('par');
  await card(page, 'Atelier Verger').getByRole('button', { name: 'Demander' }).tap();
  await expect(screen(page)).toHaveAccessibleName('Atelier Verger');
  await put(page, 'Qui vient jeudi ?');
  await expect(sheet(page)).toContainText('Sur « Ordinateur du bureau », Codex lira vos questions');
  await sheet(page).getByRole('button', { name: 'Poser la question' }).tap();
  await expect(question(page, 'Qui vient jeudi')).toBeVisible();
  await screen(page).getByRole('button', { name: 'Fermer' }).tap();
  await opened(page);
  await expect(screen(page).locator('[data-question]')).toHaveCount(0);
});

test('a recording of this phone takes its place, and leaves the page below', async ({ page }) => {
  await openPhone(page, { os: 'android', room: ROOMS.foldOpen, sync: 'listening' });
  await opened(page);
  await field(page).fill('Est-ce que le contrat');
  // The bar at the side stays in reach.
  await startsRecording(page);
  await expect(screen(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Réduire l’enregistrement' }).tap();
  await expect(page.locator('[data-recording]')).toHaveCount(0);
  await expect(screen(page)).toHaveCount(0);
  await opened(page);
  await expect(field(page)).toHaveValue('Est-ce que le contrat');
  await tab(page, 'notes').tap();
  await expect(screen(page)).toHaveCount(0);
  await expect(tab(page, 'notes')).toHaveAttribute('aria-current', 'page');
});

test('a question being typed stays, when the phone is folded and once the meeting is here', async ({ page }) => {
  await openPhone(page, { os: 'android', room: ROOMS.foldOpen, sync: 'listening' });
  await opened(page);
  await field(page).fill('Est-ce que le contrat');
  await resize(page, ROOMS.foldClosed);
  await expect(field(page)).toHaveValue('Est-ce que le contrat');
  await callBecomes(page, { state: 'over' });
  await callBecomes(page, 'here');
  await expect(field(page)).toHaveValue('Est-ce que le contrat');
  await screen(page).getByRole('button', { name: 'Ouvrir la réunion' }).tap();
  await expect(shown(page).locator('.ask textarea')).toHaveValue('Est-ce que le contrat');
});
