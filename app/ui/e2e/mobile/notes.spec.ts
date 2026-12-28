import { expect, test, type Page } from '@playwright/test';
import { call, inSight, keyboard, longPress, openPhone, sheet, shown, slide, tab } from './phone';

type Memo = { id: number; title: string; body: string; tags: string[]; pinned_at?: string | null; confidential: boolean };
const NOTE = 'Idées pour la reprise sur erreur';
const openNotes = async (page: Page) => {
  await openPhone(page);
  await tab(page, 'notes').tap();
};
const lineOf = (page: Page, title: string) => shown(page).locator('.ln').filter({ hasText: title });
const memoOf = async (page: Page, title: string) => {
  const { memos, pinned } = await call<{ memos: Memo[]; pinned?: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 200, pinsFirst: true } });
  const found = [...(pinned ?? []), ...memos].find((m) => m.title === title);
  return found ? call<Memo>(page, 'get_memo', { id: found.id }) : null;
};
/** Notes are saved a moment after the last key. */
const saved = async (page: Page) => {
  await page.clock.runFor(3000);
};

test('a note is written, saved as it is typed, and found again in the list', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByLabel('Titre de la note').fill('Visite des locaux Hublot');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Trois salles au deuxième étage');
  await saved(page);
  expect((await memoOf(page, 'Visite des locaux Hublot'))?.body).toBe('Trois salles au deuxième étage');
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, 'Visite des locaux Hublot')).toContainText('Trois salles au deuxième étage');
});

test('a note left at once is saved all the same, and an empty one leaves nothing', async ({ page }) => {
  await openNotes(page);
  await expect(lineOf(page, NOTE)).toBeVisible();
  const before = await shown(page).locator('.ln').count();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(shown(page).locator('.ln')).toHaveCount(before);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('Rappeler Karim');
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, 'Rappeler Karim')).toBeVisible();
});

test('a list of tasks started from a widget is kept once something is written in it, not before', async ({ page }) => {
  const count = async () => (await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } })).memos.length;
  await openPhone(page, { plays: { open: 'list' } });
  await expect(shown(page).locator('.cm-content')).toBeFocused();
  await saved(page);
  const before = await count();
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await saved(page);
  expect(await count()).toBe(before);
  await openPhone(page, { plays: { open: 'list' } });
  await expect(shown(page).locator('.cm-content')).toBeFocused();
  await page.keyboard.type('Badges');
  await saved(page);
  expect(await count()).toBe(before + 1);
  const { memos } = await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 1 } });
  expect((await call<Memo>(page, 'get_memo', { id: memos[0].id })).body).toBe('- [ ] Badges');
});

test('Android’s back button closes the keyboard, and the tabs come back', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  // The keyboard of the system takes the bottom of the page, then gives it back.
  const { width, height } = page.viewportSize()!;
  await page.setViewportSize({ width, height: height - 300 });
  await expect(page.locator('html')).toHaveClass(/\bkb\b/);
  await expect(page.getByRole('toolbar', { name: 'Mise en forme' })).toBeVisible();
  await page.setViewportSize({ width, height });
  await expect(page.getByRole('navigation')).toBeVisible();
  await expect(page.getByRole('toolbar', { name: 'Mise en forme' })).toHaveCount(0);
});

test('the bar shapes the line, undoes, and takes the place of the tabs', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await expect(page.getByRole('navigation')).toHaveCount(0);
  await page.keyboard.type('Prévenir le support');
  const bar = page.getByRole('toolbar', { name: 'Mise en forme' });
  await bar.getByRole('button', { name: 'Liste de cases' }).tap();
  await expect(bar.getByRole('button', { name: 'Liste de cases' })).toHaveAttribute('aria-pressed', 'true');
  // The text keeps the focus: the keyboard stays up.
  await expect(shown(page).locator('.cm-content')).toBeFocused();
  await saved(page);
  const body = async () => (await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 1 } })).memos[0].id;
  const id = await body();
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('- [ ] Prévenir le support');
  await bar.getByRole('button', { name: 'Annuler la frappe' }).tap();
  await saved(page);
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('Prévenir le support');
  await bar.getByRole('button', { name: 'Rétablir la frappe' }).tap();
  await bar.getByRole('button', { name: 'Titres et autres formes' }).tap();
  await bar.getByRole('button', { name: 'Titre 2' }).tap();
  await saved(page);
  expect((await call<Memo>(page, 'get_memo', { id })).body).toBe('## Prévenir le support');
  await page.getByRole('button', { name: 'Fermer le clavier' }).tap();
  await expect(page.getByRole('navigation')).toBeVisible();
});

