// Settings on Windows: calendar files and https addresses (#1724), on the fake backend.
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

test('the other systems have no such setting', async ({ page }) => {
  for (const platform of ['macos', 'linux']) {
    await page.goto(`/?platform=${platform}#/settings?section=permissions`);
    await expect(page.locator('.perms')).toBeVisible();
    await expect(page.locator('[data-setting="calendars"]')).toHaveCount(0);
  }
});

test('"Delete everything" says that the calendars go on Windows, and only there', async ({ page }) => {
  for (const [platform, said] of [['windows', true], ['linux', false]] as const) {
    await page.goto(`/?platform=${platform}#/settings?section=privacy`);
    const row = page.locator('.danger-zone');
    await expect(row).toContainText('réglages sont conservés');
    expect(((await row.textContent()) ?? '').includes('calendriers')).toBe(said);
    await row.getByRole('button', { name: 'Tout supprimer…' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('réglages sont conservés');
    expect(((await dialog.textContent()) ?? '').includes('calendriers')).toBe(said);
  }
});
