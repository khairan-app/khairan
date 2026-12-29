// What a screen reader is told each time the screen changes: where the user is, and no more than that. `checks.spec.ts` looks at what
// it finds on each screen.
import { expect, test, type Page } from '@playwright/test';
import { keyboard, openPhone, ROOMS, sheet, shown, startsRecording, tab } from './phone';

const region = (page: Page, name: string) => page.getByRole('region', { name, exact: true });
/** The sheets and the page of the recording take the time they do on a phone: what is under them cannot have the focus meanwhile. */
const moving = (page: Page) => page.emulateMedia({ reducedMotion: 'no-preference' });

test('a page that opens is told by its name, and not read out from end to end', async ({ page }) => {
  await openPhone(page);
  await expect(region(page, 'Aujourd’hui')).toBeVisible();
  await tab(page, 'meetings').tap();
  await expect(region(page, 'Réunions')).toBeVisible();
  await shown(page).getByText('Daily CYGNE').first().tap();
  await expect(region(page, 'Réunion')).toBeFocused();
  await tab(page, 'today').tap();
  await shown(page).getByRole('button', { name: 'Réglages' }).tap();
  await expect(region(page, 'Réglages')).toBeFocused();
});

test('the first opening has the name of the app', async ({ page }) => {
  await openPhone(page, { first: true });
  await expect(region(page, 'Khairan')).toBeVisible();
});

test('once a recording has ended, the focus is on its meeting, then on what is under it: « Arrêter » is no longer there', async ({ page }) => {
  await openPhone(page);
  await moving(page);
  await startsRecording(page);
  await page.getByRole('button', { name: 'Arrêter' }).tap();
  await expect(region(page, 'Réunion')).toBeFocused();
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect(region(page, 'Aujourd’hui')).toBeFocused();
});

test('put aside, a recording gives the focus to the page, then back to the bar that opened it again', async ({ page }) => {
  await openPhone(page);
  await moving(page);
  await startsRecording(page);
  const aside = page.getByRole('button', { name: 'Réduire l’enregistrement' });
  await aside.tap();
  await expect(region(page, 'Aujourd’hui')).toBeFocused();
  const bar = page.locator('.going button').first();
  await expect(bar).toHaveAccessibleName(/Enregistrement · \d+\s+s$/);
  await bar.focus();
  await bar.tap();
  await expect(region(page, 'Enregistrement en cours')).toBeFocused();
  await aside.tap();
  await expect(bar).toBeFocused();
});

test('a question with a field is answered at once, and the focus goes back to what asked it', async ({ page }) => {
  await openPhone(page);
  await moving(page);
  await startsRecording(page);
  await page.getByRole('button', { name: 'À propos de cette réunion' }).tap();
  const name = sheet(page).getByRole('button', { name: /^Nom/ });
  await name.focus();
  await name.tap();
  const asked = page.getByRole('dialog', { name: 'Nom de la réunion' });
  await expect(asked.getByRole('textbox')).toBeFocused();
  // The name it has goes with the first letter.
  await page.keyboard.type('Point Cygne');
  await expect(asked.getByRole('textbox')).toHaveValue('Point Cygne');
  await asked.getByRole('button', { name: 'Annuler' }).tap();
  await expect(name).toBeFocused();
});

/** An iPhone gives no focus to a button that is touched, and takes it from what had it. */
const asOnIPhone = (page: Page) =>
  page.addInitScript(() =>
    document.addEventListener('mousedown', (e) => {
      if (!(e.target as Element).closest('button')) return;
      e.preventDefault();
      (document.activeElement as HTMLElement | null)?.blur();
    }),
  );