test('a line slid to the left deletes the note, and « Annuler » brings it back', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'left');
  await expect(lineOf(page, NOTE)).toHaveCount(0);
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(lineOf(page, NOTE)).toBeVisible();
});

test('a line slid to the right pins the note', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'right');
  await expect.poll(async () => !!(await memoOf(page, NOTE))?.pinned_at).toBe(true);
  await page.clock.runFor(1000);
  await expect(shown(page).locator('h2').first()).toHaveText(/Épinglée/);
  // The tap that ends the slide opens nothing.
  await expect(shown(page)).not.toHaveAttribute('data-kind');
});

test('a pinned note says which day it was written, as its group does not', async ({ page }) => {
  await openNotes(page);
  const line = lineOf(page, 'Préparer mon point individuel');
  // Under « Hier ».
  await expect(line.locator('time')).toHaveText('18:30');
  await slide(page, line, 'right');
  await page.clock.runFor(1000);
  await expect(line.locator('time')).toHaveText('Hier');
});

test('a long press opens the menu of the page, and selects no text', async ({ page }) => {
  await openNotes(page);
  await longPress(page, lineOf(page, NOTE));
  await expect(sheet(page).getByRole('heading', { name: NOTE })).toBeVisible();
  const held = await sheet(page).locator('.rw b').allTextContents();
  expect(held).toEqual(['Partager…', 'Copier le texte', 'Épingler', 'Déplacer vers…', 'Étiquettes…', 'Associer à une réunion prévue…', 'Historique', 'Dupliquer', 'Confidentielle', 'Supprimer']);
  expect(await page.evaluate(() => String(getSelection()))).toBe('');
  await page.touchscreen.tap(200, 60);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  expect(await sheet(page).locator('.rw b').allTextContents()).toEqual(held);
});

test('a note deleted from its page goes back to the list; undone, it is open again', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await sheet(page).getByRole('button', { name: /^Supprimer/ }).tap();
  await expect(shown(page)).not.toHaveAttribute('data-kind');
  await page.getByRole('button', { name: 'Annuler' }).tap();
  await expect(shown(page).getByLabel('Titre de la note')).toHaveValue(NOTE);
});

test('a confidential note says so on its line, shows nothing of its text, and warns before it is shared', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).getByRole('button', { name: 'Actions de la note' }).tap();
  await sheet(page).getByRole('switch', { name: /Confidentielle/ }).tap();
  await expect.poll(async () => (await memoOf(page, NOTE))?.confidential).toBe(true);
  await sheet(page).getByRole('button', { name: /^Partager/ }).tap();
  await sheet(page).getByRole('radio', { name: 'Texte' }).tap();
  await expect(sheet(page)).toContainText('Partagée, elle quitte ce téléphone.');
  await sheet(page).getByRole('button', { name: 'Annuler' }).tap();
  await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
  await expect(lineOf(page, NOTE)).toContainText('Reste sur ce téléphone');
  await expect(lineOf(page, NOTE)).not.toContainText('contexte');
});

test('tags are set in their sheet, and filter the list', async ({ page }) => {
  await openNotes(page);
  await longPress(page, lineOf(page, NOTE));
  await sheet(page).getByRole('button', { name: /^Étiquettes/ }).tap();
  await sheet(page).getByRole('textbox', { name: 'Ajouter une étiquette' }).fill('visite');
  await page.keyboard.press('Enter');
  await expect(sheet(page).getByRole('button', { name: 'Retirer l’étiquette visite' })).toBeVisible();
  await expect.poll(async () => (await memoOf(page, NOTE))?.tags).toContain('visite');
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await page.clock.runFor(1000);
  await shown(page).getByRole('group', { name: 'Filtrer les notes' }).getByRole('button', { name: 'visite' }).tap();
  await expect(shown(page).locator('.ln')).toHaveCount(1);
  await shown(page).getByRole('button', { name: 'Toutes', exact: true }).tap();
  await expect(shown(page).locator('.ln').nth(1)).toBeVisible();
});

