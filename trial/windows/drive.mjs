// Uses the installed app as someone does, on a Windows desktop: its pages through the debugging port of WebView2,
// its windows, shortcuts and icon through the desktop (desk.ps1). Every step is told and pictured; none stops the rest.
import { chromium } from 'playwright-core';
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import readline from 'node:readline';

const [scripts, programs, out, voices] = process.argv.slice(2);
const app = path.join(programs, 'khairan-app.exe');
const pictures = path.join(out, 'pictures');
fs.mkdirSync(pictures, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const results = [];
const only = (process.env.STEPS ?? '').split(',').filter(Boolean);

const desk = spawn('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(scripts, 'desk.ps1'), '-Out', pictures], { stdio: ['pipe', 'pipe', 'inherit'] });
const waiting = [];
let lines = [];
readline.createInterface({ input: desk.stdout }).on('line', (l) => {
  if (l !== '.') return void lines.push(l);
  waiting.shift()?.(lines);
  lines = [];
});
const answer = () => new Promise((r) => waiting.push(r));
await answer();
async function hand(command) {
  const said = answer();
  desk.stdin.write(command + '\n');
  const got = await said;
  const error = got.find((l) => l.startsWith('ERROR'));
  if (error) throw new Error(error);
  return got;
}
const windows = async () => (await hand('windows')).map((l) => { const [front, program, cls, title, rect] = l.split('|'); return { front: !!front, program, cls, title, rect }; });
const ours = async () => (await windows()).filter((w) => w.program === 'khairan-app' && w.cls === 'Tauri Window');
async function until(what, f, ms = 15000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try { const v = await f(); if (v) return v; last = v; } catch (e) { last = e; }
    await sleep(200);
  }
  throw new Error(`${what} (${last instanceof Error ? last.message.split('\n')[0] : JSON.stringify(last)})`);
}
let n = 0;
async function step(name, f) {
  const id = String(++n).padStart(2, '0') + '-' + name.toLowerCase().replace(/[^a-z0-9]+/g, '-').slice(0, 50);
  if (only.length ? !only.some((o) => name.toLowerCase().includes(o)) : /^(More|Later): /.test(name)) return;
  await desktopFree().catch((e) => console.log(`      ${e.message}`));
  const t = Date.now();
  let verdict = 'PASS';
  let detail = '';
  try { detail = (await f(id)) ?? ''; } catch (e) { verdict = 'FAIL'; detail = String(e?.message ?? e).split('\n').slice(0, 6).join(' | '); }
  results.push({ name, verdict, detail });
  console.log(`${verdict}  ${name}  (${((Date.now() - t) / 1000).toFixed(1)} s)  ${typeof detail === 'string' ? detail : JSON.stringify(detail)}`);
  await hand(`picture ${id}`).catch((e) => console.log(`      no picture: ${e.message}`));
  if (verdict === 'PASS' || !page) return;
  try {
    await mainPage();
    await invoke('live_state');
  } catch (e) {
    console.log(`      the app no longer answers (${String(e.message).split('\n')[0]}): started again`);
    await startAgain().catch((x) => console.log(`      ${x.message}`));
    await mainPage().catch((x) => console.log(`      ${x.message}`));
  }
}
const must = (ok, why) => { if (!ok) throw new Error(why); };
const launch = (...args) => spawn(app, args, { detached: true, stdio: 'ignore' }).unref();

let browser;
const pages = () => (browser?.contexts() ?? []).flatMap((c) => c.pages());
/** WebView2 ends with the app's last window, and starts again with the next one. */
async function connected() {
  if (!browser?.isConnected()) browser = await chromium.connectOverCDP('http://127.0.0.1:9222', { timeout: 4000 });
}
function pageAt(what, match, ms) {
  let since = Date.now();
  return until(`no page: ${what}`, async () => {
    await connected();
    const found = pages().find((p) => match(p.url()));
    // A window made again in a browser that did not end is not always told to a connection already open.
    if (!found && Date.now() - since > 3000) { await browser.close().catch(() => {}); browser = undefined; since = Date.now(); }
    return found;
  }, ms);
}
const isMain = (u) => /index\.html/.test(u) ? !/#\/tray/.test(u) : /localhost\/?(#(?!\/tray).*)?$/.test(u);
let page;
const within = (what, promise, ms = 15000) => Promise.race([promise, sleep(ms).then(() => { throw new Error(`${what}: no answer in ${ms / 1000} s`); })]);
const invokeIn = (p, cmd, args = {}) => within(cmd, p.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]));
const invoke = (cmd, args) => invokeIn(page, cmd, args);
/** What a pixel of the interface measures on the screen; the windows are known by their size in the interface's pixels. */
let scale = 1;
const sized = (o) => o.rect.split(/[x ]/).slice(0, 2).map((v) => Number(v) / scale);
const mainShown = async () => (await ours()).find((o) => o.title === 'Khairan' && sized(o)[0] > 700);
const captureShown = async () => (await ours()).find((o) => { const [w, h] = sized(o); return w >= 425 && w < 470 && h >= 305 && h < 350; });
const panelShown = async () => (await ours()).find((o) => { const [w] = sized(o); return w >= 345 && w < 400; });
/** The quick panel, opened by a second launch as a shortcut of the desktop does: on the screen, and staying there. */
async function openPanel(id) {
  launch('--note');
  const panel = await pageAt('quick panel', (u) => /#\/tray/.test(u), 20000);
  await until('the panel is not on the screen', panelShown, 5000).catch(async (e) => { await hand(`picture ${id}-missing`); throw e; });
  await sleep(1200);
  must(await panelShown(), 'the panel went away by itself');
  return panel;
}
/** The main window's page, found again: the app destroys a window left hidden. */
async function mainPage() {
  page = await pageAt('main window', isMain, 20000);
  await page.waitForLoadState('domcontentloaded', { timeout: 20000 });
  await until('the page is not ready', () => within('the page', page.evaluate(() => !!document.querySelector('nav, main')), 5000), 20000);
}
async function destroyed() {
  await hand('close Khairan');
  await until('still shown', async () => !(await mainShown()), 6000);
  await until('its page is still there', () => !pages().some((p) => isMain(p.url())), 400000);
}
const exec = (file, args) => new Promise((r) => spawn(file, args, { stdio: 'ignore' }).on('close', r));
async function startAgain(...args) {
  await exec('taskkill', ['/F', '/T', '/IM', 'khairan-app.exe']);
  await sleep(1500);
  launch(...args);
  await browser?.close().catch(() => {});
  await sleep(4000);
  browser = await until('no debugging port', () => chromium.connectOverCDP('http://127.0.0.1:9222'), 40000);
}
/** The Start menu, which Windows 11 opens by itself on a new machine, takes the keyboard from everything. */
async function desktopFree() {
  for (let i = 0; i < 3; i++) {
    const front = (await windows()).find((w) => w.front);
    if (front && !/StartMenu|SearchHost|SearchApp|ShellExperience|LockApp/i.test(front.program)) return;
    if (!front && i > 0) return;
    await hand('keys esc');
    await sleep(700);
  }
}
/** The main window in front, by a click on its title bar where nothing is pressed: what is asked next comes in front too. */
async function toFront() {
  const main = await until('no main window', mainShown, 5000);
  const [, , , x, y] = main.rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  await hand(`click ${Math.round(x + 260 * scale)},${Math.round(y + 14 * scale)}`);
  await sleep(400);
  const front = (await windows()).find((w) => w.front);
  must(front?.program === 'khairan-app', `in front: ${front?.program} ${front?.title}`);
}
const button = (p, name) => p.getByRole('button', { name, exact: true });
const go = async (route) => { await page.evaluate((r) => { location.hash = '#' + r; }, route); await sleep(700); };

await step('Connect to the app', async () => {
  browser = await until('no debugging port', () => chromium.connectOverCDP('http://127.0.0.1:9222'), 40000);
  page = await pageAt('main window', isMain);
  page.on('pageerror', (e) => console.log(`      page error: ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error') console.log(`      console: ${m.text().slice(0, 200)}`); });
  scale = await page.evaluate(() => devicePixelRatio);
  return `${page.url()}, a screen at ${Math.round(scale * 100)} %`;
});

await step('The main window fits the screen', async () => {
  const [x, y, w, h] = (await hand('workarea'))[0].split(',').map(Number);
  const main = (await ours()).find((o) => o.title === 'Khairan');
  must(main, 'no main window');
  const [, ww, wh, wx, wy] = main.rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  // Windows counts an invisible border in a window's size, but at its top.
  const border = 8 * scale + 2;
  must(wy + wh <= y + h + border && wy >= y - border && wx >= x - border && wx + ww <= x + w + border, `window ${main.rect}, work area ${w}x${h} at ${x},${y}`);
  return `window ${main.rect}, work area ${w}x${h}`;
});

await step('Wizard: microphone and sound', async (id) => {
  await page.getByRole('heading', { level: 1 }).waitFor();
  const next = button(page, 'Next');
  const box = await next.boundingBox();
  const inner = await page.evaluate(() => innerHeight);
  must(box && box.y + box.height <= inner, `the button is at ${JSON.stringify(box)} of ${inner}`);
  await next.click();
  return `${await page.evaluate(() => `${innerWidth}x${innerHeight} at ${devicePixelRatio}`)}`;
});

await step('Wizard: the agent is found and answers', async () => {
  await page.getByRole('heading', { level: 1, name: 'AI agent' }).waitFor();
  await button(page, 'Test agent').waitFor({ timeout: 40000 });
  await button(page, 'Test agent').click();
  const said = page.locator('.res');
  await until('no result', async () => (await said.innerText()).trim(), 60000);
  const text = (await said.innerText()).trim();
  must(await page.locator('.res.okc').count(), text);
  await button(page, 'Next').click();
  return text;
});

await step('Wizard: wake word, then the app', async () => {
  await page.getByRole('heading', { level: 1, name: 'Wake word' }).waitFor();
  await button(page, 'Done').click();
  await until('still in the wizard', () => /#\/today/.test(page.url()), 20000);
  await sleep(1500);
  return page.url();
});

await step('A question from the quick panel', async (id) => {
  const panel = await openPanel(id);
  const w = await panelShown();
  await hand(`picture ${id}-shown`);
  const front = (await windows()).find((x) => x.front);
  // As someone does: a click in the field, then the keyboard.
  const field = await panel.getByRole('textbox').first().boundingBox();
  const [, , , px, py] = w.rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  await hand(`click ${Math.round(px + (field.x + field.width / 2) * scale)},${Math.round(py + (field.y + field.height / 2) * scale)}`);
  await sleep(300);
  const focused = await panel.evaluate(() => `${document.hasFocus()} ${document.activeElement?.tagName}`);
  await hand('type Que dit historique du verrou ?');
  await sleep(400);
  const typed = await panel.getByRole('textbox').first().inputValue();
  if (typed) await hand('keys enter');
  else { await panel.getByRole('textbox').first().fill('Que dit historique du verrou ?'); await panel.getByRole('textbox').first().press('Enter'); }
  await until('no answer', async () => (await invoke('recent_requests', { limit: 1 }))[0]?.status === 'done', 60000);
  await sleep(700);
  await hand(`picture ${id}-answered`);
  await panel.screenshot({ path: path.join(pictures, `${id}-page.png`) }).catch(() => {});
  must(typed === 'Que dit historique du verrou ?', `typed on the keyboard: « ${typed} », focus: ${focused}, in front: ${front?.program} ${front?.rect}`);
  return `panel ${w.rect}, typed on the keyboard, answered`;
});

await step('The quick panel goes away with a click elsewhere', async (id) => {
  if (!(await panelShown())) await openPanel(id);
  const [, , , x, y] = (await mainShown()).rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  // On the title bar of the main window, where nothing is pressed.
  await hand(`click ${Math.round(x + 260 * scale)},${Math.round(y + 14 * scale)}`);
  await until('still shown', async () => !(await panelShown()), 3000);
  must((await windows()).find((w) => w.front)?.title === 'Khairan', 'the main window is not in front');
});

await step('Quick capture, typed on the keyboard', async (id) => {
  const before = (await invoke('list_memos', {})).length;
  launch('--capture');
  const capture = await pageAt('quick capture', (u) => /capture\.html/.test(u), 20000);
  await until('not shown', captureShown, 10000);
  await sleep(600);
  const front = (await windows()).find((w) => w.front);
  await hand('type Made-up note typed on Windows: éà €');
  await sleep(400);
  const typed = await capture.locator('textarea').inputValue();
  await capture.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  await hand('keys ctrl+enter');
  await until('not saved', async () => (await invoke('list_memos', {})).length > before, 8000);
  await until('still shown', async () => !(await captureShown()), 5000);
  must(typed === 'Made-up note typed on Windows: éà €', `typed: « ${typed} », in front: ${front?.program} ${front?.title}`);
  return `typed: ${typed}`;
});

await step('Quick capture with its shortcut', async () => {
  await hand('keys ctrl+alt+c');
  await until('not shown', captureShown, 6000);
  await sleep(500);
  await hand('keys esc');
  await until('still shown', async () => !(await captureShown()), 5000);
  // The same keys open it, then close it.
  await hand('keys ctrl+alt+c');
  await until('not shown again', captureShown, 6000);
  await sleep(700);
  await hand('keys ctrl+alt+c');
  await until('the shortcut does not close it', async () => !(await captureShown()), 5000);
});

await step('Close the window, open the app again', async () => {
  await hand('close Khairan');
  await until('still shown', async () => !(await ours()).some((o) => o.title === 'Khairan'), 6000);
  launch();
  await until('not shown again', async () => (await ours()).some((o) => o.title === 'Khairan' && o.front), 10000);
});

await step('Opened again long after it was closed', async () => {
  await destroyed();
  launch();
  await until('not shown again', mainShown, 15000);
  await mainPage();
  must((await invoke('live_state')).state, 'no answer');
});

await step('From the quick panel to the main window, closed long ago', async () => {
  await destroyed();
  const panel = await openPanel('panel-main');
  await invokeIn(panel, 'open_main', { route: '/meetings' });
  await until('not shown again', mainShown, 15000);
  await mainPage();
  must((await invoke('live_state')).state, 'no answer');
});

await step('From the quick panel to a new note', async () => {
  await until('the capture page is still there', () => !pages().some((p) => /capture\.html/.test(p.url())), 400000);
  const panel = await openPanel('panel-note');
  await invokeIn(panel, 'capture_window', { action: 'open' });
  await until('not shown', captureShown, 15000);
  must((await invoke('live_state')).state, 'no answer');
  await sleep(500);
  await hand('keys esc');
});

await step('The icon and its menu', async (id) => {
  const said = await hand('tray left');
  await sleep(1200);
  await hand(`picture ${id}-menu`);
  const menu = (await hand('windows')).find((w) => /\|khairan-app\|#32768\|/.test(w));
  await hand('keys esc');
  await sleep(300);
  await hand('keys esc');
  if (!menu) throw new Error(`no menu: ${said.join(' ')}`);
  return `${said.join(' ')}, its menu ${menu.split('|').at(-1)}`;
});

// Only when asked: each click opens the menu, not only the first one.
if (only.includes('again:')) await step('Again: the icon clicked several times', async (id) => {
  const told = [];
  for (let i = 0; i < 6; i++) {
    console.log(`      --- click ${i + 1}`);
    for (const l of await hand('icons')) console.log(`      ${l}`);
    const said = await hand(`tray ${i % 2 ? 'right' : 'left'}`);
    await sleep(1200);
    await hand(`picture ${id}-${i + 1}`);
    const shown = await hand('windows');
    const menu = shown.find((w) => /\|khairan-app\|#32768\|/.test(w));
    console.log(`      ${said.join(' ')} -> ${menu ?? 'no menu'}`);
    for (const l of shown) console.log(`        ${l}`);
    told.push(menu ? 'menu' : 'NO MENU');
    await hand('keys esc');
    await sleep(300);
    // Every other time, the place behind the chevron is closed too.
    if (i % 4 < 2) await hand('keys esc');
    await sleep(900);
  }
  if (told.includes('NO MENU')) throw new Error(told.join(', '));
  return told.join(', ');
});

await step('A note dragged into a folder', async (id) => {
  await invoke('create_memo_folder', { name: 'Dossier essai' });
  const memo = await invoke('create_memo', { title: 'Note to drag', body: 'Made-up.' });
  await go('/notes');
  // The row of the list: the sidebar links to the same note under « Recent ».
  const row = page.locator(`a[href="#/notes/${memo.id}"]:not(.subitem)`).first();
  const folder = page.getByRole('treeitem', { name: /Dossier essai/ });
  const parent = page.getByRole('treeitem', { name: /No project|Sans projet/ }).first();
  await row.waitFor(); await parent.waitFor();
  if ((await parent.getAttribute('aria-expanded')) === 'false') { await parent.focus(); await page.keyboard.press('ArrowRight'); }
  await folder.waitFor({ timeout: 8000 });
  await sleep(400);
  const [, ww, wh, wx, wy] = (await mainShown()).rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  const inner = await page.evaluate(() => ({ h: innerHeight, w: innerWidth, r: devicePixelRatio }));
  const at = async (l) => { const b = await l.boundingBox(); return `${Math.round(wx + (ww - inner.w * inner.r) / 2 + (b.x + b.width / 2) * inner.r)},${Math.round(wy + wh - 8 * inner.r - inner.h * inner.r + (b.y + b.height / 2) * inner.r)}`; };
  await page.evaluate(() => { window.__drag = []; for (const k of ['pointerdown', 'dragstart', 'dragover', 'drop', 'dragend', 'pointercancel', 'pointerup']) document.addEventListener(k, () => { if (window.__drag.at(-1) !== k) window.__drag.push(k); }, true); });
  await hand(`drag ${await at(row)} ${await at(folder)}`);
  await sleep(800);
  const seen = await page.evaluate(() => window.__drag.join(' '));
  const now = (await invoke('list_memos', {})).find((m) => m.id === memo.id);
  must(now?.folder_id != null, `still outside; the page saw: ${seen}`);
  return seen;
});

await step('A file someone sent, double-clicked', async (id) => {
  must(process.env.SENT, 'no file');
  spawn('explorer.exe', [process.env.SENT], { stdio: 'ignore' });
  await until('not shown', mainShown, 20000);
  await mainPage();
  const asked = page.getByRole('dialog').first();
  await asked.waitFor({ timeout: 20000 });
  const text = (await asked.innerText()).replace(/\s+/g, ' ').slice(0, 160);
  await hand(`picture ${id}-asked`);
  await page.keyboard.press('Escape');
  return text;
});

await step('Settings, every section, in French', async () => {
  const s = await invoke('get_settings');
  s.profile.language = 'fr';
  await invoke('save_settings', { settings: s });
  await sleep(1200);
  const found = [];
  for (const id of ['agent', 'repos', 'connectors', 'correlation', 'reports', 'voice', 'audio', 'permissions', 'privacy', 'updates', 'profile', 'import', 'notes-sync', 'help']) {
    await go('/settings?section=' + id);
    await page.screenshot({ path: path.join(pictures, `settings-${id}.png`) });
    const text = await page.locator('main').first().innerText();
    fs.writeFileSync(path.join(out, `settings-${id}.txt`), text);
    for (const m of text.matchAll(/.{0,50}(macOS|\bMac\b|barre de menus|barre des menus|Finder|Dock|encoche|⌘|⌥|⌃|bundle|Apple).{0,50}/g)) found.push(`${id}: ${m[0].replace(/\s+/g, ' ')}`);
  }
  return found.length ? `Mac words: ${JSON.stringify(found)}` : 'no Mac word';
});

await step('Every page, in French', async () => {
  for (const id of ['today', 'notes', 'meetings', 'projects', 'actions', 'live', 'search']) {
    await go('/' + id);
    await page.screenshot({ path: path.join(pictures, `page-${id}.png`) });
  }
});

await step('Diagnosis', async () => {
  const items = await invoke('doctor');
  for (const i of items) console.log(`      ${i.status}\t${i.name}: ${i.detail ?? i.message ?? ''}${i.fix ? ' -> ' + i.fix : ''}`);
  return `${items.length} rows`;
});

await step('A call is seen', async () => {
  must(voices, 'no voices');
  spawn(path.join(voices, 'ms-teams.exe'), [path.join(voices, 'them.wav'), '3', '25', path.join(out, 'teams.log')], { detached: true, stdio: 'ignore' }).unref();
  const st = await until('no call', async () => { const s = await invoke('live_state'); return s.call?.active && s; }, 20000);
  return JSON.stringify(st.call);
});

await step('Listening is transcribed', async (id) => {
  await go('/live');
  await button(page, 'Démarrer l’écoute').first().click();
  const t = Date.now();
  await until('not listening', async () => (await invoke('live_state')).state === 'listening', 60000);
  const started = ((Date.now() - t) / 1000).toFixed(1);
  const id2 = (await invoke('live_state')).meeting.id;
  await until('nothing transcribed', async () => (await invoke('get_transcript', { id: id2, includePrivate: true })).length > 0, 120000);
  await hand(`picture ${id}-live`);
  await sleep(35000);
  const segs = await invoke('get_transcript', { id: id2, includePrivate: true });
  for (const s of segs) console.log(`      ${s.channel ?? s.speaker}\t${s.t0 ?? ''}\t${s.text}`);
  must(/^Good morning/.test(segs[0].text), `the first words are lost: ${segs[0].text}`);
  await page.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  return `listening after ${started} s, ${segs.length} sentences, state ${JSON.stringify((await invoke('live_state')).sidecar)}`;
});

await step('A notification, clicked, opens its page', async (id) => {
  const hide = async () => {
    await go('/notes');
    await hand('close Khairan');
    await until('still shown', async () => !(await mainShown()), 6000);
  };
  // The moment marked with its shortcut, Khairan out of sight: what Windows keeps of it, and where it shows it.
  const marked = async () => {
    await hand('keys ctrl+alt+m');
    const kept = await until('no notification in the list of Windows', async () => (await hand('toasts')).find((l) => /Moment marqué/.test(l)), 8000);
    return [kept.trim(), await until('no banner', () => hand('toast'), 4000).then((l) => l[0], () => '')];
  };
  await hide();
  let [kept, place] = await marked();
  if (!place) {
    // A new Windows 11 starts with « Do not disturb »: its button has the keyboard when the notification centre opens.
    await hand('keys win+n');
    await sleep(1800);
    await hand('keys space');
    await sleep(800);
    await hand(`picture ${id}-do-not-disturb`);
    await hand('keys esc');
    await sleep(1000);
    [kept, place] = await marked();
  }
  await hand(`picture ${id}-shown`);
  let banner = 'no banner: Windows shows none on this machine';
  if (place) {
    await hand('toast click');
    await until('the click opens nothing', mainShown, 10000);
    await mainPage();
    await until('not on its page', () => /#\/live/.test(page.url()), 5000);
    banner = `${place}, opened by the click`;
    await hide();
    await hand('keys ctrl+alt+m');
  }
  // Later, from the notification centre: told, whatever it does.
  await sleep(9000);
  let centre;
  try {
    centre = (await hand('toast-list Moment marqué'))[0];
    centre += await until('', mainShown, 6000).then(() => ' -> opens Khairan', () => ' -> opens nothing');
  } catch (e) { centre = e.message; }
  await hand(`picture ${id}-centre`);
  if (await mainShown()) { await mainPage(); centre += ` at ${page.url().split('#')[1]}`; }
  else { await hand('keys esc'); launch(); await until('not shown', mainShown, 15000); await mainPage(); }
  await go('/live');
  return `${kept} | ${banner} | ${centre}`;
});

let listened;
await step('Stopped, then the summary', async (id) => {
  const meeting = listened = (await invoke('live_state')).meeting.id;
  await button(page, 'Arrêter l’écoute').first().click();
  const ended = page.getByRole('dialog', { name: 'Réunion terminée' });
  await ended.waitFor({ timeout: 60000 });
  await hand(`picture ${id}-ended`);
  await ended.getByRole('button', { name: 'Rédiger maintenant' }).click();
  const detail = await until('no summary', async () => { const d = await invoke('get_meeting', { id: meeting }); return d.report && d; }, 120000);
  await go('/meetings/' + meeting);
  await sleep(1500);
  await page.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  return `summary of ${detail.report.markdown?.length} characters`;
});

await step('The summary saved as a Word file', async (id) => {
  const file = path.join(process.env.USERPROFILE, 'Documents', 'Compte rendu d’essai.docx');
  fs.rmSync(file, { force: true });
  await toFront();
  const saved = within('save_export', page.evaluate((m) => window.__TAURI_INTERNALS__.invoke('save_export', { id: m, format: 'docx' }), listened), 60000);
  saved.catch(() => {});
  const box = await until('no window to choose the file', async () => (await windows()).find((w) => w.program === 'khairan-app' && w.cls === '#32770'), 15000);
  await sleep(1500);
  await hand(`picture ${id}-asked`);
  await hand('keys ctrl+a');
  await hand(`type ${file}`);
  await hand('keys enter');
  const at = await saved;
  must(fs.existsSync(file) && fs.statSync(file).size > 2000, `not written: ${at}`);
  return `« ${box.title} » ${box.rect}, ${fs.statSync(file).size} bytes in ${at}`;
});

await step('Printed', async (id) => {
  await toFront();
  await page.evaluate(() => { setTimeout(() => window.__TAURI_INTERNALS__.invoke('print_window'), 0); });
  await sleep(6000);
  await hand(`picture ${id}-asked`);
  const shown = (await windows()).filter((w) => w.program !== 'explorer').map((w) => `${w.program} [${w.cls}] ${w.title}`);
  await hand('keys esc');
  await sleep(1500);
  must((await invoke('live_state')).state, 'no answer');
  return shown.join(', ');
});

await step('Other devices: what Windows asks', async (id) => {
  const said = async (file, args) => { let t = ''; const p = spawn(file, args); p.stdout.on('data', (d) => { t += d; }); await new Promise((r) => p.on('close', r)); return t; };
  const firewall = (await said('netsh', ['advfirewall', 'show', 'allprofiles', 'state'])).match(/\b(ON|OFF)\b/g)?.join(' ');
  const name = (w) => `${w.program} [${w.cls}] ${w.title}`;
  const before = (await windows()).map(name);
  const status = await invoke('device_sync_set_direct', { on: true });
  await sleep(6000);
  await hand(`picture ${id}-asked`);
  const asked = (await windows()).map(name).filter((w) => !before.includes(w));
  must((await invoke('live_state')).state, 'no answer');
  const rules = (await said('netsh', ['advfirewall', 'firewall', 'show', 'rule', 'name=all'])).split(/\r?\n\r?\n/).filter((r) => /khairan/i.test(r)).map((r) => r.replace(/\s+/g, ' ').slice(0, 200));
  if (asked.length) await hand('keys esc');
  await invoke('device_sync_set_direct', { on: false });
  return `firewall: ${firewall}; asked: ${asked.join(', ') || 'nothing'}; rules: ${rules.join(' || ') || 'none'}; ${JSON.stringify(status).slice(0, 300)}`;
});

await step('A summary by the local AI', async (id) => {
  const { machine, models } = await invoke('local_model_status');
  const model = models.find((m) => m.id === 'ministral-3-3b');
  if (!machine.cpu_supported) return `this processor cannot run it: ${model.verdict}`;
  must(listened, 'no meeting to sum up');
  let t = Date.now();
  await invoke('download_local_model', { id: model.id });
  let status;
  await until('not downloaded', async () => { status = await invoke('local_model_status'); return status.models.find((m) => m.id === model.id).installed || status.download?.state === 'failed'; }, 300000);
  must(status.download?.state !== 'failed', `download: ${status.download?.error}`);
  const downloaded = ((Date.now() - t) / 1000).toFixed(0);
  const settings = await invoke('get_settings');
  settings.agent.local_model = model.id;
  settings.agent.tiers.summary = { agent: 'local', model: '', effort: '' };
  await invoke('save_settings', { settings });
  const before = (await invoke('get_meeting', { id: listened })).report;
  t = Date.now();
  await invoke('regenerate_report', { id: listened });
  const log = path.join(process.env.LOCALAPPDATA, 'Khairan', 'logs', 'khairan.log');
  const failures = () => fs.readFileSync(log, 'utf8').split('\n').filter((l) => /\(report\) en échec/.test(l));
  const known = failures().length;
  let refused;
  const report = await until('no summary', async () => {
    refused = failures().slice(known)[0];
    if (refused) return true;
    const r = (await invoke('get_meeting', { id: listened })).report;
    return r && r.version !== before?.version && r;
  }, 600000);
  must(!refused, `the summary failed: ${refused}`);
  await go('/meetings/' + listened);
  await sleep(1500);
  await page.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  const { markdown, ...rest } = report;
  console.log(markdown.split('\n').map((l) => '      ' + l).join('\n'));
  return `downloaded in ${downloaded} s, written in ${((Date.now() - t) / 1000).toFixed(0)} s, ${JSON.stringify(rest)}`;
});

await step('More: the connectors of the agent', async () => {
  const found = await invoke('refresh_connectors');
  must(found.length >= 3, JSON.stringify(found));
  return found.map((c) => `${c.name}: ${c.status}`).join(', ');
});

// Nobody is signed in on this machine: what Khairan says of it, and what shows on the screen meanwhile.
await step('The real Claude Code, without an account', async (id) => {
  if (process.arch !== 'x64') return 'not tried on this processor';
  const claude = path.join(process.env.USERPROFILE, '.local', 'bin', 'claude.exe');
  fs.renameSync(claude, claude.replace('claude.exe', 'stand-in.exe'));
  const t = Date.now();
  await exec('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', 'irm https://claude.ai/install.ps1 | iex']);
  must(fs.existsSync(claude), 'not installed');
  const installed = ((Date.now() - t) / 1000).toFixed(0);
  await go('/settings?section=agent');
  await button(page, 'Détecter à nouveau').click();
  await until('not found again', async () => /Version \d/.test(await page.locator('main').first().innerText()), 30000);
  await sleep(1500);
  const version = (await page.locator('main').first().innerText()).match(/Version [^\n]+/)?.[0];
  console.log(`      --- ${new Date().toISOString()} test started, ${version}, installed in ${installed} s`);
  await button(page, 'Tester l’agent').click();
  await button(page, 'Test en cours…').waitFor({ timeout: 5000 }).catch(() => {});
  await button(page, 'Tester l’agent').waitFor({ timeout: 90000 });
  await sleep(500);
  console.log(`      --- ${new Date().toISOString()} test ended`);
  await page.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  const said = (await page.locator('main').first().innerText()).split('Détecter à nouveau')[1]?.split('Modèles et réflexion')[0]?.replace(/\s+/g, ' ').trim();
  return `${version}: ${said}`;
});

// ---- What no trial had tried before. Asked for by « more: », left out of a run without filter.
const run = (file, args, ms = 120000) => new Promise((resolve) => {
  let said = ''; let errors = '';
  const p = spawn(file, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  const late = setTimeout(() => { errors += '\nNOT FINISHED in time'; spawn('taskkill', ['/F', '/T', '/PID', String(p.pid)], { stdio: 'ignore' }); }, ms);
  p.stdout.on('data', (d) => { said += d; }); p.stderr.on('data', (d) => { errors += d; });
  p.on('error', (e) => { errors += e.message; });
  p.on('close', (code) => { clearTimeout(late); resolve({ code, said: said.trim(), errors: errors.trim() }); });
});
const khairan = (args, ms) => run(path.join(programs, 'khairan.exe'), args, ms);
const documents = path.join(process.env.USERPROFILE, 'Documents');
/** Played on the speakers by a program that is not the call's: the microphone hears it, through the cable. */
const play = (file) => run('powershell', ['-NoProfile', '-Command', `(New-Object Media.SoundPlayer '${file}').PlaySync()`], 60000);
/** A point of the page, on the screen. */
async function onScreen(x, y) {
  const [, ww, wh, wx, wy] = (await mainShown()).rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  const inner = await page.evaluate(() => ({ h: innerHeight, w: innerWidth, r: devicePixelRatio }));
  return [Math.round(wx + (ww - inner.w * inner.r) / 2 + x * inner.r), Math.round(wy + wh - 8 * inner.r - inner.h * inner.r + y * inner.r)];
}
const body = async (id) => (await invoke('get_memo', { id })).body;

await step('More: a recording imported from the interface', async (id) => {
  const file = path.join(documents, 'Réunion d’équipe du lundi.m4a');
  fs.copyFileSync(path.join(voices, 'them.m4a'), file);
  await go('/meetings');
  await toFront();
  await button(page, 'Importer').first().click();
  await page.getByRole('menuitem', { name: /enregistrement audio ou vidéo/ }).click();
  const box = await until('no window to choose the file', async () => (await windows()).find((w) => w.program === 'khairan-app' && w.cls === '#32770'), 15000);
  await sleep(1500);
  await hand(`type ${file}`);
  await hand(`picture ${id}-asked`);
  await hand('keys enter');
  const dialog = page.getByRole('dialog', { name: 'Importer un enregistrement' });
  await dialog.waitFor({ timeout: 15000 });
  await dialog.getByRole('textbox', { name: 'Titre de la réunion importée' }).waitFor({ timeout: 15000 });
  const title = await dialog.getByRole('textbox', { name: 'Titre de la réunion importée' }).inputValue();
  await hand(`picture ${id}-read`);
  const t = Date.now();
  await dialog.getByRole('button', { name: 'Importer', exact: true }).click();
  await until('not imported', () => /#\/meetings\/.+/.test(page.url()), 240000);
  const took = ((Date.now() - t) / 1000).toFixed(0);
  const meeting = page.url().split('/').pop().split('?')[0];
  const text = (await invoke('get_transcript', { id: meeting, includePrivate: true })).map((s) => s.text).join(' ');
  must(/Good morning|Bonjour/.test(text) && /Thursday|jeudi/i.test(text) && /Wednesday|mercredi/i.test(text), `written: ${text}`);
  return `« ${box.title} », title « ${title} », in ${took} s: ${text.slice(0, 120)}`;
});

await step('More: recordings of every kind', async () => {
  const said = [];
  for (const kind of ['mp3', 'mp4', 'mov', 'flac', 'ogg', 'aiff', 'opus', 'webm']) {
    const file = path.join(voices, `them.${kind}`);
    if (!fs.existsSync(file)) { said.push(`${kind}: not made`); continue; }
    const t = Date.now();
    const r = await khairan(['import', file, '--confidential', '--title', `Made-up ${kind}`], 180000);
    const id = r.said.split(/\s+/).pop();
    const text = r.code === 0 ? (await khairan(['export', id, '--format', 'txt'])).said : '';
    const whole = /Good morning|Bonjour/.test(text) && /Wednesday|mercredi/i.test(text);
    said.push(`${kind}: ${whole ? 'whole' : `code ${r.code} ${r.errors.split('\n').pop()} ${text.slice(0, 80)}`} (${((Date.now() - t) / 1000).toFixed(0)} s)`);
  }
  for (const s of said) console.log(`      ${s}`);
  must(said.filter((s) => /: whole/.test(s)).length >= 5, 'fewer than five kinds are read');
  return said.join('; ');
});

await step('More: two voices told apart', async () => {
  const r = await khairan(['import', path.join(voices, 'two.wav'), '--confidential', '--title', 'Two voices'], 240000);
  must(r.code === 0, `code ${r.code}: ${r.errors}`);
  const text = (await khairan(['export', r.said.split(/\s+/).pop(), '--format', 'txt'])).said;
  console.log(text.split('\n').map((l) => `      ${l}`).join('\n'));
  const who = new Set([...text.matchAll(/^\s*(?:\[?[\d:]+\]?\s*)?([^:\n]{2,40}?)\s*:/gm)].map((m) => m[1]));
  return [...who].join(', ');
});

await step('More: a note dictated, the keys held', async (id) => {
  const before = new Set((await invoke('list_memos', {})).map((m) => m.id));
  await hand('down ctrl+alt+d');
  await until('not recording', async () => (await invoke('dictation_state')).state === 'recording', 10000);
  await sleep(700);
  await play(path.join(voices, 'me.wav'));
  await hand(`picture ${id}-held`);
  await sleep(400);
  await hand('up ctrl+alt+d');
  const st = await until('not written', async () => { const s = await invoke('dictation_state'); return ['done', 'empty', 'error'].includes(s.state) && s; }, 60000);
  must(st.state === 'done', JSON.stringify(st));
  const made = (await invoke('list_memos', {})).find((m) => !before.has(m.id));
  must(made, 'no note');
  const text = await body(made.id);
  must(/posters/i.test(text), `written: ${text}`);
  return text;
});

await step('More: dictated into the note that is open', async () => {
  const memo = await invoke('create_memo', { title: 'Dictated here', body: 'Before. ' });
  await go('/notes/' + memo.id);
  await page.locator('.cm-content').first().click();
  await invoke('start_dictation', { memoId: memo.id });
  await sleep(700);
  await play(path.join(voices, 'me.wav'));
  await sleep(400);
  await invoke('stop_dictation');
  await until('not written in the note', async () => /posters/i.test(await page.locator('.cm-content').first().innerText()), 60000);
  await until('not saved', async () => /posters/i.test(await body(memo.id)), 15000);
  return await body(memo.id);
});

await step('More: a picture dropped on a note from Explorer', async (id) => {
  const dir = path.join(documents, 'Pièces à déposer');
  fs.mkdirSync(dir, { recursive: true });
  fs.copyFileSync(path.join(voices, 'plan.png'), path.join(dir, 'Plan de l’étage.png'));
  const memo = await invoke('create_memo', { title: 'Note with a picture', body: 'The plan:\n\n' });
  await go('/notes/' + memo.id);
  const editor = page.locator('.cm-content').first();
  await editor.waitFor();
  spawn('explorer.exe', [dir], { stdio: 'ignore' });
  await until('no Explorer window', async () => (await windows()).some((w) => w.cls === 'CabinetWClass'), 20000);
  await sleep(2500);
  const [, ay, , ah] = (await hand('workarea'))[0].split(',').map(Number);
  await hand(`place CabinetWClass|0,${ay + ah - 380},520,380`);
  await sleep(1500);
  await hand(`picture ${id}-explorer`);
  const at = (await until('the file is not in Explorer', async () => {
    for (const name of ['Plan de l’étage.png', 'Plan de l’étage']) { const found = await hand(`item CabinetWClass|${name}`).catch(() => null); if (found) return found; }
  }, 10000))[0].split(',').map(Number);
  const b = await editor.boundingBox();
  const [tx, ty] = await onScreen(b.x + b.width * 0.7, b.y + 40);
  await hand(`drag ${Math.round(at[0] + Math.min(at[2] / 2, 45))},${Math.round(at[1] + at[3] / 2)} ${tx},${ty}`);
  await sleep(1500);
  await hand(`picture ${id}-dropped`);
  await hand('end CabinetWClass');
  const files = await until('not attached', async () => { const f = await invoke('list_memo_files', { memoId: memo.id }); return f.length && f; }, 10000);
  const image = page.locator('img.cm-file-img').first();
  await image.waitFor({ timeout: 10000 });
  const width = await until('the picture is not drawn', () => image.evaluate((i) => i.complete && i.naturalWidth), 10000);
  await until('the note does not name it', async () => (await body(memo.id)).includes(files[0].name), 10000);
  await hand(`picture ${id}-drawn`);
  return `${files[0].name}, ${files[0].mime}, ${files[0].size} bytes, drawn from ${width} pixels; the note: ${JSON.stringify(await body(memo.id))}`;
});

await step('More: a document of a note opened by Windows', async (id) => {
  const file = path.join(documents, 'Liste des salles.txt');
  fs.writeFileSync(file, 'Salle Érable : 12 places\r\n');
  const memo = await invoke('create_memo', { title: 'Note with a document', body: '' });
  const added = await invoke('add_memo_file_path', { memoId: memo.id, path: file });
  must(added?.name === 'Liste des salles.txt', JSON.stringify(added));
  await invoke('open_memo_file', { id: added.id });
  const w = await until('nothing opens it', async () => (await windows()).find((x) => /Liste des salles/.test(x.title)), 20000);
  await hand(`picture ${id}-opened`);
  await exec('taskkill', ['/F', '/IM', 'notepad.exe']);
  return `${w.program} « ${w.title} »`;
});

await step('More: a link opened in the browser', async (id) => {
  const memo = await invoke('create_memo', { title: 'Note with a link', body: 'See [the rules](https://example.com/) first.\n\nAnd https://example.org/ too.' });
  await go('/notes/' + memo.id);
  await page.locator('.cm-content').first().waitFor();
  await sleep(1200);
  const opened = async () => (await windows()).find((w) => w.program === 'msedge' && w.title);
  const told = [];
  for (const [what, place] of [['in the text', page.locator('.cm-link').first()], ['below it', page.getByText('example.org', { exact: true }).last()]]) {
    await toFront();
    const b = await place.boundingBox();
    must(b, `the link ${what} is not in the page`);
    const [x, y] = await onScreen(b.x + b.width / 2, b.y + b.height / 2);
    await hand(`click ${x},${y}`);
    const w = await until(`${what}: nothing opens`, opened, 25000);
    await sleep(4000);
    await hand(`picture ${id}-${what.replace(/ /g, '-')}`);
    told.push(`${what}: ${(await opened())?.title ?? w.title}`);
    await exec('taskkill', ['/F', '/T', '/IM', 'msedge.exe']);
    await sleep(1500);
  }
  return told.join(' | ');
});

await step('More: a folder of notes imported', async (id) => {
  const dir = path.join(documents, 'Carnet d’été');
  fs.mkdirSync(path.join(dir, 'Équipe', 'Images'), { recursive: true });
  fs.copyFileSync(path.join(voices, 'plan.png'), path.join(dir, 'Équipe', 'Images', 'plan.png'));
  fs.writeFileSync(path.join(dir, 'Idées.md'), '---\ntags: [été, projet]\n---\n# Idées\n\nVoir [[Réunion du lundi]] et [le plan](Équipe/Images/plan.png).\n');
  fs.writeFileSync(path.join(dir, 'Équipe', 'Réunion du lundi.md'), '# Réunion du lundi\r\n\r\n- [ ] Réserver la salle\r\n\r\n![plan](Images/plan.png)\r\n');
  const seen = await invoke('inspect_memo_import', { path: dir });
  for (const i of seen.items) console.log(`      ${i.key} « ${i.title} » tags ${i.tags.join(' ')} links ${i.links} files ${i.attachments} ${i.error ?? ''}`);
  const done = await invoke('import_memos', { path: dir, keys: seen.items.map((i) => i.key), confidential: false });
  must(done.created.length === 2 && !done.failed.length, JSON.stringify(done));
  const notes = await Promise.all(done.created.map((x) => invoke('get_memo', { id: x })));
  const names = (await invoke('list_memo_folders')).folders.map((f) => f.name);
  must(names.includes('Équipe'), `folders: ${names.join(', ')}`);
  const again = await invoke('inspect_memo_import', { path: dir });
  must(again.existing_count === 2, `read again: ${JSON.stringify(again).slice(0, 300)}`);
  const meeting = notes.find((n) => n.title === 'Réunion du lundi');
  await go('/notes/' + meeting.id);
  const image = page.locator('img.cm-file-img').first();
  await image.waitFor({ timeout: 10000 });
  await until('the picture is not drawn', () => image.evaluate((i) => i.complete && i.naturalWidth), 10000);
  await hand(`picture ${id}-imported`);
  return `${done.created.length} notes, ${done.attachments} files, ${done.links_converted} links; folders ${names.join(', ')}; ${JSON.stringify(notes.map((n) => n.body)).slice(0, 300)}`;
});

await step('More: a folder kept in step with a folder of the disk', async (id) => {
  const dir = path.join(documents, 'Coffre partagé');
  fs.mkdirSync(path.join(dir, 'Plans'), { recursive: true });
  fs.writeFileSync(path.join(dir, 'Plans', 'Budget.md'), 'Budget inventé : 1 200 €\n');
  const folder = await invoke('create_memo_folder', { name: 'Coffre' });
  const folderId = folder.id;
  const link = await invoke('link_memo_folder', { dir, folderId });
  const state = async () => (await invoke('list_memo_sync_links')).find((l) => l.id === link.id);
  await until('not in step', async () => (await state()).state === 'active', 30000);
  const memos = () => invoke('list_memos', {});
  const budget = await until('the file makes no note', async () => (await memos()).find((m) => m.title === 'Budget'), 20000);
  const told = [];
  // Written here: a file.
  const here = await invoke('create_memo', { title: 'Écrite ici', body: 'Première version.', folderId });
  const file = path.join(dir, 'Écrite ici.md');
  let t = Date.now();
  await until('no file for the note', () => fs.existsSync(file) && /Première version/.test(fs.readFileSync(file, 'utf8')), 40000);
  told.push(`file after ${((Date.now() - t) / 1000).toFixed(0)} s`);
  // Changed in another program: the note.
  t = Date.now();
  fs.writeFileSync(path.join(dir, 'Plans', 'Budget.md'), 'Budget inventé : 1 500 €\r\n');
  await until('the note does not follow its file', async () => /1 500/.test(await body(budget.id)), 60000);
  told.push(`note after ${((Date.now() - t) / 1000).toFixed(0)} s`);
  // Renamed here: the file too.
  t = Date.now();
  await invoke('update_memo', { id: here.id, title: 'Renommée ici' });
  await until('the file keeps its former name', () => fs.existsSync(path.join(dir, 'Renommée ici.md')) && !fs.existsSync(file), 40000);
  told.push(`renamed after ${((Date.now() - t) / 1000).toFixed(0)} s`);
  // Its file deleted: to the trash.
  t = Date.now();
  fs.rmSync(path.join(dir, 'Plans', 'Budget.md'));
  await until('the note stays', async () => !(await memos()).some((m) => m.id === budget.id), 60000);
  told.push(`to the trash after ${((Date.now() - t) / 1000).toFixed(0)} s`);
  const end = await state();
  must(!end.last_error && end.state === 'active', JSON.stringify(end));
  await go('/settings?section=notes-sync');
  await hand(`picture ${id}-settings`);
  await invoke('unlink_memo_folder', { id: link.id });
  return `${told.join(', ')}; ${JSON.stringify(end)}; left: ${fs.readdirSync(dir).join(', ')}`;
});

await step('More: listening started and stopped from a terminal', async () => {
  const status = await khairan(['listen', 'status']);
  const started = await khairan(['listen', 'start', '--title', 'Point d’équipe'], 40000);
  must(started.code === 0, `start: ${started.code} ${started.errors}`);
  const live = await until('not listening', async () => { const l = await invoke('live_state'); return l.state === 'listening' && l; }, 60000);
  must(live.meeting?.title === 'Point d’équipe', JSON.stringify(live.meeting));
  await sleep(3000);
  const stopped = await khairan(['listen', 'stop'], 40000);
  must(stopped.code === 0, `stop: ${stopped.code} ${stopped.errors}`);
  await until('still listening', async () => (await invoke('live_state')).state === 'idle', 60000);
  await sleep(1500);
  await page.keyboard.press('Escape');
  return `${status.said} | ${started.said} | ${stopped.said}`;
});

let recorded;
await step('More: a call with an aside, its audio kept', async (id) => {
  const settings = await invoke('get_settings');
  settings.privacy.keep_meeting_audio = true;
  await invoke('save_settings', { settings });
  // Not Teams: what the user says is played on the speakers for the microphone to hear it, and all that they play would be the call's.
  const zoom = path.join(voices, 'Zoom.exe');
  if (!fs.existsSync(zoom)) fs.copyFileSync(path.join(voices, 'ms-teams.exe'), zoom);
  const call = spawn(zoom, [path.join(voices, 'them.wav'), '0', '12', path.join(out, 'zoom-aside.log')], { detached: true, stdio: 'ignore' });
  call.unref();
  await until('no call', async () => (await invoke('live_state')).call?.active, 20000);
  await go('/live');
  await button(page, 'Démarrer l’écoute').first().click();
  await until('not listening', async () => (await invoke('live_state')).state === 'listening', 60000);
  recorded = (await invoke('live_state')).meeting.id;
  const segments = () => invoke('get_transcript', { id: recorded, includePrivate: true });
  await until('the call is not transcribed to its end', async () => (await segments()).some((s) => /work for you/i.test(s.text)), 120000);
  await toFront();
  await hand('down ctrl+alt+space');
  await until('no aside', async () => (await invoke('live_state')).aside, 5000);
  await play(path.join(voices, 'me.wav'));
  await hand(`picture ${id}-aside`);
  await sleep(800);
  await hand('up ctrl+alt+space');
  await until('the aside goes on', async () => !(await invoke('live_state')).aside, 5000);
  const mine = await until('the aside is not written', async () => (await segments()).find((s) => s.channel === 'me' && /posters/i.test(s.text)), 30000);
  for (const s of await segments()) console.log(`      ${s.channel}\t${s.private ? 'private' : ''}\t${s.is_echo ? 'echo' : ''}\t${s.t0}\t${s.text}`);
  must(mine.private, `not private: ${JSON.stringify(mine)}`);
  must((await segments()).filter((s) => s.channel === 'them').every((s) => !s.private), 'the call is said private');
  const notice = (await invoke('live_state')).capture_notice;
  await button(page, 'Arrêter l’écoute').first().click();
  const ended = page.getByRole('dialog', { name: 'Réunion terminée' });
  await ended.waitFor({ timeout: 60000 });
  await ended.getByRole('button', { name: 'Plus tard' }).click().catch(() => page.keyboard.press('Escape'));
  const kept = await until('the audio is not kept', async () => { const a = await invoke('get_meeting_audio', { id: recorded }); return ['kept', 'failed'].includes(a.state) && a; }, 180000);
  must(kept.state === 'kept', JSON.stringify(kept));
  return `aside: ${mine.text} | notice: ${notice} | audio: ${JSON.stringify(kept).slice(0, 260)}`;
});

await step('More: the kept audio is played', async (id) => {
  must(recorded, 'no meeting');
  await go('/meetings/' + recorded);
  await sleep(1500);
  const heard = await within('the player', page.evaluate(async (m) => {
    const a = new Audio(window.__TAURI_INTERNALS__.convertFileSrc(m, 'stenoaudio'));
    a.muted = true;
    await new Promise((r, x) => { a.onloadedmetadata = r; a.onerror = () => x(new Error(`${a.error?.code} ${a.error?.message}`)); });
    await a.play();
    await new Promise((r) => setTimeout(r, 1500));
    const at = a.currentTime;
    a.currentTime = a.duration / 2;
    await new Promise((r) => { a.onseeked = r; });
    a.pause();
    return { duration: a.duration, at, sought: a.currentTime };
  }, recorded), 20000);
  await hand(`picture ${id}-page`);
  must(heard.duration > 10 && heard.at > 0.5 && heard.sought > 5, JSON.stringify(heard));
  const text = (await page.locator('main').first().innerText()).match(/.{0,40}(Écouter|audio).{0,60}/gi);
  return `${JSON.stringify(heard)}; the page: ${JSON.stringify(text?.slice(0, 4))}`;
});

await step('More: a meeting given as a file, and read back', async () => {
  must(recorded, 'no meeting');
  const dir = path.join(documents, 'À envoyer');
  fs.mkdirSync(dir, { recursive: true });
  const out1 = await khairan(['export', recorded, '--format', 'khairan', '--transcript', '--out', dir]);
  must(out1.code === 0, `${out1.code} ${out1.errors}`);
  const file = path.join(dir, fs.readdirSync(dir).find((f) => /\.khairan$/.test(f)));
  const read = await invoke('open_meeting_file', { path: file });
  const words = await khairan(['export', recorded, '--format', 'docx', '--out', dir]);
  must(words.code === 0, `docx: ${words.code} ${words.errors}`);
  const held = JSON.stringify(read);
  must(!/posters/i.test(held), 'the aside is in the file');
  return `${path.basename(file)}, ${fs.statSync(file).size} bytes; ${held.slice(0, 160)}; ${fs.readdirSync(dir).join(', ')}`;
});

await step('More: transcripts of another tool', async () => {
  const dir = path.join(documents, 'Transcriptions');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'Atelier Érable.vtt'), 'WEBVTT\r\n\r\n00:00:01.000 --> 00:00:04.000\r\n<v Camille>On garde la salle Érable.</v>\r\n\r\n00:00:05.000 --> 00:00:08.000\r\n<v Noé>D’accord, je réserve.</v>\r\n');
  fs.writeFileSync(path.join(dir, 'Point hebdo.srt'), '1\r\n00:00:01,000 --> 00:00:03,000\r\nCamille: Le devis est signé.\r\n\r\n2\r\n00:00:04,000 --> 00:00:06,000\r\nNoé: Parfait.\r\n');
  const r = await khairan(['import', dir, '--confidential']);
  must(r.code === 0, `${r.code} ${r.errors}`);
  const titles = (await invoke('list_meetings', {})).map((m) => m.title);
  must(titles.includes('Atelier Érable') && titles.includes('Point hebdo'), titles.join(', '));
  return `${r.said.replace(/\s+/g, ' ').slice(0, 200)}`;
});

await step('More: the settings of Windows opened for the microphone', async (id) => {
  await invoke('open_permission_settings', { kind: 'microphone' });
  const w = await until('Windows does not open its settings', async () => (await windows()).find((x) => /Settings|Paramètres/.test(x.title) || /SystemSettings/.test(x.program)), 20000);
  await sleep(2500);
  await hand(`picture ${id}-opened`);
  await exec('taskkill', ['/F', '/IM', 'SystemSettings.exe']);
  return `${w.program} « ${w.title} »`;
});

await step('More: what it says of updates', async (id) => {
  const st = await invoke('check_update');
  await go('/settings?section=updates');
  await sleep(1000);
  await hand(`picture ${id}-settings`);
  return JSON.stringify(st).slice(0, 400);
});

await step('More: the meetings given to the real Claude Code', async () => {
  if (process.arch !== 'x64') return 'not tried on this processor';
  const home = process.env.USERPROFILE;
  const claude = path.join(home, '.local', 'bin', 'claude.exe');
  must(fs.existsSync(path.join(home, '.local', 'bin', 'stand-in.exe')), 'the real one is not installed');
  const st = await invoke('install_steno_skill');
  console.log(`      ${JSON.stringify(st)}`);
  const skill = path.join(home, '.claude', 'skills', 'khairan', 'SKILL.md');
  must(fs.existsSync(skill), 'no skill file');
  const got = await run(claude, ['mcp', 'get', 'khairan'], 60000);
  must(/khairan\.exe/.test(got.said), `${got.code} ${got.said} ${got.errors}`);
  must(st.mcp.some((m) => m.agent === 'Claude Code' && m.registered), 'Khairan does not see it');
  return got.said.replace(/\s+/g, ' ').slice(0, 260);
});

await step('More: at rest', async () => {
  await go('/today');
  await sleep(20000);
  const sample = async () => (await run('powershell', ['-NoProfile', '-Command', `
    $all = Get-CimInstance Win32_Process; $ours = @($all | Where-Object { $_.Name -match '^khairan' } | ForEach-Object ProcessId)
    do { $more = @($all | Where-Object { $ours -contains $_.ParentProcessId -and $ours -notcontains $_.ProcessId } | ForEach-Object ProcessId); $ours += $more } while ($more.Count)
    foreach ($i in $ours) { $p = Get-Process -Id $i -ErrorAction SilentlyContinue; if ($p) { '{0}|{1}|{2}|{3}' -f $i, $p.ProcessName, [math]::Round($p.TotalProcessorTime.TotalMilliseconds), [math]::Round($p.PrivateMemorySize64 / 1MB) } }`])).said.split(/\r?\n/).map((l) => l.split('|'));
  const a = await sample(); const t = Date.now(); await sleep(30000); const b = await sample();
  const seconds = (Date.now() - t) / 1000;
  const of = (id) => a.find((x) => x[0] === id)?.[2] ?? 0;
  const lines = b.map(([id, name, cpu, mb]) => ({ name, percent: ((Number(cpu) - Number(of(id))) / seconds / 10), mb: Number(mb) }));
  for (const l of lines) console.log(`      ${l.name}: ${l.percent.toFixed(1)} % of a core, ${l.mb} MB`);
  return `${lines.reduce((s, l) => s + l.percent, 0).toFixed(1)} % of a core, ${lines.reduce((s, l) => s + l.mb, 0)} MB for ${lines.length} processes`;
});

await step('More: everything deleted', async () => {
  const data = path.join(process.env.LOCALAPPDATA, 'Khairan');
  const size = (dir) => fs.existsSync(dir) ? fs.readdirSync(dir, { recursive: true }).length : 0;
  fs.cpSync(path.join(data, 'logs'), path.join(out, 'logs-before-the-deletion'), { recursive: true });
  const before = `files ${size(path.join(data, 'files'))}, audio ${size(path.join(data, 'audio'))}`;
  await within('delete_all_data', page.evaluate(() => window.__TAURI_INTERNALS__.invoke('delete_all_data')), 60000);
  await sleep(2000);
  await mainPage();
  const notes = await invoke('list_memos', {});
  const meetings = await invoke('list_meetings', {});
  must(!notes.length && !meetings.length, `left: ${notes.length} notes, ${meetings.length} meetings`);
  const after = `files ${size(path.join(data, 'files'))}, audio ${size(path.join(data, 'audio'))}`;
  const memo = await invoke('create_memo', { title: 'After', body: 'Still works.' });
  must(memo.id, 'no note can be written');
  return `${before} -> ${after}`;
});

await step('More: nothing of a browser', async (id) => {
  const memo = await invoke('create_memo', { title: 'Touches', body: 'Une phrase.' });
  await mainPage();
  await page.evaluate(() => { window.__kept = true; });
  const seen = async () => (await windows()).map((w) => `${w.program} « ${w.title} » ${w.cls}`);
  const wrong = [];
  const kept = async (what) => { const k = await within('the page', page.evaluate(() => !!window.__kept), 4000).catch((e) => e.message); if (k !== true) wrong.push(`${what}: ${k}`); };
  for (const keys of ['f5', 'ctrl+r', 'ctrl+shift+r', 'ctrl+f5', 'ctrl+p', 'ctrl+shift+p', 'ctrl+j']) {
    await toFront();
    await go(`/notes/${memo.id}`);
    await within('the note', page.locator('.cm-content').first().click(), 8000);
    const before = await seen();
    await hand(`keys ${keys}`);
    await sleep(1800);
    await hand(`picture ${id}-${keys.replace(/\+/g, '-')}`);
    const more = (await seen()).filter((w) => !before.includes(w));
    if (more.length) wrong.push(`${keys}: ${more.join(' + ')}`);
    await kept(keys);
    await hand('keys esc');
    await sleep(300);
  }
  const main = await until('no main window', mainShown, 5000);
  const [, w, h, x, y] = main.rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
  const told = [];
  for (const [name, dx, dy] of [['side', 90 * scale, h - 140 * scale], ['text', w - 420 * scale, h / 2]]) {
    const before = await seen();
    await hand(`menu ${Math.round(x + dx)},${Math.round(y + dy)}`);
    await sleep(1200);
    await hand(`picture ${id}-menu-${name}`);
    told.push(`${name}: ${(await seen()).filter((v) => !before.includes(v)).join(' + ') || 'no menu'}`);
    await hand('keys esc');
    await sleep(600);
  }
  // Still the app's own: the search in the note, and the zoom.
  await within('the note', page.locator('.cm-content').first().click(), 8000);
  await hand('keys ctrl+f');
  await sleep(800);
  await hand(`picture ${id}-ctrl-f`);
  told.push(`Ctrl+F: ${await page.getByPlaceholder('Rechercher dans la note…').count()} field`);
  must(!wrong.length, wrong.join(' | '));
  return told.join(', ');
});

await step('Later: turned off in the startup apps of Windows', async (id) => {
  const reg = (...args) => new Promise((r) => { let said = ''; const p = spawn('reg', args); p.stdout.on('data', (d) => { said += d; }); p.on('close', (code) => r({ ok: code === 0, said })); });
  const RUN = ['HKCU', 'HKLM'].map((h) => `${h}\\Software\\Microsoft\\Windows\\CurrentVersion\\Run`);
  const APPROVED = 'HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run';
  const there = async () => (await Promise.all(RUN.map((k) => reg('query', k, '/v', 'Khairan')))).some((r) => r.ok);
  const allowed = async () => !/03000000/.test((await reg('query', APPROVED, '/v', 'Khairan')).said);
  const saved = async () => (await invoke('get_settings')).profile.launch_at_login;
  must(await there() && await saved() === true, `before: there ${await there()}, saved ${await saved()}`);
  // As Windows writes it when its switch is turned off.
  must((await reg('add', APPROVED, '/v', 'Khairan', '/t', 'REG_BINARY', '/d', '03000000803ACBC95F13DC01', '/f')).ok, 'not turned off');
  const settings = await invoke('get_settings');
  settings.profile.slash_search = !settings.profile.slash_search;
  await invoke('save_settings', { settings });
  await sleep(2500);
  must(!(await allowed()), 'another setting saved turned it on again');
  await startAgain();
  await mainPage();
  await sleep(2000);
  must(!(await there()), 'written again at the next start');
  must(await saved() === false, `still ticked: ${await saved()}`);
  await go('/settings?section=profile');
  const box = page.getByRole('switch', { name: /Ouvrir Khairan à l.ouverture de session|Open Khairan at login/ });
  must(!(await box.isChecked()), 'ticked in Settings');
  await page.screenshot({ path: path.join(pictures, `${id}-page.png`) });
  await box.click();
  await until('not written once ticked again', there, 6000);
  must(await allowed(), 'ticked again in Khairan, still turned off in Windows');
  return 'stays off, unticked in Settings, on again once ticked there';
});

// Only when asked: the firewall as on someone's computer, where Windows asks about a program that waits for others.
if (only.includes('firewall:')) await step('Firewall: another device reaches this computer', async (id) => {
  const ps = async (mode, address = 'none') => (await run('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', path.join(scripts, 'firewall.ps1'), '-Mode', mode, '-Address', address], 240000));
  const say = (what, r) => console.log(`      ${what}: ${`${r.said}\n${r.errors}`.trim().replace(/\s*\r?\n\s*/g, ' // ')}`);
  const name = (w) => `${w.program} [${w.cls}] ${w.title} ${w.rect}`;
  say('as it is', await ps('told'));
  say('as at home', await ps('home'));
  // The question of Windows is no ordinary window: the mouse answers it where it is, in the middle of a screen of 1024x768.
  const answers = [['refused', '609,527'], ['allowed', '414,527']];
  for (const [what, at] of answers) {
    say(`${what}: rules before`, await ps('forget'));
    if (what === 'allowed') { await startAgain(); await mainPage(); await sleep(2000); }
    const before = (await windows()).map(name);
    const status = await invoke('device_sync_set_direct', { on: true });
    const address = `${status.direct.addresses[0]?.value}:${status.direct.port}`;
    await sleep(7000);
    await hand(`picture ${id}-${what}-asked`);
    console.log(`      ${what}: ${address}; windows: ${(await windows()).map(name).filter((w) => !before.includes(w)).join(', ') || 'none new'}`);
    say(`${what}: before the answer, from another machine`, await ps('outside', address));
    await hand(`click ${at}`);
    await sleep(3000);
    await hand(`picture ${id}-${what}-answered`);
    say(`${what}: rules after`, await ps('told'));
    say(`${what}: from another machine`, await ps('outside', address));
    await invoke('device_sync_set_direct', { on: false });
    await sleep(1500);
  }
});

// Only when asked: someone who writes Polish, where AltGr and S, N or C are letters.
if (only.includes('altgr:')) await step('AltGr: what is typed is no shortcut', async (id) => {
  const file = path.join(pictures, '..', 'typed.txt');
  const read = async (f) => { try { return fs.readFileSync(f, 'utf8').trim(); } catch { return ''; } };
  const state = async () => { const l = await invoke('live_state'); return l.state; };
  const shown = async () => (await ours()).map((o) => o.title).join(', ');
  const wrong = [];
  const others = spawn('powershell', ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', path.join(scripts, 'typing.ps1'), '-File', file], { stdio: 'inherit' });
  try {
    await until('no text field', async () => (await windows()).some((w) => w.title === 'Typing'), 30000);
    await sleep(1500);
    await hand('click 480,260');
    console.log(`      the field: keyboard ${await read(`${file}.keyboard`)}; ours before: ${await shown()}; ${await state()}`);
    for (const key of ['s', 'n', 'c']) { console.log(`      altgr+${key}: ${(await hand(`altgr ${key}`)).join(' ')}`); await sleep(900); }
    await sleep(1500);
    await hand(`picture ${id}-typed`);
    const typed = await read(file);
    const now = await state();
    console.log(`      typed « ${typed} »; ${now}; ours: ${await shown()}`);
    if (typed !== 'śńć') wrong.push(`typed « ${typed} »`);
    if (now !== 'idle') { wrong.push(`listening: ${now}`); await sleep(4000); await invoke('stop_meeting').catch((e) => console.log(`      ${e.message}`)); await until('still listening', async () => await state() === 'idle', 60000).catch((e) => console.log(`      ${e.message}`)); }
    // The same keys with the other Alt key are the shortcut.
    await hand('click 480,260');
    const front = (await windows()).find((w) => w.front);
    const count = (await ours()).length;
    await hand('keys ctrl+alt+n');
    await sleep(1800);
    await hand(`picture ${id}-shortcut`);
    console.log(`      ctrl+alt+n: ours ${await shown()}; typed « ${await read(file)} » (in front before: ${front?.title})`);
    if ((await ours()).length <= count) wrong.push(`the shortcut did nothing: ${await shown()}`);
    if (await read(file) !== typed) wrong.push('the shortcut typed something');
    await hand('keys esc');
  } finally {
    others.kill();
  }
  // In a note of Khairan, whose page belongs to another program.
  console.log(`      ${(await hand('keyboard 00000415')).join(' ')}`);
  await startAgain();
  await mainPage();
  await go('/notes/new');
  await toFront();
  const text = page.locator('.cm-content').last();
  await text.click();
  for (const key of ['s', 'n', 'c']) { await hand(`altgr ${key}`); await sleep(900); }
  await sleep(1200);
  await hand(`picture ${id}-note`);
  const note = (await text.innerText()).trim();
  console.log(`      in a note: « ${note} »; ${await state()}`);
  if (!note.includes('śńć')) wrong.push(`in a note « ${note} »`);
  if (await state() !== 'idle') wrong.push('listening from a note');
  must(!wrong.length, wrong.join('; '));
  return 'typed in another program and in a note, and still a shortcut with the left Alt key';
});

if (only.includes('title bar')) await step('The title bar in the colour of the app', async (id) => {
  const FRAMES = { steno: ['#123c2f', '#0d1c17'], terracotta: ['#321e15', '#2a170e'], contrast: ['#000000', '#000000'], ocean: ['#0a2435', '#041e2e'] };
  const eleven = Number(process.env.BUILD) >= 22000;
  const told = [];
  /** The bar without its buttons, the buttons, and the first lines of the page below them. */
  const look = async () => {
    const main = await until('no main window', mainShown, 5000);
    const [, w, , x, y] = main.rect.match(/(\d+)x(\d+) at (-?\d+),(-?\d+)/).map(Number);
    const s = (v) => Math.round(v * scale);
    const ask = async (dx, dy, dw, dh) => (await hand(`colours ${dx},${dy},${dw},${dh}`))[0].split(' ');
    const [bar, lightest, darkest] = await ask(x + s(16), y + s(6), w - s(16 + 170), s(18));
    const [, glyph] = await ask(x + w - s(8 + 138), y + s(6), s(130), s(18));
    const [below] = await ask(x + s(16), y + s(33), w - s(40), s(3));
    return { bar, plain: lightest === darkest, glyph, below, x, y, w, s };
  };
  const light = (c) => [1, 3, 5].every((i) => parseInt(c.slice(i, i + 2), 16) > 0xa0);
  const dark = (c) => [1, 3, 5].every((i) => parseInt(c.slice(i, i + 2), 16) < 0x48);
  const settings = await invoke('get_settings');
  const before = { theme: settings.profile.theme, color_theme: settings.profile.color_theme };
  // Playwright holds the page in light: let it follow the app.
  await page.emulateMedia({ colorScheme: null });
  const wrong = [];
  for (const [theme, scheme] of [['steno', 'light'], ['steno', 'dark'], ['terracotta', 'light'], ['contrast', 'dark'], ['ocean', 'light'], [before.color_theme, before.theme]]) {
    Object.assign(settings.profile, { theme: scheme, color_theme: theme });
    await invoke('save_settings', { settings });
    await sleep(1500);
    await toFront();
    await sleep(500);
    const l = await look();
    const want = FRAMES[theme]?.[scheme === 'dark' ? 1 : 0];
    await hand(`picture ${id}-${theme}-${scheme}`);
    told.push(`${theme} ${scheme}: bar ${l.bar}${l.plain ? '' : ' (something drawn on it)'}, buttons ${l.glyph}, page below ${l.below}, wanted ${want}`);
    if (!(eleven ? l.bar === want : dark(l.bar)) || !light(l.glyph)) wrong.push(`${theme} ${scheme}`);
  }
  // Windows says that a setting changed, as a company's policies do several times a day.
  await hand('setting-changed Policy');
  await sleep(1200);
  let l = await look();
  await hand(`picture ${id}-setting-changed`);
  told.push(`a setting of Windows changed: bar ${l.bar}, buttons ${l.glyph}`);
  await hand('keys win+d');
  await sleep(1200);
  await hand('keys win+d');
  await sleep(1200);
  await toFront();
  await sleep(500);
  l = await look();
  told.push(`back in front: bar ${l.bar}, buttons ${l.glyph}`);
  if (!light(l.glyph) || !dark(l.bar)) wrong.push('back in front');
  // The buttons are those of Windows.
  const at = (n) => `${l.x + l.w - l.s(8 + 23 + 46 * n)},${l.y + l.s(15)}`;
  await hand(`pointer ${at(1)}`);
  await sleep(1800);
  await hand(`picture ${id}-over-maximise`);
  const was = (await mainShown()).rect;
  await hand(`click ${at(1)}`);
  await sleep(1200);
  await hand(`picture ${id}-maximised`);
  const big = (await mainShown()).rect;
  must(big !== was, `not maximised: ${was}`);
  const m = await look();
  told.push(`maximised ${big}: bar ${m.bar}, buttons ${m.glyph}`);
  await hand('keys win+down');
  await sleep(1200);
  l = await look();
  await hand(`click ${at(2)}`);
  await sleep(1500);
  const small = (await ours()).find((o) => o.title === 'Khairan');
  told.push(`minimised: ${small ? small.rect : 'no longer on the screen'}`);
  launch();
  await until('not back', mainShown, 8000);
  await sleep(800);
  console.log(told.map((t) => `      ${t}`).join('\n'));
  must(!wrong.length, `wrong: ${wrong.join('; ')}`);
  return `${told.length} looks, buttons of Windows`;
});

if (only.includes('title bar')) await step('The title bar from the first moment of the window', async (id) => {
  await exec('taskkill', ['/F', '/T', '/IM', 'khairan-app.exe']);
  await browser?.close().catch(() => {});
  browser = undefined;
  await sleep(2500);
  launch();
  await until('no window', async () => (await ours()).find((o) => o.title === 'Khairan'), 20000);
  const [x, y, w, h] = (await hand('workarea'))[0].split(',').map(Number);
  const times = await hand(`burst ${id}-moment|${x},${y},${w},${h},14`);
  await sleep(3000);
  browser = await until('no debugging port', () => chromium.connectOverCDP('http://127.0.0.1:9222'), 40000);
  await mainPage();
  return `pictures at ${times} ms`;
});

await step('Quit from the icon', async (id) => {
  const running = async () => { let said = ''; const p = spawn('tasklist', ['/FO', 'CSV', '/NH']); p.stdout.on('data', (d) => { said += d; }); await new Promise((r) => p.on('close', r)); return [...said.matchAll(/"(khairan[^"]*)"/gi)].map((m) => m[1]); };
  const before = await running();
  const said = await hand('tray left');
  await sleep(1200);
  await hand(`picture ${id}-before`);
  if (!(await hand('windows')).some((w) => /\|khairan-app\|#32768\|/.test(w))) throw new Error(`no menu: ${said.join(' ')}`);
  await hand('keys up');
  await hand(`picture ${id}-menu`);
  await hand('keys enter');
  await until('still running', async () => !(await running()).length, 20000).catch(async (e) => { throw new Error(`${e.message}: ${(await running()).join(', ')}`); });
  return `ended: ${before.join(', ')} (${said.join(' ')})`;
});

const failed = results.filter((r) => r.verdict === 'FAIL');
console.log(`\n${results.length - failed.length} passed, ${failed.length} failed`);
for (const f of failed) console.log(`  FAIL ${f.name}: ${f.detail}`);
fs.writeFileSync(path.join(out, 'results.json'), JSON.stringify(results, null, 1));
desk.stdin.end();
await Promise.race([browser?.close().catch(() => {}), sleep(3000)]);
process.exit(0);
