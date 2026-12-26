// The order of a meeting's notes, as the core reads them (`Db::notes`): the instant each was started, to the second (a time keeps
// the offset of when it was written), then its number.
import type { Note } from './types';

type Line = Pick<Note, 'ts' | 'id'>;
const second = (n: Line) => Math.floor(Date.parse(n.ts) / 1000) || 0;
export const byStart = (a: Line, b: Line): number => second(a) - second(b) || a.id - b.id;
