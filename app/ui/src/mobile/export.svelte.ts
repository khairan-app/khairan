// The export being written (#1457), kept while the user looks elsewhere.
import { toastError } from '../lib/ui.svelte';
import { keepScreenOn, onExportProgress, shareExport, writeExport, type Exported } from './native';
import { isAndroid } from './system.svelte';

let writing = $state(false);
let progress = $state.raw({ done: 0, total: 0 });
/** Android: written, waiting to be saved or sent. */
let ready = $state.raw<Exported | null>(null);

export const exporting = {
  get writing() {
    return writing;
  },
  get progress() {
    return progress;
  },
  get ready() {
    return ready;
  },
  forget: () => void (ready = null),
};

export async function startExport(confidential: boolean): Promise<void> {
  if (writing) return;
  writing = true;
  ready = null;
  progress = { done: 0, total: 0 };
  const off = onExportProgress((p) => (progress = p));
  // The screen off, the system would stop the app half way.
  void keepScreenOn(true).catch(() => {});
  try {
    const done = await writeExport(confidential);
    // The iPhone's own sheet also saves to « Fichiers ».
    if (done && isAndroid) ready = done;
    else if (done) await shareExport();
  } catch (e) {
    toastError(e);
  } finally {
    off();
    writing = false;
    void keepScreenOn(false).catch(() => {});
  }
}
