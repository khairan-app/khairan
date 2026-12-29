// An installed app finds the published version, installs it and starts again, from its own page of settings.
import { chromium } from 'playwright-core';
import path from 'node:path';

const [version, pictures] = process.argv.slice(2);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function until(what, f, ms) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    try { const v = await f(); if (v) return v; last = v; } catch (e) { last = e; }
    await sleep(500);
  }
  throw new Error(`${what} (${last instanceof Error ? last.message.split('\n')[0] : JSON.stringify(last)})`);
}
const browser = await until('no debugging port', () => chromium.connectOverCDP('http://127.0.0.1:9222'), 60000);
const isMain = (u) => /index\.html/.test(u) ? !/#\/tray/.test(u) : /localhost\/?(#(?!\/tray).*)?$/.test(u);
const page = await until('no main window', () => browser.contexts().flatMap((c) => c.pages()).find((p) => isMain(p.url())), 30000);
await until('the page is not ready', () => page.evaluate(() => !!document.querySelector('nav, main')), 30000);
const invoke = (cmd, args = {}) => page.evaluate(([c, a]) => window.__TAURI_INTERNALS__.invoke(c, a), [cmd, args]);
const told = (s) => `${s.current} -> ${s.latest}, available ${s.available}, ${s.state}${s.message ? `, "${s.message}"` : ''}`;

const skip = page.getByRole('button', { name: /^(Passer l’assistant|Passer l'assistant|Skip the assistant)$/ });
if (await skip.count()) { await skip.first().click(); await sleep(1000); }
let st = await invoke('check_update');
console.log('asked:', told(st));
if (st.latest !== version || !st.available) throw new Error(`expected ${version} to be offered`);
await page.evaluate(() => { location.hash = '#/settings?section=updates'; });
await sleep(1500);
await page.screenshot({ path: path.join(pictures, '2-offered.png') });
st = await invoke('get_update_status');
// It may have started by itself: installing new versions automatically is a setting.
if (st.state !== 'installing' && st.state !== 'installed') await page.getByRole('button', { name: /^(Installer|Install) \d/ }).first().click();
const start = Date.now();
st = await until('not installed', async () => { const s = await invoke('get_update_status'); if (s.state === 'error') { console.log('error:', told(s)); process.exit(1); } return s.state === 'installed' && s; }, 900000);
console.log(`ready after ${Math.round((Date.now() - start) / 1000)} s:`, told(st));
await sleep(1000);
await page.screenshot({ path: path.join(pictures, '3-ready.png') });
await page.getByRole('button', { name: /^(Redémarrer Khairan|Restart Khairan)$/ }).first().click();
await sleep(3000);
console.log('asked to start again');
process.exit(0);
