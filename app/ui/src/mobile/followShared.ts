// What the user shared from another app: a note that came in is shown (Android) or told (iPhone, and during a
// recording), files of notes open the import.
import { tick } from 'svelte';
import { t } from '../lib/i18n.svelte';
import { dismissToast, toast, toastError } from '../lib/ui.svelte';
import { closeLayers, onTop, push } from './nav.svelte';
import { given } from './notesImport.svelte';
import { tn } from './numbers';
import { rec } from './recording.svelte';
import { onShared, takeShared, type Taken } from './shared';

/** Above the page, with nothing open over it: what is typed under stays. */
async function open(what: Parameters<typeof push>[0]): Promise<void> {
  closeLayers();
  rec.open = false;
  await tick();
  onTop();
  push(what);
}

/** Errors told one by one, which stay until closed: past it, the rest is a count. */
const TOLD = 3;

function tell(failed: string[]): void {
  const all = [...new Set(failed)];
  const told = all.length > TOLD ? all.slice(0, TOLD - 1) : all;
  for (const why of told) toast(why, 'err');
  if (told.length < all.length) toast(t('{n} autres éléments n’ont pas été gardés.', { n: all.length - told.length }), 'err');
}

/** The message of the last note that came: the next one takes its place. */
let arrived = 0;

async function show({ notes, show, import: files, failed }: Taken): Promise<void> {
  tell(failed);
  const last = show ?? notes.at(-1);
  // The recording's screen is not left for a note.
  if (last !== undefined && (show === null || rec.open)) {
    const run = () => void open({ kind: 'note', id: last }).catch(toastError);
    dismissToast(arrived);
    arrived = toast(tn(notes.length, 'Une note est arrivée.', '{n} notes sont arrivées.'), 'ok', { duration: 10_000, action: { label: t('Ouvrir'), run } });
  } else if (show !== null) await open({ kind: 'note', id: show });
  if (files) {
    void given();
    await open({ kind: 'import' });
  }
}

export function followShared(): () => void {
  let last: Promise<unknown> = Promise.resolve();
  // One after the other: two looks at once would show the same page twice.
  return onShared(() => (last = last.then(async () => show(await takeShared())).catch(toastError)));
}
