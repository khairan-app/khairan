// What the « Licences » page of the phone app shows (`src/mobile/licences.ts`): every free project that the app holds, with the
// text of its licence. Gathered from the app itself each time it is built, so that no list is kept by hand but `byHand.ts`.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import type { Plugin } from 'vite';
import type { Licences, Project } from '../src/mobile/licences.ts';
import { byHand } from './byHand.ts';
import { apache, bsd3, mit, mpl } from './texts.ts';

/** A project, before each text is written once. */
export type Found = Omit<Project, 'texts'> & { texts: string[] };

const LICENCE_FILE = /^(licen[sc]e|copying|copyright|notice|unlicense)/i;

/** The texts that a package comes with. When its authors leave the choice and MIT is one of them, that one alone. */
function textsIn(folder: string, licence: string): string[] {
  const files = readdirSync(folder).filter((f) => LICENCE_FILE.test(f) && statSync(join(folder, f)).isFile());
  const mits = / AND /.test(licence) || !/\bMIT\b/.test(licence) ? [] : files.filter((f) => /mit/i.test(f));
  return (mits.length ? mits : files).sort().map((f) => readFileSync(join(folder, f), 'utf8'));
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

/** The crates in the program `app` of this workspace, on one system: neither those that only build it, nor ours. */
export function cratesOf(app: string, target: string): Found[] {
  const cargo = (...args: string[]) => execFileSync('cargo', args, { cwd: import.meta.dirname, encoding: 'utf8', maxBuffer: 2 ** 28 });
  const tree = cargo('tree', '--locked', '-p', app, '--target', target, '-e', 'normal,no-proc-macro', '--prefix', 'none', '-f', '{p}');
  const used = new Set(tree.split('\n').map((line) => line.replace(/ \(.*/, '')));
  const { packages } = JSON.parse(cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', target)) as { packages: Crate[] };
  const crates = packages.filter((c) => c.source && used.has(`${c.name} v${c.version}`));
  const own = new Map(crates.map((c) => [c, textsIn(dirname(c.manifest_path), c.license ?? '')]));
  return crates.map((c) => {
    const licence = c.license ?? '';
    // Without its text: that of a crate of the same repository, or the standard one.
    const besides = () => crates.filter((o) => o.repository && o.repository === c.repository);
    const alike = () => own.get(besides().find((o) => o.license === c.license && own.get(o)!.length)!);
    const authors = () => (c.authors.length ? c.authors : [...new Set(besides().flatMap((o) => o.authors))]);
    const texts = own.get(c)!.length ? own.get(c)! : (alike() ?? standard(licence, authors()));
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
    return { name: p.name, version: p.version, licence, url: at ? page(at) : `https://www.npmjs.com/package/${p.name}`, texts: textsIn(folder, licence) };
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

/** What the program `app` holds, built for `target`, and its page, made of `modules`. Without a target, for a browser: no crate, and
 * what is written by hand for every system. */
export function allOf(app: string, target: string | undefined, modules: string[]): Licences {
  const system = target && (target.includes('android') ? 'android' : 'ios');
  const mine = byHand().filter((p) => !system || !p.on || p.on === system);
  return gathered([...mine, ...packagesOf(modules), ...(target ? cratesOf(app, target) : [])]);
}

/** Writes `licences.json` beside the page. Tauri says which system the app is built for. */
export function licences(app: string): Plugin {
  return {
    name: 'khairan-licences',
    apply: 'build',
    generateBundle(_, bundle) {
      const modules = Object.values(bundle).flatMap((file) => (file.type === 'chunk' ? file.moduleIds : []));
      this.emitFile({ type: 'asset', fileName: 'licences.json', source: JSON.stringify(allOf(app, process.env.TAURI_ENV_TARGET_TRIPLE, modules)) });
    },
  };
}
