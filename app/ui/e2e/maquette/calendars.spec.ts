// Settings on Windows and Linux: calendar files and https addresses (#1724), on the fake backend.
import { expect, test } from '@playwright/test';

const ADDRESS = 'https://calendar.example.org/private-7f3a9c1e5b/basic.ics';

test('a file and an address are added and removed, and the address is not shown again', async ({ page }) => {
  await page.goto('/?platform=windows#/settings?section=permissions');
  const calendars = page.getByRole('region', { name: 'Calendriers' });
  await expect(calendars.getByText('Aucun calendrier ajouté.')).toBeVisible();

  await calendars.getByRole('button', { name: 'Choisir un fichier…' }).click();
  await expect(calendars.getByText('Fichier travail.ics', { exact: true })).toBeVisible();

  // With the keyboard alone.
  const field = calendars.getByLabel('Adresse https:// ou chemin d’un fichier .ics');
  await field.fill(ADDRESS);
  await field.press('Enter');
  await expect(calendars.getByText('Adresse sur calendar.example.org', { exact: true })).toBeVisible();
  await expect(calendars.getByRole('status')).toHaveText('Calendrier ajouté.');
  await expect(field).toHaveValue('');
  expect(await page.content()).not.toContain('private-7f3a9c1e5b');

  await calendars.getByRole('button', { name: /^Retirer « Équipe CYGNE »$/ }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Retirer', exact: true }).click();
  await expect(calendars.getByText('Adresse sur calendar.example.org', { exact: true })).toHaveCount(0);
  await expect(field).toBeFocused();
});

test('a refused address is explained without being repeated', async ({ page }) => {
  await page.goto('/?platform=windows#/settings?section=permissions');
  const calendars = page.getByRole('region', { name: 'Calendriers' });
  const field = calendars.getByLabel('Adresse https:// ou chemin d’un fichier .ics');
  const refused = [
    ['http://calendar.example.org/private-1a2b', 'Les adresses en http://'],
    ['ftp://calendar.example.org/private-1a2b', 'Seules les adresses'],
    ['\\\\server\\private-1a2b\\a.ics', 'pas un dossier du réseau'],
    ['', 'Indiquez l’adresse'],
  ];
  for (const [entry, why] of refused) {
    await field.fill(entry);
    await calendars.getByRole('button', { name: 'Ajouter', exact: true }).click();
    const alert = calendars.getByRole('alert');
    await expect(alert).toContainText(why);
    await expect(alert).not.toContainText('private-1a2b');
  }
  await expect(calendars.getByText('Aucun calendrier ajouté.')).toBeVisible();
});

test('macOS has no such setting', async ({ page }) => {
  await page.goto('/?platform=macos#/settings?section=permissions');
  await expect(page.locator('.perms')).toBeVisible();
  await expect(page.locator('[data-setting="calendars"]')).toHaveCount(0);
});

test('without the calendars of GNOME, Linux leads from « Réunions » to the setting, and an added calendar shows its meetings', async ({ page }) => {
  await page.goto('/?platform=linux#/today');
  await page.evaluate(() => (window as unknown as { __stenoMock: { permission: (kind: string, value: string) => void } }).__stenoMock.permission('calendar', 'unknown'));
  await page.goto('/?platform=linux#/meetings');
  const main = page.getByRole('main');
  await expect(main.getByRole('button', { name: 'Préparer' })).toHaveCount(0);
  await main.getByRole('button', { name: 'Afficher les réunions de mon calendrier' }).click();

  const calendars = page.getByRole('region', { name: 'Calendriers' });
  await expect(calendars).toBeInViewport();
  await expect(calendars).toContainText('GNOME');
  await calendars.getByRole('button', { name: 'Choisir un fichier…' }).click();
  await expect(calendars.getByText('Fichier travail.ics', { exact: true })).toBeVisible();
  const field = calendars.getByLabel('Adresse https:// ou chemin d’un fichier .ics');
  await field.fill(ADDRESS);
  await field.press('Enter');
  await expect(calendars.getByText('Adresse sur calendar.example.org', { exact: true })).toBeVisible();
  expect(await page.content()).not.toContain('private-7f3a9c1e5b');

  await page.goto('/?platform=linux#/meetings');
  await expect(main.getByRole('button', { name: 'Préparer' }).first()).toBeVisible();
  await expect(main.getByRole('button', { name: 'Afficher les réunions de mon calendrier' })).toHaveCount(0);
});

test('led to the setting in a small window, the page keeps its header in full', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  for (const platform of ['linux', 'windows']) {
    await page.goto(`/?platform=${platform}#/settings?section=permissions&setting=calendars`);
    await expect(page.getByRole('region', { name: 'Calendriers' })).toBeInViewport();
    await expect(page.getByRole('combobox', { name: 'Chercher un réglage' })).toBeInViewport({ ratio: 1 });
    expect(await page.locator('main.content').evaluate((main) => main.scrollTop)).toBe(0);
  }
});

test('with the calendars of GNOME, nothing is asked in « Réunions » on Linux', async ({ page }) => {
  await page.goto('/?platform=linux#/meetings');
  const main = page.getByRole('main');
  await expect(main.getByRole('button', { name: 'Préparer' }).first()).toBeVisible();
  await expect(main.getByRole('button', { name: 'Afficher les réunions de mon calendrier' })).toHaveCount(0);
});

test('what was written by hand on Linux is shown as such and cannot be removed', async ({ page }) => {
  await page.goto('/?platform=linux&calendars=by-hand#/settings?section=permissions');
  const calendars = page.getByRole('region', { name: 'Calendriers' });
  await expect(calendars.getByText('Écrit à la main', { exact: true })).toHaveCount(2);
  await expect(calendars.getByRole('button', { name: /^Retirer/ })).toHaveCount(0);
  await calendars.getByRole('button', { name: 'Choisir un fichier…' }).click();
  await expect(calendars.getByRole('button', { name: /^Retirer/ })).toHaveCount(1);
});

test('a calendar that is written by hand too stays once removed on Linux, and the row says why', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/?platform=linux&calendars=both#/settings?section=permissions&setting=calendars');
  const calendars = page.getByRole('region', { name: 'Calendriers' });
  await calendars.getByRole('button', { name: 'Retirer « Chorale »' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Retirer' }).click();
  const row = calendars.getByRole('listitem');
  await expect(row).toContainText('Écrit à la main');
  const why = 'Il reste dans cette liste, car il est aussi écrit dans votre fichier calendars.txt.';
  await expect(row.getByText(why)).toBeInViewport();
  await expect(calendars.getByRole('status')).toContainText(why);
  await expect(calendars.getByRole('button', { name: /^Retirer/ })).toHaveCount(0);
});

test('"Delete everything" says that the calendars go on Windows and Linux, and what stays on Linux', async ({ page }) => {
  for (const [platform, said] of [['windows', true], ['linux', true], ['macos', false]] as const) {
    await page.goto(`/?platform=${platform}#/settings?section=privacy`);
    const row = page.locator('.danger-zone');
    await expect(row).toContainText('réglages sont conservés');
    expect(((await row.textContent()) ?? '').includes('calendriers')).toBe(said);
    await row.getByRole('button', { name: 'Tout supprimer…' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('réglages sont conservés');
    const text = (await dialog.textContent()) ?? '';
    expect(text.includes('calendriers ajoutés et leurs adresses privées')).toBe(said);
    expect(text.includes('calendars.txt')).toBe(platform === 'linux');
  }
});
