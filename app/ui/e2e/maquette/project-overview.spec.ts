// The project page opens on an overview (#1295): before a meeting, the first screen says where the
// project stands. Made-up project of the fake backend (mock.ts).
import { expect, test, type Locator, type Page } from '@playwright/test';

test.use({ viewport: { width: 1200, height: 780 } });

const detail = (page: Page) => page.getByRole('region', { name: 'Détail du projet' });
const nextCard = (page: Page) =>
  detail(page).locator('section.rcard').filter({ has: page.getByRole('heading', { name: 'Avant la prochaine réunion' }) });

test('the first screen shows the status, the late action and the next meeting', async ({ page }) => {
  await page.clock.install({ time: new Date('2026-11-26T10:00:00+01:00') });
  await page.goto('/#/projects/1');
  await detail(page).getByRole('button', { name: 'Rédiger l’état du projet' }).click();
  await page.clock.runFor(2000);
  await expect(detail(page).getByRole('article', { name: 'État du projet' })).toContainText('Où en est le projet');

  // A late action, and a meeting planned later in the day.
  await detail(page).getByRole('link', { name: /^Voir (l’action|les \d+ actions)$/ }).click();
  await detail(page).getByRole('button', { name: /^Corriger «\sAjouter la reprise sur erreur/ }).click();
  await detail(page).getByLabel('Échéance').fill('2026-11-20');
  await detail(page).getByRole('button', { name: 'Enregistrer' }).click();
  await page.evaluate(() => {
    type Store = { meeting: { id: string; title: string; status: string; started_at: string; project_id: number | null } };
    type Mock = { meetings: Store[]; emit(name: string, payload: unknown): void };
    const mock = (window as unknown as { __stenoMock: Mock }).__stenoMock;
    const daily = mock.meetings.find((m) => m.meeting.id === 'daily-cygne')!;
    const planned = { ...structuredClone(daily), reports: [], actions: [], decisions: [] };
    Object.assign(planned.meeting, { id: 'point-prevu', title: 'Point CYGNE', status: 'planned', started_at: '2026-11-26T16:30:00+01:00', project_id: 1 });
    mock.meetings.unshift(planned);
    mock.emit('steno://meetings', null);
  });
  await detail(page).getByRole('tab', { name: 'Vue d’ensemble' }).click();

  await expect(detail(page).getByRole('article', { name: 'État du projet' })).toBeInViewport();
  const actions = detail(page).getByRole('region', { name: 'Actions en attente' });
  await expect(actions.getByRole('listitem').first()).toContainText('reprise sur erreur');
  for (const item of await actions.getByRole('listitem').all()) await expect(item).toBeInViewport({ ratio: 1 });
  await expect(detail(page).locator('.next a')).toBeInViewport({ ratio: 1 });
  await expect(nextCard(page)).not.toContainText('Aucune réunion prévue');
  // Where the project stands comes before the question to the AI.
  const top = async (l: Locator) => (await l.boundingBox())!.y;
  const question = detail(page).getByLabel('Question sur ce projet');
  expect(await top(question)).toBeGreaterThan(await top(detail(page).getByRole('article', { name: 'État du projet' })));
});

// The demo « Daily CYGNE » is at 09:30 today: before that hour no past meeting is found, after it
// the daily is the last one.
for (const [time, last] of [['08:00', 'Rien à reprendre d’une réunion passée.'], ['15:00', 'Depuis la dernière réunion']] as const) {
  test(`at ${time}, with nothing planned, the card about the next meeting says so`, async ({ page }) => {
    await page.clock.install({ time: new Date(`2026-11-26T${time}:00+01:00`) });
    await page.goto('/#/projects/1');
    await expect(nextCard(page)).toContainText('Aucune réunion prévue dans ce projet.');
    await expect(nextCard(page)).toContainText(last);
  });
}

test('at the minimum size the question field is wide enough to read', async ({ page }) => {
  await page.setViewportSize({ width: 860, height: 560 });
  await page.goto('/#/projects/1');
  const field = detail(page).getByLabel('Question sur ce projet');
  await field.scrollIntoViewIfNeeded();
  expect((await field.boundingBox())!.width).toBeGreaterThanOrEqual(220);
  await expect(detail(page).getByRole('button', { name: 'Demander à l’IA' })).toBeInViewport({ ratio: 1 });
});

for (const [old, heading] of [['extracts', /^Extraits/], ['decisions', /^Décisions/], ['settings', /^Réglages$/]] as const) {
  test(`an old ?tab=${old} address opens at its section`, async ({ page }) => {
    await page.goto(`/#/projects/1?tab=${old}`);
    const title = detail(page).getByRole('heading', { level: 2, name: heading });
    await expect(title).toBeFocused();
    await expect(title).toBeInViewport({ ratio: 1 });
  });
}

test('unsaved context survives a change of tab', async ({ page }) => {
  await page.goto('/#/projects/1?tab=context');
  const field = detail(page).getByLabel('Contexte de base', { exact: true });
  await field.fill('Bascule Atlas le 12 mars.');
  await detail(page).getByRole('tab', { name: 'Vue d’ensemble' }).click();
  await detail(page).getByRole('tab', { name: 'Contexte et réglages' }).click();
  await expect(field).toHaveValue('Bascule Atlas le 12 mars.');
});
