import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

// The two READMEs, the pages of docs/guide/ (#1330) and the privacy policy: the READMEs stay short, every
// relative link and `#anchor` leads somewhere, and the two languages have the same pages and headings.

const root = join(__dirname, '../../../../..');
const read = (file: string) => readFileSync(join(root, file), 'utf8');
const guide = existsSync(join(root, 'docs/guide'))
  ? readdirSync(join(root, 'docs/guide'))
      .filter((f) => f.endsWith('.md'))
      .map((f) => `docs/guide/${f}`)
  : [];
const pages = [...guide, 'docs/privacy-policy.md', 'docs/privacy-policy.fr.md'];
const readmes = ['README.md', 'README.fr.md'];
const files = [...readmes, ...pages];
const english = files.filter((f) => !f.endsWith('.fr.md'));
const french = (file: string) => file.replace(/\.md$/, '.fr.md');

const withoutFences = (text: string) => text.replace(/^([ \t]*)```[\s\S]*?^\1```[ \t]*$/gm, '');
const headings = (text: string) => [...withoutFences(text).matchAll(/^(#{1,6}) +(.+?) *$/gm)].map((m) => ({ level: m[1].length, title: m[2] }));

/** The anchors GitHub gives the headings: lower case, accents kept, no punctuation, spaces as hyphens, `-1` for a repeat. */
function anchors(file: string): Set<string> {
  const seen = new Map<string, number>();
  return new Set(
    headings(read(file)).map(({ title }) => {
      const slug = title
        .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')
        .toLowerCase()
        .replace(/[^\p{L}\p{M}\p{N} _-]/gu, '')
        .replace(/ /g, '-');
      const n = seen.get(slug) ?? 0;
      seen.set(slug, n + 1);
      return n ? `${slug}-${n}` : slug;
    }),
  );
}

/** Relative targets of the Markdown links and of the HTML `href` / `src`, code left out. */
function links(file: string): string[] {
  const prose = withoutFences(read(file)).replace(/(`+)(?!`)([\s\S]*?[^`])\1(?!`)/g, '');
  return [...prose.matchAll(/\]\(([^)\s]+)\)|(?:href|src)="([^"]+)"/g)].map((m) => m[1] ?? m[2]).filter((t) => !/^[a-z]+:/i.test(t));
}

describe('READMEs, docs/guide and the privacy policy', () => {
  it.each(files)('has no broken relative link or anchor: %s', (file) => {
    const broken = links(file).filter((target) => {
      const [path, anchor] = target.split('#');
      const to = path ? resolve(root, dirname(file), path) : resolve(root, file);
      if (!existsSync(to)) return true;
      return anchor !== undefined && !anchors(to.slice(root.length + 1)).has(decodeURIComponent(anchor));
    });
    expect(broken).toEqual([]);
  });

  // GitHub splits a row on every `|` not written `\|`, even inside code, and drops the extra cells.
  it.each(files)('has no table row with more cells than its header: %s', (file) => {
    const cells = (row: string) => row.split(/(?<!\\)\|/).length;
    const tables = withoutFences(read(file)).match(/(?:^\|.*\n)+/gm) ?? [];
    const cut = tables.flatMap((table) => {
      const [header, ...rows] = table.trimEnd().split('\n');
      return rows.filter((row) => cells(row) !== cells(header)).map((row) => row.slice(0, 40));
    });
    expect(cut).toEqual([]);
  });

  it('has every page in both languages', () => {
    expect(guide.length).toBeGreaterThan(0);
    expect(pages.filter((f) => f.endsWith('.fr.md')).sort()).toEqual(english.filter((f) => f.startsWith('docs/')).map(french).sort());
  });

  it.each(english)('has the same headings, level by level, in French: %s', (file) => {
    const levels = (f: string) => headings(read(f)).map((h) => h.level);
    expect(levels(french(file))).toEqual(levels(file));
  });

  it.each(readmes)('keeps %s under 250 lines', (file) => {
    expect(read(file).split('\n').length).toBeLessThan(250);
  });
});