test('on an iPhone, the keyboard that a touch has closed does not come back by itself', async ({ page }) => {
  await asOnIPhone(page);
  await openPhone(page);
  await shown(page).getByRole('button', { name: 'Rechercher' }).tap();
  const words = page.getByRole('searchbox', { name: 'Rechercher' });
  await words.fill('huddle');
  await shown(page).getByRole('button', { name: /Huddle #equipe-flotte/ }).first().tap();
  await expect(words).toHaveCount(0);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'search');
  await expect(shown(page)).toBeFocused();
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  // The same in a note that is written, once its menu is closed.
  await tab(page, 'notes').tap();
  await shown(page).locator('.ln button').first().tap();
  await shown(page).locator('.cm-line').first().tap();
  await expect(shown(page).locator('.cm-content')).toBeFocused();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await expect(sheet(page)).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(sheet(page)).toHaveCount(0);
  await expect(shown(page)).toBeFocused();
});

for (const [phone, touched] of [
  ['Android', true],
  ['an iPhone', false],
] as const)
  test(`on ${phone}, a sheet that led to another has the place again once that one is closed`, async ({ page }) => {
    if (!touched) await asOnIPhone(page);
    await openPhone(page, { os: touched ? 'android' : 'ios' });
    await tab(page, 'notes').tap();
    await shown(page).getByRole('button', { name: 'Dossiers' }).tap();
    const folders = page.getByRole('region', { name: 'Dossiers' });
    const title = folders.getByRole('heading', { name: 'Dossiers' });
    await expect(title).toBeFocused();
    const more = folders.getByRole('button', { name: 'Nouveau dossier ou projet' });
    await more.tap();
    await page.getByRole('radio', { name: 'Un dossier' }).tap();
    const asked = page.getByRole('dialog', { name: 'Nouveau dossier' });
    await expect(asked.getByRole('textbox')).toBeFocused();
    await keyboard(page, 300);
    await asked.getByRole('button', { name: 'Annuler' }).tap();
    await expect(asked).toHaveCount(0);
    // The keyboard goes once the focus has left the field.
    await keyboard(page, 0);
    // The title is said again.
    await expect(touched ? more : title).toBeFocused();
  });

test('a field has the name of its placeholder, and is reached from anywhere in its box', async ({ page }) => {
  await openPhone(page, { sync: 'linked' });
  /** At the left end of the box, outside the field. */
  const reached = async (name: string, box: string) => {
    const field = page.getByRole(/recherche/i.test(name) ? 'searchbox' : 'textbox', { name, exact: true });
    await field.blur();
    await page.locator(box).tap({ position: { x: 6, y: 10 } });
    await expect(field).toBeFocused();
  };
  await shown(page).getByRole('button', { name: 'Rechercher' }).tap();
  await reached('Rechercher', '.bar .srch');
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Daily CYGNE').first().tap();
  await reached('Poser une question…', '.ask');
  await shown(page).getByRole('button', { name: 'Transcription', exact: true }).tap();
  await sheet(page).getByRole('button', { name: 'Rechercher dans la transcription' }).tap();
  await reached('Rechercher dans la transcription', '.sheet .srch');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await startsRecording(page);
  await reached('Noter quelque chose…', '.noted');
});

test('the search has the cursor at once, and gives the focus back to what opened it', async ({ page }) => {
  await openPhone(page);
  const opener = shown(page).getByRole('button', { name: 'Rechercher' });
  await opener.tap();
  await expect(page.getByRole('searchbox', { name: 'Rechercher' })).toBeFocused();
  await shown(page).getByRole('button', { name: 'Annuler' }).tap();
  await expect(opener).toBeFocused();
});

for (const [size, room] of [
  ['alone', undefined],
  ['beside its list', ROOMS.duoOpen],
] as const)
  test(`a page opened from a sheet has the focus once the sheet has gone, ${size}`, async ({ page }) => {
    await openPhone(page, { room });
    await moving(page);
    await tab(page, 'notes').tap();
    const folders = page.getByRole('button', { name: 'Dossiers', exact: true });
    await folders.focus();
    await folders.tap();
    await region(page, 'Dossiers').getByRole('button', { name: /^Corbeille/ }).tap();
    await expect(region(page, 'Corbeille')).toBeVisible();
    await expect(region(page, 'Dossiers')).toHaveCount(0);
    await expect(region(page, 'Corbeille')).toBeFocused();
  });

test('an iPhone gives no focus to what is touched: the page that is back has it', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  // As WebKit does: a click, and no focus.
  const touch = (e: HTMLElement) => ((document.activeElement as HTMLElement | null)?.blur(), e.click());
  await shown(page).locator('.ln [data-meeting]').first().evaluate(touch);
  await expect(region(page, 'Réunion')).toBeFocused();
  await shown(page).getByRole('button', { name: 'Retour : Réunions' }).evaluate(touch);
  await expect(region(page, 'Réunions')).toBeFocused();
});

// Android's reader says all that a dialog holds when it opens, and each time what covered it goes: good for a few buttons, not for an hour of
// what was said.
test('what is long is a place with a name, a question is a dialog', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'meetings').tap();
  await shown(page).getByText('Daily CYGNE').first().tap();
  await shown(page).getByRole('button', { name: 'Transcription', exact: true }).tap();
  const transcript = region(page, 'Transcription');
  await expect(transcript.locator('[data-segment]').first()).toBeVisible();
  await transcript.locator('[data-more]').first().tap();
  await expect(page.getByRole('dialog', { name: 'Phrase' })).toBeVisible();
  await page.getByRole('dialog', { name: 'Phrase' }).getByRole('button', { name: 'Fermer' }).tap();
  await expect(transcript.locator('[data-more]').first()).toBeFocused();
  await transcript.getByRole('button', { name: 'Fermer' }).tap();
  await tab(page, 'actions').tap();
  await shown(page).locator('.act .main').first().tap();
  await expect(sheet(page)).toHaveRole('dialog');
});

test('how long a recording has lasted is said in words', async ({ page }) => {
  await openPhone(page);
  await startsRecording(page);
  const clock = region(page, 'Enregistrement en cours').getByRole('timer');
  await page.clock.runFor(4000);
  await expect(clock).toContainText(/Durée enregistrée, \d+\s+s$/);
  await page.clock.runFor(80_000);
  await expect(clock).toContainText(/Durée enregistrée, 1\s+min \d+\s+s$/);
});

test('a meeting that a computer listens to: its screen says its name, and for how long, then the focus goes back to its card', async ({ page }) => {
  await openPhone(page, { sync: 'listening' });
  await moving(page);
  const card = region(page, 'Point client Hublot');
  await expect(card).toContainText(/12\s+min \d+\s+s/);
  const ask = card.getByRole('button', { name: 'Demander' });
  await ask.focus();
  await ask.tap();
  const screen = page.locator('[data-listening]');
  await expect(screen).toHaveRole('region');
  await expect(screen).toBeFocused();
  await expect(screen.locator('.clock')).toContainText(/Écoute depuis 12\s+min \d+\s+s$/);
  await screen.getByRole('button', { name: 'Fermer' }).tap();
  await expect(ask).toBeFocused();
});

test('the text of a note is reached at once, without an empty stop before it', async ({ page }) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
  await shown(page).getByText('Idées pour la reprise sur erreur').tap();
  await expect(shown(page).getByRole('textbox', { name: 'Texte de la note' })).toBeVisible();
  await expect(shown(page).locator('.cm-scroller')).not.toHaveAttribute('tabindex');
});
