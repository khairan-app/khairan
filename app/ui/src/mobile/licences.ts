// « Licences »: the free projects that the app holds, each with the text of its licence. `licences/collect.ts` gathers them
// while the app is built.
export type System = 'android' | 'ios' | 'linux' | 'macos' | 'windows';
export type Project = {
  name: string;
  /** The app may hold several of them. */
  version?: string;
  /** As its authors name it, an SPDX expression most often. */
  licence: string;
  url: string;
  /** In the app of these systems only. */
  on?: System[];
  /** Not in the app: it is downloaded. */
  downloaded?: true;
  /** Their places in `Licences.texts`. */
  texts: number[];
};
export type Licences = { projects: Project[]; texts: string[] };

export async function readLicences(): Promise<Licences> {
  const answer = await fetch('licences.json');
  if (!answer.ok) throw new Error(`licences.json: ${answer.status}`);
  return answer.json();
}

/** What starts a line of its own: a point of a list, an owner, an address. */
const STARTS = /^([-*•]|\(?[0-9a-z]{1,3}[.)])\s|^(copyright\s*(\(c\)|©|&copy;|\d{4})|©|https?:)/i;
/** A line drawn across the page. */
const RULE = /^[-=_*#~]{4,}$/;

/**
 * A licence is laid out for 80 columns, twice those of a phone: its lines are put back together, so that each paragraph goes to
 * the edge of the screen. A line that ends well before the others is one of a title or of an address, and stays alone.
 */
export function paragraphs(text: string): string[] {
  const all: string[] = [];
  let going = '';
  const end = () => {
    if (going) all.push(going);
    going = '';
  };
  for (const raw of text.split('\n')) {
    const line = raw.trim();
    if (!line || RULE.test(line)) {
      end();
      continue;
    }
    if (STARTS.test(line)) end();
    going = going ? `${going} ${line}` : line;
    if (line.length < 45) end();
  }
  end();
  return all;
}
