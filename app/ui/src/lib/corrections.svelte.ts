// Correcting or removing an action or a decision where it is shown (#1290): which row is being
// edited, saving, the removal and its undo, and where the focus goes afterwards. A row is named by
// the `data-edit` attribute of its edit button (`action-<id>`, `decision-<id>`).

import { tick } from 'svelte';
import { api } from './api';
import { t } from './i18n.svelte';
import { toast, toastError } from './ui.svelte';

/** What an edit changes: only the fields the user touched. */
export type ItemChange = { text?: string; owner?: string; due?: string };

/** Time left to undo a removal, in milliseconds. */
const UNDO_MS = 8000;

const editButtons = (kind: string) => [...document.querySelectorAll<HTMLElement>(`[data-edit^="${kind}-"]`)];
const editButton = (key: string) => document.querySelector<HTMLElement>(`[data-edit="${key}"]`);

export class Corrections {
  editing = $state<string | null>(null);
  /** Place of the edited row among the action rows, to focus the next one once it is removed. */
  #index = 0;

  /** `reload`: reads the screen's lists again. */
  constructor(private reload: () => Promise<unknown>) {}

  open(key: string): void {
    this.#index = Math.max(0, editButtons(key.split('-')[0]).indexOf(editButton(key) as HTMLElement));
    this.editing = key;
  }

  /** Closes the editor and gives the focus back to the row's edit button. */
  async close(): Promise<void> {
    const key = this.editing;
    this.editing = null;
    await tick();
    if (key) editButton(key)?.focus();
  }

  async saveAction(id: number, change: ItemChange): Promise<void> {
    await this.#save(Object.keys(change).length ? () => api.updateAction(id, change) : null, t('Action corrigée.'));
  }

  async saveDecision(id: number, change: ItemChange): Promise<void> {
    const text = change.text;
    await this.#save(text === undefined ? null : () => api.updateDecision(id, text), t('Décision corrigée.'));
  }

  async #save(write: (() => Promise<unknown>) | null, done: string): Promise<void> {
    if (write) {
      try {
        await write();
        await this.reload();
        toast(done);
      } catch (e) {
        // The editor stays open with what was typed.
        toastError(e);
        return;
      }
    }
    await this.close();
  }

  async removeAction(id: number): Promise<void> {
    try {
      await api.removeAction(id);
      this.editing = null;
      await this.reload();
    } catch (e) {
      toastError(e);
      return;
    }
    toast(t('Action supprimée.'), 'info', {
      duration: UNDO_MS,
      action: { label: t('Annuler la suppression'), run: () => void this.#restore(id) },
    });
    await tick();
    const rows = editButtons('action');
    const next = rows[Math.min(this.#index, rows.length - 1)];
    if (next) return next.focus();
    // No row left: the page's title keeps the focus rather than the window.
    const title = document.querySelector<HTMLElement>('h1');
    title?.setAttribute('tabindex', '-1');
    title?.focus();
  }

  async #restore(id: number): Promise<void> {
    try {
      await api.restoreAction(id);
      await this.reload();
      await tick();
      editButton(`action-${id}`)?.focus();
    } catch (e) {
      toastError(e);
    }
  }
}
