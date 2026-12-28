// The transcript of a meeting on the phone: its speakers are named there, and its sentences corrected,
// put back or removed (#1447).
import { expect, test, type Locator, type Page } from '@playwright/test';
import { call, emit, inSight, longPress, openPhone, sheet, shown } from './phone';

type Said = { id: number; speaker: string; text: string; original_text: string | null; is_echo: boolean };
type Detail = { speakers: { label: string; display_name: string | null }[] };

const said = (page: Page) => call<Said[]>(page, 'get_transcript', { id: 'daily-cygne', includePrivate: false });
const lines = (page: Page) => page.getByRole('region', { name: 'Transcription' }).locator('[data-segment]');
const named = async (page: Page, label: string) =>
  (await call<Detail>(page, 'get_meeting', { id: 'daily-cygne' })).speakers.find((s) => s.label === label)?.display_name ?? null;

async function opened(page: Page) {
  await openPhone(page);
  await shown(page).getByRole('button', { name: /^09:30\s+Daily CYGNE/ }).tap();
  await shown(page).locator('[data-transcript]').tap();
  await lines(page).first().waitFor();
}
/** The first sentence of a speaker who has no name yet. */
async function other(page: Page) {
  const { speakers } = await call<Detail>(page, 'get_meeting', { id: 'daily-cygne' });
  return (await said(page)).find((s) => s.speaker !== 'Moi' && !speakers.find((p) => p.label === s.speaker)?.display_name)!;
}

test('a speaker touched is named for the whole meeting, the names already known offered first', async ({ page }) => {
  await opened(page);
  const first = await other(page);
  const theirs = (await said(page)).filter((s) => s.speaker === first.speaker).map((s) => s.id);
  await page.locator(`[data-segment="${first.id}"] [data-speaker]`).tap();
  const asked = sheet(page);
  await expect(asked.getByRole('heading', { name: 'Nommer l’intervenant' })).toBeVisible();
  // A participant of the meeting, before anything is typed.
  await expect(asked.locator('[data-name]').filter({ hasText: 'Marie' })).toBeVisible();
  await asked.getByRole('textbox').fill('Camille');
  await asked.getByRole('button', { name: 'Enregistrer' }).tap();
  await expect.poll(() => named(page, first.speaker)).toBe('Camille');
  for (const id of theirs) await expect(page.locator(`[data-segment="${id}"] [data-speaker]`)).toHaveText('Camille');
});

test('a name offered is taken with one touch, and an empty one gives the label back', async ({ page }) => {
  await opened(page);
  const first = await other(page);
  const speaker = page.locator(`[data-segment="${first.id}"] [data-speaker]`);
  const before = (await speaker.textContent())!;
  await speaker.tap();
  await sheet(page).locator('[data-name]').filter({ hasText: 'Marie' }).tap();
  await expect(speaker).toHaveText('Marie');
  await speaker.tap();
  await sheet(page).getByRole('textbox').fill('');
  await sheet(page).getByRole('button', { name: 'Enregistrer' }).tap();
  await expect(speaker).toHaveText(before);
  // Nothing of the remembered voices on a phone.
  await speaker.tap();
  await expect(sheet(page)).not.toContainText('voix');
});

test('two voices given the same name are one person among those to choose from', async ({ page }) => {
  await opened(page);
  // An echo is not shown.
  const all = (await said(page)).filter((s) => !s.is_echo);
  const voices = [...new Set(all.map((s) => s.speaker))];
  const [one, two] = voices.filter((l) => l !== 'Moi');
  const chips = page.getByRole('group', { name: 'Intervenants et chapitres' }).locator('.who');
  await expect(chips).toHaveCount(voices.length);
  for (const label of [one, two]) {
    await page.locator(`[data-segment="${all.find((s) => s.speaker === label)!.id}"] [data-speaker]`).tap();
    await sheet(page).getByRole('textbox').fill('Camille');
    await sheet(page).getByRole('button', { name: 'Enregistrer' }).tap();
    await expect.poll(() => named(page, label)).toBe('Camille');
  }
  const camille = chips.filter({ hasText: 'Camille' });
  await expect(camille).toHaveCount(1);
  await expect(chips).toHaveCount(voices.length - 1);
  // One person, one colour.
  const colours = await lines(page).filter({ has: page.locator('[data-speaker]', { hasText: 'Camille' }) }).evaluateAll((all) => all.map((l) => (l as HTMLElement).style.getPropertyValue('--c')));
  expect(new Set(colours).size).toBe(1);
  await camille.tap();
  await expect(camille).toHaveAttribute('aria-pressed', 'true');
  await expect(lines(page)).toHaveCount(all.filter((s) => [one, two].includes(s.speaker)).length);
  await camille.tap();
  await expect(lines(page)).toHaveCount(all.length);
});