test('with many projects, they are chosen in a list, and so are the tags: a note has to be of both', async ({ page }) => {
  await openNotes(page);
  const chips = shown(page).getByRole('group', { name: 'Filtrer les notes' });
  await expect(chips.getByRole('button', { name: 'CYGNE' })).toBeVisible();
  for (let i = 1; i <= 18; i++) await call(page, 'create_project', { name: `Chantier ${i}` });
  await expect(chips.getByRole('button')).toHaveText(['Toutes', 'Projets', 'Étiquettes']);
  // Nothing to slide for.
  expect(await chips.evaluate((e) => e.scrollWidth - e.clientWidth)).toBeLessThanOrEqual(0);
  const { memos } = await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 200 } });
  const note = memos.find((m) => m.title === NOTE)!;
  await call(page, 'update_memo', { id: note.id, projectId: 1 });
  await call(page, 'set_memo_tags', { id: note.id, tags: ['visite'] });
  await page.clock.runFor(1000);
  await chips.getByRole('button', { name: 'Projets' }).tap();
  await sheet(page).getByRole('radio', { name: 'CYGNE' }).tap();
  await expect(chips.getByRole('button')).toHaveText(['Toutes', 'CYGNE', 'Étiquettes']);
  await expect(lineOf(page, NOTE)).toBeVisible();
  await chips.getByRole('button', { name: 'Étiquettes' }).tap();
  await sheet(page).getByRole('radio', { name: 'visite' }).tap();
  await expect(chips.getByRole('button')).toHaveText(['Toutes', 'CYGNE', 'visite']);
  await expect(shown(page).locator('.ln')).toHaveCount(1);
  await expect(lineOf(page, NOTE)).toBeVisible();
  await chips.getByRole('button', { name: 'CYGNE' }).tap();
  await sheet(page).getByRole('radio', { name: 'Brindille' }).tap();
  await expect(shown(page)).toContainText('Aucune note ne correspond.');
  await chips.getByRole('button', { name: 'Toutes' }).tap();
  await expect(chips.getByRole('button')).toHaveText(['Toutes', 'Projets', 'Étiquettes']);
  await expect(shown(page).locator('.ln').nth(1)).toBeVisible();
});

test('the trash gives a note back, or erases it after a question', async ({ page }) => {
  await openNotes(page);
  await slide(page, lineOf(page, NOTE), 'left');
  await expect(lineOf(page, NOTE)).toHaveCount(0);
  await shown(page).getByRole('button', { name: 'Dossiers' }).tap();
  await sheet(page).getByRole('button', { name: /^Corbeille/ }).tap();
  await shown(page).getByRole('button', { name: `Restaurer « ${NOTE} »` }).tap();
  await expect(shown(page)).toContainText('La corbeille est vide.');
  expect(await memoOf(page, NOTE)).not.toBeNull();
});

test('a new note is filed in the project the list shows', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('group', { name: 'Filtrer les notes' }).getByRole('button', { name: 'CYGNE' }).tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByLabel('Titre de la note').fill('Suite du chantier');
  await saved(page);
  await expect(shown(page).locator('.chips')).toContainText('CYGNE');
});

test('a box is ticked by the left of its line, while the note is written too', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('- [ ] Badges\nPlan des stands');
  const box = shown(page).getByRole('checkbox', { name: 'Badges' });
  await expect(shown(page).getByRole('checkbox')).toHaveCount(2);
  const at = (await box.boundingBox())!;
  await page.touchscreen.tap(8, at.y + at.height / 2);
  await expect(box).toBeChecked();
  await expect(shown(page).locator('.cm-task-done')).toHaveText(/Badges/);
});

test('in a note, the keyboard puts capitals and corrects, as it does everywhere else on a phone; the spelling service is not given the text', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  const text = shown(page).locator('.cm-content');
  await expect(text).toHaveAttribute('autocapitalize', 'sentences');
  await expect(text).toHaveAttribute('autocorrect', 'on');
  await expect(text).toHaveAttribute('spellcheck', 'false');
});

