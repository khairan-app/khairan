// #1287: the user reads « Vérification avec le code et les outils » and « application en ligne de
// commande », never « Corrélation » or « CLI ». In the code, « correlation » stays the name of the
// feature, so only what reaches the user is read: the two languages of the interface, and the
// French and English texts of the Rust code.

import { readdirSync, readFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import { describe, expect, it } from 'vitest';
import en from '../i18n/en/index';

const FORBIDDEN_FR = /corr[eéè]l|\bCLI\b/i;
const FORBIDDEN_EN = /correlat|\bCLI\b/i;

/** Product names. */
const PRODUCTS = /Gemini CLI/g;
/** Hidden search words of the command palette: the old words still find their screens. */
const SEARCH_WORDS = new Set(['préférences configuration corrélation budget', 'préférences configuration cli']);

describe('interface texts', () => {
  it('use neither « Corrélation » nor « CLI » alone, in French or in English', () => {
    const found = Object.entries(en)
      .filter(([fr]) => !SEARCH_WORDS.has(fr))
      .filter(([fr, english]) => FORBIDDEN_FR.test(fr.replace(PRODUCTS, '')) || FORBIDDEN_EN.test(String(english).replace(PRODUCTS, '')));
    expect(found).toEqual([]);
  });
});

const root = join(__dirname, '../../../../..');

/** Instructions sent to the agent: they keep their words (#1287). */
const AGENT_TEXTS = new Set(['crates/khairan-core/src/prompts.rs', 'crates/khairan-core/src/instructions.rs']);

function rustFiles(dir: string): string[] {
  return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((e) => {
    const path = `${dir}/${e.name}`;
    if (e.isDirectory()) return e.name === 'tests' ? [] : rustFiles(path);
    return path.endsWith('.rs') && !/tests\.rs$/.test(path) && !AGENT_TEXTS.has(path) ? [path] : [];
  });
}

/** The string literals of a file, without its comments, log messages and unit tests. */
function literals(file: string): string[] {
  const code = readFileSync(join(root, file), 'utf8').split(/^\s*#\[cfg\(test\)\]\s*\n\s*(?:pub(?:\(crate\))? )?mod /m)[0];
  return code
    .split('\n')
    .filter((l) => !/^\s*\/\/|tracing::/.test(l))
    .flatMap((l) => l.match(/"(?:\\.|[^"\\])*"/g) ?? []);
}

describe('texts of the Rust code', () => {
  const files = ['crates/khairan-core/src', 'crates/khairan-cli/src', 'app/src-tauri/src'].flatMap(rustFiles);

  it('use neither « Corrélation » nor « CLI » alone, in French or in English', () => {
    const table = 'crates/khairan-core/src/i18n_messages.rs';
    expect(files).toContain(table);
    const found = files.flatMap((file) => {
      // The translation table holds sentences only; elsewhere, a lower-case « correlat… » is a
      // command, a job, a setting or a column.
      const forbidden = file === table ? /corr[eéè]l|Correlat|correlat|\bCLI\b/ : /[Cc]orr[éè]l|\bCorrelat|\bCLI\b/;
      return literals(file)
        .filter((s) => forbidden.test(s.replace(PRODUCTS, '')))
        .map((s) => `${relative('.', file)}: ${s}`);
    });
    expect(found).toEqual([]);
  });
});
