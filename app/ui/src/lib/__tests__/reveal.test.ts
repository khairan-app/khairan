// #1320: a setting that is not on screen gives way to the other one (`or`) at once, unless the
// section is still reading the list that would show it (`data-reading`).
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { reveal } from '../../routes/settings/reveal';

const ADD = '<button>Ajouter un dossier…</button>';
const LABEL = '<input aria-label="Libellé du dépôt" />';

let root: HTMLElement;
/** The control that has the focus, by its name; nothing when none has. */
const focused = () => (document.activeElement === document.body ? null : (document.activeElement?.getAttribute('aria-label') ?? document.activeElement?.textContent));

beforeEach(() => {
  vi.useFakeTimers();
  Element.prototype.scrollIntoView = () => {};
  root = document.body.appendChild(document.createElement('div'));
});
afterEach(async () => {
  await vi.runAllTimersAsync();
  vi.useRealTimers();
  root.remove();
});

describe('reveal, a setting that is not on screen', () => {
  it('goes to the other one without waiting when nothing is being read', async () => {
    root.innerHTML = ADD;
    void reveal(() => root, 'repo-label');
    await vi.advanceTimersByTimeAsync(0);
    expect(focused()).toBe('Ajouter un dossier…');
  });

  it('waits for the reading of the section, however long it takes', async () => {
    root.innerHTML = `<div data-reading></div>${ADD}`;
    void reveal(() => root, 'repo-label');
    await vi.advanceTimersByTimeAsync(3000);
    expect(focused()).not.toBe('Ajouter un dossier…');
    root.innerHTML = `${LABEL}${ADD}`;
    await vi.advanceTimersByTimeAsync(100);
    expect(focused()).toBe('Libellé du dépôt');
  });

  it('goes to the other one once the reading has brought nothing', async () => {
    root.innerHTML = `<div data-reading></div>${ADD}`;
    void reveal(() => root, 'repo-label');
    await vi.advanceTimersByTimeAsync(200);
    root.innerHTML = ADD;
    await vi.advanceTimersByTimeAsync(100);
    expect(focused()).toBe('Ajouter un dossier…');
  });
});
