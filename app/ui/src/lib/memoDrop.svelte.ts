// Routes Tauri window-level file drops to an open note editor (#1095) instead of the meeting
// recording/transcript importer (`recordingImport.svelte.ts`). Only one note editor is mounted at
// a time; unregistering restores the window-wide importer.

export type MemoDropHandler = {
  onDrag(over: boolean): void;
  onDrop(paths: string[]): void;
};

let active: MemoDropHandler | null = null;

/** Registers the open note editor as the drop target while it is mounted. */
export function registerMemoDrop(handler: MemoDropHandler): () => void {
  active = handler;
  return () => {
    if (active === handler) active = null;
  };
}

export function memoDropActive(): boolean {
  return active !== null;
}

export function dispatchMemoDrag(over: boolean): boolean {
  if (!active) return false;
  active.onDrag(over);
  return true;
}

export function dispatchMemoDrop(paths: string[]): boolean {
  if (!active) return false;
  active.onDrag(false);
  active.onDrop(paths);
  return true;
}
