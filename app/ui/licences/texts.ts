// The texts of licences kept here (`texts/`): for what comes without its own.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const read = (...path: string[]) => readFileSync(join(import.meta.dirname, ...path), 'utf8').replaceAll('\r', '');
export const text = (name: string) => read('texts', name);
const heldBy = (name: string, holder: string) => text(name).replace('{holder}', () => holder);

export const khairan = () => read('../../../LICENSE');
export const apache = () => text('Apache-2.0.txt');
export const mpl = () => text('MPL-2.0.txt');
export const mit = (holder: string) => heldBy('MIT.txt', holder);
/** Its first line ends the name with a full stop. */
export const bsd3 = (holder: string) => heldBy('BSD-3-Clause.txt', holder.replace(/\.$/, ''));