test('names of other meetings come as one types, the most recently met first', async ({ page }) => {
  await opened(page);
  const found = await call<{ name: string }[]>(page, 'find_people', { query: 'so' });
  expect(found.length).toBeGreaterThan(0);
  await page.locator(`[data-segment="${(await other(page)).id}"] [data-speaker]`).tap();
  await sheet(page).getByRole('textbox').fill('so');
  await expect(sheet(page).locator('[data-name]')).toHaveText(found.map((p) => p.name));
});

test('a sentence held is corrected, then given its first text back', async ({ page }) => {
  await opened(page);
  const [first] = await said(page);
  const line = page.locator(`[data-segment="${first.id}"]`);
  await longPress(page, line.locator('p'));
  await expect(sheet(page).locator('.rw b')).toHaveText(['Corriger', 'Copier', 'Supprimer la phrase']);
  await sheet(page).getByRole('button', { name: 'Corriger' }).tap();
  await expect(sheet(page).getByRole('textbox')).toHaveValue(first.text);
  await sheet(page).getByRole('textbox').fill('Une phrase reprise au doigt.');
  await sheet(page).getByRole('button', { name: 'Enregistrer' }).tap();
  await expect(line).toContainText('Une phrase reprise au doigt.');
  await expect(line).toContainText('Corrigée');
  await longPress(page, line.locator('p'));
  await sheet(page).getByRole('button', { name: 'Rétablir le texte transcrit' }).tap();
  await expect(line).toContainText(first.text);
  await expect(line).not.toContainText('Corrigée');
});

test('a sentence is removed after a few seconds, and « Annuler » keeps it', async ({ page }) => {
  await opened(page);
  const [first, second] = await said(page);
  const remove = async (id: number) => {
    await longPress(page, page.locator(`[data-segment="${id}"] p`));
    await sheet(page).getByRole('button', { name: 'Supprimer la phrase' }).tap();
    await expect(page.locator(`[data-segment="${id}"]`)).toHaveCount(0);
  };
  await remove(first.id);
  await page.getByRole('button', { name: 'Annuler la suppression' }).tap();
  await expect(page.locator(`[data-segment="${first.id}"]`)).toBeVisible();
  await remove(second.id);
  // Closing the transcript keeps what was asked.
  await sheet(page).getByRole('button', { name: 'Fermer', exact: true }).tap();
  await expect.poll(async () => (await said(page)).map((s) => s.id)).not.toContain(second.id);
  expect((await said(page)).map((s) => s.id)).toContain(first.id);
});

test('the same actions are reached without holding: by a button on each sentence, with the keyboard too', async ({ page }) => {
  await opened(page);
  const [first] = await said(page);
  const more = page.locator(`[data-segment="${first.id}"]`).getByRole('button', { name: /^Actions de la phrase de/ });
  await more.focus();
  await page.keyboard.press('Enter');
  await expect(sheet(page).getByRole('button', { name: 'Corriger' })).toBeVisible();
  await sheet(page).getByRole('button', { name: 'Corriger' }).focus();
  await page.keyboard.press('Enter');
  await sheet(page).getByRole('textbox').fill('Au clavier.');
  await sheet(page).getByRole('button', { name: 'Enregistrer' }).focus();
  await page.keyboard.press('Enter');
  await expect(more).toBeFocused();
  await expect(page.locator(`[data-segment="${first.id}"]`)).toContainText('Au clavier.');
});

for (const motion of ['reduce', 'no-preference'] as const)
  test(`once a sentence is removed, the next one’s button has the focus (motion: ${motion})`, async ({ page }) => {
    await opened(page);
    await page.emulateMedia({ reducedMotion: motion });
    const [first, second] = await said(page);
    await page.locator(`[data-segment="${first.id}"] [data-more]`).focus();
    await page.keyboard.press('Enter');
    await sheet(page).getByRole('button', { name: 'Supprimer la phrase' }).focus();
    await page.keyboard.press('Enter');
    await expect(sheet(page)).toHaveCount(1);
    await expect(page.locator(`[data-segment="${second.id}"] [data-more]`)).toBeFocused();
  });

test('the long press is the sentences’ alone: the search field keeps the system’s own', async ({ page }) => {
  await opened(page);
  await sheet(page).getByRole('button', { name: 'Rechercher dans la transcription' }).tap();
  const prevented = await sheet(page).getByRole('searchbox').evaluate((field) => !field.dispatchEvent(new Event('contextmenu', { bubbles: true, cancelable: true })));
  expect(prevented).toBe(false);
});

