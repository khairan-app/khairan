// jsdom loads no image: a `new Image()` is told here what it turns out to be.
import { vi } from 'vitest';

/** The shape of each image, by the end of its address. `null`: it cannot be read. */
export function imagesLoad(shapes: Record<string, [width: number, height: number] | null>): void {
  vi.stubGlobal(
    'Image',
    class {
      naturalWidth = 0;
      naturalHeight = 0;
      onload?: () => void;
      onerror?: () => void;
      set src(url: string) {
        const shape = Object.entries(shapes).find(([end]) => url.endsWith(end))?.[1];
        [this.naturalWidth, this.naturalHeight] = shape ?? [0, 0];
        queueMicrotask(() => (shape ? this.onload : this.onerror)?.());
      }
    },
  );
}
