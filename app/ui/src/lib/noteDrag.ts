// A note row dragged from a notes list onto the folder tree (#1221). The id travels in the drag data;
// `draggedNote` keeps it too, for a webview that hides the data until the drop.
export const NOTE_DRAG_TYPE = 'application/x-khairan-note';

export const draggedNote: { id: number | null } = { id: null };

/** Starts dragging the note `id` (a list row's `dragstart`). */
export function startNoteDrag(e: DragEvent, id: number): void {
  draggedNote.id = id;
  if (!e.dataTransfer) return;
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData(NOTE_DRAG_TYPE, String(id));
}

/** The drag is over (dropped or abandoned). */
export function endNoteDrag(): void {
  draggedNote.id = null;
}
