// The actions of a summary that are not the live ones (#1424): plain bullets, nothing that looks
// like a box to tick.
import { expect, test, type Page } from '@playwright/test';

const main = (page: Page) => page.locator('main.content');
const actions = (page: Page) => main(page).getByRole('region', { name: 'Actions' });
/** What is drawn before the first action of the written list. */
const marker = (page: Page) =>
  actions(page).locator('.md li').first().evaluate((el) => {
    const s = getComputedStyle(el, '::before');
    return { content: s.content, width: parseFloat(s.width), radius: s.borderTopLeftRadius, shadow: s.boxShadow };
  });

/** Edits the current summary by hand and returns the number of the version this writes. */
async function edit(page: Page, change: (text: string) => string): Promise<string> {
  const version = main(page).getByLabel('Version du compte rendu');
  const before = Number(await version.inputValue());
  await main(page).getByRole('button', { name: 'Modifier', exact: true }).click();
  const editor = main(page).locator('.editor textarea');
  await editor.fill(change(await editor.inputValue()));
  await main(page).getByRole('button', { name: 'Enregistrer la modification' }).click();
  await expect(version).toHaveValue(String(before + 1));
  return String(before + 1);
}

test('an older version of a summary: plain bullets, and the current one keeps its checkboxes', async ({ page }) => {
  await page.goto('/#/meetings/daily-cygne');
  await expect(actions(page).getByRole('checkbox').first()).toBeVisible();
  // The fake backend writes its actions as a table: a list, as a summary may write them, saved by
  // hand, then one more edit, so that the version with the list is an older one.
  const written = await edit(page, (text) =>
    text.replace(/(## Actions[^\n]*\n)[\s\S]*?(\n## )/, '$1- Moi : Ajouter la reprise sur erreur\n- Eux-2 : Mettre à jour le ticket\n$2'),
  );
  await edit(page, (text) => `${text}\n\nUne ligne de plus.`);
  await expect(actions(page).getByRole('checkbox').first()).toBeVisible();

  await main(page).getByLabel('Version du compte rendu').selectOption(written);
  await expect(main(page).getByText('Ancienne version', { exact: true })).toBeVisible();
  await expect(actions(page).getByRole('checkbox')).toHaveCount(0);
  expect(await marker(page)).toEqual({ content: '""', width: 5, radius: '50%', shadow: 'none' });
});
