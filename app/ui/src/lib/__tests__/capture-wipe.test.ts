// « Tout supprimer » while the quick capture window exists (#1179): hidden or on screen, it keeps
// nothing of its draft, in memory or in storage, the « Rétablir » text included.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '../api';
import { capture, captureClosed, eraseCapture, flushCapture, restoreCapture } from '../capture.svelte';
import Capture from '../../routes/Capture.svelte';

const KEY = 'khairan.capture.draft';
let component: ReturnType<typeof mount> | undefined;

const field = () => document.querySelector('textarea')!;
const button = (name: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
function type(text: string) {
  field().value = text;
  field().dispatchEvent(new Event('input', { bubbles: true }));
  flushSync();
}

/** The window as the app shows it, listening to the backend. */
async function shown() {
  const ready = vi.spyOn(api, 'captureWindow');
  component = mount(Capture, { target: document.body });
  await vi.waitFor(() => expect(ready).toHaveBeenCalledWith('ready'));
  flushSync();
}

beforeEach(() => localStorage.clear());
afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  document.body.innerHTML = '';
  localStorage.clear();
  vi.restoreAllMocks();
});

describe('Delete all data, with the quick capture window alive', () => {
  it.each(['on screen', 'hidden'])('empties the draft of a window %s', async (where) => {
    await shown();
    type('Chiffre sensible');
    if (where === 'hidden') captureClosed();
    else flushCapture();
    expect(localStorage.getItem(KEY)).toContain('Chiffre sensible');

    await api.deleteAllData();
    await vi.waitFor(() => expect(field().value).toBe(''));
    // Closing or losing the focus afterwards writes nothing back.
    captureClosed();
    window.dispatchEvent(new Event('blur'));
    expect([capture.text, localStorage.getItem(KEY)]).toEqual(['', null]);
  });

  it('forgets the text « Rétablir » would bring back, and a write still waiting', async () => {
    await shown();
    type('Chiffre sensible');
    flushCapture();
    eraseCapture();
    type('Encore en attente');
    expect(button('Rétablir')).toBeDefined();

    await api.deleteAllData();
    await vi.waitFor(() => expect(field().value).toBe(''));
    expect(button('Rétablir')).toBeUndefined();
    restoreCapture();
    flushCapture();
    await new Promise((r) => setTimeout(r, 300));
    expect([capture.text, capture.erased, localStorage.getItem(KEY)]).toEqual(['', null, null]);
  });
});
