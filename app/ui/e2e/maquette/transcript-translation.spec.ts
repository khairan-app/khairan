// The translation of a transcript (#1028) on the fake backend, at the window's default and minimum
// sizes.
import { expect, test, type Locator, type Page } from '@playwright/test';
import { measureLayout } from './layout-audit';
import { measureTargets } from './target-audit';

const panel = (page: Page) => page.locator('#transcript-panel');
const languages = (page: Page) => panel(page).getByRole('group', { name: 'Langue de la transcription' });

const open = async (page: Page, query = '', meeting = 'daily-cygne') => {
  await page.goto(`/${query}#/meetings/${meeting}?tab=transcript`);
  await expect(panel(page).locator('li.seg').first()).toBeVisible();
};

/** Picks a language in « Traduire… » and accepts what the dialog says it will send. */
const translate = async (page: Page, language: string) => {
  await panel(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: language }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Traduire', exact: true }).click();
};

/** Picks the translation in the choice and waits for its last sentence to be written. */
const showWhole = async (page: Page, language: string) => {
  await languages(page).getByRole('button', { name: language }).click();
  await expect(panel(page).getByRole('button', { name: 'Supprimer la traduction' })).toBeVisible();
  await expect(panel(page)).not.toContainText('Pas encore traduite');
};

const nothingCut = async (page: Page, part: Locator) => {
  expect(await part.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  // A greyed-out button takes no pointer: its reason's wrapper does (`AgentGate`).
  const defects = (await measureLayout(page, '#transcript-panel')).defects.filter((d) => !d.includes('is covered by span.gate'));
  expect(defects).toEqual([]);
  expect(await measureTargets(page, '#transcript-panel')).toEqual([]);
};

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`transcript translation at ${size.width}×${size.height}: asked, read and exported by keyboard`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page);
    const sentences = panel(page).locator('li.seg');
    const total = await sentences.count();
    const first = await sentences.first().locator('p.text').innerText();

    const button = panel(page).getByRole('button', { name: 'Traduire…' });
    await button.focus();
    await page.keyboard.press('ArrowDown');
    const menu = page.getByRole('menu');
    await expect(menu).toBeInViewport({ ratio: 0.99 });
    await expect(menu.getByRole('menuitem')).toHaveCount(7);
    await menu.getByRole('menuitem', { name: 'Anglais' }).focus();
    await page.keyboard.press('Enter');

    // What leaves is said first: nothing is translated before the answer.
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('Traduire la transcription : Anglais');
    await expect(dialog).toContainText(/\d+ phrases à traduire\./);
    await expect(dialog).toContainText('1 demande envoyée à Claude Code. Elle compte dans votre abonnement.');
    await expect(dialog).toContainText('Les apartés ne sont pas envoyés.');
    await expect(dialog).toBeInViewport({ ratio: 0.99 });
    await expect(languages(page)).toHaveCount(0);
    await dialog.getByRole('button', { name: 'Traduire', exact: true }).focus();
    await page.keyboard.press('Enter');

    // The tab stays on the original until the translation is picked.
    const english = languages(page).getByRole('button', { name: 'Anglais' });
    await expect(languages(page).getByRole('button', { name: 'Original' })).toHaveAttribute('aria-pressed', 'true');
    await expect(sentences.first().locator('p.text')).toHaveText(first);
    await expect(panel(page).getByRole('status')).not.toContainText('Traduction en cours');
    await english.focus();
    await page.keyboard.press('Enter');
    await expect(english).toHaveAttribute('aria-pressed', 'true');
    await expect(sentences).toHaveCount(total);
    await expect(sentences.first().locator('p.text')).toHaveAttribute('lang', 'en');
    await expect(sentences.first().locator('p.text')).toContainText('(en)');
    await expect(panel(page)).not.toContainText('Pas encore traduite');
    await expect(panel(page)).toContainText('Pour corriger une phrase, revenez à l’original.');
    await expect(panel(page).getByRole('button', { name: 'Corriger cette phrase' })).toHaveCount(0);
    await nothingCut(page, panel(page));

    await panel(page).getByRole('button', { name: /^Exporter/ }).click();
    await expect(page.getByRole('menu')).toBeInViewport({ ratio: 0.99 });
    await expect(page.getByRole('menuitem', { name: /Sous-titres SRT.*Anglais/ })).toBeVisible();
    const download = page.waitForEvent('download');
    await page.getByRole('menuitem', { name: /Sous-titres WebVTT/ }).click();
    expect((await download).suggestedFilename()).toMatch(/-daily-cygne-transcription-en\.vtt$/);

    // « Choisir un passage » is for the original: it goes back to it.
    await panel(page).getByRole('button', { name: 'Choisir un passage' }).click();
    await expect(languages(page).getByRole('button', { name: 'Original' })).toHaveAttribute('aria-pressed', 'true');
    await expect(sentences.first().locator('p.text')).toHaveText(first);
  });
}