test('the first touch in a note puts the caret under the finger, in a heading and in a word in bold too', async ({ page }) => {
  for (const os of ['android', 'ios'] as const) {
    await openPhone(page, { os });
    await tab(page, 'notes').tap();
    for (const [title, body, before, after, written] of [
      ['Zinc', 'Accueil au 2e étage', 'Accueil au 2e ', 'étage', 'Accueil au 2e bel étage'],
      ['Cobalt', '## Points du jour', 'Points ', 'du jour', '## Points bel du jour'],
      ['Nickel', 'Un mot **fort** ici', 'fo', 'rt', 'Un mot **fobel rt** ici'],
    ]) {
      await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
      await shown(page).getByLabel('Titre de la note').fill(title);
      await page.keyboard.press('Enter');
      await page.keyboard.type(body);
      await saved(page);
      await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
      await lineOf(page, title).tap();
      const text = shown(page).locator('.cm-content');
      await expect(text).toContainText(before + after);
      // The signs of this line show as soon as it is written in: they move what is under the finger.
      await expect(text).not.toContainText(/##|\*\*/);
      const at = await text.evaluate((e, [before, after]) => {
        const texts = document.createTreeWalker(e, NodeFilter.SHOW_TEXT);
        while (texts.nextNode()) {
          const node = texts.currentNode as Text;
          const from = node.data.indexOf(before + after);
          if (from < 0) continue;
          const letter = document.createRange();
          letter.setStart(node, from + before.length);
          letter.setEnd(node, from + before.length + 1);
          const { left, top, height } = letter.getBoundingClientRect();
          return { x: left + 1, y: top + height / 2 };
        }
        throw new Error(`${before}${after} is not on the page`);
      }, [before, after]);
      await page.touchscreen.tap(at.x, at.y);
      await expect(text).toBeFocused();
      await page.keyboard.type('bel ');
      await saved(page);
      expect((await memoOf(page, title))?.body).toBe(written);
      await shown(page).getByRole('button', { name: 'Retour : Notes' }).tap();
    }
  }
});

test('on Android, a short note being written is higher than what the keyboard leaves, or each touch would move the whole page', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  const text = shown(page).locator('.cm-content');
  const box = () => text.evaluate((e) => ({ top: e.getBoundingClientRect().top, high: e.clientHeight, left: visualViewport!.height }));
  // A new note is ready to be written in.
  await text.blur();
  const read = await box();
  expect(read.high).toBeLessThan(read.left);
  await text.tap();
  // Before the keyboard shows too: Android looks at the field as soon as it does.
  for (const height of [0, 340]) {
    await keyboard(page, height);
    const written = await box();
    expect(written.high).toBeGreaterThan(written.left);
    expect(written.top).toBe(read.top);
  }
  await text.blur();
  await keyboard(page, 0);
  expect(await box()).toEqual(read);
});

/** One red pixel. */
const PHOTO = { name: 'salle.png', mimeType: 'image/png', buffer: Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==', 'base64') };

test('a photo goes below the line being written, never through a word', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('Trois salles\nBadges');
  for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowLeft');
  const asked = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Ajouter une photo' }).tap();
  await (await asked).setFiles(PHOTO);
  await expect(shown(page).locator('.cm-file-block')).toBeVisible();
  // The system's own viewer keeps and sends the picture: one button opens it, not two.
  await expect(shown(page).locator('.cm-file-btn')).toHaveCount(2);
  await saved(page);
  const { memos } = await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 1 } });
  expect((await call<Memo>(page, 'get_memo', { id: memos[0].id })).body).toMatch(/^Trois salles\nBadges\n!\[/);
});

/** The fake backend takes `ms` more to store a file. */
const slowFiles = (page: Page, ms: number) =>
  page.evaluate((n) => (window as unknown as { __stenoMock: { slow: (cmd: string, ms: number) => void } }).__stenoMock.slow('add_memo_file', n), ms);
const pick = async (page: Page, files: { name: string; mimeType: string; buffer: Buffer }[]) => {
  const asked = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Ajouter une photo' }).tap();
  await (await asked).setFiles(files);
};

/** The text of a note once it has `what`: the browser takes a time of its own to read a picture, whatever the clock says. */
const textWith = async (page: Page, read: () => Promise<Memo | null>, what: RegExp) => {
  let body = '';
  await expect(async () => {
    await page.clock.runFor(1000);
    body = (await read())?.body ?? '';
    expect(body).toMatch(what);
  }).toPass({ timeout: 15_000 });
  return body;
};

test('photos go on being added once the note is left', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).locator('.cm-line').last().tap();
  const before = (await memoOf(page, NOTE))!.body;
  await slowFiles(page, 2000);
  await pick(page, [PHOTO, { ...PHOTO, name: 'plan.png' }]);
  await expect(shown(page).getByText('Ajout des photos…')).toBeVisible();
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect(shown(page)).not.toHaveAttribute('data-kind');
  const after = await textWith(page, () => memoOf(page, NOTE), /!\[[^\]]*\]\([^)]*\)\n!\[/);
  // Below the last line, where the tap put the caret.
  expect(after.slice(0, before.trimEnd().length)).toBe(before.trimEnd());
});

