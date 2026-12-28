// Linking a computer, the first exchange, and the sync as the phone shows it, on the fake backend.
import { expect, test, type Page } from '@playwright/test';
import { call, CODE, drag, openPhone, setSync, setWaiting, sheet, showCode, shown, tab } from './phone';

const line = (page: Page) => shown(page).locator('.sync-line');
const toLink = async (page: Page) => {
  await shown(page).getByRole('button', { name: 'Relier à un ordinateur' }).tap();
  await expect(shown(page).getByRole('img', { name: /Appareil photo/ })).toBeVisible();
};
const toSync = async (page: Page) => {
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await shown(page).getByRole('button', { name: /^Synchronisation/ }).tap();
};
const pullDown = (page: Page) => drag(page, { x: 200, y: 330 }, { x: 204, y: 560 });
/** What the computers answer comes when the test says so. */
const holdTime = (page: Page) => page.clock.pauseAt(new Date('2026-11-26T14:20:00+01:00'));

test('the first opening is shown once', async ({ page }) => {
  await openPhone(page, { first: true });
  await expect(shown(page).getByRole('heading', { name: 'Bienvenue dans Khairan' })).toBeVisible();
  await expect(page.getByRole('navigation')).toHaveCount(0);
  // Dark from top to bottom, whatever the theme: so are the clock's line and the system's buttons.
  await expect(page.locator('html')).toHaveAttribute('data-light-clock');
  await expect(page.locator('html')).toHaveAttribute('data-light-buttons');
  await toLink(page);
  await expect(page.locator('html')).toHaveAttribute('data-light-clock');
  await expect(page.locator('html')).not.toHaveAttribute('data-light-buttons');
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect(page.locator('html')).toHaveAttribute('data-light-buttons');
  await shown(page).getByRole('button', { name: 'Utiliser ce téléphone seul' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
  await expect(page.locator('html')).not.toHaveAttribute('data-light-clock');
  await expect(page.locator('html')).not.toHaveAttribute('data-light-buttons');
  await expect(shown(page).locator('.day')).toBeVisible();
  await expect(line(page)).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('navigation')).toBeVisible();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
});

test('a phone used alone says so on its first day, and never again', async ({ page }) => {
  await openPhone(page, { first: true, empty: true });
  await shown(page).getByRole('button', { name: 'Utiliser ce téléphone seul' }).tap();
  await expect(line(page)).toHaveText('Ce téléphone n’est relié à aucun ordinateur');
  await call(page, 'create_memo', { title: 'Acheter des graines', body: '' });
  await expect(shown(page).locator('.day')).toContainText('Acheter des graines');
  await expect(line(page)).toHaveCount(0);
  await toSync(page);
  await expect(shown(page).getByRole('button', { name: 'Relier à un ordinateur' })).toBeVisible();
});

test('a phone is linked by the code its camera reads, and the first exchange is followed to its end', async ({ page }) => {
  await openPhone(page, { first: true });
  await toLink(page);
  // What goes and what never does, before any code is read.
  await expect(shown(page).getByText('Vos appareils auront les mêmes notes, projets et réunions terminées. Le son et ce qui est confidentiel ne partent jamais.')).toBeInViewport({ ratio: 1 });
  // Any other code says so, and the camera goes on.
  await showCode(page, 'https://example.com');
  await expect(shown(page)).toContainText('Ce n’est pas un code de Khairan. Visez celui que l’ordinateur affiche.');
  await expect(shown(page).getByRole('img', { name: /Appareil photo/ })).toBeVisible();
  await showCode(page, CODE);
  await expect(shown(page).getByRole('heading', { name: 'Relié à MacBook de Camille' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-screen-on');
  const bar = shown(page).getByRole('progressbar');
  await page.clock.runFor(1000);
  await expect(bar).toHaveAttribute('aria-valuetext', /sur 1\s200$/);
  await page.clock.runFor(3000);
  await expect(shown(page)).toContainText('Tout est arrivé sur ce téléphone.');
  await expect(page.locator('html')).not.toHaveAttribute('data-screen-on');
  // The images and files may be long to come, or wait for the Wi-Fi.
  await setSync(page, { files: { left: 48, bytes: 163_000_000, waits: null, any_network: false } });
  await expect(shown(page)).toContainText('Vos textes sont arrivés. Vos images et fichiers suivent.');
  await setSync(page, { files: { left: 48, bytes: 163_000_000, waits: 'network', any_network: false } });
  await expect(shown(page)).toContainText('Vos textes sont arrivés. Vos images et fichiers viendront en Wi-Fi.');
  await expect(shown(page)).not.toContainText('Tout est arrivé');
  await shown(page).getByRole('button', { name: 'Commencer' }).tap();
  await expect(line(page)).toHaveText('À jour avec MacBook de Camille');
  await page.reload();
  await expect(shown(page).getByRole('heading', { name: 'Aujourd’hui' })).toBeVisible();
});

test('a code that is over is told once, and tried again only when asked', async ({ page }) => {
  await openPhone(page, { first: true });
  await toLink(page);
  await showCode(page, 'khairan://link#expire');
  await expect(shown(page)).toContainText('Ce code n’est plus valable.');
  // It stays in view: nothing blinks.
  await showCode(page, 'khairan://link#expire');
  await expect(shown(page)).toContainText('Ce code n’est plus valable.');
  await shown(page).getByRole('button', { name: 'Retour', exact: true }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Bienvenue dans Khairan' })).toBeVisible();
});

test('without the camera, the code is pasted', async ({ page }) => {
  await openPhone(page, { first: true, camera: 'denied' });
  await shown(page).getByRole('button', { name: 'Relier à un ordinateur' }).tap();
  await expect(shown(page)).toContainText('Khairan n’a pas accès à l’appareil photo. Vous pouvez coller le code à la place.');
  await expect(shown(page).getByRole('button', { name: 'Ouvrir les réglages' })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Coller un code' }).tap();
  await sheet(page).getByLabel('Code de l’ordinateur').fill(` ${CODE}\n`);
  await sheet(page).getByRole('button', { name: 'Relier' }).tap();
  await expect(shown(page).getByRole('heading', { name: 'Relié à MacBook de Camille' })).toBeVisible();
});

test('a first exchange that is cut stays where it was, and says who is awaited', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const first = { id: 'portable', name: 'MacBook de Camille', type: 'computer', via: 'wifi', last_at: null, error: null, version: 'same', answers: true, silent: false };
  await setSync(page, { devices: [{ ...first, state: 'syncing' }], progress: { done: 340, total: 1200 } });
  await expect(line(page)).toHaveText('Première synchronisation : 340 sur 1 200');
  await setSync(page, { devices: [{ ...first, state: 'never' }], progress: null });
  await toSync(page);
  await expect(shown(page).getByRole('progressbar')).toHaveAttribute('aria-valuenow', '28');
  await expect(shown(page)).toContainText('MacBook de Camille est hors de portée. La suite arrive dès qu’il revient.');
  // Taken up again: only what is left is counted by the core.
  await setSync(page, { devices: [{ ...first, state: 'syncing' }], progress: { done: 60, total: 860 } });
  await expect(shown(page).getByRole('progressbar')).toHaveAttribute('aria-valuetext', /^400 sur 1\s200$/);
});

test('« Synchronisation » shows each computer, and syncs now', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  const row = shown(page).getByRole('button', { name: /^Synchronisation/ });
  await expect(row).toContainText('MacBook de Camille, à jour');
  await row.tap();
  await expect(shown(page).locator('[data-device="portable"]')).toContainText('Relié par le Wi-Fi, à jour');
  await expect(shown(page).locator('[data-device="bureau"]')).toContainText('Hors de portée depuis hier');
  // The online space of a phone is not there yet.
  await expect(shown(page)).not.toContainText('espace en ligne');
  await shown(page).getByRole('button', { name: 'Synchroniser maintenant' }).tap();
  await expect(shown(page).getByRole('button', { name: 'Synchronisation en cours…' })).toBeDisabled();
  await page.clock.runFor(700);
  await expect(shown(page).getByRole('button', { name: 'Synchroniser maintenant' })).toBeEnabled();
  await expect(page.locator('.toast')).toHaveCount(0);
  const way = shown(page).getByRole('switch', { name: /En direct entre vos appareils/ });
  await way.tap();
  await expect(way).toHaveAttribute('aria-checked', 'false');
  await expect(shown(page).getByRole('button', { name: 'Synchroniser maintenant' })).toHaveCount(0);
});

test('images and files come by Wi-Fi only, unless the user says otherwise, and what they wait for is said', async ({ page }) => {
  await openPhone(page, { sync: 'mobile' });
  // The texts are in step all the same.
  await expect(line(page)).toHaveText('À jour avec MacBook de Camille');
  await toSync(page);
  const files = shown(page).locator('[data-files]');
  const only = files.getByRole('switch', { name: /^Images et fichiers en Wi-Fi seulement/ });
  await expect(only).toHaveAttribute('aria-checked', 'true');
  await expect(files.locator('.coming')).toHaveText(/^12 attendent le Wi-Fi\s·\s34\sMo$/);
  await only.tap();
  await expect(only).toHaveAttribute('aria-checked', 'false');
  await expect(files.locator('.coming')).toHaveText(/^Encore 12 à recevoir\s·\s34\sMo$/);
  // They come.
  await setSync(page, { files: { left: 0, bytes: 0, waits: null, any_network: true } });
  await expect(files.locator('.coming')).toHaveCount(0);
  await only.tap();
  await expect(only).toHaveAttribute('aria-checked', 'true');
  // Nothing to choose any more once the sync is off for good.
  await shown(page).getByRole('button', { name: /^Ne plus synchroniser/ }).tap();
  await sheet(page).getByRole('button', { name: 'Ne plus synchroniser' }).tap();
  await expect(files).toHaveCount(0);
});

test('a phone with too little room left says so from its first page', async ({ page }) => {
  await openPhone(page, { sync: 'full' });
  await expect(line(page)).toHaveText('Plus assez de place pour vos images et fichiers');
  await expect(line(page).locator('.led')).not.toHaveClass(/\bon\b/);
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await expect(shown(page).getByRole('button', { name: /^Synchronisation/ })).toContainText('Plus assez de place pour vos images et fichiers');
  await shown(page).getByRole('button', { name: /^Synchronisation/ }).tap();
  await expect(shown(page).locator('[data-files] .coming')).toHaveText(/^48 attendent de la place\s·\s163\sMo\s?Khairan garde 1\sGo libre sur ce téléphone\. Libérez de la place pour tout recevoir\.$/);
});

test('a second computer is linked from the first one, or the phone changes for another', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await toSync(page);
  await shown(page).getByRole('button', { name: 'Relier un autre appareil' }).tap();
  await expect(sheet(page)).toContainText('il quittera les appareils auxquels il est déjà relié');
  await sheet(page).getByRole('button', { name: 'Compris' }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'sync');
  await shown(page).getByRole('button', { name: 'Relier un autre appareil' }).tap();
  await sheet(page).getByRole('button', { name: 'Viser un autre code' }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'link');
});

test('a computer with another version of Khairan is in step, and the one to update is said', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  const laptop = { id: 'portable', name: 'MacBook de Camille', type: 'computer', state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T14:00:00+01:00', error: null, answers: true, silent: false };
  await setSync(page, { devices: [{ ...laptop, version: 'newer' }, { ...laptop, id: 'bureau', name: 'Ordinateur du bureau', version: 'older' }] });
  await expect(line(page)).toHaveText('À jour avec MacBook de Camille');
  await toSync(page);
  const here = 'Sa version de Khairan est plus récente. Mettez à jour Khairan sur ce téléphone pour tout recevoir.';
  await expect(shown(page).locator('[data-device="portable"] small')).toHaveText(['Relié par le Wi-Fi, à jour', here]);
  await expect(shown(page).locator('[data-device="bureau"] small')).toHaveText(['Relié par le Wi-Fi, à jour', 'Sa version de Khairan est plus ancienne. Mettez-la à jour pour qu’il reçoive tout.']);
  await shown(page).locator('[data-device="portable"]').tap();
  await expect(shown(page).getByRole('heading', { name: 'MacBook de Camille' })).toBeVisible();
  await expect(shown(page)).toContainText(here);
});

test('a device is taken out, then the phone leaves', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await toSync(page);
  await shown(page).locator('[data-device="bureau"]').tap();
  await expect(shown(page).getByRole('heading', { name: 'Ordinateur du bureau' })).toBeVisible();
  await shown(page).getByRole('button', { name: /Retirer cet appareil/ }).tap();
  await sheet(page).getByRole('button', { name: 'Retirer', exact: true }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'sync');
  await expect(shown(page).locator('[data-device]')).toHaveCount(1);
  await shown(page).getByRole('button', { name: /^Ne plus synchroniser/ }).tap();
  await sheet(page).getByRole('button', { name: 'Ne plus synchroniser' }).tap();
  await expect(shown(page).getByRole('button', { name: 'Relier à un ordinateur' })).toBeVisible();
  await expect(shown(page)).toContainText('Les notes de ce téléphone ne sont dans aucune sauvegarde en ligne.');
});

test('a phone taken out from the computer says so, and can be linked again', async ({ page }) => {
  await openPhone(page, { sync: 'removed' });
  await line(page).tap();
  await expect(shown(page)).toContainText('Vos notes et vos réunions restent ici, mais elles ne sont plus échangées.');
  await shown(page).getByRole('button', { name: 'Relier à nouveau' }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'link');
});

test('out of reach, the phone says what waits here, on each line too', async ({ page }) => {
  await openPhone(page, { sync: 'away' });
  await expect(line(page)).toHaveText('Recherche de MacBook de Camille…');
  const made = await call<{ id: number }>(page, 'create_memo', { title: 'Retour de l’atelier', body: 'Prévoir une salle plus grande' });
  await setWaiting(page, { notes: [made.id], meetings: ['daily-cygne'], actions: [1] });
  await page.clock.runFor(6500);
  await expect(line(page)).toHaveText('MacBook de Camille est hors de portée');
  await expect(shown(page)).toContainText('Continuez normalement : 1 note, 1 action et 1 réunion partiront dès qu’il revient.');
  await expect(shown(page).locator('.ev', { hasText: 'Retour de l’atelier' })).toContainText('Pas encore sur l’ordinateur');
  await expect(shown(page).locator('.unsent')).toHaveCount(2);
});

test('a list pulled down asks the computers, and says when none answers', async ({ page }) => {
  await openPhone(page, { sync: 'away' });
  await page.clock.runFor(6500);
  await tab(page, 'notes').tap();
  await holdTime(page);
  await pullDown(page);
  await expect(page.locator('.spin')).toBeVisible();
  await page.clock.runFor(6500);
  await expect(page.locator('.toast')).toContainText('MacBook de Camille est hors de portée.');
  await expect(page.locator('.spin')).toHaveCount(0);
});

test('a list pulled down ends without a word when a computer answers, and does nothing while none is linked', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await tab(page, 'meetings').tap();
  await holdTime(page);
  await pullDown(page);
  await expect(page.locator('.spin')).toBeVisible();
  await page.clock.runFor(700);
  await expect(page.locator('.spin')).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);
  await setSync(page, { devices: [] });
  await pullDown(page);
  await expect(page.locator('.spin')).toHaveCount(0);
});

