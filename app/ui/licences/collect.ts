// Every free project that the app holds, with the text of its licence: on a phone, a page shows them (`src/mobile/licences.ts`);
// on a computer, a file of each package has them. Gathered from the app itself each time it is built, so that no list is kept by
// hand but `byHand.ts`.
import { execFileSync } from 'node:child_process';
import { type Dirent, readdirSync, readFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
import type { Plugin } from 'vite';
import type { Licences, Project, System } from '../src/mobile/licences.ts';
import { byHand, notHeld, said } from './byHand.ts';
import { apache, bsd3, mit, mpl } from './texts.ts';

/** A project, before each text is written once. */
export type Found = Omit<Project, 'texts'> & { texts: string[] };

const LICENCE_FILE = /(^|[-_.])(licen[sc]e|copying|copyright|notice|unlicense|patents)([-_.]|$)/i;
const CODE = /\.(c|cc|cmake|cpp|css|h|hpp|html|js|json|m|mjs|py|rs|sh|svg|toml|ts|ya?ml)$/i;
/** What tries a package, builds it or explains it: not in the app. */
const ASIDE = /^(\..*|node_modules|benches|ci|cmake|docs?|documentation|examples?|fuzz|tests?)$/i;

/** The paths of the licences in `folder`, a package: its own, then those of what it holds of others, each in a folder of its own. */
function licenceFiles(folder: string, name: string, at = ''): string[] {
  const here = readdirSync(join(folder, at), { withFileTypes: true }).filter((e) => !notHeld.includes(join(name, at, e.name).replaceAll('\\', '/')));
  // A folder « LICENSES » holds nothing else.
  const files = here.filter((e) => !e.isDirectory() && (/^licen[sc]es$/i.test(basename(at)) || (LICENCE_FILE.test(e.name) && !CODE.test(e.name))));
  const folders = here.filter((e) => e.isDirectory() && !ASIDE.test(e.name));
  const names = (all: Dirent[]) => all.map((e) => join(at, e.name)).sort();
  return [...names(files), ...names(folders).flatMap((f) => licenceFiles(folder, name, f))];
}

/** The texts that a package comes with: its own, and those of what it holds of others. When its authors leave the choice and MIT is
 * one of them, that one alone. */
function textsIn(folder: string, name: string, licence: string): { own: string[]; others: string[] } {
  const files = licenceFiles(folder, name);
  const own = files.filter((f) => dirname(f) === '.');
  const mits = / AND /.test(licence) || !/\bMIT\b/.test(licence) ? [] : own.filter((f) => /mit/i.test(f));
  const read = (all: string[]) => all.map((f) => readFileSync(join(folder, f), 'utf8'));
  return { own: read(mits.length ? mits : own), others: read(files.filter((f) => !own.includes(f))) };
}

/** The standard text of a licence, for a package that comes without its own. */
function standard(licence: string, authors: string[]): string[] {
  const names = licence.split(/[^\w.-]+/);
  if (names.includes('AND')) return [];
  if (names.includes('Apache-2.0')) return [apache()];
  const holder = authors.map((a) => a.replace(/ *<.*/, '')).join(', ');
  if (names.includes('MPL-2.0')) return [mpl()];
  if (!holder) return [];
  return names.includes('MIT') ? [mit(holder)] : names.includes('BSD-3-Clause') ? [bsd3(holder)] : [];
}

type Crate = { name: string; version: string; source: string | null; license: string | null; authors: string[]; repository: string | null; manifest_path: string };

/** The crates in these programs of the workspace, on one system: neither those that only build them, nor ours. */
export function cratesOf(programs: string[], target: string): Found[] {
  const cargo = (...args: string[]) => execFileSync('cargo', args, { cwd: import.meta.dirname, encoding: 'utf8', maxBuffer: 2 ** 28 });
  const tree = cargo('tree', '--locked', ...programs.flatMap((p) => ['-p', p]), '--target', target, '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}');
  const used = new Set(tree.split('\n').map((line) => line.replace(/ \(.*/, '')));
  const { packages } = JSON.parse(cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', target)) as { packages: Crate[] };
  const crates = packages.filter((c) => c.source && used.has(`${c.name} v${c.version}`));
  const held = new Map(crates.map((c) => [c, textsIn(dirname(c.manifest_path), c.name, c.license ?? '')]));
  return crates.map((c) => {
    const { holder, licence = c.license ?? '' } = said[c.name] ?? {};
    const { own, others } = held.get(c)!;
    // Without its text: that of a crate of the same repository, or the standard one.
    const besides = () => crates.filter((o) => o.repository && o.repository === c.repository);
    const alike = () => held.get(besides().find((o) => o.license === c.license && held.get(o)!.own.length)!)?.own;
    const authors = () => (holder ? [holder] : c.authors.length ? c.authors : [...new Set(besides().flatMap((o) => o.authors))]);
    const texts = [...(own.length ? own : (alike() ?? standard(licence, authors()))), ...others];
    return { name: c.name, version: c.version, licence, url: c.repository ?? `https://crates.io/crates/${c.name}`, texts };
  });
}

type Npm = { name: string; version: string; license?: string; repository?: string | { url: string } };

/** Where a package says that its code is: `git+https://….git`, `github:owner/name` or `owner/name`. */
export const page = (repository: string) =>
  repository
    .replace(/^(github:)?([\w.-]+\/[\w.-]+)$/, 'https://github.com/$2')
    .replace(/^(git\+)?(https|git|ssh):\/\/(git@)?/, 'https://')
    .replace(/\.git$/, '');

/** The npm packages that these modules come from. */
export function packagesOf(modules: string[]): Found[] {
  const folders = new Set(modules.map((id) => /^[^\0].*\/node_modules\/(@[^/]+\/)?[^/]+(?=\/)/.exec(id.replaceAll('\\', '/'))?.[0]).filter((f) => f !== undefined));
  return [...folders].map((folder) => {
    const p = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8')) as Npm;
    const licence = p.license ?? '';
    const at = typeof p.repository === 'string' ? p.repository : p.repository?.url;
    const { own, others } = textsIn(folder, p.name, licence);
    return { name: p.name, version: p.version, licence, url: at ? page(at) : `https://www.npmjs.com/package/${p.name}`, texts: [...own, ...others] };
  });
}

/** The packages in the sidecar of a Mac. `swift build` leaves them there: it comes first (`make sidecar`). */
export function swiftPackages(): Found[] {
  const sidecar = join(import.meta.dirname, '../../../audio/KhairanAudio');
  const { pins } = JSON.parse(readFileSync(join(sidecar, 'Package.resolved'), 'utf8')) as { pins: { location: string; state: { version: string } }[] };
  return pins.map(({ location, state }) => {
    const url = page(location);
    const name = basename(url);
    const { own, others } = textsIn(join(sidecar, '.build/checkouts', name), name, '');
    return { name, version: state.version, licence: said[name]?.licence ?? '', url, texts: [...own, ...others] };
  });
}

/** « MIT/Apache-2.0 » is how Cargo once wrote « MIT OR Apache-2.0 ». */
const written = (licence: string) => licence.replace(/^\(([^()]*)\)$/, '$1').replace(/ *\/ */g, ' OR ');

/** By name. A project is there once, whatever the number of its versions, and so is each text: hundreds share a few. Throws for one
 * that comes without its text. */
export function gathered(found: Found[]): Licences {
  const texts: string[] = [];
  const places = new Map<string, number>();
  const place = (text: string) => {
    const words = text.replace(/\s+/g, ' ').trim();
    if (!places.has(words)) places.set(words, texts.push(text.replace(/^\uFEFF|\r/g, '').trim()) - 1);
    return places.get(words)!;
  };
  const projects = new Map<string, Project>();
  for (const p of found) {
    if (!p.licence || (!p.texts.length && p.licence !== 'Public domain')) throw new Error(`The licence of ${p.name} is not known: say it in app/ui/licences/byHand.ts`);
    const { name, version, licence, url, on, downloaded } = { ...p, licence: written(p.licence) };
    const same = projects.get(`${name} ${licence} ${url}`);
    const own = p.texts.map(place);
    if (same) Object.assign(same, { version: `${same.version}, ${version}`, texts: [...new Set([...same.texts, ...own])] });
    else projects.set(`${name} ${licence} ${url}`, { name, version, licence, url, on, downloaded, texts: own });
  }
  return { projects: [...projects.values()].sort((a, b) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' })), texts };
}

const systemOf = (target: string): System =>
  (['android', 'ios', 'windows'] as const).find((s) => target.includes(s)) ?? (target.includes('darwin') ? 'macos' : 'linux');

/** What Cargo builds of the app for a system. */
export function programsFor(target: string): string[] {
  const system = systemOf(target);
  if (system === 'android' || system === 'ios') return ['khairan-mobile'];
  // The sidecar of a Mac is in Swift (`swiftPackages`), but for its echo cancellation.
  return ['khairan-app', 'khairan-cli', 'khairan-llm', system === 'macos' ? 'khairan-aec' : `khairan-audio-${system}`];
}

/** What the app holds, built for `target`, and its page, made of `modules`. Without a target, for a browser: no crate, and what is
 * written by hand for every system. */
export function allOf(target: string | undefined, modules: string[]): Licences {
  const system = target && systemOf(target);
  const mine = byHand().filter((p) => !system || !p.on || p.on.includes(system));
  return gathered([...mine, ...packagesOf(modules), ...(target ? cratesOf(programsFor(target), target) : []), ...(system === 'macos' ? swiftPackages() : [])]);
}

/** A file of text: what is held, then each text under the names of those that share it. */
export function asText({ projects, texts }: Licences, first: string): string {
  const named = projects.map((p) => `${[p.name, p.version].filter(Boolean).join(' ')}: ${p.licence}, ${p.url}`);
  const shared = texts.map((text, at) => ({ text, by: projects.filter((p) => p.texts.includes(at)).map((p) => p.name) }));
  shared.sort((a, b) => projects.findIndex((p) => p.name === a.by[0]) - projects.findIndex((p) => p.name === b.by[0]));
  const parts = shared.map(({ text, by }) => `${by.join(', ').replace(/(.{1,79})( |$)/g, '$1\n')}\n${text}`);
  return `${[`${first}\n\n${named.join('\n')}`, ...parts].join(`\n\n${'-'.repeat(80)}\n`)}\n`;
}

/** The file in the packages of the computer: `tauri.conf.json` says where it goes, and the workflows for the installer of Windows. */
export const LICENCES_FILE = 'third-party-licenses.txt';

/** Writes what the app holds beside the page, as it is built. Tauri says for which system. */
export function licences(fileName: string, write: (all: Licences) => string): Plugin {
  return {
    name: 'khairan-licences',
    apply: 'build',
    generateBundle(_, bundle) {
      const modules = Object.values(bundle).flatMap((file) => (file.type === 'chunk' ? file.moduleIds : []));
      this.emitFile({ type: 'asset', fileName, source: write(allOf(process.env.TAURI_ENV_TARGET_TRIPLE, modules)) });
    },
  };
}
