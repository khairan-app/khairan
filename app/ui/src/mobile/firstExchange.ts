// The first exchange as the user follows it. Cut (the phone locked, the network lost), it goes on from where it was, and
// the core then counts only what is left: what is shown stays where it was, and never goes back.
import type { DeviceSyncStatus } from '../lib/types';

type Progress = NonNullable<DeviceSyncStatus['progress']>;
const KEY = 'khairan.phone.sync.first';

function read(text: string | null | undefined): Progress | null {
  const [done, total] = (text ?? '').split('/').map(Number);
  return total > 0 && done >= 0 ? { done, total } : null;
}

export class FirstExchange {
  #kept: Progress | null = null;
  constructor(private store: Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> | null) {
    try {
      this.#kept = read(store?.getItem(KEY));
    } catch {
      // Storage unavailable: counted from this start.
    }
  }

  /** What to show of `p`, the core's own count; `null` when it is over (`going`), or not counted yet. */
  shown(p: Progress | null, going: boolean): Progress | null {
    if (!going) this.#keep(null);
    else if (p?.total) {
      const total = Math.max(this.#kept?.total ?? 0, p.total);
      this.#keep({ done: Math.max(this.#kept?.done ?? 0, total - (p.total - p.done)), total });
    }
    return this.#kept;
  }

  #keep(p: Progress | null) {
    if (p?.done === this.#kept?.done && p?.total === this.#kept?.total) return;
    this.#kept = p;
    try {
      if (p) this.store?.setItem(KEY, `${p.done}/${p.total}`);
      else this.store?.removeItem(KEY);
    } catch {
      // As above.
    }
  }
}