test('a computer in touch a moment ago, that does not answer when asked, is out of reach', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await expect(line(page)).toHaveText('À jour avec MacBook de Camille');
  await page.evaluate(() => (window as unknown as { __stenoMock: { silenceDeviceSync: () => void } }).__stenoMock.silenceDeviceSync());
  await holdTime(page);
  await pullDown(page);
  await page.clock.runFor(6500);
  await expect(page.locator('.toast')).toContainText('MacBook de Camille est hors de portée.');
  await expect(line(page)).toHaveText('MacBook de Camille est hors de portée');
});

test('a phone that turns out to have been taken out stops looking at once', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  await page.evaluate(() => (window as unknown as { __stenoMock: { silenceDeviceSync: () => void } }).__stenoMock.silenceDeviceSync());
  await holdTime(page);
  await pullDown(page);
  await expect(page.locator('.spin')).toBeVisible();
  // The core has been asked.
  await page.clock.runFor(500);
  await setSync(page, { devices: [], paused: 'removed' });
  await expect(page.locator('.spin')).toHaveCount(0);
  await expect(page.locator('.toast')).toHaveCount(0);
});

test('many deletions wait for an answer', async ({ page }) => {
  await openPhone(page, { sync: 'emptied' });
  const card = shown(page).getByRole('region', { name: '42 notes supprimées sur l’ordinateur' });
  await expect(card).toContainText('Rien n’est supprimé ici sans votre accord.');
  await card.getByRole('button', { name: 'Voir les 42 notes' }).tap();
  await expect(shown(page).locator('.list li').first()).toBeVisible();
  // A second thought is allowed before anything goes.
  await shown(page).getByRole('button', { name: 'Supprimer ici aussi' }).tap();
  await sheet(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).getByRole('button', { name: 'Tout garder' })).toBeVisible();
  await shown(page).getByRole('button', { name: 'Tout garder' }).tap();
  await expect(page.locator('.toast')).toContainText('Tout est gardé');
  await expect(shown(page)).toContainText('Aucune suppression n’attend votre réponse.');
});

test('a page title of one word is not broken in two by large text', async ({ page }) => {
  await openPhone(page, { scale: 2, sync: 'linked' });
  await shown(page).getByRole('button', { name: /MacBook de Camille/ }).first().click();
  await page.clock.runFor(700);
  const title = shown(page).getByRole('heading', { name: 'Synchronisation', exact: true });
  await expect(title).toBeVisible();
  const lines = await title.evaluate((el) => {
    const range = document.createRange();
    range.selectNodeContents(el);
    return new Set([...range.getClientRects()].map((r) => Math.round(r.top))).size;
  });
  expect(lines).toBe(1);
});
