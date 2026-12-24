// Routes Tauri window-level file drops to an open note editor (#1095) instead of the meeting
// recording/transcript importer (`recordingImport.svelte.ts`). Only one note editor is mounted at
// a time; unregistering restores the window-wide importer.
import type { Platform } from './platform';

/** A point of the page, in CSS pixels. */
export type DropPoint = { x: number; y: number };

export type MemoDropHandler = {
  onDrag(over: boolean): void;
  /** `at`: where in the page. */
  onDrop(paths: string[], at?: DropPoint): void;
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

/**
 * The point of the page the system's drop event names. wry gives it as each system does: in points
 * of the window on macOS and Linux, in pixels of the screen on Windows. The page's own zoom
 * (`pageZoom.ts`) is in neither the points nor `devicePixelRatio` on macOS.
 */
export function dropPoint(at: DropPoint, view: { platform: Platform; pageZoom: number; pixelRatio: number }): DropPoint {
  const by = (view.platform === 'windows' ? view.pixelRatio : view.pageZoom) || 1;
  return { x: at.x / by, y: at.y / by };
}

export function dispatchMemoDrop(paths: string[], at?: DropPoint): boolean {
  if (!active) return false;
  active.onDrag(false);
  active.onDrop(paths, at);
  return true;
}