test('a new note left while its only photo is being added keeps it', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await slowFiles(page, 2000);
  await pick(page, [PHOTO]);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await textWith(page, () => memoOf(page, 'salle'), /^!\[/);
});

test('photos added while the note changed elsewhere are not lost with the version left', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  await shown(page).locator('.cm-line').first().tap();
  const id = (await memoOf(page, NOTE))!.id;
  await slowFiles(page, 2000);
  await pick(page, [PHOTO]);
  await page.keyboard.type('Écrit ici ');
  await call(page, 'update_memo', { id, body: 'Écrit sur l’ordinateur' });
  await page.clock.runFor(1500);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await sheet(page).getByRole('button', { name: 'Quitter sans enregistrer' }).tap();
  await textWith(page, () => call<Memo>(page, 'get_memo', { id }), /^Écrit sur l’ordinateur\n!\[/);
});

test('a line added on the computer while the note is written here: both stay, in the middle of the last word too', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).getByLabel('Titre de la note').fill('Jeudi 17 décembre 2026');
  await page.keyboard.press('Enter');
  await page.keyboard.type('Relire le plan');
  await saved(page);
  const id = (await memoOf(page, 'Jeudi 17 décembre 2026'))!.id;
  const body = async () => (await call<Memo>(page, 'get_memo', { id })).body;
  const text = shown(page).locator('.cm-content');
  // The keyboard of an Android phone composes each word: it is not typed yet.
  const keyboard = await page.context().newCDPSession(page);
  const compose = (word: string) => keyboard.send('Input.imeSetComposition', { text: word, selectionStart: word.length, selectionEnd: word.length });
  await compose(' de');
  await call(page, 'update_memo', { id, body: 'Relire le plan\n- **10:05** Commander les bouées' });
  await expect(text).toContainText('Commander les bouées');
  await compose(' demain');
  await saved(page);
  expect(await body()).toBe('Relire le plan demain\n- **10:05** Commander les bouées');
  // Another one, before the page has heard of it.
  await compose(' demain matin');
  await keyboard.send('Input.insertText', { text: ' demain matin' });
  await call(page, 'update_memo', { id, body: 'Relire le plan demain\n- **10:05** Commander les bouées\n- **10:06** Et les cordages' });
  await saved(page);
  expect(await body()).toBe('Relire le plan demain matin\n- **10:05** Commander les bouées\n- **10:06** Et les cordages');
  await expect(text).toContainText('Et les cordages');
  await expect(shown(page)).not.toContainText('Modifiée ailleurs');
});

