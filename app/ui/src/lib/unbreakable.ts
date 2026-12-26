// French puts a space before « : ; ? ! % », inside « », and between a number and its unit. A line that breaks there starts with a
// lone sign, or parts « 14 » from « h »: often on a phone. These spaces become ones a line never breaks at: a thin one before
// « ; ? ! » and inside « », a whole one before « : % » and a unit.

const THIN = '$1\u202f';
const WHOLE = '$1\u00a0';
const END = '(?:[\\s.,:;?!)»…]|$)';
const THINLY = new RegExp(`(\\S) (?=[;?!»]${END})`, 'g');
const WHOLLY = new RegExp(`(\\S) (?=[:%€]${END})`, 'g');

export function unbreakable(text: string): string {
  return text
    .replace(THINLY, THIN)
    .replace(/(«) (?=\S)/g, THIN)
    .replace(WHOLLY, WHOLE)
    .replace(/([\d}]) (?=(?:h|min|s|Ko|Mo|Go)(?![\p{L}\p{N}’']))/gu, WHOLE);
}
