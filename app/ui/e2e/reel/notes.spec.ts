// Notes outside meetings against the real core: typed, saved, still there after a reload, found by
// Search, made confidential. The server is shared with the other specs: the note is deleted at the end.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { expect, test } from '@playwright/test';
import { go, main } from './helpers';

test('notes: a typed note survives a reload, is found by Search and can be made confidential', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  let memoId: number | null = null;
  try {
    await go(page, '/notes/new');
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toBeFocused();
    await editor.getByRole('textbox', { name: 'Titre de la note' }).fill('Carnet des lanternes');
    await expect(page).toHaveURL(/#\/notes\/\d+/);
    memoId = Number(/notes\/(\d+)/.exec(page.url())![1]);
    // The body is a CodeMirror editor: click it and type.
    await editor.getByRole('textbox', { name: 'Texte de la note' }).click();
    await page.keyboard.type('Compter les lanternes du phare avant mardi.');
    await expect.poll(async () => (await invoke('get_memo', { id: memoId })).body).toBe('Compter les lanternes du phare avant mardi.');

    // After a reload the note is still there, in the list and in the editor.
    await page.reload();
    await expect(main(page).getByRole('textbox', { name: 'Titre de la note' })).toHaveValue('Carnet des lanternes');
    await expect(main(page).getByRole('textbox', { name: 'Texte de la note' })).toHaveText('Compter les lanternes du phare avant mardi.');
    await expect(main(page).getByRole('region', { name: 'Liste des notes' }).getByRole('link', { name: /Carnet des lanternes/ })).toBeVisible();

    // Search finds it.
    await go(page, '/search');
    await page.getByLabel('Rechercher dans toutes les réunions').fill('lanternes du phare');
    await page.keyboard.press('Enter');
    const hit = page.locator('a.hit', { hasText: 'Carnet des lanternes' });
    await expect(hit).toBeVisible();
    await hit.click();
    await expect(page).toHaveURL(new RegExp(`#/notes/${memoId}`));

    // Confidential.
    const conf = main(page).getByRole('switch', { name: 'Confidentielle' });
    await conf.check();
    await expect.poll(async () => (await invoke('get_memo', { id: memoId })).confidential).toBe(true);
    await page.reload();
    await expect(main(page).getByRole('switch', { name: 'Confidentielle' })).toBeChecked();
  } finally {
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
  }
});

