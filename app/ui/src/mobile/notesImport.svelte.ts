// « Importer des notes » (#1531) as it goes, kept while the user looks elsewhere.
import { t } from '../lib/i18n.svelte';
import type { MemoImportOutcome } from '../lib/types';
import { toast, toastError } from '../lib/ui.svelte';
import { cancelImport, discardFiles, giveFiles, onImportProgress, runImport, sharedPreview, type Destination, type FilesPreview } from './intake';
import { keepScreenOn } from './native';
import { tn } from './numbers';
import { lookAgain } from './shared';

export type Step =
  | { at: 'start' }
  | { at: 'reading'; done: number; total: number }
  | { at: 'preview'; found: FilesPreview }
  | { at: 'importing'; done: number; total: number; stopping: boolean }
  | { at: 'done'; outcome: MemoImportOutcome; stopped: boolean };

let step = $state.raw<Step>({ at: 'start' });
/** Each choice of files makes the one before it moot. */
let round = 0;
/** The pages that show it: with none, the end is told by a message. */
let shown = 0;

export const importing = {
  get step() {
    return step;
  },
  /** While a page shows it; left before the import itself, the files given are deleted. */
  show(): () => void {
    shown++;
    return () => {
      if (--shown === 0 && step.at !== 'importing') importing.forget();
    };
  },
  forget(): void {
    round++;
    step = { at: 'start' };
    // What was shared during the import opens it again.
    void discardFiles().then(lookAgain);
  },
};

export async function choose(files: File[]): Promise<void> {
  if (!files.length || step.at === 'importing') return;
  const mine = ++round;
  const goOn = () => mine === round;
  const total = files.reduce((sum, f) => sum + f.size, 0);
  step = { at: 'reading', done: 0, total };
  try {
    const found = await giveFiles(files, (done) => goOn() && (step = { at: 'reading', done, total }), goOn);
    if (found && goOn()) step = { at: 'preview', found };
  } catch (e) {
    if (!goOn()) return;
    importing.forget();
    toastError(e);
  }
}

/** Another app shared files of notes, which the app holds already (`shared.ts`). */
export async function given(): Promise<void> {
  if (step.at === 'importing') return;
  const mine = ++round;
  step = { at: 'reading', done: 0, total: 0 };
  try {
    const found = await sharedPreview();
    if (found && mine === round) step = { at: 'preview', found };
  } catch (e) {
    if (mine !== round) return;
    importing.forget();
    toastError(e);
  }
}

export async function start(to: Destination): Promise<void> {
  if (step.at !== 'preview') return;
  const { new_count, existing_count } = step.found;
  const total = new_count + existing_count;
  let stopping = false;
  step = { at: 'importing', done: 0, total, stopping };
  const off = onImportProgress((done) => step.at === 'importing' && (step = { ...step, done }));
  // The screen off, the system would stop the app half way.
  void keepScreenOn(true).catch(() => {});
  try {
    const outcome = await runImport(to, total);
    stopping = step.at === 'importing' && step.stopping;
    if (!outcome) return;
    step = { at: 'done', outcome, stopped: stopping };
    if (!shown) {
      const n = outcome.created.length;
      toast(n ? tn(n, '1 note importée.', '{n} notes importées.') : t('Aucune note importée.'), 'ok');
      importing.forget();
    }
  } catch (e) {
    importing.forget();
    toastError(e);
  } finally {
    off();
    void keepScreenOn(false).catch(() => {});
  }
}

export function stop(): void {
  if (step.at !== 'importing') return;
  step = { ...step, stopping: true };
  void cancelImport().catch(toastError);
}
