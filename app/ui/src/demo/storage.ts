// What the interface remembers in the browser (its language, a closed panel, a draft) stays in the
// memory of the demo's page: closing the tab leaves nothing behind.
import type { Lang } from '../lib/i18n.svelte';

class Memory implements Storage {
  #kept = new Map<string, string>();
  get length(): number {
    return this.#kept.size;
  }
  clear(): void {
    this.#kept.clear();
  }
  getItem(key: string): string | null {
    return this.#kept.get(String(key)) ?? null;
  }
  key(index: number): string | null {
    return [...this.#kept.keys()][index] ?? null;
  }
  removeItem(key: string): void {
    this.#kept.delete(String(key));
  }
  setItem(key: string, value: string): void {
    this.#kept.set(String(key), String(value));
  }
}

/** Takes the place of the browser's storages, before the interface is loaded, and starts it in `lang`. */
export function keepNothing(lang: Lang): void {
  for (const name of ['localStorage', 'sessionStorage'] as const) {
    Object.defineProperty(window, name, { value: new Memory(), configurable: true });
  }
  localStorage.setItem('steno.language', lang);
}
