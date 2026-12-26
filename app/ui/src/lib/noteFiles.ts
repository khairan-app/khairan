// The files attached to a note, wherever they are: those of this device, and those it still waits for from another.
import { api } from './api';
import type { AwaitedFile, MemoFile } from './types';

/** `awaited`: `null` while it is not known. */
export type NoteFiles = { files: MemoFile[]; awaited: AwaitedFile[] | null };

export async function noteFiles(memoId: number): Promise<NoteFiles> {
  const [files, awaited] = await Promise.all([api.listMemoFiles(memoId), api.listAwaitedFiles(memoId)]);
  return { files: files ?? [], awaited: awaited ?? [] };
}
