// Captures de docs/screenshots : 1440×900 (×2), en clair et en sombre, contre le cœur réel
// (`steno serve`, base neuve, faux CLI `claude`, simulateur audio). `npm run captures`.
import { expect, test, type Locator, type Page } from '@playwright/test';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { go, main, nav, openMeeting, passOnboarding } from '../reel/helpers';

const OUT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../../../docs/screenshots');

/** « Khairan X is available » in the sidebar says nothing of the screen shown. */
const NO_UPDATE = '.side .upd { display: none }';

/** Une seule capture, dans un seul thème, sans déplacer la souris (aperçu au survol). */
async function shotOne(page: Page, name: string, scheme: 'light' | 'dark') {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 10_000 });
  await page.emulateMedia({ colorScheme: scheme });
  await page.waitForTimeout(300);
  await page.screenshot({ path: path.join(OUT, `${name}-${scheme === 'light' ? 'clair' : 'sombre'}.png`), animations: 'disabled', style: NO_UPDATE });
  await page.emulateMedia({ colorScheme: 'light' });
}

async function shot(page: Page, name: string) {
  await expect(page.locator('.toast')).toHaveCount(0, { timeout: 10_000 });
  for (const [scheme, suffix] of [['light', 'clair'], ['dark', 'sombre']] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await page.waitForTimeout(250);
    await page.mouse.move(0, 899);
    await page.screenshot({ path: path.join(OUT, `${name}-${suffix}.png`), animations: 'disabled', style: NO_UPDATE });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

/** Scrolls the meeting document so that its « Compte rendu » heading sits at the top. */
async function scrollToSummary(detail: Locator) {
  await detail.locator('#report-title').evaluate((el) => {
    const doc = el.closest('.doc') as HTMLElement;
    doc.scrollTop += el.getBoundingClientRect().top - doc.getBoundingClientRect().top - 24;
  });
}

test('captures', async ({ page, browser, timezoneId }) => {
  // On remplace les captures produites ici (les images « avant-apres-* », faites à la main, sont conservées).
  fs.mkdirSync(OUT, { recursive: true });
  for (const f of fs.readdirSync(OUT)) if (/-(clair|sombre)\.png$/.test(f) && !f.startsWith('avant-apres-')) fs.rmSync(path.join(OUT, f));

  // Assistant de premier lancement.
  await go(page, '/onboarding');
  await expect(page.locator('ul.perms li').nth(2)).toBeVisible({ timeout: 20_000 });
  await shot(page, 'onboarding');
  await passOnboarding(page);

  // Panneau de la barre de menu : appel Teams détecté, rien n'écoute.
  const ctx = await browser.newContext({ viewport: { width: 360, height: 520 }, deviceScaleFactor: 2, locale: 'fr-FR', timezoneId });
  const tray = await ctx.newPage();
  await go(tray, '/tray');
  await expect(tray.getByText('Appel Teams détecté :')).toBeVisible();
  await tray.waitForTimeout(500);
  await shot(tray, 'tray');
  await ctx.close();

  // En direct pendant l'écoute.
  await nav(page).getByRole('link', { name: 'En direct', exact: true }).click();
  const live = main(page);
  await expect(live.getByText('Appel Teams détecté : Daily CYGNE')).toBeVisible();
  await live.getByRole('button', { name: 'Démarrer l’écoute' }).click();
  const feed = live.getByRole('complementary', { name: 'Demandes à Khairan' });
  await live.getByLabel('Demander à Khairan').fill('Où en est le ticket APP-1234 ?');
  await live.getByRole('button', { name: 'Envoyer' }).click();
  await expect(live.getByLabel('Demander à Khairan')).toHaveValue('');
  await live.getByLabel('Demander à Khairan').fill('Poste ça sur Slack');
  await live.getByRole('button', { name: 'Envoyer' }).click();
  const voice = feed.locator('article.req', { hasText: 'les erreurs Datadog sur ms-booking' });
  await expect(voice.getByText('Terminée', { exact: true })).toBeVisible({ timeout: 90_000 });
  await page.waitForTimeout(1500);
  await shot(page, 'en-direct');

  const tx = live.getByRole('region', { name: 'Transcription en direct' });
  await expect(tx.getByText('Je relancerai le support Brindille cet après-midi.').first()).toBeAttached({ timeout: 90_000 });
  await live.getByRole('button', { name: 'Arrêter l’écoute' }).click();
  await page.getByRole('dialog', { name: 'Réunion terminée' }).getByRole('button', { name: 'Rédiger maintenant' }).click();

  // Compte rendu corrélé.
  await openMeeting(page, /Daily CYGNE/);
  const detail = page.getByRole('region', { name: 'Détail de la réunion' });
  await expect(detail.locator('article.report')).toContainText('verrou de créneau', { timeout: 90_000 });
  await detail.getByRole('button', { name: 'Vérifier avec le code et les outils' }).click();
  await expect(detail.getByLabel('Version du compte rendu')).toContainText('code vérifié', { timeout: 90_000 });
  // The document scrolled to its summary: decisions and actions, each pointing at its sentences.
  await scrollToSummary(detail);
  await page.waitForTimeout(500);
  await shot(page, 'detail-compte-rendu');
  await detail.locator('#report-title').evaluate((el) => { (el.closest('.doc') as HTMLElement).scrollTop = 0; });

  // Collapsed sidebar (⌘\): the icon rail, then expanded again.
  await page.mouse.move(900, 500);
  await page.keyboard.press('ControlOrMeta+Backslash');
  await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
  await page.waitForTimeout(400);
  await shotOne(page, 'sidebar-reduite', 'light');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await expect(page.getByRole('button', { name: 'Replier la barre latérale' })).toBeVisible();

  // Palette de commandes (⌘K).
  await page.locator('body').press('ControlOrMeta+k');
  const palette = page.getByRole('dialog', { name: 'Palette de commandes' });
  await expect(palette.getByRole('group', { name: 'Récemment ouvert' })).toBeVisible();
  await page.waitForTimeout(300);
  await shotOne(page, 'palette-commandes', 'dark');
  await page.keyboard.press('Escape');
  await expect(palette).toBeHidden();

  // Transcript side panel, with the sidebar as a rail to leave the document its width.
  await page.mouse.move(900, 500);
  await page.keyboard.press('ControlOrMeta+Backslash');
  await expect(page.getByRole('button', { name: 'Afficher la barre latérale' })).toBeVisible();
  await detail.getByRole('button', { name: 'Transcription', exact: true }).click();
  await expect(detail.locator('ol.segs li').first()).toBeVisible();
  await detail.getByText('Khairan, cherche les erreurs Datadog sur ms-booking depuis hier.').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await page.waitForTimeout(400);
  await shot(page, 'detail-transcription');
  await page.getByRole('button', { name: 'Afficher la barre latérale' }).click();
  await expect(page.getByRole('button', { name: 'Replier la barre latérale' })).toBeVisible();

  await detail.getByRole('button', { name: 'Fermer la transcription' }).click();
  await detail.locator('#requests-title').evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await expect(detail.locator('article.req').first()).toBeVisible();
  await shot(page, 'detail-demandes');

  // Home « Aujourd’hui »: the meeting above, a few made-up notes and a meeting planned later today.
  const invoke = async (cmd: string, data: Record<string, unknown>) => {
    const r = await page.request.post(`/api/invoke/${cmd}`, { data });
    expect(r.ok(), `${cmd}: ${await r.text()}`).toBe(true);
    return r.json();
  };
  await invoke('create_memo', {
    title: 'Idées pour la v2 du verrou de créneau',
    body: '- Relâcher le verrou dans la compensation de la saga\n- Expiration au bout de 5 minutes\n- En reparler avec Marie au prochain daily',
  });
  await invoke('create_memo', {
    title: 'Préparer la revue de sprint',
    body: 'Démo du nouvel écran de réservation, chiffres de la semaine, points bloquants côté ms-booking.',
  });
  await invoke('create_memo', { body: 'Réserver la salle Pléiade pour l’atelier de jeudi avec l’équipe flotte.' });
  const later = new Date(Date.now() + 90 * 60_000);
  later.setMinutes(later.getMinutes() < 30 ? 30 : 60, 0, 0);
  if (later.toDateString() === new Date().toDateString()) {
    await invoke('plan_meeting', { title: 'Revue de sprint CYGNE', scheduledAt: later.toISOString() });
  }
  await nav(page).getByRole('link', { name: 'Aujourd’hui', exact: true }).click();
  const today = main(page);
  await expect(today.getByRole('heading', { name: 'Aujourd’hui', exact: true })).toBeVisible();
  await expect(today.getByRole('list', { name: 'La journée' }).getByText('Daily CYGNE')).toBeVisible();
  await expect(today.locator('li.nt')).toHaveCount(3);
  await expect(today.locator('li.act')).toHaveCount(2);
  await page.waitForTimeout(400);
  await shot(page, 'aujourdhui');

  // Search has no sidebar link any more (⌘K and the search field lead to it).
  await page.evaluate(() => { location.hash = '#/search'; });
  await page.getByLabel('Rechercher dans toutes les réunions').fill('Brindille');
  await expect(main(page).locator('mark').first()).toBeVisible();
  await page.getByLabel('Rechercher dans toutes les réunions').blur();
  await shot(page, 'recherche');

  await nav(page).getByRole('link', { name: 'Décisions & actions', exact: true }).click();
  await page.getByLabel('Statut').selectOption('all');
  await expect(page.getByLabel(/^Fait\s: /).first()).toBeVisible();
  await page.getByLabel(/^Fait\s: .*Confluence/).check();
  await page.waitForTimeout(400);
  await shot(page, 'actions');

  await go(page, '/settings?section=voice');
  // "Khairan" yields no rejected variant: wait for the generation answer instead.
  const generated = page.waitForResponse((r) => r.url().includes('/api/invoke/generate_variants'));
  await page.locator('[data-advanced] > summary').click();
  await page.getByRole('button', { name: 'Générer les variantes' }).click();
  await generated;
  await page.waitForTimeout(300);
  await page.locator('#wake').blur();
  await page.locator('#wake').evaluate((el) => el.scrollIntoView({ block: 'center' }));
  await shot(page, 'reglages-voix');

  // Réglages → Audio & transcription : carte « Micro » (périphériques du simulateur), puis
  // « Apps de visio » (liste par défaut du cœur).
  await go(page, '/settings?section=audio');
  await page.reload();
  const mic = page.getByRole('radiogroup', { name: 'Micro' });
  await expect(mic.getByText('Micro par défaut du système (Micro du MacBook Pro)')).toBeVisible();
  await mic.getByText('AirPods Pro', { exact: true }).click();
  await expect(page.locator('[data-save-status]')).toHaveText('');
  await page.waitForTimeout(300);
  await shot(page, 'reglages-audio');

  await expect(page.getByRole('heading', { name: 'Apps de visio' })).toBeVisible();
  await expect(page.getByText(/capte tout le son du navigateur/)).toBeVisible();
  await page.getByRole('heading', { name: 'Apps de visio' }).evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await page.waitForTimeout(300);
  await shot(page, 'reglages-apps');

  // Réglages → Agent IA : carte « Modèles et réflexion » (agents et modèles du cœur, faux CLI).
  const cur = await (await page.request.post('/api/invoke/get_settings', { data: {} })).json();
  cur.agent.tiers = {
    search: { agent: 'grok', model: 'grok-4.7', effort: 'medium' },
    summary: { agent: 'claude-code', model: 'opus', effort: 'high' },
    quick: { agent: '', model: '', effort: '' },
  };
  expect((await page.request.post('/api/invoke/save_settings', { data: { settings: cur } })).ok()).toBe(true);
  await go(page, '/settings?section=agent');
  await page.reload();
  const tiers = page.getByRole('group', { name: 'Modèles et réflexion' });
  const search = tiers.getByRole('group', { name: 'Recherches et vérification du code' });
  await expect(search.getByLabel('Modèle', { exact: true })).toHaveValue('grok-4.7');
  await expect(tiers.getByRole('group', { name: 'Compte rendu' }).getByLabel('Réflexion')).toHaveValue('high');
  await page.getByRole('heading', { name: 'Modèles et réflexion' }).evaluate((el) => el.scrollIntoView({ block: 'start' }));
  await page.locator('.sbody').evaluate((el) => el.scrollBy(0, -120));
  await page.waitForTimeout(400);
  await shot(page, 'reglages-agent');

  // Panneau de la barre de menu avec un appel Slack détecté (faux backend : même interface, sans `?backend=http`).
  const ctx2 = await browser.newContext({ viewport: { width: 360, height: 520 }, deviceScaleFactor: 2, locale: 'fr-FR', timezoneId });
  const tray2 = await ctx2.newPage();
  await tray2.goto('/#/tray');
  await expect(tray2.getByText('Appel Teams détecté :')).toBeVisible();
  await tray2.evaluate(() => (window as unknown as { __stenoMock: { call(a: string, t: string): boolean } }).__stenoMock.call('slack', 'Huddle dans #equipe-flotte'));
  await expect(tray2.getByText('Appel Slack détecté : Huddle dans #equipe-flotte')).toBeVisible();
  await tray2.waitForTimeout(500);
  await shot(tray2, 'tray-slack');
  await ctx2.close();

  // Project page, Actions tab, after the agent checked them (fake backend: the made-up CYGNE
  // project with its checks and evidence; used on the website).
  const ctx3 = await browser.newContext({ viewport: { width: 1440, height: 900 }, deviceScaleFactor: 2, locale: 'fr-FR', timezoneId });
  const proj = await ctx3.newPage();
  await proj.goto('/#/projects/1?tab=actions');
  const detail3 = proj.getByRole('region', { name: 'Détail du projet' });
  await detail3.getByRole('button', { name: 'Vérifier avec l’agent' }).click();
  await expect(detail3.getByRole('group', { name: 'Vérification de l’agent' })).toHaveCount(2);
  await shot(proj, 'projet-actions');
  await ctx3.close();

  // English interface, light only, for README.md (docs/screenshots/en/): the same made-up data,
  // with the action ticked for « actions » open again.
  for (const a of await invoke('list_actions', { filter: { status: 'done' } })) {
    await invoke('set_action_status', { id: a.id, status: 'open' });
  }
  const settings = await (await page.request.post('/api/invoke/get_settings', { data: {} })).json();
  settings.profile = { ...(settings.profile ?? {}), language: 'en' };
  expect((await page.request.post('/api/invoke/save_settings', { data: { settings } })).ok()).toBe(true);
  fs.mkdirSync(path.join(OUT, 'en'), { recursive: true });
  const shotEn = async (name: string) => {
    await expect(page.locator('.toast')).toHaveCount(0, { timeout: 10_000 });
    await page.emulateMedia({ colorScheme: 'light' });
    await page.waitForTimeout(300);
    await page.mouse.move(0, 899);
    await page.screenshot({ path: path.join(OUT, 'en', `${name}-light.png`), animations: 'disabled', style: NO_UPDATE });
  };
  await go(page, '/today');
  await page.reload();
  const todayEn = main(page);
  await expect(todayEn.getByRole('heading', { name: 'Today', exact: true })).toBeVisible();
  await expect(todayEn.locator('li.nt')).toHaveCount(3);
  await page.waitForTimeout(400);
  await shotEn('today');

  await todayEn.getByRole('list', { name: 'The day' }).getByRole('link', { name: /Daily CYGNE/ }).click();
  const detailEn = page.getByRole('region', { name: 'Meeting details' });
  await expect(detailEn.locator('#report-title')).toBeVisible();
  await scrollToSummary(detailEn);
  await page.waitForTimeout(400);
  await shotEn('meeting-summary');
});
