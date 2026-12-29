// Tests de bout en bout.
//  - « maquette » : `vite preview` + faux backend en mémoire (mock.ts) ;
//  - « mobile »   : the phone app's interface, at the size of a phone, on the same fake backend;
//  - « demo »     : the website's demo (`npm run build:demo`), as the site serves it;
//  - « reel »     : `steno serve` (cœur réel, base neuve, faux CLI `claude`, simulateur audio) ;
//  - « captures » : comme « reel », produit les captures de docs/screenshots (hors `npm test`).
import { chromium, defineConfig, devices } from '@playwright/test';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { PORTS } from './e2e/ports';

const UI = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(UI, '../..');
const STENO = path.join(ROOT, 'target/debug/khairan');
const FAKE_BIN = path.join(ROOT, 'fixtures/fake-bin');


// Projets demandés sur la ligne de commande (tous si aucun) : on ne lance que les serveurs utiles.
function selectedProjects(): Set<string> {
  const out = new Set<string>();
  const argv = process.argv;
  argv.forEach((a, i) => {
    if (a.startsWith('--project=')) out.add(a.slice('--project='.length));
    else if (a === '--project' && argv[i + 1]) out.add(argv[i + 1]);
  });
  return out.size ? out : new Set(['maquette', 'reel']);
}
const wanted = selectedProjects();

// Dossier KHAIRAN_HOME neuf par serveur, créé une seule fois (les workers héritent de l'environnement).
function freshHome(key: string): string {
  const v = `KHAIRAN_E2E_HOME_${key.toUpperCase()}`;
  if (!process.env[v]) {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), `steno-e2e-${key}-`));
    process.env[v] = dir;
    removeOnExit(dir);
  }
  return process.env[v]!;
}

// Removes a folder this process created once the run is over. Not a `globalTeardown`: Playwright
// runs it before stopping the web servers, while `steno serve` may still be writing to its home.
// Process exit comes after they are stopped, and also covers a failed start, Ctrl-C and `--list`.
// Only the folder made by `mkdtempSync` above is removed, never one passed in the environment.
function removeOnExit(dir: string) {
  process.once('exit', () => fs.rmSync(dir, { recursive: true, force: true }));
}

// API token of the `steno serve` instances (`X-Steno-Token`), drawn once: the workers inherit
// it from the environment. Playwright adds it to every request of the page, the event stream
// and `page.request` included.
process.env.KHAIRAN_E2E_TOKEN ??= crypto.randomBytes(24).toString('hex');
const TOKEN = process.env.KHAIRAN_E2E_TOKEN;
const withToken = { extraHTTPHeaders: { 'X-Steno-Token': TOKEN } };

/** Time zone of the browser and of the `khairan serve` instances. */
const TIME_ZONE = 'Europe/Paris';

/** The screenshots show a working day, whatever the hour they are taken at: the time zone where it
 *  is ten in the morning. Drawn once: the workers inherit it from the environment. */
function morningZone(): string {
  const ahead = 10 - new Date().getUTCHours();
  const offset = ahead < -12 ? ahead + 24 : ahead;
  // The sign of these names is reversed: `Etc/GMT-3` is three hours ahead of UTC.
  return offset === 0 ? 'Etc/GMT' : `Etc/GMT${offset > 0 ? '-' : '+'}${Math.abs(offset)}`;
}
process.env.KHAIRAN_E2E_MORNING ??= morningZone();
const MORNING = process.env.KHAIRAN_E2E_MORNING;

function stenoServer(key: keyof typeof PORTS, fixture: string, speed: number, timeZone = TIME_ZONE) {
  const env: Record<string, string> = {
    ...(process.env as Record<string, string>),
    KHAIRAN_HOME: freshHome(key),
    // Same language as the browser (`locale: 'fr-FR'`), whatever the computer's.
    LANGUAGE: 'fr',
    // And its time zone: near midnight, « today » would be another day for the page than for the core.
    TZ: timeZone,
    PATH: `${FAKE_BIN}${path.delimiter}${process.env.PATH ?? ''}`,
    KHAIRAN_SIDECAR: `${STENO} replay ${fixture} --speed ${speed}`,
    KHAIRAN_SERVE_TOKEN: TOKEN,
  };
  return {
    command: `"${STENO}" serve --port ${PORTS[key]} --ui "${path.join(UI, 'dist')}"`,
    url: `http://127.0.0.1:${PORTS[key]}/`,
    env,
    reuseExistingServer: false,
    timeout: 60_000,
    stdout: 'ignore' as const,
    stderr: 'pipe' as const,
  };
}