test('a language already translated is shown without asking again, and can be deleted', async ({ page }) => {
  await open(page);
  await translate(page, 'Anglais');
  await showWhole(page, 'Anglais');
  await languages(page).getByRole('button', { name: 'Original' }).click();
  await panel(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: /Anglais.*déjà traduite/ }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(languages(page).getByRole('button', { name: 'Anglais' })).toHaveAttribute('aria-pressed', 'true');

  await panel(page).getByRole('button', { name: 'Supprimer la traduction' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Supprimer', exact: true }).click();
  await expect(languages(page)).toHaveCount(0);
  await expect(panel(page).locator('li.seg p.text').first()).not.toContainText('(en)');
});

test('the dialog can be left without sending anything', async ({ page }) => {
  await open(page);
  await panel(page).getByRole('button', { name: 'Traduire…' }).click();
  await page.getByRole('menuitem', { name: 'Allemand' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Annuler' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(languages(page)).toHaveCount(0);
  await expect(panel(page).getByRole('status')).not.toContainText('Traduction');
});

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`at ${size.width}×${size.height}: a cancelled translation is partial and goes on`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, '?translationSlow');
    await translate(page, 'Anglais');
    const status = panel(page).getByRole('status');
    // Cancelled once the first request is written: before it, nothing would be kept.
    await expect(status).toContainText(/Traduction en cours\s: Anglais\. [1-9]\d* phrases sur \d+ traduites\./);
    await nothingCut(page, panel(page));
    await status.getByRole('button', { name: 'Annuler' }).click();
    await expect(status).not.toContainText('Traduction en cours');

    await languages(page).getByRole('button', { name: 'Anglais' }).click();
    await expect(panel(page)).toContainText(/\d+ phrases sur \d+ traduites/);
    await expect(panel(page).locator('li.seg').last()).toContainText('Pas encore traduite');
    await expect(panel(page).getByRole('button', { name: 'Continuer' })).toBeVisible();
    await nothingCut(page, panel(page));
    await panel(page).getByRole('button', { name: /^Exporter/ }).click();
    await expect(page.getByRole('menu')).toContainText(/phrases? non traduites? restent? dans leur langue/);
    await page.keyboard.press('Escape');

    // « Continuer » sends without asking again.
    await panel(page).getByRole('button', { name: 'Continuer' }).click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(status).toContainText('Traduction en cours : Anglais.');
  });

  test(`at ${size.width}×${size.height}: a failed translation says why and keeps what is written`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, '?translationError');
    await translate(page, 'Anglais');
    const alert = panel(page).getByRole('alert');
    await expect(alert).toContainText('La traduction a échoué : Anglais.');
    await expect(alert).toContainText(/\d+ phrases sur \d+ traduites/);
    await expect(alert.getByRole('button', { name: 'Continuer' })).toBeVisible();
    await nothingCut(page, panel(page));
    await alert.getByRole('button', { name: 'Fermer' }).click();
    await expect(alert).toHaveCount(0);
    await expect(languages(page).getByRole('button', { name: 'Anglais' })).toBeVisible();
  });
}

for (const size of [{ width: 1200, height: 780 }, { width: 860, height: 560 }]) {
  test(`a confidential meeting at ${size.width}×${size.height}: refused without a local model, local only with one`, async ({ page }) => {
    await page.setViewportSize(size);
    await open(page, '', 'one-on-one-thomas');
    await expect(panel(page).getByRole('button', { name: 'Traduire…' })).toBeDisabled();
    // The reason is read whole, inside the panel.
    await panel(page).locator('[data-unavailable]').focus();
    const reason = panel(page).getByRole('tooltip').filter({ hasText: 'installez un modèle local' });
    await expect(reason).toBeVisible();
    const [tip, box] = [await reason.boundingBox(), await panel(page).boundingBox()];
    expect(tip!.x).toBeGreaterThanOrEqual(box!.x);
    expect(tip!.x + tip!.width).toBeLessThanOrEqual(box!.x + box!.width);

    await page.goto('/#/settings/agent');
    const balanced = page.locator('[data-model="moyen-8b"]');
    await balanced.getByRole('button', { name: 'Télécharger (5,2 Go)' }).click();
    await expect(balanced.getByText('Téléchargé', { exact: true })).toBeVisible();

    await page.goto('/#/meetings/one-on-one-thomas?tab=transcript');
    await panel(page).getByRole('button', { name: 'Traduire…' }).click();
    await page.getByRole('menuitem', { name: 'Anglais' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('demande à l’IA locale. Le texte reste sur cet ordinateur, et cela peut être long.');
    await expect(dialog).not.toContainText('abonnement');
  });
}

// The header of the printed transcript is in the file's language, date and time included.
for (const c of [
  { ui: 'fr', target: 'Anglais', header: /^(22 Dec|Dec 22) at 09:30( AM)?$/ },
  { ui: 'en', target: 'French', header: /^22 déc\. à 09:30$/ },
] as const) {
  test(`printed with a ${c.ui} interface, the translation's header is in its own language`, async ({ page }) => {
    await page.clock.install({ time: new Date('2026-12-22T11:00:00') });
    await page.addInitScript(() => (window.print = () => {}));
    const en = c.ui === 'en';
    if (en) {
      await page.goto('/#/settings?section=profile');
      await page.getByLabel('Langue').selectOption('en');
      // Reloading before the save has landed would lose it.
      await expect(page.locator('[data-save-status]')).toHaveText('Saved');
      await page.goto('/#/meetings/daily-cygne?tab=transcript');
      await page.reload();
    } else await page.goto('/#/meetings/daily-cygne?tab=transcript');
    await expect(panel(page).locator('li.seg').first()).toBeVisible();
    await panel(page).getByRole('button', { name: en ? 'Translate…' : 'Traduire…' }).click();
    await page.getByRole('menuitem', { name: c.target }).click();
    await page.getByRole('dialog').getByRole('button', { name: en ? 'Translate' : 'Traduire', exact: true }).click();
    await panel(page).getByRole('button', { name: c.target, exact: true }).click();
    await panel(page).getByRole('button', { name: en ? /^Export/ : /^Exporter/ }).click();
    await page.getByRole('menuitem', { name: en ? /Print or save as PDF/ : /Imprimer ou enregistrer en PDF/ }).click();
    await expect(page.locator('#print-doc > p em')).toHaveText(c.header);
  });
}
