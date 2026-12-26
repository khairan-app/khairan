import { existsSync, readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { expect, it } from 'vitest';

// The phone app refuses every command of the core that is not in `ALLOWED` (app/mobile/src/commands.rs).
// A page that calls another one works in a browser, on the fake backend, and fails on a phone.

const SRC = join(__dirname, '../..');
const RUST = readFileSync(join(SRC, '../../mobile/src/commands.rs'), 'utf8');
const allowed = new Set([...RUST.slice(RUST.indexOf('ALLOWED: &[&str]'), RUST.indexOf('\n];')).matchAll(/^ {4}"(\w+)"/gm)].map((m) => m[1]));

/** Shared code the phone loads for something else: these calls are behind menus and windows a phone does not have. */
const COMPUTER_ONLY: Record<string, string[]> = {
  'lib/meetingActions.svelte.ts': ['correlate', 'regenerate_report'],
  'lib/prefs.svelte.ts': ['get_permissions'],
  'lib/projects.svelte.ts': ['suggest_project'],
  'lib/exporting.ts': ['print_window', 'save_export'],
  'lib/components/BulkTagDialog.svelte': ['tag_meetings'],
};
const COMPUTER_FILES = ['lib/stenoFiles.svelte.ts', 'lib/extracts.ts'];

function loaded(): string[] {
  const seen = new Set<string>();
  const todo = [join(SRC, 'mobile/main.ts')];
  while (todo.length) {
    const f = todo.pop()!;
    if (seen.has(f) || /mock(-data)?\.ts$/.test(f)) continue;
    seen.add(f);
    for (const m of readFileSync(f, 'utf8').matchAll(/(?:import|from)\s*\(?\s*['"](\.[^'"]+)['"]/g)) {
      const base = join(dirname(f), m[1]);
      const found = [base, `${base}.ts`, `${base}.svelte`, join(base, 'index.ts')].find((x) => /\.(ts|svelte)$/.test(x) && existsSync(x));
      if (found) todo.push(found);
    }
  }
  return [...seen];
}
/** Method of `api` → the command it calls. */
function methods(): Map<string, string> {
  const src = readFileSync(join(SRC, 'lib/api.ts'), 'utf8');
  const body = src.slice(src.indexOf('export const api = {'));
  const keys = [...body.matchAll(/^ {2}(?:async )?(\w+)\s*[:(]/gm)];
  return new Map(keys.flatMap((k, i) => {
    const cmd = /\b(?:call|invoke)\b.*?\(\s*'(\w+)'/s.exec(body.slice(k.index, keys[i + 1]?.index))?.[1];
    return cmd ? [[k[1], cmd] as const] : [];
  }));
}

it('a phone may call every command its pages use', () => {
  const commands = methods();
  expect(commands.get('resolveWikilinks')).toBe('resolve_wikilinks');
  const missing: string[] = [];
  for (const f of loaded()) {
    const file = relative(SRC, f).replaceAll('\\', '/');
    if (file === 'lib/api.ts' || COMPUTER_FILES.includes(file)) continue;
    for (const m of readFileSync(f, 'utf8').matchAll(/\bapi\s*\.(\w+)/g)) {
      const cmd = commands.get(m[1]);
      if (cmd && !allowed.has(cmd) && !COMPUTER_ONLY[file]?.includes(cmd)) missing.push(`${cmd} (${file})`);
    }
  }
  expect([...new Set(missing)]).toEqual([]);
});