test('a speaker filtered on who has no sentence left no longer filters', async ({ page }) => {
  await opened(page);
  const first = await other(page);
  const theirs = (await said(page)).filter((s) => s.speaker === first.speaker);
  for (const s of theirs.slice(1)) await call(page, 'delete_segment', { id: s.id });
  await emit(page, 'steno://transcript', { meeting_id: 'daily-cygne' });
  await expect(lines(page).filter({ hasText: theirs.at(-1)!.text })).toHaveCount(0);
  const speaker = (await page.locator(`[data-segment="${first.id}"] [data-speaker]`).textContent())!;
  await sheet(page).getByRole('button', { name: speaker }).first().tap();
  await expect(lines(page)).toHaveCount(1);
  await page.locator(`[data-segment="${first.id}"] [data-more]`).tap();
  await sheet(page).getByRole('button', { name: 'Supprimer la phrase' }).tap();
  await expect.poll(() => lines(page).count()).toBeGreaterThan(1);
});

test('the example meeting is only read', async ({ page }) => {
  await openPhone(page, { empty: true });
  await shown(page).getByRole('button', { name: /exemple/i }).first().tap();
  await shown(page).locator('[data-transcript]').tap();
  await lines(page).first().waitFor();
  await expect(sheet(page).getByRole('button', { name: /^Actions de la phrase de/ })).toHaveCount(0);
  await expect(sheet(page).locator('[data-speaker]')).toHaveCount(0);
});

// Those above it have their height only once they are drawn: they pushed it away, out of the screen in a large text.
for (const scale of [1, 2])
  test(`in a text at ${scale * 100} %, the sentence looked for is in the middle, and a chapter shows its name`, async ({ page }) => {
    await openPhone(page, { scale });
    await shown(page).getByRole('button', { name: /^09:30\s+Daily CYGNE/ }).tap();
    await shown(page).getByRole('button', { name: 'Voir dans la transcription' }).first().tap();
    const text = page.locator('.in-sheet');
    const from = async (line: Locator, at: 'middle' | 'top') => {
      const [a, b] = [(await line.boundingBox())!, (await text.boundingBox())!];
      return at === 'top' ? a.y - b.y : Math.abs(a.y + a.height / 2 - b.y - b.height / 2);
    };
    await expect.poll(() => from(text.locator('.hit').first(), 'middle')).toBeLessThan(3);
    await sheet(page).getByRole('button', { name: 'Chapitres' }).tap();
    await page.getByRole('dialog', { name: 'Chapitres' }).getByText('Résultats Datadog').tap();
    const name = text.getByRole('heading', { name: 'Résultats Datadog' });
    await expect.poll(() => from(name, 'top')).toBeLessThan(20);
    expect(await from(name, 'top')).toBeGreaterThan(0);
  });

test('closed by the phone while it was out of sight, the app opens the transcript again at what was read', async ({ page }) => {
  await opened(page);
  await lines(page).nth(11).evaluate((el) => el.scrollIntoView({ block: 'center' }));
  const top = async () => (await lines(page).nth(11).boundingBox())!.y;
  const read = await top();
  await inSight(page, false);
  await page.reload();
  // Where it was, give or take a line.
  await expect.poll(async () => Math.abs((await top()) - read)).toBeLessThan(60);
  await expect(page.locator('.hit'), 'nothing was looked for').toHaveCount(0);
  // It was closed when the app was left again: the meeting is found, without it.
  await sheet(page).getByRole('button', { name: 'Fermer' }).tap();
  await expect(sheet(page)).toHaveCount(0);
  await inSight(page, false);
  await page.reload();
  await expect(shown(page)).toHaveAttribute('data-kind', 'meeting');
  await shown(page).locator('[data-transcript]').waitFor();
  await expect(sheet(page)).toHaveCount(0);
});

test('closed by the phone with a transcript open, then started by a widget, the app shows what the widget opens', async ({ page }) => {
  await opened(page);
  await inSight(page, false);
  await page.goto(`${page.url()}&open=new`);
  await expect(shown(page)).toHaveAttribute('data-kind', 'note');
  await expect(shown(page).locator('.cm-content')).toBeVisible();
  await page.clock.runFor(2000);
  await expect(sheet(page)).toHaveCount(0);
  await shown(page).getByRole('button', { name: /^Retour/ }).tap();
  await expect(shown(page)).toHaveAttribute('data-kind', 'meeting');
  await expect(sheet(page)).toHaveCount(0);
});