test('what is typed while a photo is stored stays as it was typed', async ({ page }) => {
  await openNotes(page);
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  await page.keyboard.type('Trois salles\nBadges');
  await page.keyboard.press('ArrowUp');
  await slowFiles(page, 2000);
  await pick(page, [PHOTO]);
  await page.keyboard.press('Home');
  await page.keyboard.type('Au deuxième étage : ');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('End');
  await page.keyboard.type(' et plans');
  await page.clock.runFor(3000);
  await expect(shown(page).locator('.cm-file-block')).toBeVisible();
  // The caret is where the user left it.
  await page.keyboard.type(' des stands');
  await saved(page);
  const { memos } = await call<{ memos: Memo[] }>(page, 'list_memo_summaries', { filter: { limit: 1 } });
  expect((await call<Memo>(page, 'get_memo', { id: memos[0].id })).body).toMatch(/^Au deuxième étage : Trois salles\n!\[[^\n]*\n+Badges et plans des stands$/);
});

test('Android asks whether to take the photo or to choose it', async ({ page }) => {
  await openPhone(page, { os: 'android' });
  await tab(page, 'notes').tap();
  await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
  await shown(page).locator('.cm-content').tap();
  for (const [choice, camera] of [['Prendre une photo', true], ['Choisir des photos', false]] as const) {
    await page.getByRole('button', { name: 'Ajouter une photo' }).tap();
    const asked = page.waitForEvent('filechooser');
    await sheet(page).getByRole('radio', { name: choice }).tap();
    expect(await (await asked).element().getAttribute('capture')).toBe(camera ? 'environment' : null);
    // The camera gives its photo a long name of its own: the note shows a readable one.
    await (await asked).setFiles({ ...PHOTO, name: 'JPEG_20261224_104354_8228226922270163007_8228226922270163007.jpg' });
    await expect(shown(page).locator('.cm-file-block').last()).toContainText(camera ? 'photo-2026-11-26-1405.jpg' : 'JPEG_2026');
    await shown(page).locator('.cm-line').first().tap();
  }
  // A long name is shortened: the page never slides sideways.
  const wide = await shown(page).locator('.cm-scroller').evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(wide).toBeLessThanOrEqual(0);
  const button = (await shown(page).locator('.cm-file-btn').first().boundingBox())!;
  expect(Math.min(button.width, button.height)).toBeGreaterThanOrEqual(48);
  if (process.env.PHONE_SHOTS) await page.screenshot({ path: `${process.env.PHONE_SHOTS}/photo.png` });
});

test('a folder is set in from its project', async ({ page }) => {
  await openNotes(page);
  const { id } = await call<{ id: number }>(page, 'create_memo_folder', { name: 'Fiches', projectId: 1 });
  await call(page, 'create_memo_folder', { name: 'Anciennes', parentId: id });
  await shown(page).getByRole('button', { name: 'Dossiers' }).tap();
  const left = async (name: string) => (await sheet(page).locator('.to', { hasText: name }).locator('.icon').boundingBox())!.x;
  await expect(sheet(page).locator('.to', { hasText: 'Anciennes' })).toBeVisible();
  expect((await left('Fiches')) - (await left('CYGNE'))).toBeGreaterThan(20);
  expect((await left('Anciennes')) - (await left('Fiches'))).toBeGreaterThan(20);
});

test('a note just written is above the line of the present', async ({ page }) => {
  await openPhone(page, { empty: true });
  await page.clock.runFor(10_000);
  await call(page, 'create_memo', { title: 'Affiche', body: '' });
  const day = shown(page).locator('.day > *');
  await expect(day.filter({ hasText: 'Affiche' })).toBeVisible();
  await expect(day).toContainText(['Affiche', 'maintenant', 'Point d’équipe']);
});

test('a note deleted elsewhere while it is open comes back with its restoration, and with what was being typed', async ({ page }) => {
  await openNotes(page);
  await lineOf(page, NOTE).tap();
  const id = (await memoOf(page, NOTE))!.id;
  await shown(page).locator('.cm-line').last().tap();
  await page.keyboard.press('End');
  await call(page, 'delete_memo', { id });
  await expect(shown(page)).toContainText('Cette note a été supprimée ailleurs');
  await call(page, 'restore_memo', { id });
  await expect(shown(page).getByLabel('Titre de la note')).toHaveValue(NOTE);
  await expect(shown(page).locator('.cm-content')).toContainText('contexte');

  // Typed a moment before the deletion: saved once the note is back.
  await shown(page).locator('.cm-line').last().tap();
  await page.keyboard.press('End');
  await page.keyboard.type(' Relire.');
  await call(page, 'delete_memo', { id });
  await expect(shown(page)).toContainText('Cette note a été supprimée ailleurs');
  await call(page, 'restore_memo', { id });
  await saved(page);
  expect((await call<Memo>(page, 'get_memo', { id })).body).toMatch(/ Relire\.\s*$/);
  // Written elsewhere before the page hears of the restoration: the user is asked.
  await shown(page).locator('.cm-line').last().tap();
  await page.keyboard.press('End');
  await page.keyboard.type(' Encore.');
  await call(page, 'delete_memo', { id });
  await expect(shown(page)).toContainText('Cette note a été supprimée ailleurs');
  await page.evaluate((n) => {
    const mock = (window as unknown as { __stenoMock: { invokeNow: (cmd: string, args: unknown) => unknown } }).__stenoMock;
    mock.invokeNow('restore_memo', { id: n });
    mock.invokeNow('update_memo', { id: n, body: 'Écrit sur l’ordinateur' });
  }, id);
  await saved(page);
  await expect(shown(page).getByRole('alert')).toContainText('Modifiée ailleurs');
  await expect(shown(page).locator('.cm-content')).toContainText('Relire. Encore.');
});

/** On Android: its camera, or the photos it has, are open. */
const asksForPhoto = async (page: Page, how: 'Prendre une photo' | 'Choisir des photos') => {
  await shown(page).locator('.cm-line').first().tap();
  await page.getByRole('button', { name: 'Ajouter une photo' }).tap();
  const asked = page.waitForEvent('filechooser');
  await sheet(page).getByRole('radio', { name: how }).tap();
  return asked;
};
/** The phone closes the app there, and gives it `PHOTO` once it is opened again. */
const closedByTheCamera = async (page: Page) => {
  await page.addInitScript((photo) => Object.assign(window, { playedPhoto: photo }), PHOTO.buffer.toString('base64'));
  await inSight(page, false);
  await page.reload();
};

for (const isNew of [false, true])
  test(`Android closes the app while its camera is open: the photo is in ${isNew ? 'a new note' : 'the note, where it was asked for'}`, async ({ page }) => {
    await openPhone(page, { os: 'android' });
    await tab(page, 'notes').tap();
    if (isNew) await shown(page).getByRole('button', { name: 'Nouvelle note' }).tap();
    else await shown(page).getByText(NOTE).tap();
    const [line, ...rest] = isNew ? [] : (await memoOf(page, NOTE))!.body.split('\n');
    await asksForPhoto(page, 'Prendre une photo');
    await closedByTheCamera(page);
    await expect(shown(page).locator('.cm-file-block')).toContainText('photo-2026-11-26-1405.jpg');
    await saved(page);
    const { body } = (await memoOf(page, isNew ? 'photo-2026-11-26-1405' : NOTE))!;
    expect(body.replace(/!\[photo-2026-11-26-1405\.jpg\]\([^)]+\)/, '(photo)')).toBe(isNew ? '(photo)\n' : [line, '(photo)', '', ...rest].join('\n'));
  });

