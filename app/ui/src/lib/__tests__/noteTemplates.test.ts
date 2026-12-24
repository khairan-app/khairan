// Placeholders of note templates (#1172): filled when the template is used, in either language.
import { describe, expect, it } from 'vitest';
import { longDate, time } from '../format';
import { fillPlaceholders } from '../noteTemplates.svelte';

const AT = new Date('2026-03-02T14:05:00');

describe('fillPlaceholders', () => {
  const date = longDate('2026-03-02');
  const hour = time(AT.toISOString());

  it('fills the French and the English names, whatever the language', () => {
    expect(fillPlaceholders('{date} {heure} {titre} | {date} {time} {title}', 'Cygne', AT)).toBe(`${date} ${hour} Cygne | ${date} ${hour} Cygne`);
  });
  it('leaves anything else between braces as typed', () => {
    expect(fillPlaceholders('{nom} {Date} { date } {{date}} {}', '', AT)).toBe(`{nom} {Date} { date } {${date}} {}`);
  });
  it('gives nothing for the title of a note without one, and never reads a title as a pattern', () => {
    expect(fillPlaceholders('[{titre}]', '', AT)).toBe('[]');
    expect(fillPlaceholders('{title}', '$& {date}', AT)).toBe('$& {date}');
  });
});