const servers = [];
if (wanted.has('maquette')) {
  servers.push({
    // `--bypass-lock`: Vite refuses a second preview of the same checkout, and a forgotten
    // `npm run preview` must not stop the tests (they use their own port).
    command: `npx vite preview --port ${PORTS.maquette} --strictPort --host 127.0.0.1 --bypass-lock`,
    url: `http://127.0.0.1:${PORTS.maquette}/`,
    // Always this checkout's build: a server already on the port is never reused (#437).
    reuseExistingServer: false,
    timeout: 60_000,
  });
}
if (wanted.has('mobile')) {
  // The phone app's interface (`npm run build:mobile`) on the fake backend.
  servers.push({
    command: `npx vite preview --config vite.mobile.config.ts --port ${PORTS.mobile} --strictPort --host 127.0.0.1 --bypass-lock`,
    url: `http://127.0.0.1:${PORTS.mobile}/mobile.html`,
    reuseExistingServer: false,
    timeout: 60_000,
  });
}
if (wanted.has('demo')) {
  // The website's demo (`npm run build:demo`), which replaces the backend itself.
  servers.push({
    command: `npx vite preview --config vite.demo.config.ts --port ${PORTS.demo} --strictPort --host 127.0.0.1 --bypass-lock`,
    url: `http://127.0.0.1:${PORTS.demo}/demo/`,
    reuseExistingServer: false,
    timeout: 60_000,
  });
}
if (wanted.has('reel')) {
  servers.push(stenoServer('reel', path.join(ROOT, 'fixtures/daily-45min.jsonl'), 40));
  servers.push(stenoServer('voix', path.join(UI, 'e2e/fixtures/arret-voix.jsonl'), 10));
  servers.push(stenoServer('slack', path.join(UI, 'e2e/fixtures/appel-slack.jsonl'), 10));
}
if (wanted.has('captures')) {
  servers.push(stenoServer('captures', path.join(ROOT, 'fixtures/daily-45min.jsonl'), 40, MORNING));
}

// Chromium préinstallé (environnement d'intégration) si celui de Playwright est absent ;
// sur un poste de dev : `npx playwright install chromium`.
let executablePath: string | undefined;
try {
  if (!fs.existsSync(chromium.executablePath())) throw new Error('absent');
} catch {
  const pre = process.env.PW_CHROMIUM_PATH ?? '/opt/pw-browsers/chromium';
  if (fs.existsSync(pre)) executablePath = pre;
}

const desktop = {
  ...devices['Desktop Chrome'],
  // 'Desktop Chrome' reports Windows: the interface would show its Windows texts. The tests and
  // the screenshots show the Mac app; `?platform=linux` or `?platform=windows` tests the others.
  userAgent: devices['Desktop Chrome'].userAgent.replace(/\(Windows NT [^)]*\)/, '(Macintosh; Intel Mac OS X 10_15_7)'),
  viewport: { width: 1440, height: 900 },
  locale: 'fr-FR',
  timezoneId: TIME_ZONE,
  launchOptions: { args: ['--lang=fr-FR'], ...(executablePath ? { executablePath } : {}) },
};

/** The size of an iPhone 18 Pro; a test asks for Android with `openPhone(page, { os: 'android' })`. */
const phone = {
  viewport: { width: 402, height: 874 },
  deviceScaleFactor: 2,
  isMobile: true,
  hasTouch: true,
  locale: 'fr-FR',
  timezoneId: 'Europe/Paris',
  launchOptions: desktop.launchOptions,
};

export default defineConfig({
  testDir: './e2e',
  outputDir: './test-results',
  fullyParallel: false,
  forbidOnly: !!process.env.CI,
  retries: 0,
  workers: 1,
  reporter: process.env.CI ? 'line' : [['list']],
  expect: { timeout: 10_000 },
  use: { trace: 'off', screenshot: 'only-on-failure', actionTimeout: 10_000 },
  projects: [
    {
      name: 'maquette',
      testDir: './e2e/maquette',
      // CI runs this project in parts (`--shard`): split by test, not by file, so that the two
      // largest files do not each weigh on one part. With one worker, the order stays the same.
      fullyParallel: true,
      use: { ...desktop, baseURL: `http://127.0.0.1:${PORTS.maquette}` },
    },
    {
      name: 'mobile',
      testDir: './e2e/mobile',
      fullyParallel: true,
      use: { ...phone, baseURL: `http://127.0.0.1:${PORTS.mobile}` },
    },
    {
      name: 'demo',
      testDir: './e2e/demo',
      fullyParallel: true,
      use: { ...desktop, baseURL: `http://127.0.0.1:${PORTS.demo}` },
    },
    {
      name: 'reel',
      testDir: './e2e/reel',
      timeout: 240_000,
      use: { ...desktop, ...withToken, baseURL: `http://127.0.0.1:${PORTS.reel}` },
    },
    {
      name: 'captures',
      testDir: './e2e/captures',
      timeout: 360_000,
      use: { ...desktop, ...withToken, timezoneId: MORNING, deviceScaleFactor: 2, baseURL: `http://127.0.0.1:${PORTS.captures}` },
    },
  ],
  webServer: servers,
});
