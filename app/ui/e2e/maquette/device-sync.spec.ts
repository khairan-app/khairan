// Settings › « Synchronisation » against the fake backend (`mock-device-sync.ts`: everything off, or the state
// named by `?deviceSync=…`): another device linked by a code scanned or copied here, or pasted here, the devices
// and the online space, what waits for the user, leaving; the page in English; axe and the size of
// the targets on each state, in both themes. The folders on disk are in `notes-sync.spec.ts`.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { measureTargets } from './target-audit';

type Mock = {
  setDeviceSync(patch: Record<string, unknown>): void;
  fail(cmd: string, on?: boolean): void;
  slow(cmd: string, ms: number): void;
  callCount(cmd: string): number;
};
const mock = (page: Page) => ({
  /** The state changes as the core would announce it. */
  set: (patch: Record<string, unknown>) => page.evaluate((p) => (window as unknown as { __stenoMock: Mock }).__stenoMock.setDeviceSync(p), patch),
  fail: (cmd: string, on = true) => page.evaluate(([c, o]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.fail(c, o), [cmd, on] as const),
  slow: (cmd: string, ms: number) => page.evaluate(([c, m]) => (window as unknown as { __stenoMock: Mock }).__stenoMock.slow(c, m), [cmd, ms] as const),
  calls: (cmd: string) => page.evaluate((c) => (window as unknown as { __stenoMock: Mock }).__stenoMock.callCount(c), cmd),
});

const OFFICE = { id: 'bureau', name: 'Ordinateur du bureau', type: 'computer', state: 'never', via: null, last_at: null, error: null, version: 'same', answers: true, silent: false };

function parts(page: Page) {
  const main = page.locator('main.content');
  const direct = main.getByRole('region', { name: 'En direct entre vos appareils' });
  return {
    main,
    direct,
    space: main.getByRole('region', { name: 'Par votre espace en ligne' }),
    toggle: direct.getByRole('switch', { name: 'En direct entre vos appareils' }),
    /** Opens the code to copy, or the field to paste one. */
    give: direct.getByRole('button', { name: 'Relier un autre appareil', exact: true }),
    take: direct.getByRole('button', { name: 'Relier cet ordinateur à un autre', exact: true }),
    code: direct.getByRole('group', { name: 'Relier un autre appareil' }),
    devices: direct.getByRole('list', { name: 'Appareils reliés' }).getByRole('listitem'),
  };
}
async function open(page: Page, scene = '') {
  await page.goto(`/${scene && `?deviceSync=${scene}`}#/settings?section=notes-sync`);
  await expect(page.getByRole('heading', { level: 1, name: 'Synchronisation', exact: true })).toBeVisible();
  return parts(page);
}
/** « hier », at any hour: for the page, whose time zone is not the one of the test. */
const yesterday = (page: Page) =>
  page.evaluate(() => {
    const d = new Date();
    return new Date(d.getFullYear(), d.getMonth(), d.getDate() - 1, 12).toISOString();
  });
const said = (page: Page, text: string) => expect(page.getByText(text, { exact: true })).toBeVisible();

test('nothing is on by default: the three ways, and what never leaves', async ({ page }) => {
  const { main, direct, space, toggle } = await open(page);
  await expect(main).toContainText(
    'Khairan fonctionne sans rien synchroniser. Pour retrouver vos notes et vos réunions sur un autre appareil, choisissez par où elles passent. Vous pouvez en activer plusieurs.',
  );
  await said(page, 'Rien ne passe par un serveur de Khairan. L’audio et ce qui est confidentiel ne partent jamais.');
  await expect(main.getByRole('heading', { level: 2 })).toHaveText(['En direct entre vos appareils', 'Par votre espace en ligne', 'Par un dossier ou un dépôt git']);
  await expect(direct).toContainText('Par le Wi-Fi, ou par Tailscale quand vous êtes ailleurs. Chiffré d’un appareil à l’autre.');
  await expect(toggle).toBeEnabled();
  await expect(toggle).not.toBeChecked();
  await expect(direct.getByRole('button')).toHaveCount(0);
  await expect(space).toContainText('iCloud, Google Drive, OneDrive, Dropbox ou Nextcloud. Fichiers chiffrés. Marche aussi quand l’ordinateur est éteint.');
  await expect(space.getByRole('button', { name: 'Choisir…' })).toBeEnabled();
  await said(page, 'Tout est chiffré avant de partir et la clé reste sur vos appareils, sauf dans un dossier ou un dépôt git, où vos fichiers restent lisibles.');
  // Nothing to sync, nor to leave.
  await expect(main.getByRole('button', { name: /^(Synchroniser maintenant|Ne plus synchroniser)$/ })).toHaveCount(0);
});

test('the page is found by its former name and by what it links, before Help in the menu', async ({ page }) => {
  await page.goto('/#/today');
  // No key is heard before the page is drawn.
  await page.waitForFunction(() => '__stenoMock' in window);
  for (const words of ['dossiers synchronisés', 'tailscale']) {
    await page.keyboard.press('Meta+k');
    await page.getByRole('combobox', { name: 'Rechercher une réunion, une note ou une commande' }).fill(words);
    await page.getByRole('option', { name: /Réglages › Synchronisation/ }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Synchronisation', exact: true })).toBeVisible();
  }
  const sections = page.getByRole('list', { name: 'Sections des réglages' }).getByRole('link');
  await expect(sections.nth(-2)).toHaveText('Synchronisation');
  await expect(sections.last()).toHaveText('Aide');
});

test('another computer is linked by a code copied here, with the keyboard alone', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const copied = () => page.evaluate(() => navigator.clipboard.readText());
  const { direct, toggle, give, code, devices } = await open(page);
  await expect(toggle).toBeEnabled();
  await toggle.focus();
  await page.keyboard.press('Space');
  await expect(toggle).toBeChecked();
  await expect(direct).toContainText('Vos autres appareils voient cet ordinateur sous le nom « MacBook de Camille ».');
  await page.keyboard.press('Tab');
  await expect(give).toBeFocused();
  await page.keyboard.press('Enter');

  // The panel takes the focus: a screen reader starts with its title, the keyboard with its boxes.
  await expect(code).toBeFocused();
  await expect(code).toContainText('Sur l’autre ordinateur, ouvrez Réglages › Synchronisation et activez « En direct entre vos appareils ».');
  await expect(code).toContainText('Choisissez « Relier cet ordinateur à un autre », collez le code, puis « Relier ».');
  await expect(code).toContainText(/Valable 10 minutes, une seule fois\. Encore (10:00|9:5\d)\./);
  const ways = code.getByRole('group', { name: 'L’autre appareil joindra celui-ci par' });
  const wifi = ways.getByRole('checkbox', { name: 'Wi-Fi 192.168.1.24' });
  const tailscale = ways.getByRole('checkbox', { name: 'Tailscale 100.101.102.103' });
  await expect(wifi).toBeChecked();
  await expect(tailscale).toBeChecked();
  await page.keyboard.press('Tab');
  const copy = code.getByRole('button', { name: 'Copier le code' });
  await expect(copy).toBeFocused();
  // In full as well: it can be read, or selected by hand.
  await expect(code.getByText('khairan://link#exemple-1-wifi-tailscale', { exact: true })).toBeVisible();
  await page.keyboard.press('Enter');
  await said(page, 'Code copié : collez-le dans Khairan sur l’autre appareil.');
  expect(await copied()).toBe('khairan://link#exemple-1-wifi-tailscale');

  // Another address: another code, and the last box ticked stays so.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Tab');
  await expect(wifi).toBeFocused();
  await page.keyboard.press('Space');
  await expect(wifi).not.toBeChecked();
  await expect(code.getByRole('status')).toHaveText('Le code a changé : copiez-le à nouveau.');
  await expect(tailscale).toBeChecked();
  await expect(tailscale).toBeDisabled();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(copy).toBeFocused();
  await page.keyboard.press('Enter');
  await expect.poll(copied).toBe('khairan://link#exemple-2-tailscale');

  // The other computer used it.
  await mock(page).set({ devices: [OFFICE], code: { state: 'used', device: OFFICE.id } });
  await expect(code).toBeHidden();
  await said(page, '« Ordinateur du bureau » est relié.');
  await expect(give).toBeFocused();
  await expect(devices).toHaveText([/Ordinateur du bureau\s*Jamais relié depuis son ajout/]);
});

test('a phone reads the code drawn here, and joins the list', async ({ page }) => {
  const { direct, give, code, devices } = await open(page, 'on');
  await give.click();
  await expect(code.getByRole('img', { name: 'QR code à scanner avec le téléphone' })).toBeVisible();
  // The phone's steps come first: the drawing is above them.
  await expect(code.getByRole('heading', { level: 4 })).toHaveText(['Sur un téléphone', 'Sur un autre ordinateur']);
  await expect(code.getByRole('list').first()).toContainText('Ouvrez Khairan, puis touchez « Relier à un ordinateur ». Ce bouton est aussi dans Réglages › Synchronisation.');
  await expect(code.getByRole('list').first()).toContainText('Scannez le QR code. S’il n’est pas lu, envoyez-vous le code et touchez « Coller un code ».');
  const phone = { ...OFFICE, id: 'telephone', name: 'iPhone de Camille', type: 'phone' };
  await mock(page).set({ devices: [phone], code: { state: 'used', device: phone.id } });
  await expect(code).toBeHidden();
  await said(page, '« iPhone de Camille » est relié.');
  await expect(devices).toHaveText([/iPhone de Camille/]);
  await expect(direct).toContainText('Un téléphone se synchronise quand Khairan y est ouvert.');
});

test('the code stops working once hidden, or its page left', async ({ page }) => {
  const { direct, toggle, give, code } = await open(page, 'on');
  const cancelled = (n: number) => expect.poll(() => mock(page).calls('device_sync_cancel_code')).toBe(n);
  const show = async () => {
    await give.click();
    await expect(code).toContainText('Encore ');
  };
  await show();
  await code.getByRole('button', { name: 'Masquer le code' }).click();
  await expect(give).toBeFocused();
  await cancelled(1);
  // Another section, then another page.
  const sidebar = page.getByRole('navigation', { name: 'Navigation principale' });
  await show();
  await sidebar.getByRole('link', { name: 'Aide', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Aide', exact: true })).toBeVisible();
  await cancelled(2);
  await sidebar.getByRole('link', { name: 'Synchronisation', exact: true }).click();
  await show();
  await sidebar.getByRole('link', { name: 'Notes', exact: true }).click();
  await expect(code).toHaveCount(0);
  await cancelled(3);
  // The direct way turned off.
  await page.goBack();
  await show();
  await toggle.uncheck();
  await expect(direct.getByRole('button')).toHaveCount(0);
  await cancelled(4);
});

test('a code nobody used is over after 10 minutes, and another one takes its place', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-11-26T15:00:00+01:00') });
  const { give, code } = await open(page, 'on');
  await give.click();
  await expect(code).toContainText(/Encore (10:00|9:5\d)\./);
  await page.clock.fastForward('09:00');
  await expect(code).toContainText(/Encore (1:00|0:5\d)\./);
  await page.clock.fastForward('01:00');
  await expect(code.getByRole('status')).toHaveText('Ce code n’est plus valable.');
  await expect(code.getByRole('button', { name: 'Copier le code' })).toHaveCount(0);
  await code.getByRole('button', { name: 'Nouveau code' }).click();
  await expect(code).toContainText(/Encore (10:00|9:5\d)\./);
  await expect(code.getByRole('button', { name: 'Copier le code' })).toBeFocused();
});

test('a code tried too many times is over before its time', async ({ page }) => {
  const { give, code } = await open(page, 'on');
  await give.click();
  await expect(code).toContainText('Encore ');
  await mock(page).set({ code: { state: 'over' } });
  await expect(code.getByRole('status')).toHaveText('Ce code n’est plus valable.');
  await expect(code).not.toContainText('Encore ');
  await code.getByRole('button', { name: 'Nouveau code' }).click();
  await expect(code.getByRole('button', { name: 'Copier le code' })).toBeFocused();
  await expect(code).toContainText('Encore ');
});

test('this computer is linked by the code of another one: a refusal is said under the field, then the first exchange goes on', async ({ page }) => {
  const { main, direct, take, devices } = await open(page, 'on');
  await take.click();
  const form = direct.getByRole('form', { name: 'Relier cet ordinateur à un autre' });
  const field = form.getByRole('textbox', { name: 'Code de l’autre ordinateur' });
  const link = form.getByRole('button', { name: 'Relier', exact: true });
  await expect(field).toBeFocused();
  await expect(field).toHaveAccessibleDescription('Les notes, projets et réunions des deux ordinateurs seront réunis. Rien n’est effacé.');
  await expect(link).toBeDisabled();

  await field.fill('le code de Camille');
  await page.keyboard.press('Enter');
  const refusal = form.getByRole('alert');
  await expect(refusal).toHaveText('Ce n’est pas un code de Khairan. Copiez-le à nouveau sur l’autre ordinateur.');
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toHaveAccessibleDescription(/^Ce n’est pas un code de Khairan\./);
  const under = (await refusal.boundingBox())!.y - (await field.boundingBox())!.y;
  expect(under).toBeGreaterThan(0);
  expect(under).toBeLessThan(60);
  // Typed or pasted over, it goes away.
  await page.keyboard.type('khairan://link#expire');
  await expect(field).toHaveValue('khairan://link#expire');
  await expect(refusal).toHaveCount(0);
  await link.click();
  await expect(refusal).toHaveText('Ce code n’est plus valable. Faites-en un nouveau sur l’autre ordinateur.');

  // As a message may give it back: with a space in it.
  await field.fill('khairan://link# exemple-1-wifi');
  await link.click();
  await said(page, 'Cet ordinateur est relié. Vos notes et vos réunions arrivent.');
  await expect(form).toHaveCount(0);
  const bar = main.getByRole('progressbar', { name: 'Avancement de la première synchronisation' });
  await expect(bar).toHaveAttribute('aria-valuetext', /^\d[\d\s]* sur 1\s200$/);
  await expect(main).toContainText('Vous pouvez continuer à utiliser Khairan pendant ce temps.');
  await expect(devices).toHaveText([/Ordinateur du bureau\s*Synchronisation en cours…/]);
  await expect(bar).toHaveCount(0);
  await expect(devices).toHaveText([/Ordinateur du bureau\s*Relié par le Wi-Fi, à jour/]);

  // Linked from now on: another code would make it leave.
  await take.click();
  await expect(field).toHaveAccessibleDescription(/Cet ordinateur quittera les appareils auxquels il est déjà relié\.$/);
  await form.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(take).toBeFocused();
});

test('left while the other computer is being asked, the page still tells a refusal', async ({ page }) => {
  const { direct, take } = await open(page, 'on');
  await mock(page).slow('device_sync_join', 1500);
  await take.click();
  await direct.getByRole('textbox').fill('khairan://link#expire');
  await direct.getByRole('button', { name: 'Relier', exact: true }).click();
  await expect(direct.getByRole('button', { name: 'Connexion…' })).toBeVisible();
  await page.getByRole('navigation', { name: 'Navigation principale' }).getByRole('link', { name: 'Notes', exact: true }).click();
  await expect(direct).toHaveCount(0);
  await expect(page.getByRole('alert')).toContainText('Ce code n’est plus valable. Faites-en un nouveau sur l’autre ordinateur.');
});

test('the first exchange says how far it is: « 340 sur 1 200 »', async ({ page }) => {
  const { main } = await open(page, 'first');
  const bar = main.getByRole('progressbar', { name: 'Avancement de la première synchronisation' });
  await expect(bar).toHaveAttribute('aria-valuetext', /^340 sur 1\s200$/);
  expect(await bar.evaluate((el: HTMLProgressElement) => el.position)).toBeCloseTo(340 / 1200);
  await expect(main.getByText(/^340 sur 1\s200$/)).toBeVisible();
});

test('a device is removed once confirmed, and the focus goes to the next one', async ({ page }) => {
  const { devices, toggle } = await open(page, 'linked');
  await expect(devices).toHaveText([/iPhone de Camille\s*Relié par le Wi-Fi, à jour/, /Ordinateur du bureau\s*Hors de portée depuis hier/]);
  const phone = devices.getByRole('button', { name: 'Retirer iPhone de Camille' });
  const office = devices.getByRole('button', { name: 'Retirer Ordinateur du bureau' });
  await phone.click();
  const ask = page.getByRole('dialog', { name: 'Retirer « iPhone de Camille » ?' });
  await expect(ask).toContainText('Les notes et les réunions déjà sur cet appareil y restent. Il n’en recevra plus de nouvelles.');
  await ask.getByRole('button', { name: 'Annuler' }).click();
  await expect(phone).toBeFocused();
  await expect(devices).toHaveCount(2);

  await phone.click();
  await ask.getByRole('button', { name: 'Retirer', exact: true }).click();
  await said(page, '« iPhone de Camille » est retiré.');
  await expect(devices).toHaveCount(1);
  await expect(office).toBeFocused();
  await office.click();
  await page.getByRole('dialog', { name: 'Retirer « Ordinateur du bureau » ?' }).getByRole('button', { name: 'Retirer', exact: true }).click();
  await expect(devices).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

test('a phone that is away is no fault, and taking a device away tells of the online space it can still read', async ({ page }) => {
  const { main, direct, devices } = await open(page, 'linked');
  const note = direct.getByText('Un téléphone se synchronise quand Khairan y est ouvert.');
  await expect(note).toBeVisible();
  const phone = { ...OFFICE, id: 'telephone', name: 'iPhone de Camille', type: 'phone', state: 'unreachable', last_at: await yesterday(page) };
  await mock(page).set({ devices: [phone, OFFICE], space: { service: 'icloud', dir: '/home/demo/iCloud Drive', state: 'active', last_at: null, error: null } });
  await expect(devices).toHaveText([/iPhone de Camille\s*Dernière synchronisation\s: hier/, /Ordinateur du bureau\s*Jamais relié depuis son ajout/]);
  await devices.getByRole('button', { name: 'Retirer iPhone de Camille' }).click();
  const ask = page.getByRole('dialog', { name: 'Retirer « iPhone de Camille » ?' });
  await expect(ask).toContainText('S’il n’est plus à vous, retirez-lui aussi l’accès à votre espace en ligne, dans les réglages de ce service.');
  await ask.getByRole('button', { name: 'Annuler' }).click();
  // Without a phone, nothing of phones.
  await mock(page).set({ devices: [OFFICE] });
  await expect(devices).toHaveCount(1);
  await expect(main.getByText(/téléphone/)).toHaveCount(0);
});

test('a device with another version of Khairan is in step, and the one to update is said', async ({ page }) => {
  const { devices } = await open(page, 'linked');
  await expect(devices.first()).not.toContainText('version');
  const inStep = { ...OFFICE, state: 'up_to_date', via: 'wifi' };
  await mock(page).set({ devices: [{ ...inStep, version: 'older' }, { ...inStep, id: 'telephone', name: 'iPhone de Camille', type: 'phone', version: 'newer' }] });
  await expect(devices).toHaveText([
    /Relié par le Wi-Fi, à jour\s*Sa version de Khairan est plus ancienne\. Mettez-la à jour pour qu’il reçoive tout\./,
    /Relié par le Wi-Fi, à jour\s*Sa version de Khairan est plus récente\. Mettez à jour Khairan sur cet ordinateur pour tout recevoir\./,
  ]);
});

test('what keeps a device or the direct way from working is said', async ({ page }) => {
  const { direct, devices, give } = await open(page, 'linked');
  await mock(page).set({
    direct: { on: true, port: null, addresses: [], error: 'Aucun port n’est libre.' },
    devices: [{ ...OFFICE, error: 'Khairan est trop ancien sur cet appareil.' }],
  });
  await expect(direct.getByRole('status')).toHaveText('Aucun port n’est libre.');
  await expect(devices).toHaveText([/Ordinateur du bureau\s*Khairan est trop ancien sur cet appareil\./]);
  await give.click();
  await expect(direct).toContainText('Cet ordinateur n’est relié à aucun réseau. Connectez-le au Wi-Fi ou à Tailscale.');
  await direct.getByRole('button', { name: 'Fermer', exact: true }).click();
  await expect(give).toBeFocused();
});

test('a switch that failed shows the state the core has', async ({ page }) => {
  const { toggle } = await open(page);
  await mock(page).fail('device_sync_set_direct');
  await expect(toggle).toBeEnabled();
  await toggle.click();
  await expect(page.getByRole('alert')).toContainText('Échec simulé');
  await expect(toggle).not.toBeChecked();
});

test('the online space: one found here, another folder, its state, and how to stop', async ({ page }) => {
  const { main, space } = await open(page, 'linked');
  const choose = space.getByRole('button', { name: 'Choisir…' });
  await choose.click();
  const dialog = page.getByRole('dialog', { name: 'Choisir votre espace en ligne' });
  const list = dialog.getByRole('combobox', { name: 'Espace en ligne' });
  await expect(list.getByRole('option')).toHaveText(['iCloud', 'Google Drive', 'Dropbox', 'Un autre dossier…']);
  await page.keyboard.press('Escape');
  await expect(choose).toBeFocused();
  await expect(space).not.toContainText('/home/demo');

  await choose.click();
  await list.selectOption('Google Drive');
  await dialog.getByRole('button', { name: 'Choisir', exact: true }).click();
  await said(page, 'Khairan utilise cet espace en ligne.');
  await expect(space).toContainText(/Google Drive\s*\/home\/demo\/Google Drive\s*Pas encore synchronisé/);
  await expect(space).toContainText('Ce n’est pas une sauvegarde : si vous perdez tous vos appareils reliés, la clé est perdue et ces fichiers ne peuvent plus être lus.');
  const change = space.getByRole('button', { name: 'Changer…' });
  await expect(change).toBeFocused();
  await main.getByRole('button', { name: 'Synchroniser maintenant' }).click();
  await expect(space).toContainText('Dernière synchronisation : Aujourd\'hui · ');

  // The one in use is the one shown; the last choice opens the system's folder picker.
  await change.click();
  await expect(list).toHaveValue('/home/demo/Google Drive');
  await list.selectOption('Un autre dossier…');
  await dialog.getByRole('button', { name: 'Choisir', exact: true }).click();
  await expect(space).toContainText(/Dossier\s*\/Users\/camille\//);
  await mock(page).set({ space: { service: 'folder', dir: '/home/demo/Partage', state: 'missing', last_at: null, error: null } });
  await expect(space).toContainText('Dossier introuvable. La synchronisation reprend quand il revient.');

  await space.getByRole('button', { name: 'Arrêter' }).click();
  await said(page, 'Khairan n’utilise plus cet espace en ligne. Les fichiers déjà écrits y restent.');
  await expect(space).not.toContainText('/home/demo');
  await expect(choose).toBeFocused();
});

test('through the online space alone, its block lists the devices and links another one', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const { direct, space, toggle, give } = await open(page, 'space');
  await expect(space.getByRole('listitem')).toHaveText([/Ordinateur du bureau\s*Par votre espace en ligne, à jour/]);
  await expect(toggle).not.toBeChecked();
  await space.getByRole('button', { name: 'Relier un autre appareil', exact: true }).click();
  const code = space.getByRole('group', { name: 'Relier un autre ordinateur' });
  await expect(code).toContainText('Dans « Par votre espace en ligne », choisissez le même dossier.');
  await expect(code.getByRole('checkbox')).toHaveCount(0);
  await code.getByRole('button', { name: 'Copier le code' }).click();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe('khairan://link#exemple-1-espace');
  await code.getByRole('button', { name: 'Masquer le code' }).click();
  // Listed once, and linked from one place, whichever ways are on.
  await toggle.check();
  await expect(direct.getByRole('listitem')).toHaveCount(1);
  await expect(space.getByRole('listitem')).toHaveCount(0);
  await expect(space.getByRole('button', { name: 'Relier un autre appareil', exact: true })).toHaveCount(0);
  await give.click();
  await expect(direct).toContainText('Jamais sur le même réseau ?');
});

test('the folder of the user’s other computers asks for the code of one of them, and links this one there', async ({ page }) => {
  const { main, space, toggle } = await open(page);
  const choose = space.getByRole('button', { name: 'Choisir…' });
  const dialog = page.getByRole('dialog', { name: 'Choisir votre espace en ligne' });
  const pick = async () => {
    await choose.click();
    await dialog.getByRole('combobox', { name: 'Espace en ligne' }).selectOption('Dropbox');
    await dialog.getByRole('button', { name: 'Choisir', exact: true }).click();
  };
  await pick();
  await expect(space).toContainText('Vos autres ordinateurs utilisent déjà ce dossier : reliez celui-ci à l’un d’eux. /home/demo/Dropbox');
  const form = space.getByRole('form', { name: 'Relier cet ordinateur à un autre' });
  const field = form.getByRole('textbox', { name: 'Code de l’autre ordinateur' });
  await expect(field).toBeFocused();
  await form.getByRole('button', { name: 'Annuler', exact: true }).click();
  await expect(form).toHaveCount(0);
  await expect(space).not.toContainText('/home/demo');
  await expect(choose).toBeFocused();

  await pick();
  await mock(page).slow('device_sync_join', 800);
  await field.fill('khairan://link#espace');
  await page.keyboard.press('Enter');
  await expect(form.getByRole('status')).toHaveText('L’autre ordinateur répond par votre espace en ligne : cela peut prendre une minute ou deux. Laissez sa page ouverte.');
  await said(page, 'Cet ordinateur est relié. Vos notes et vos réunions arrivent.');
  await expect(form).toHaveCount(0);
  await expect(space).toContainText(/Dropbox\s*\/home\/demo\/Dropbox/);
  await expect(space.getByRole('listitem')).toHaveText([/Ordinateur du bureau\s*Par votre espace en ligne, à jour/]);
  await expect(space).toContainText('Dernière synchronisation : ');
  // The direct way is another matter.
  await expect(toggle).not.toBeChecked();
  await expect(main.getByRole('button', { name: 'Synchroniser maintenant' })).toBeVisible();
});

test('many deletions made elsewhere wait for an answer', async ({ page }) => {
  const { main, toggle } = await open(page, 'held');
  const question = main.locator('[data-sync-notice="held"]');
  await expect(question.getByRole('status')).toContainText('4 notes, 3 réunions et 1 projet ont été supprimés sur un autre appareil.');
  await expect(question.getByRole('button')).toHaveText(['Voir la liste', 'Supprimer ici aussi', 'Tout garder']);
  // Announced when it comes while the page is open.
  await mock(page).set({ held: null });
  await expect(question).toHaveCount(0);
  await mock(page).set({ held: { notes: 40, meetings: 0, projects: 0, folders: 0 } });
  await expect(question).toContainText('40 notes ont été supprimées sur un autre appareil.');
  await question.getByRole('button', { name: 'Tout garder' }).click();
  await said(page, 'Tout est gardé, et reviendra sur vos autres appareils.');
  await expect(question).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

test('what was deleted elsewhere can be looked at, then answered', async ({ page }) => {
  const { main } = await open(page, 'held');
  const question = main.locator('[data-sync-notice="held"]');
  const list = question.getByRole('list', { name: 'Supprimé sur un autre appareil' });
  await expect(list).toHaveCount(0);
  await question.getByRole('button', { name: 'Voir la liste' }).press('Enter');
  await expect(list.getByRole('listitem')).toHaveCount(4 + 3 + 1);
  const first = list.getByRole('link').first();
  const title = (await first.textContent())!;
  await page.keyboard.press('Tab');
  await expect(first).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 1, name: 'Synchronisation', exact: true })).toHaveCount(0);
  await expect(page.locator('main.content')).toContainText(title);
  // The question is still there.
  await page.goBack();
  await expect(question.getByRole('button', { name: 'Tout garder' })).toBeVisible();
});

test('deleting here what was deleted elsewhere is asked twice', async ({ page }) => {
  const { main, toggle } = await open(page, 'held');
  const question = main.locator('[data-sync-notice="held"]');
  const remove = question.getByRole('button', { name: 'Supprimer ici aussi' });
  await remove.click();
  const sure = page.getByRole('dialog', { name: 'Supprimer ici aussi ?' });
  await expect(sure).toContainText('Ce qui a été effacé pour de bon ne pourra pas être récupéré.');
  await sure.getByRole('button', { name: 'Annuler' }).click();
  await expect(sure).toHaveCount(0);
  await expect(question).toBeVisible();
  await remove.click();
  await sure.getByRole('button', { name: 'Supprimer ici aussi' }).click();
  await said(page, 'Supprimé ici aussi.');
  await expect(question).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

test('data copied from another computer: the sync waits for a new link', async ({ page }) => {
  const { main, direct, space, toggle, devices } = await open(page, 'linked');
  await expect(devices).toHaveCount(2);
  // Whatever was on stays so in the state: nothing of it works until the new link.
  await mock(page).set({ paused: 'copied', space: { service: 'icloud', dir: '/home/demo/iCloud Drive', state: 'active', last_at: null, error: null } });
  const notice = main.locator('[data-sync-notice="copied"]');
  await expect(notice.getByRole('status')).toContainText('Ces données viennent d’un autre ordinateur.');
  await expect(direct).toContainText('En pause');
  await expect(toggle).toHaveCount(0);
  await expect(devices).toHaveCount(0);
  await expect(space).toContainText('En pause');
  await expect(space.getByRole('button')).toHaveCount(0);
  await expect(main.getByRole('button', { name: 'Synchroniser maintenant' })).toHaveCount(0);

  const again = notice.getByRole('button', { name: 'Relier à nouveau' });
  await again.click();
  const field = notice.getByRole('textbox', { name: 'Code de l’autre ordinateur' });
  await expect(field).toBeFocused();
  await notice.getByRole('button', { name: 'Annuler', exact: true }).click();
  await again.click();
  await field.fill('khairan://link#exemple-1-wifi');
  await page.keyboard.press('Enter');
  await expect(notice).toHaveCount(0);
  await expect(toggle).toBeChecked();
  await expect(devices).toHaveCount(1);
});

test('taken out of the group from another device, this computer says so and can forget it', async ({ page }) => {
  const { main, direct, toggle } = await open(page, 'removed');
  const notice = main.locator('[data-sync-notice="removed"]');
  await expect(notice.getByRole('status')).toContainText('Cet ordinateur a été retiré du groupe depuis un autre appareil.');
  await expect(direct).toContainText('En pause');
  await main.getByRole('button', { name: 'Ne plus synchroniser' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Ne plus synchroniser' }).click();
  await expect(notice).toHaveCount(0);
  await expect(toggle).not.toBeChecked();
});

test('« Synchroniser maintenant », then « Ne plus synchroniser » once confirmed', async ({ page }) => {
  const { main, devices, toggle } = await open(page, 'linked');
  await main.getByRole('button', { name: 'Synchroniser maintenant' }).click();
  await said(page, 'Synchronisation lancée.');
  await expect(devices.first()).toContainText('Synchronisation en cours…');
  await expect(devices.first()).toContainText('Relié par le Wi-Fi, à jour');

  const stop = main.getByRole('button', { name: 'Ne plus synchroniser' });
  await stop.click();
  const ask = page.getByRole('dialog', { name: 'Ne plus synchroniser cet ordinateur ?' });
  await expect(ask).toContainText('Les données restent sur cet ordinateur et sur les autres. Elles ne seront plus échangées.');
  await ask.getByRole('button', { name: 'Annuler' }).click();
  await expect(stop).toBeFocused();
  await stop.click();
  await ask.getByRole('button', { name: 'Ne plus synchroniser' }).click();
  await said(page, 'Cet ordinateur n’est plus synchronisé.');
  await expect(toggle).not.toBeChecked();
  await expect(toggle).toBeFocused();
  await expect(stop).toHaveCount(0);
  // The folders on disk are another matter.
  await expect(main.getByRole('region', { name: 'CYGNE' })).toBeVisible();
});

test('a state that cannot be read is said, and read again on request', async ({ page }) => {
  await page.goto('/#/today');
  await page.waitForFunction(() => '__stenoMock' in window);
  await mock(page).fail('device_sync_status');
  await page.evaluate(() => (location.hash = '#/settings?section=notes-sync'));
  const { main, toggle } = parts(page);
  const notice = main.locator('[data-sync-notice="unavailable"]');
  await expect(notice).toContainText('Khairan n’a pas pu lire l’état de la synchronisation.');
  await expect(toggle).toBeDisabled();
  // The folders on disk do not depend on it.
  await expect(main.getByRole('region', { name: 'CYGNE' })).toBeVisible();
  await mock(page).fail('device_sync_status', false);
  await notice.getByRole('button', { name: 'Réessayer' }).click();
  await expect(notice).toHaveCount(0);
  await expect(toggle).toBeEnabled();
});

test('a project is linked to a folder on disk from this page too', async ({ page }) => {
  const { main } = await open(page);
  const folder = main.getByRole('region', { name: 'Par un dossier ou un dépôt git' });
  const choose = folder.getByRole('button', { name: 'Choisir…' });
  await choose.click();
  const what = page.getByRole('dialog', { name: 'Que voulez-vous garder dans un dossier ?' });
  const list = what.getByRole('combobox', { name: 'Projet ou dossier de notes' });
  // Already linked: shown, but not to be chosen again.
  await expect(list.getByRole('option', { name: 'CYGNE' })).toBeDisabled();
  await list.selectOption('Brindille');
  await what.getByRole('button', { name: 'Continuer', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Synchroniser « Brindille » avec un dossier' });
  await expect(dialog).toBeVisible();
  // Two dialogs in a row: closing the second one still gives the focus back to the button.
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(choose).toBeFocused();
  await choose.click();
  await list.selectOption('Brindille');
  await what.getByRole('button', { name: 'Continuer', exact: true }).click();
  await dialog.getByRole('textbox', { name: 'Chemin du dossier' }).fill('/home/demo/Notes');
  await dialog.getByRole('button', { name: 'Continuer', exact: true }).click();
  await dialog.getByRole('button', { name: 'Synchroniser', exact: true }).click();
  await expect(folder.getByRole('region', { name: 'Brindille' })).toContainText('/home/demo/Notes');
  await expect(choose).toBeFocused();
});

test('the page in English, in every state', async ({ page }) => {
  await page.goto('/#/settings?section=profile');
  await page.getByLabel('Langue').selectOption('en');
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  await page.goto('/#/settings?section=notes-sync');
  const main = page.locator('main.content');
  await expect(main.getByRole('heading', { level: 1, name: 'Sync', exact: true })).toBeVisible();
  await expect(main.getByRole('heading', { level: 2 })).toHaveText(['Directly between your devices', 'Through your online storage', 'Through a folder or a git repository']);
  await expect(main).toContainText('Audio and anything confidential never leave this computer.');
  const direct = main.getByRole('region', { name: 'Directly between your devices' });
  /** No French left on the page (the names of the devices given here are English). */
  const english = async () => expect(await main.innerText()).not.toMatch(/[«»àâçéèêëîïôùûœ]|\b(?:le|la|les|vos|votre|cet|un|une|des|par)\b/i);
  await english();

  await direct.getByRole('switch').check();
  const link = direct.getByRole('button', { name: 'Link another device', exact: true });
  await expect(link).toBeVisible();
  const computer = { ...OFFICE, id: 'office', name: 'Office computer' };
  await mock(page).set({
    name: 'Studio computer',
    devices: [
      { ...computer, state: 'up_to_date', via: 'tailscale', version: 'older' },
      { ...computer, id: 'home', name: 'Home computer', version: 'newer', state: 'unreachable', last_at: await yesterday(page) },
      { ...computer, id: 'old', name: 'Old computer' },
    ],
    space: { service: 'nextcloud', dir: '/home/demo/Nextcloud', state: 'missing', last_at: null, error: null },
    held: { notes: 25, meetings: 3, projects: 1, folders: 4 },
    progress: { done: 340, total: 1200 },
  });
  await expect(direct.getByRole('listitem')).toHaveText([/Connected over Tailscale, up to date/, /Out of reach since yesterday/, /Never connected since it was added/]);
  await expect(main).toContainText('25 notes, 3 meetings, 1 project and 4 folders were deleted on another device.');
  await main.getByRole('button', { name: 'Show the list' }).click();
  await expect(main.getByRole('list', { name: 'Deleted on another device' }).getByRole('listitem').filter({ hasText: 'Project' })).toHaveText(['CYGNE Project']);
  await main.getByRole('button', { name: 'Hide the list' }).click();
  await expect(main.getByRole('progressbar', { name: 'Progress of the first sync' })).toHaveAttribute('aria-valuetext', '340 of 1,200');
  await link.click();
  await expect(direct).toContainText(/Valid for 10 minutes, one use only\. (10:00|9:5\d) left\./);
  await english();
  await direct.getByRole('button', { name: 'Hide the code' }).click();
  await direct.getByRole('button', { name: 'Link this computer to another one' }).click();
  await expect(direct).toContainText('The notes, projects and meetings of both computers will be brought together. Nothing is erased.');
  await english();
  const space = main.getByRole('region', { name: 'Through your online storage' });
  await mock(page).set({ direct: { on: false, port: null, addresses: [], error: null } });
  await space.getByRole('button', { name: 'Link another device', exact: true }).click();
  await expect(space).toContainText('Paste the code there, then “Link”. Keep this page open until then: it can take a minute or two.');
  await english();
  await space.getByRole('button', { name: 'Change…' }).click();
  await page.getByRole('dialog').getByRole('combobox').selectOption('Dropbox');
  await page.getByRole('dialog').getByRole('button', { name: 'Choose', exact: true }).click();
  await expect(space).toContainText('Your other computers already use this folder: link this one to one of them.');
  await english();
  for (const [paused, text] of [
    ['copied', 'This data comes from another computer.'],
    ['removed', 'This computer was removed from the group on another device.'],
  ]) {
    await mock(page).set({ paused, held: null, progress: null });
    await expect(main).toContainText(text);
    await english();
  }
});

for (const scheme of ['light', 'dark'] as const) {
  test(`every state passes axe and has large enough targets, ${scheme} theme`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    const check = async (what: string) => {
      // The window's noise texture hides the text from axe's contrast check.
      await page.addStyleTag({ content: '.shell::before { display: none !important; }' });
      const { violations } = await new AxeBuilder({ page }).include('main.content').withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']).analyze();
      expect(violations, `${what}: ${JSON.stringify(violations, null, 2)}`).toEqual([]);
      expect(await measureTargets(page, 'main.content .sbody'), what).toEqual([]);
    };
    const { direct, space, give, take, code } = await open(page, 'linked');
    await mock(page).set({
      held: { notes: 25, meetings: 3, projects: 1, folders: 4 },
      progress: { done: 340, total: 1200 },
      space: { service: 'icloud', dir: '/home/demo/iCloud Drive', state: 'missing', last_at: null, error: null },
      devices: [OFFICE, { ...OFFICE, id: 'vieux', name: 'Vieil ordinateur', error: 'Khairan est trop ancien sur cet appareil.' }],
    });
    await give.click();
    await expect(code).toContainText('Encore ');
    await page.getByRole('button', { name: 'Voir la liste' }).click();
    await expect(page.getByRole('list', { name: 'Supprimé sur un autre appareil' }).getByRole('link').first()).toBeVisible();
    await check('devices, code, questions');

    await code.getByRole('button', { name: 'Masquer le code' }).click();
    await take.click();
    await direct.getByRole('textbox').fill('bonjour');
    await page.keyboard.press('Enter');
    await expect(direct.getByRole('alert')).toBeVisible();
    await check('code to paste, refused');

    await mock(page).set({ held: null, progress: null, space: { service: 'icloud', dir: '/home/demo/iCloud Drive', state: 'active', last_at: null, error: null }, direct: { on: false, port: null, addresses: [], error: null } });
    await space.getByRole('button', { name: 'Relier un autre appareil', exact: true }).click();
    await expect(space).toContainText('Encore ');
    await check('the online space alone, its code');

    await mock(page).set({ paused: 'copied', space: null, devices: [] });
    await page.getByRole('button', { name: 'Relier à nouveau' }).click();
    await check('paused');
  });
}