for (const took of [true, false])
  test(`a photo ${took ? 'that came' : 'the user did not take'} is not waited for once the phone has closed the app`, async ({ page }) => {
    await openPhone(page, { os: 'android' });
    await tab(page, 'notes').tap();
    await shown(page).getByText(NOTE).tap();
    const camera = await asksForPhoto(page, 'Prendre une photo');
    if (took) {
      await camera.setFiles(PHOTO);
      await expect(shown(page).locator('.cm-file-block')).toBeVisible();
    } else await shown(page).locator('[data-pick="camera"]').dispatchEvent('cancel');
    await closedByTheCamera(page);
    // The one chosen since is the only one there: the fake backend starts from nothing each time.
    await (await asksForPhoto(page, 'Choisir des photos')).setFiles(PHOTO);
    await expect(shown(page).locator('.cm-file-block', { hasText: PHOTO.name })).toBeVisible();
    await expect(shown(page).locator('.cm-file-block')).toHaveCount(1);
  });

test('closed by the phone while it was out of sight, the app opens a long note again at the line that was read', async ({ page }) => {
  // Its paragraphs are of very different heights, that the page only guesses before it draws them.
  const body = Array.from({ length: 220 }, (_, i) => `${i % 9 ? '' : '## '}${i + 1}. ${'La navette du port revient avant la marée. '.repeat(1 + ((i * 7) % 11))}`).join('\n\n');
  // The fake backend starts from nothing each time: the note is there at once.
  await page.addInitScript((text) => {
    Object.defineProperty(window, '__stenoMock', {
      configurable: true,
      set(mock: { invokeNow: (cmd: string, args: unknown) => void }) {
        Object.defineProperty(window, '__stenoMock', { value: mock });
        mock.invokeNow('create_memo', { title: 'Carnet du port', body: text, confidential: false });
      },
    });
  }, body);
  await openPhone(page);
  await tab(page, 'notes').tap();
  await shown(page).getByText('Carnet du port').tap();
  await expect(shown(page).locator('.cm-line').first()).toBeVisible();
  await shown(page).evaluate(async (el) => {
    for (let y = 0; y <= 14_000; y += 350) {
      el.scrollTop = y;
      await new Promise((done) => requestAnimationFrame(done));
    }
  });
  const read = () =>
    shown(page).evaluate((el) => {
      const top = el.getBoundingClientRect().top;
      const line = [...el.querySelectorAll('.cm-line')].find((l) => l.textContent && l.getBoundingClientRect().bottom > top + 1);
      return { text: line?.textContent.slice(0, 40), off: (line?.getBoundingClientRect().top ?? NaN) - top };
    });
  const before = await read();
  await inSight(page, false);
  await page.reload();
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  await expect.poll(async () => (await read()).text).toBe(before.text);
  expect(Math.abs((await read()).off - before.off)).toBeLessThan(3);
});
