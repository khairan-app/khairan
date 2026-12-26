// The text of a note that came from another device names what is not here yet (`steno:file/~<uid>`, `steno:note/~<uid>`,
// `docs/contracts.md` §10): once the thing is here, the core writes its address in that text (`steno:file/12`). Nobody
// changed the note: whoever has it open goes on writing, with the new addresses.

const NAMED = /steno:([a-z]+)\/~[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}/g;

/** The addresses named in `before` that are local in `after`, when the two texts differ by nothing else; `null` otherwise. */
export function arrivals(before: string, after: string): Map<string, string> | null {
  if (!before.includes('/~')) return null;
  const found = new Map<string, string>();
  let from = 0;
  let at = 0;
  for (const named of before.matchAll(NAMED)) {
    const between = before.slice(from, named.index);
    if (!after.startsWith(between, at)) return null;
    at += between.length;
    from = named.index + named[0].length;
    if (after.startsWith(named[0], at)) {
      at += named[0].length;
      continue;
    }
    const local = new RegExp(`steno:${named[1]}/[^\\s()~]+`, 'y');
    local.lastIndex = at;
    const address = local.exec(after)?.[0];
    if (!address) return null;
    found.set(named[0], address);
    at += address.length;
  }
  return found.size && before.length - from === after.length - at && after.endsWith(before.slice(from)) ? found : null;
}

/** `text` with the addresses of `found`. */
export function withArrivals(text: string, found: ReadonlyMap<string, string>): string {
  return found.size && text.includes('/~') ? text.replace(NAMED, (named) => found.get(named) ?? named) : text;
}
