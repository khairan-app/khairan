// One line of a note read as plain text, as the core reads it for lists and for the title of a note
// without one (`plain_line`, `crates/khairan-core/src/db/plain_line.rs`): the lists get it from the
// core already; the editor's own label, a search hit's excerpt and the fake backend (`mock.ts`) read
// it here. Both follow the cases of `fixtures/notes/plain-lines.json`, and read a line in time
// linear in its length, whatever it holds. Characters are code points, classes are Rust's
// (`char::is_whitespace`: White_Space, `char::is_alphanumeric`: Alphabetic or a number).

const SPACE = /^\p{White_Space}$/u;
const WORD = /^[\p{Alphabetic}\p{N}]$/u;
const PUNCTUATION = /^[!-/:-@[-`{-~]$/;
const isSpace = (c: string | undefined) => c === undefined || SPACE.test(c);
const isWord = (c: string | undefined) => c !== undefined && WORD.test(c);
// Loops, not `/…+$/` regexes: V8 retries those from every position (quadratic on a long run of spaces).
// White_Space characters are all in the Basic Multilingual Plane: one UTF-16 unit each.
const trimStart = (s: string) => {
  let i = 0;
  while (i < s.length && SPACE.test(s[i])) i++;
  return s.slice(i);
};
const trimEnd = (s: string) => {
  let i = s.length;
  while (i > 0 && SPACE.test(s[i - 1])) i--;
  return s.slice(0, i);
};
const trim = (s: string) => trimEnd(trimStart(s));
/** `s` without the run of `#` at its end. */
const trimClosingHashes = (s: string) => {
  let i = s.length;
  while (i > 0 && s[i - 1] === '#') i--;
  return s.slice(0, i);
};

/** At most this many digits make an ordered list mark, as CommonMark. */
const LIST_DIGITS = 9;

/** A line is read up to this many characters (code points), as the core's `READ_CHARS`. */
export const READ_CHARS = 4_096;

/** One line of a note as plain text, trimmed: its first `READ_CHARS` characters (see the core's `plain_line`). */
export function plainLine(line: string): string {
  const s = line.startsWith('\ufeff') ? line.slice(1) : line;
  let end = 0;
  for (let k = 0; k < READ_CHARS && end < s.length; k++) end += (s.codePointAt(end) ?? 0) > 0xffff ? 2 : 1;
  return readLine(s.slice(0, end));
}

/** `line` as plain text, read whole: see `plainLine`. Exported for its tests. */
export function readLine(line: string): string {
  const rest = blockText(trim(line));
  if (rest === null) return '';
  return trim(inlineText(rest));
}

/** `line` (trimmed) without its block marks, or null when it is only a mark. */
function blockText(line: string): string | null {
  let s = line;
  for (;;) {
    const before = s.length;
    if (s.startsWith('>')) s = trimStart(s.slice(1));
    s = listMark(s) ?? s;
    if (s.length === before) break;
  }
  if (isFence(s) || ['-', '*', '_', '='].some((c) => only(s, c))) return null;
  let hashes = 0;
  while (hashes < 7 && s[hashes] === '#') hashes++;
  if (hashes >= 1 && hashes <= 6 && isSpace(firstChar(s.slice(hashes)))) {
    s = trim(s.slice(hashes));
    // A closing run: `# Titre ##`, not `# C#`.
    const end = trimClosingHashes(s);
    if (end === '' || isSpace(lastChar(end))) s = trimEnd(end);
  }
  return s;
}

const firstChar = (s: string): string | undefined => s.codePointAt(0) !== undefined ? String.fromCodePoint(s.codePointAt(0)!) : undefined;
const lastChar = (s: string): string | undefined => (s === '' ? undefined : [...s.slice(-2)].at(-1));

/** Whether `s` is three or more `c` and nothing else but spaces. */
function only(s: string, c: string): boolean {
  let count = 0;
  for (const x of s) {
    if (x === c) count++;
    else if (!SPACE.test(x)) return false;
  }
  return count >= 3;
}

/** Whether `s` opens or closes a fenced code block: three or more `` ` `` (then no `` ` ``) or `~`. */
function isFence(s: string): boolean {
  let backticks = 0;
  while (s[backticks] === '`') backticks++;
  return (backticks >= 3 && !s.slice(backticks).includes('`')) || s.startsWith('~~~');
}

/** `s` after a list item mark and the task box after it, if it starts with one followed by a space or nothing. */
function listMark(s: string): string | null {
  let digits = 0;
  while (digits <= LIST_DIGITS && s[digits] >= '0' && s[digits] <= '9') digits++;
  let mark: number;
  if (s[0] === '-' || s[0] === '+' || s[0] === '*') mark = 1;
  else if (digits >= 1 && digits <= LIST_DIGITS && (s[digits] === '.' || s[digits] === ')')) mark = digits + 1;
  else return null;
  const after = s.slice(mark);
  if (!isSpace(firstChar(after))) return null;
  const rest = trimStart(after);
  for (const task of ['[ ]', '[x]', '[X]']) {
    if (rest.startsWith(task) && isSpace(firstChar(rest.slice(task.length)))) return trimStart(rest.slice(task.length));
  }
  return rest;
}

const NONE = Number.MAX_SAFE_INTEGER;

/** The inline text of `s`: see `plainLine`. Where what each character opens closes is found once, before reading. */
function inlineText(s: string): string {
  const chars = [...s];
  const n = chars.length;
  const escaped = chars.map(() => false);
  for (let i = 1; i < n; i++) escaped[i] = chars[i - 1] === '\\' && !escaped[i - 1];
  const nextAngle = new Array<number>(n + 1).fill(n);
  for (let i = n - 1; i >= 0; i--) nextAngle[i] = chars[i] === '>' ? i : nextAngle[i + 1];
  // The closing bracket of each unescaped opening one (balanced), or NONE.
  const pairs = (open: string, close: string) => {
    const closes = new Array<number>(n).fill(NONE);
    const stack: number[] = [];
    for (let i = 0; i < n; i++) {
      if (escaped[i]) continue;
      if (chars[i] === open) stack.push(i);
      else if (chars[i] === close && stack.length) closes[stack.pop()!] = i;
    }
    return closes;
  };
  const bracketClose = pairs('[', ']');
  const parenClose = pairs('(', ')');
  // Backtick runs: a run opens a code span closed by the next run of the same length. An escaped
  // backtick is text, the rest of its run a run.
  const runs: [number, number][] = [];
  for (let i = 0; i < n; ) {
    if (chars[i] === '`') {
      let len = 0;
      while (chars[i + len] === '`') len++;
      if (!escaped[i]) runs.push([i, len]);
      else if (len > 1) runs.push([i + 1, len - 1]);
      i += len;
    } else i++;
  }
  const byLen = new Map<number, number[]>();
  for (const [start, len] of runs) {
    const queue = byLen.get(len);
    if (queue) queue.push(start);
    else byLen.set(len, [start]);
  }
  const heads = new Map<number, number>();
  const codeClose = new Map<number, number>();
  let after = 0;
  for (const [start, len] of runs) {
    if (start < after) continue;
    const queue = byLen.get(len)!;
    let h = heads.get(len) ?? 0;
    while (h < queue.length && queue[h] <= start) h++;
    if (h < queue.length) {
      codeClose.set(start, queue[h]);
      after = queue[h] + len;
      h++;
    }
    heads.set(len, h);
  }

  const link = (i: number, to: number): [number, number] | null => {
    const o = chars[i] === '!' ? i + 1 : i;
    if (o >= to || chars[o] !== '[') return null;
    const close = bracketClose[o];
    if (close === NONE || close + 1 >= to || chars[close + 1] !== '(') return null;
    const end = parenClose[close + 1];
    return end < to ? [close, end + 1] : null;
  };

  const text = (from: number, to: number): string => {
    let out = '';
    let i = from;
    while (i < to) {
      const c = chars[i];
      if (c === '\\' && i + 1 < to && PUNCTUATION.test(chars[i + 1])) {
        out += chars[i + 1];
        i += 2;
      } else if (c === '`') {
        let len = 0;
        while (i + len < to && chars[i + len] === '`') len++;
        const close = codeClose.get(i);
        if (close !== undefined && close + len <= to) {
          out += codeText(chars.slice(i + len, close));
          i = close + len;
        } else {
          out += chars.slice(i, i + len).join('');
          i += len;
        }
      } else if (c === '*' || c === '_' || c === '~') {
        let run = 0;
        while (i + run < to && chars[i + run] === c) run++;
        const before = i > from ? chars[i - 1] : undefined;
        const next = i + run < to ? chars[i + run] : undefined;
        const mark =
          c === '~' ? run === 2 && !(isSpace(before) && isSpace(next)) : !(isSpace(before) && isSpace(next)) && !(isWord(before) && isWord(next));
        if (!mark) out += chars.slice(i, i + run).join('');
        i += run;
      } else if (c === '[' || c === '!') {
        const l = link(i, to);
        if (l) {
          out += text(c === '!' ? i + 2 : i + 1, l[0]);
          i = l[1];
        } else {
          out += c;
          i++;
        }
      } else if (c === '<') {
        const close = Math.min(nextAngle[i + 1], to);
        if (close < to && autolink(chars, i + 1, close)) {
          out += chars.slice(i + 1, close).join('');
          i = close + 1;
        } else {
          out += c;
          i++;
        }
      } else if (c === 'h' && (i === from || !isWord(chars[i - 1])) && bareAddress(chars, i, to)) {
        // To the next space, without the emphasis marks that close around it.
        let end = i;
        while (end < to && !SPACE.test(chars[end])) end++;
        while (chars[end - 1] === '*' || chars[end - 1] === '_' || chars[end - 1] === '~') end--;
        out += chars.slice(i, end).join('');
        i = end;
      } else {
        out += c;
        i++;
      }
    }
    return out;
  };
  return text(0, n);
}

/** A code span's text: as typed, one space each side left out when both are there and it is not only spaces. */
function codeText(inside: string[]): string {
  const strip = inside.length >= 2 && inside[0] === ' ' && inside[inside.length - 1] === ' ' && inside.some((c) => c !== ' ');
  return (strip ? inside.slice(1, -1) : inside).join('');
}

/**
 * Whether `chars[from..to]`, an autolink's inside, is a URI (`scheme:` then no space) or an email
 * address, without `<` or a space (read once: the insides of successive `<` do not overlap past
 * their first space or `<`).
 */
function autolink(chars: string[], from: number, to: number): boolean {
  if (from === to) return false;
  let at = false;
  for (let i = from; i < to; i++) {
    if (SPACE.test(chars[i]) || chars[i] === '<') return false;
    if (chars[i] === '@') at = true;
  }
  let scheme = 0;
  while (from + scheme < to && /^[A-Za-z0-9+.-]$/.test(chars[from + scheme])) scheme++;
  return (scheme >= 2 && scheme <= 32 && chars[from + scheme] === ':') || at;
}

/** Whether `chars[i..to]` starts with a bare web address (`http://` or `https://`). */
function bareAddress(chars: string[], i: number, to: number): boolean {
  return ['http://', 'https://'].some((p) => i + p.length <= to && chars.slice(i, i + p.length).join('') === p);
}