test('notes: a reference typed with a typo resolves against the real core and exports without addresses', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const cited = await invoke('create_memo', { title: 'Carnet des balises' });
  const ids = [cited.id as number];
  try {
    await go(page, '/notes/new');
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    const body = editor.getByRole('textbox', { name: 'Texte de la note' });
    await expect(body).toBeFocused();
    await page.keyboard.type('Voir [[balsies');
    await expect(page.getByRole('option', { name: /Carnet des balises/ })).toBeVisible();
    // CodeMirror ignores Enter for 75 ms after the menu opens.
    await page.waitForTimeout(150);
    await page.keyboard.press('Enter');
    // The citing note exists from its first character: clean it up whatever the assertions say.
    await expect(page).toHaveURL(/#\/notes\/\d+/);
    const citing = Number(/notes\/(\d+)/.exec(page.url())![1]);
    ids.push(citing);
    const chip = body.locator('.cm-ref');
    await expect(chip.locator('.cm-ref-title')).toHaveText('Carnet des balises');
    await expect
      .poll(async () => (await invoke('get_memo', { id: citing })).body)
      .toContain(`](steno:note/${cited.id})`);
    const exported = (await invoke('export_memo', { id: citing })) as string;
    expect(exported).toContain('Carnet des balises');
    expect(exported).not.toContain('steno:');
  } finally {
    for (const id of ids) await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

test('the home screen loads against the real core', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  let memoId: number | null = null;
  try {
    await go(page, '/today');
    await expect(main(page).getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
    await main(page).getByRole('radio', { name: 'Nouvelle note' }).click();
    const field = main(page).getByRole('textbox', { name: 'Écrire une nouvelle note…' });
    await expect(field).toBeVisible();
    await field.fill('Note écrite depuis l’accueil');
    await field.press('Enter');
    await expect(page).toHaveURL(/#\/notes\/\d+/);
    memoId = Number(/notes\/(\d+)/.exec(page.url())![1]);
    await expect(main(page).getByRole('textbox', { name: 'Texte de la note' })).toHaveText('Note écrite depuis l’accueil');
  } finally {
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
  }
});

test('the note of the day: lines typed on the home screen, against the real core (#1178)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  let id: number | null = null;
  try {
    await go(page, '/today');
    await expect(main(page).getByRole('heading', { name: 'Aujourd’hui', level: 1 })).toBeVisible();
    expect(await invoke('get_day_note')).toBeNull();
    const field = main(page).getByRole('textbox', { name: 'Ajouter à la note du jour…' });
    const card = main(page).locator('a[data-day-note]');
    for (const text of ['Vérifier les balises', 'Appeler la capitainerie']) {
      await field.fill(text);
      await field.press('Enter');
      await expect(card).toContainText(text);
    }
    await expect(card).toContainText('2 lignes');
    id = (await invoke('get_day_note')).id as number;
    const memo = await invoke('get_memo', { id });
    // The server's own date and time zone: only their shape is checked.
    expect(memo.title).toMatch(/^\p{L}+ \d{1,2}(er)? \p{L}+ \d{4}$/u);
    expect(memo.body).toMatch(/^- \*\*\d\d:\d\d\*\* Vérifier les balises\n- \*\*\d\d:\d\d\*\* Appeler la capitainerie$/);
    // A line added by another client shows without a reload.
    await invoke('add_day_note_line', { text: 'Ajoutée ailleurs' });
    await expect(card).toContainText('Ajoutée ailleurs');
    // « Notes » gathers it behind its line, and the note opens with the bar of the days. The core
    // dates a note itself, so there is no earlier day to move to here.
    await go(page, '/notes');
    const line = main(page).getByRole('button', { name: /^Notes du jour/ });
    await expect(line).toContainText('1 note · dernière aujourd’hui');
    await line.click();
    await main(page).locator('[data-day-group] a.mitem').click();
    const bar = main(page).getByRole('navigation', { name: 'Note du jour et jours voisins' });
    await expect(bar).toContainText('Note du jour');
    await expect(bar.getByRole('button', { name: 'Jour précédent', exact: true })).toHaveAttribute('aria-disabled', 'true');
    await expect(bar.getByRole('button', { name: 'Jour suivant', exact: true })).toHaveAttribute('aria-disabled', 'true');
    await bar.getByRole('button', { name: 'Jours précédents', exact: true }).click();
    await expect(page.getByRole('menu').getByRole('menuitem')).toHaveText(/Toutes les notes du jour/);
  } finally {
    if (id !== null) await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

test('notes: two pages on one note, a change made in one is never written over by the other (#1152)', async ({ page, context }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const created = await invoke('create_memo', { title: 'Tournée des phares', body: 'Compter les lanternes.' });
  const id = created.id as number;
  const other = await context.newPage();
  try {
    const bodyOf = (p: typeof page) => main(p).getByRole('textbox', { name: 'Texte de la note' });
    await go(page, `/notes/${id}`);
    await go(other, `/notes/${id}`);
    await expect(bodyOf(page)).toHaveText('Compter les lanternes.');
    await expect(bodyOf(other)).toHaveText('Compter les lanternes.');
    // Page 1 has the caret at the end of the body.
    await bodyOf(page).click();
    await page.keyboard.press('ControlOrMeta+End');

    // Page 2 changes the body and saves it: page 1, where nothing was typed, shows it (#1279).
    await bodyOf(other).click();
    await other.keyboard.press('ControlOrMeta+End');
    await other.keyboard.type(' Puis les balises.');
    await expect.poll(async () => (await invoke('get_memo', { id })).body).toBe('Compter les lanternes. Puis les balises.');
    await expect(bodyOf(page)).toHaveText('Compter les lanternes. Puis les balises.');

    // Page 1 types, and page 2's next change is saved before page 1's own: page 1's save is
    // refused, its text kept, the other version stays.
    let release = () => {};
    const held = new Promise<void>((done) => (release = done));
    let holding = false;
    await page.route('**/api/invoke/update_memo', async (route) => {
      holding = true;
      await held;
      await route.continue();
    });
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.type(' Et le chenal.');
    await expect.poll(() => holding).toBe(true);
    await other.keyboard.type(' Vendredi.');
    await expect.poll(async () => (await invoke('get_memo', { id })).body).toBe('Compter les lanternes. Puis les balises. Vendredi.');
    const theirs = (await invoke('get_memo', { id })).revision as number;
    expect(theirs).toBeGreaterThan(created.revision as number);
    release();
    const banner = main(page).locator('[data-memo-conflict]');
    await expect(banner).toContainText('Modifiée ailleurs · ce que vous avez écrit n’est pas enregistré');
    await expect(bodyOf(page)).toHaveText('Compter les lanternes. Puis les balises. Et le chenal.');
    await page.waitForTimeout(1_000);
    const stored = await invoke('get_memo', { id });
    expect([stored.body, stored.revision]).toEqual(['Compter les lanternes. Puis les balises. Vendredi.', theirs]);

    // « Garder ma version »: page 1's text is written over the other version, deliberately.
    await banner.getByRole('button', { name: 'Garder ma version' }).click();
    await expect(banner).toHaveCount(0);
    await expect.poll(async () => (await invoke('get_memo', { id })).body).toBe('Compter les lanternes. Puis les balises. Et le chenal.');
    // And saving goes on from there.
    await bodyOf(page).click();
    await page.keyboard.press('ControlOrMeta+End');
    await page.keyboard.type(' Mardi.');
    await expect.poll(async () => (await invoke('get_memo', { id })).body).toBe('Compter les lanternes. Puis les balises. Et le chenal. Mardi.');
    await expect(banner).toHaveCount(0);
  } finally {
    await other.close();
    await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

test('notes: a line added to the note of the day while it is typed in stays with what is typed (#1459)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const { id } = await invoke('add_day_note_line', { text: 'Compter les lanternes' });
  try {
    const before = (await invoke('get_memo', { id })).body as string;
    await go(page, `/notes/${id}`);
    const body = main(page).getByRole('textbox', { name: 'Texte de la note' });
    await body.click();
    await page.keyboard.press('ControlOrMeta+End');
    // This page's save is held until the line is there: the core refuses it.
    let release = () => {};
    const held = new Promise<void>((done) => (release = done));
    let holding = false;
    await page.route('**/api/invoke/update_memo', async (route) => {
      holding = true;
      await held;
      await route.continue();
    });
    await page.keyboard.type(' du môle');
    await expect.poll(() => holding).toBe(true);
    await invoke('add_day_note_line', { text: 'Puis les balises' });
    const line = ((await invoke('get_memo', { id })).body as string).slice(before.length);
    expect(line).toMatch(/^\n- \*\*\d\d:\d\d\*\* Puis les balises$/);
    release();
    await expect.poll(async () => (await invoke('get_memo', { id })).body).toBe(`${before} du môle${line}`);
    await expect(body).toContainText('Puis les balises');
    await expect(body).toBeFocused();
    await expect(main(page).locator('[data-memo-conflict]')).toHaveCount(0);
  } finally {
    await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

const PNG_1X1 = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64',
);

test('notes: attachments load through /api/files, survive reload, appear in Search and Privacy usage (#1095)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  let memoId: number | null = null;
  try {
    await go(page, '/notes/new');
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    const body = editor.getByRole('textbox', { name: 'Texte de la note' });
    await expect(body).toBeFocused();

    await editor.locator('[data-memo-file-input]').setInputFiles([
      { name: 'phare.png', mimeType: 'image/png', buffer: PNG_1X1 },
      { name: 'annexe-phare.txt', mimeType: 'text/plain', buffer: Buffer.from('Inventaire complet des lentilles Fresnel') },
    ]);
    await expect(page).toHaveURL(/#\/notes\/\d+/);
    memoId = Number(/notes\/(\d+)/.exec(page.url())![1]);

    // Wait for the body with the inserted references to be saved, then reload.
    await expect.poll(async () => (await invoke('get_memo', { id: memoId })).body).toContain('](steno:file/');
    await page.reload();

    const reloadedBody = main(page).getByRole('textbox', { name: 'Texte de la note' });
    const img = reloadedBody.locator('.cm-file-block img');
    await expect(img).toBeVisible();
    await expect.poll(async () => img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth === 1)).toBe(true);
    await expect(reloadedBody.locator('.cm-file-chip')).toContainText('annexe-phare.txt');

    // Search finds the attached text file under Notes.
    await go(page, '/search');
    await page.getByLabel('Rechercher dans toutes les réunions').fill('lentilles Fresnel');
    await page.keyboard.press('Enter');
    const hit = page.locator('a.hit', { hasText: 'annexe-phare.txt' });
    await expect(hit).toBeVisible();
    await expect(hit).toContainText('Pièce jointe');

    // Settings → Privacy shows non-zero attachment usage.
    await go(page, '/settings?section=privacy');
    await expect(main(page).locator('[data-memo-files-usage]')).toContainText('2 fichiers');
  } finally {
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
  }
});

/** A photo of 16 by 8 points that says `where` it was taken and with `what`, as a camera and a program write them. */
function photoTaken(where: string, what: string): Buffer {
  const picture = Buffer.from(
    '/9j/wAALCAAIABABAREA/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/9sAQwAJCQkJCQkQCQkQFhAQEBYeFhYWFh4mHh4eHh4mLiYmJiYmJi4uLi4uLi4uNzc3Nzc3QEBAQEBISEhISEhISEhI/90ABAAC/9oACAEBAAA/APDq+4q//9k=',
    'base64',
  );
  const says = Buffer.from(`http://ns.adobe.com/xap/1.0/\0<x exif:GPSLatitude="${where}" tiff:Model="${what}"/>`);
  const length = Buffer.alloc(2);
  length.writeUInt16BE(says.length + 2);
  return Buffer.concat([picture.subarray(0, 2), Buffer.from([0xff, 0xe1]), length, says, picture.subarray(2)]);
}

test('notes: a photo no longer says where it was taken, and a PDF says nothing of it', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const [place, device] = ['48,51.504N', 'Appareil du Verger'];
  const taken = photoTaken(place, device);
  const { id } = await invoke('create_memo', { title: 'Balcon', body: '' });
  try {
    const photo = await invoke('add_memo_file', { memoId: id, name: 'balcon.jpg', dataBase64: taken.toString('base64') });
    await invoke('update_memo', { id, body: `![Le balcon](steno:file/${photo.id})` });
    // The dialog is the browser's: the page stays as it is given to it.
    await page.addInitScript(() => (window.print = () => {}));
    await go(page, `/notes/${id}`);
    await main(page).getByRole('button', { name: 'Actions sur la note' }).click();
    await page.getByRole('menuitem', { name: 'Imprimer ou enregistrer en PDF…' }).click();
    const image = page.locator('#print-doc img');
    await expect.poll(() => image.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(16);

    const pdf = await page.pdf();
    // The photo is in it byte for byte, with all that is left in it.
    expect(pdf.includes('/DCTDecode')).toBe(true);
    expect(pdf.includes(place) || pdf.includes(device)).toBe(false);
    // The note's own copy says the rest, and nothing in it moved.
    const kept = await (await page.request.get(`/api/files/${photo.id}`)).body();
    expect(kept.toString('latin1')).toBe(taken.toString('latin1').replace(place, ' '.repeat(place.length)));
  } finally {
    await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

test('notes: an image embedded in a file of a linked folder shows in the note, and follows the disk (#1277)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  // Two valid images of one pixel.
  const [first, second] = [
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  ].map((b64) => Buffer.from(b64, 'base64'));
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-coffre-'));
  const image = path.join(dir, 'Images', 'plan du phare.png');
  const text = 'Repérage du phare.\n\n![[plan du phare.png|300]]\n\nPas encore là : ![[coupe.png]]\n';
  fs.mkdirSync(path.dirname(image));
  fs.writeFileSync(image, first);
  fs.writeFileSync(path.join(dir, 'Visite du phare.md'), text);
  let project: number | null = null;
  let link: number | null = null;
  let memoId: number | null = null;
  try {
    project = (await invoke('create_project', { name: 'Coffre du phare' })).id;
    link = (await invoke('link_memo_folder', { dir, projectId: project })).id;
    await expect
      .poll(async () => {
        const { memos } = await invoke('list_memo_summaries', { filter: { projectId: project } });
        memoId = memos[0]?.id ?? null;
        return memoId === null ? 0 : (await invoke('list_memo_files', { memoId })).length;
      }, { timeout: 30_000 })
      .toBe(1);

    await go(page, `/notes/${memoId}`);
    const body = main(page).getByRole('textbox', { name: 'Texte de la note' });
    const block = body.locator('.cm-file-block');
    await expect(block.locator('.cm-file-name')).toHaveText('plan du phare.png');
    await expect.poll(() => block.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1);
    await expect(body).toContainText('![[coupe.png]]');

    // Changed in another tool: the open note shows the new one.
    const before = await block.getAttribute('data-file-id');
    fs.writeFileSync(image, second);
    await expect.poll(() => block.getAttribute('data-file-id'), { timeout: 30_000 }).not.toBe(before);
    await expect.poll(() => block.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1);

    // The text is as typed on both sides, the image as it was.
    expect((await invoke('get_memo', { id: memoId })).body).toBe(text);
    expect(fs.readFileSync(path.join(dir, 'Visite du phare.md'), 'utf8').endsWith(text)).toBe(true);
    expect(fs.readFileSync(image).equals(second)).toBe(true);
  } finally {
    if (link !== null) await page.request.post('/api/invoke/unlink_memo_folder', { data: { id: link } });
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
    if (project !== null) await page.request.post('/api/invoke/delete_project', { data: { id: project } });
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('notes: an image attached to a note of a linked folder is copied there, and follows the disk (#1277)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const changed = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
    'base64',
  );
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-coffre-'));
  const file = path.join(dir, 'Croquis du phare.md');
  const copy = path.join(dir, 'attachments', 'croquis du phare.png');
  const text = () => (fs.existsSync(file) ? fs.readFileSync(file, 'utf8') : '');
  let project: number | null = null;
  let link: number | null = null;
  let memoId: number | null = null;
  try {
    project = (await invoke('create_project', { name: 'Coffre des croquis' })).id;
    memoId = (await invoke('create_memo', { title: 'Croquis du phare', body: 'Vu du quai.\n', projectId: project })).id;
    link = (await invoke('link_memo_folder', { dir, projectId: project })).id;
    await expect.poll(text, { timeout: 30_000 }).toContain('Vu du quai.');

    await go(page, `/notes/${memoId}`);
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    const body = editor.getByRole('textbox', { name: 'Texte de la note' });
    await body.click();
    await editor
      .locator('[data-memo-file-input]')
      .setInputFiles([{ name: 'croquis du phare.png', mimeType: 'image/png', buffer: PNG_1X1 }]);
    const block = body.locator('.cm-file-block');
    await expect(block.locator('img')).toBeVisible();

    // The file names the copy by its path; the note keeps the attachment's address.
    await expect.poll(text, { timeout: 30_000 }).toContain('](attachments/croquis%20du%20phare.png)');
    expect(fs.readFileSync(copy).equals(PNG_1X1)).toBe(true);
    expect((await invoke('get_memo', { id: memoId })).body).toContain('](steno:file/');

    // Changed in another tool: the open note shows the new one, and its file does not move.
    const before = await block.getAttribute('data-file-id');
    const synced = text();
    fs.writeFileSync(copy, changed);
    await expect.poll(() => block.getAttribute('data-file-id'), { timeout: 45_000 }).not.toBe(before);
    await expect.poll(() => block.locator('img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(1);
    expect(text()).toBe(synced);

    // Confidential: neither the note nor its image stays in the folder.
    await editor.getByRole('switch', { name: 'Confidentielle' }).check();
    await expect.poll(() => fs.existsSync(file) || fs.existsSync(copy), { timeout: 30_000 }).toBe(false);
  } finally {
    if (link !== null) await page.request.post('/api/invoke/unlink_memo_folder', { data: { id: link } });
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
    if (project !== null) await page.request.post('/api/invoke/delete_project', { data: { id: project } });
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test('notes: embedded extract renders card from real get_extract and exports as quote block (#1093)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-extract-embed-'));
  const transcriptPath = path.join(tmpDir, 'point-phare.txt');
  fs.writeFileSync(
    transcriptPath,
    '[00:01] Marie : On valide le budget Q2 pour le phare.\n[00:08] Moi : Parfait, je lance la commande.\n',
    'utf8',
  );

  let meetingId: string | null = null;
  let extractId: number | null = null;
  let memoId: number | null = null;
  try {
    const imported = (await invoke('import_transcript', { path: transcriptPath, title: 'Point phare' })) as {
      meeting_id: string;
    };
    meetingId = imported.meeting_id;
    const segs = (await invoke('get_transcript', { id: meetingId, includePrivate: false })) as {
      id: number;
      text: string;
    }[];
    expect(segs.length).toBeGreaterThanOrEqual(2);

    const ext = (await invoke('create_extract', {
      meetingId,
      segmentIds: segs.map((s) => s.id),
      title: 'Passage clé phare',
    })) as { id: number };
    extractId = ext.id;

    const created = (await invoke('create_memo', {
      title: 'Note avec extrait',
      body: `Introduction\n\n![Passage clé phare](steno:extract/${extractId})\n`,
    })) as { id: number };
    memoId = created.id;

    await go(page, `/notes/${memoId}`);
    const body = main(page).getByRole('textbox', { name: 'Texte de la note' });
    const card = body.locator('.cm-extract-card');
    await expect(card).toHaveCount(1);
    await expect(card).toContainText('Passage clé phare');
    await expect(card).toContainText('Point phare');
    await expect(card).toContainText('On valide le budget Q2 pour le phare.');

    // Export turns the embedded extract into a Markdown quote block.
    const exported = (await invoke('export_memo', { id: memoId })) as string;
    expect(exported).toContain('> Marie : On valide le budget Q2 pour le phare.');
    expect(exported).toContain('> Moi : Parfait, je lance la commande.');
    expect(exported).toContain('— *Point phare');
    expect(exported).not.toContain('steno:extract/');
  } finally {
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
    if (extractId !== null) await page.request.post('/api/invoke/delete_extract', { data: { id: extractId } });
    if (meetingId !== null) await page.request.post('/api/invoke/delete_meeting', { data: { id: meetingId } });
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('notes: voice dictation inserts into an open note and creates a dictated note against the real core (#1083)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const ids: number[] = [];
  try {
    // 1. « Dicter ici » inside an existing note inserts at cursor and saves.
    const existing = (await invoke('create_memo', { title: 'Carnet de dictée', body: 'Introduction.' })) as { id: number };
    ids.push(existing.id);

    await go(page, `/notes/${existing.id}`);
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    const body = editor.getByRole('textbox', { name: 'Texte de la note' });
    await expect(body).toContainText('Introduction.');
    await body.click();
    await page.keyboard.press('End');

    const dictateBtn = editor.locator('[data-memo-dictate]');
    await dictateBtn.click();
    await expect(dictateBtn).toHaveAttribute('aria-pressed', 'true');
    await dictateBtn.click();

    await expect(body).toContainText('Relire le devis Hublot demain matin.');
    await expect
      .poll(async () => (await invoke('get_memo', { id: existing.id })).body)
      .toBe('Introduction. Relire le devis Hublot demain matin.');

    // 2. Standalone dictation (no memoId) creates a new note with source = "dictated".
    await invoke('start_dictation', { hold: false });
    await invoke('stop_dictation');
    await expect
      .poll(async () => (await invoke('dictation_state')).state)
      .toBe('done');
    const st = (await invoke('dictation_state')) as { memo_id: number | null };
    expect(st.memo_id).not.toBeNull();
    ids.push(st.memo_id!);
    const dictated = (await invoke('get_memo', { id: st.memo_id! })) as { source: string; body: string };
    expect(dictated.source).toBe('dictated');
    expect(dictated.body).toBe('Relire le devis Hublot demain matin.');
  } finally {
    for (const id of ids) await page.request.post('/api/invoke/delete_memo', { data: { id } });
  }
});

test('notes: AI rewrite proposes text side-by-side and replaces undoably against the real core (#1084)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  let memoId: number | null = null;
  try {
    const created = (await invoke('create_memo', {
      title: 'Brouillon reformulation',
      body: 'relire le budget phare avant vendredi',
    })) as { id: number };
    memoId = created.id;

    await go(page, `/notes/${memoId}`);
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    const body = editor.getByRole('textbox', { name: 'Texte de la note' });
    await expect(body).toContainText('relire le budget phare avant vendredi');

    await editor.locator('[data-memo-ai-trigger]').click();
    await editor.locator('[data-memo-rewrite]').click();
    const panel = editor.locator('[data-memo-rewrite-panel]');
    await expect(panel).toBeVisible({ timeout: 15_000 });
    await expect(panel.locator('[data-memo-rewrite-body]')).toContainText('Relire le budget phare avant vendredi.');

    await panel.locator('[data-memo-rewrite-accept]').click();
    await expect(panel).toBeHidden();
    await expect(body).toContainText('Relire le budget phare avant vendredi.');
    await expect
      .poll(async () => (await invoke('get_memo', { id: memoId })).body)
      .toBe('Relire le budget phare avant vendredi.');
  } finally {
    if (memoId !== null) await page.request.post('/api/invoke/delete_memo', { data: { id: memoId } });
  }
});

test('notes: imports an Obsidian-like folder with links, attachment and duplicate detection against the real core (#1096)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-memo-import-'));
  const png = Buffer.from(
    'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR42mP8z8AAAAMBAQAY3Y2wAAAAAElFTkSuQmCC',
    'base64',
  );
  fs.writeFileSync(path.join(tmpDir, 'schema.png'), png);
  fs.writeFileSync(
    path.join(tmpDir, 'Plan.md'),
    [
      '---',
      'title: Plan Phare',
      'created: 2026-04-01T09:00:00+02:00',
      'updated: 2026-04-05T18:00:00+02:00',
      'tags: [roadmap]',
      '---',
      "Voir [[Architecture|l'archi]].",
      '',
      '![[schema.png]]',
    ].join('\n'),
    'utf8',
  );
  fs.writeFileSync(path.join(tmpDir, 'Architecture.md'), '# Architecture phare\nContenu technique.\n', 'utf8');

  const createdIds: number[] = [];
  try {
    await go(page, '/notes');
    await main(page).getByRole('button', { name: 'Importer des notes…', exact: true }).click();

    const dlg = page.getByRole('dialog', { name: 'Importer des notes' });
    await expect(dlg).toBeVisible();
    await dlg.getByLabel('Chemin du dossier, du fichier (.md, .txt) ou de l’archive (.zip)').fill(tmpDir);
    await dlg.getByRole('button', { name: 'Continuer', exact: true }).click();

    await expect(dlg).toContainText('2 nouvelles notes');
    await expect(dlg).toContainText('1 lien converti');
    await expect(dlg).toContainText('1 pièce jointe');

    await dlg.getByRole('button', { name: 'Importer 2 notes', exact: true }).click();
    await expect(dlg).toBeHidden();

    // Both imported notes appear in the list; find their ids via the core API for cleanup & assertions.
    const listed = (await invoke('list_memo_summaries', { filter: { query: 'Plan Phare' } })) as {
      memos: { id: number; title: string; updated_at: string; tags: string[] }[];
    };
    const planSummary = listed.memos.find((m) => m.title === 'Plan Phare');
    expect(planSummary).toBeDefined();
    expect(planSummary!.updated_at).toBe('2026-04-05T18:00:00+02:00');
    expect(planSummary!.tags).toEqual(['roadmap']);
    createdIds.push(planSummary!.id);

    const archListed = (await invoke('list_memo_summaries', { filter: { query: 'Architecture phare' } })) as {
      memos: { id: number; title: string }[];
    };
    const archSummary = archListed.memos.find((m) => m.title === 'Architecture phare');
    expect(archSummary).toBeDefined();
    createdIds.push(archSummary!.id);

    // Opening Plan Phare renders the converted note link and inline PNG.
    await go(page, `/notes/${planSummary!.id}`);
    const body = main(page).getByRole('textbox', { name: 'Texte de la note' });
    await expect(body.locator('.cm-ref .cm-ref-title')).toHaveText('Architecture phare');
    const planFull = (await invoke('get_memo', { id: planSummary!.id })) as { body: string };
    expect(planFull.body).toContain(`[l'archi](steno:note/${archSummary!.id})`);
    const img = body.locator('.cm-file-block img');
    await expect(img).toBeVisible();
    await expect.poll(async () => img.evaluate((el: HTMLImageElement) => el.complete && el.naturalWidth === 1)).toBe(true);

    // Re-inspecting the same folder detects both notes as already imported.
    const secondPreview = (await invoke('inspect_memo_import', { path: tmpDir })) as {
      new_count: number;
      existing_count: number;
    };
    expect(secondPreview.new_count).toBe(0);
    expect(secondPreview.existing_count).toBe(2);
  } finally {
    for (const id of createdIds) await page.request.post('/api/invoke/delete_memo', { data: { id } });
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('notes: imports into a folder, its sub-folders below it, against the real core (#1243)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'khairan-memo-import-folder-'));
  fs.writeFileSync(path.join(tmpDir, 'Haut.md'), '# Carnet du haut\nEn tête.\n', 'utf8');
  fs.mkdirSync(path.join(tmpDir, 'Rayons'));
  fs.writeFileSync(path.join(tmpDir, 'Rayons', 'Bas.md'), '# Carnet du bas\nEn bas.\n', 'utf8');
  const top = (await invoke('create_memo_folder', { name: `Réserve ${Date.now()}` })) as { id: number };
  try {
    const out = (await invoke('import_memos', { path: tmpDir, folderId: top.id })) as { created: number[] };
    expect(out.created).toHaveLength(2);
    const tree = (await invoke('list_memo_folders')) as { folders: { id: number; name: string; parent_id: number | null }[] };
    const rayons = tree.folders.find((f) => f.name === 'Rayons' && f.parent_id === top.id);
    expect(rayons).toBeDefined();
    const notes = (await Promise.all(out.created.map((id) => invoke('get_memo', { id })))) as { title: string; folder_id: number }[];
    expect(notes.map((m) => [m.title, m.folder_id])).toEqual([
      ['Carnet du haut', top.id],
      ['Carnet du bas', rayons!.id],
    ]);
    // A project that is not the folder's is refused, writing nothing.
    const projects = (await invoke('list_projects', { includeArchived: false })) as { id: number }[];
    if (projects.length) {
      const r = await page.request.post('/api/invoke/import_memos', { data: { path: tmpDir, folderId: top.id, projectId: projects[0].id } });
      expect(r.ok()).toBe(false);
      expect(await r.text()).toMatch(/pas dans ce projet|not in this project/);
    }
  } finally {
    await page.request.post('/api/invoke/delete_memo_folder', { data: { id: top.id } });
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
});

test('remote agent assist on a public note: edit tracked changes, verified links, actions, and confidential lock (#1101)', async ({
  page,
}) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBeTruthy();
    return (await r.json()) as unknown;
  };

  // Create a public project + a public note mentioning it, and a confidential note.
  const proj = (await invoke('create_project', { name: 'Projet Phare' })) as { id: number };
  const pub = (await invoke('create_memo', {
    title: 'Point Phare',
    body: 'envoyer le devis pour Projet Phare',
  })) as { id: number };
  const secret = (await invoke('create_memo', {
    title: 'Note confidentielle',
    body: 'contenu privé',
    confidential: true,
  })) as { id: number };

  try {
    // 1. Confidential note: the assistant's actions are disabled with a clear reason.
    await go(page, `/notes/${secret.id}`);
    await main(page).locator('[data-memo-ai-trigger]').click();
    await expect(page.locator('[data-memo-assist-action="fix"]')).toHaveAttribute('aria-disabled', 'true');
    await expect(page.locator('[data-memo-ai-menu]')).toContainText('confidentielle');
    await page.keyboard.press('Escape');

    // 2. Public note: edit via ✨ → tracked changes panel → Apply.
    await go(page, `/notes/${pub.id}`);
    await main(page).locator('[data-memo-ai-trigger]').click();
    await page.locator('[data-memo-assist-action="fix"]').click();

    const panel = main(page).locator('[data-memo-assist-panel]');
    await expect(panel).toBeVisible({ timeout: 15_000 });
    await expect(panel).toContainText('Envoyer le devis pour Projet Phare.');
    await panel.locator('[data-assist-apply]').click();
    await expect(panel).toBeHidden();

    const afterEdit = (await invoke('get_memo', { id: pub.id })) as { body: string };
    expect(afterEdit.body).toBe('Envoyer le devis pour Projet Phare.');

    // 3. Suggest links via ✨ → verified candidate shown → Insert link.
    await main(page).locator('[data-memo-ai-trigger]').click();
    await page.locator('[data-memo-assist-action="link"]').click();
    await expect(panel).toBeVisible({ timeout: 15_000 });
    await expect(panel).toContainText(`steno:project/${proj.id}`);
    await panel.locator('[data-assist-apply]').click();
    await expect(panel).toBeHidden();

    const afterLink = (await invoke('get_memo', { id: pub.id })) as { body: string };
    expect(afterLink.body).toContain(`[Projet Phare](steno:project/${proj.id})`);

    // 4. Extract actions via ✨ → tickable action item → Insert checklist.
    await main(page).locator('[data-memo-ai-trigger]').click();
    await page.locator('[data-memo-assist-action="extract_actions"]').click();
    await expect(panel).toBeVisible({ timeout: 15_000 });
    await expect(panel).toContainText('Claire');
    await panel.locator('[data-assist-apply]').click();
    await expect(panel).toBeHidden();

    const afterActions = (await invoke('get_memo', { id: pub.id })) as { body: string };
    expect(afterActions.body).toContain('- [ ] ');
  } finally {
    await page.request.post('/api/invoke/delete_memo', { data: { id: pub.id } });
    await page.request.post('/api/invoke/delete_memo', { data: { id: secret.id } });
    await page.request.post('/api/invoke/delete_project', { data: { id: proj.id } });
  }
});

test('notes: a text replaced is restored from the history, and survives a reload', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  const note = (await invoke('create_memo', { title: 'Carnet du phare', body: 'Relever les marées.\nHuiler la lampe.' })) as { id: number };
  try {
    await invoke('update_memo', { id: note.id, body: 'Relever les marées.', replacing: 'ai' });
    await go(page, `/notes/${note.id}`);
    const editor = main(page).getByRole('region', { name: 'Détail de la note' });
    await editor.getByRole('button', { name: 'Actions sur la note' }).click();
    await page.getByRole('menuitem', { name: 'Historique', exact: true }).click();
    const history = editor.locator('[data-memo-history]');
    await history.getByRole('button', { name: /Avant une modification par l’IA/ }).click();
    await expect(history.locator('[data-memo-version-preview]')).toContainText('+ Huiler la lampe.');
    await history.getByRole('button', { name: 'Restaurer cette version' }).click();
    await expect.poll(async () => (await invoke('get_memo', { id: note.id })).body).toBe('Relever les marées.\nHuiler la lampe.');
    await page.reload();
    await expect(editor.getByRole('textbox', { name: 'Texte de la note' })).toContainText('Huiler la lampe.');
    const versions = (await invoke('list_memo_versions', { id: note.id })) as { reason: string }[];
    expect(versions.map((v) => v.reason)).toEqual(['restore', 'ai']);
  } finally {
    await page.request.post('/api/invoke/delete_memo', { data: { id: note.id } });
  }
});

test('notes: written on a planned meeting, kept in the order given, with a note attached on top (#1173)', async ({ page }) => {
  const invoke = async (cmd: string, data: Record<string, unknown> = {}) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('complete_onboarding');
  // Far enough not to be taken up by a spec that starts listening.
  const planned = await invoke('plan_meeting', { title: 'Comité des lanternes', scheduledAt: new Date(Date.now() + 3 * 86_400_000).toISOString() });
  const memo = await invoke('create_memo', { title: 'Chiffres du phare', body: '120 lanternes' });
  const texts = async () => (await invoke('get_meeting', { id: planned.id })).notes.map((n: { text: string }) => n.text);
  try {
    await go(page, `/meetings/${planned.id}?focus=notes`);
    const pad = main(page).getByRole('textbox', { name: 'Notes de la réunion' });
    await expect(pad).toBeFocused();
    await page.keyboard.type('Budget');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Équipe');
    await expect.poll(texts).toEqual(['Budget', 'Équipe']);
    // Typed in between, within the same second or so.
    await page.keyboard.press('ArrowUp');
    await page.keyboard.press('End');
    await page.keyboard.press('Enter');
    await page.keyboard.type('Devis');
    await expect.poll(texts).toEqual(['Budget', 'Devis', 'Équipe']);
    expect((await invoke('upcoming', { days: 7 })).with_notes).toContain(planned.id);

    await go(page, `/notes/${memo.id}`);
    await main(page).getByRole('region', { name: 'Détail de la note' }).getByRole('button', { name: 'Actions sur la note' }).click();
    await page.getByRole('menuitem', { name: 'Associer à une réunion prévue…' }).click();
    const dlg = page.getByRole('dialog', { name: 'Associer à une réunion prévue' });
    await dlg.getByLabel('Réunion', { exact: true }).selectOption(`m:${planned.id}`);
    await dlg.getByRole('button', { name: 'Associer' }).click();
    await expect.poll(texts).toEqual([`[Chiffres du phare](steno:note/${memo.id})`, 'Budget', 'Devis', 'Équipe']);
    const m = (await invoke('get_meeting', { id: planned.id })).meeting;
    expect(m.status, 'writing notes starts nothing').toBe('planned');
  } finally {
    await page.request.post('/api/invoke/delete_meeting', { data: { id: planned.id } });
    await page.request.post('/api/invoke/delete_memo', { data: { id: memo.id } });
  }
});
