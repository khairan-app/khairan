// Dragging a note or a folder on Windows. There, the app's window takes the system's drops, for the paths of the files
// dropped on it (wry's drop target), and refuses what is not a file: the page hears « dragstart », then nothing. The
// page plays the drag itself: the system's one is stopped, and the pointer's moves become the drag events that the
// screens listen to on the other systems. What may leave the app (a text, a link) stays with the system.
const OURS = 'application/x-khairan-';

type Held = { source: Element; data: DataTransfer; label: HTMLElement; over: Element | null; taken: boolean };

/** Plays the drags of notes and folders with the pointer. Returns the function that stops it. */
export function initPageDrag(): () => void {
  let held: Held | null = null;

  /** Tells `to`. True when it takes what is held (a `dragover` it prevents). */
  function tell(type: string, to: Element | null, at?: MouseEvent): boolean {
    if (!held || !to) return false;
    const { clientX = 0, clientY = 0 } = at ?? {};
    return !to.dispatchEvent(new DragEvent(type, { bubbles: true, cancelable: true, composed: true, dataTransfer: held.data, clientX, clientY }));
  }

  /** The name of what is held (the first line of its row), by the pointer. */
  function drawLabel(source: HTMLElement): HTMLElement {
    const label = document.createElement('div');
    label.dataset.pageDrag = '';
    label.ariaHidden = 'true';
    label.textContent = source.innerText.trim().split('\n')[0];
    document.body.append(label);
    return label;
  }

  // After the screen's own handler, which writes what is dragged: it can no longer be read once this event is over.
  function start(e: DragEvent) {
    const from = e.dataTransfer;
    if (held || e.defaultPrevented || !from?.types.some((x) => x.startsWith(OURS)) || !(e.target instanceof HTMLElement)) return;
    e.preventDefault();
    const data = new DataTransfer();
    for (const type of from.types) data.setData(type, from.getData(type));
    held = { source: e.target, data, label: drawLabel(e.target), over: null, taken: false };
    follow(e);
  }

  function follow(e: MouseEvent) {
    if (held) held.label.style.translate = `${e.clientX + 14}px ${e.clientY + 12}px`;
  }

  /** What is held is at this point of the page: those below it hear so. */
  function hold(e: PointerEvent) {
    if (!held) return;
    follow(e);
    const over = document.elementFromPoint(e.clientX, e.clientY);
    if (over !== held.over) {
      const left = held.over;
      held.over = over;
      tell('dragenter', over, e);
      tell('dragleave', left, e);
    }
    held.taken = tell('dragover', over, e);
    held.label.dataset.pageDrag = held.taken ? 'taken' : '';
  }

  function move(e: PointerEvent) {
    // Without the button: let go where the page could not hear it.
    if (e.buttons & 1) hold(e);
    else end();
  }

  function release(e: PointerEvent) {
    if (!held) return;
    hold(e);
    if (held.taken) {
      tell('drop', held.over, e);
      held.over = null;
    }
    end();
    // Let go on the row it was taken from: no click, as after a drag of the system.
    const swallow = (c: Event) => {
      c.preventDefault();
      c.stopImmediatePropagation();
    };
    window.addEventListener('click', swallow, true);
    setTimeout(() => window.removeEventListener('click', swallow, true));
  }

  function end() {
    if (!held) return;
    tell('dragleave', held.over);
    tell('dragend', held.source);
    held.label.remove();
    held = null;
  }

  const stop = new AbortController();
  const on = { signal: stop.signal };
  document.addEventListener('dragstart', start, on);
  window.addEventListener('pointermove', move, on);
  window.addEventListener('pointerup', release, on);
  window.addEventListener('pointercancel', end, on);
  window.addEventListener('blur', end, on);
  document.addEventListener('selectstart', (e) => { if (held) e.preventDefault(); }, on);
  window.addEventListener('keydown', (e) => {
    if (!held || e.key !== 'Escape') return;
    e.preventDefault();
    e.stopImmediatePropagation();
    end();
  }, { ...on, capture: true });
  return () => {
    end();
    stop.abort();
  };
}
