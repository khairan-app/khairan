import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { live } from '../live.svelte';
import { defaultSettings } from '../mock-data';
import type { LiveState } from '../types';
import AudioSection from '../../routes/settings/AudioSection.svelte';

// The menu by the clock and the notification open Settings → Audio & transcription when Khairan cannot listen: the page says why,
// and what to do. Runs on the fake backend (no `vi.mock` of the API).

const WHY = 'Khairan ne peut pas écouter. Réinstallez Khairan, puis réessayez.';

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;
const before = { ...live.s };

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
  live.s = { ...before };
});

const set = (sidecar: LiveState['sidecar'], last_error: string | null) => {
  live.s = { ...live.s, sidecar, last_error };
  flushSync();
};
const said = () => target.querySelector('[data-audio-broken]')?.textContent?.trim() ?? null;

describe('Settings → Audio & transcription when Khairan cannot listen', () => {
  it('says why at the top, for as long as it lasts', () => {
    set('missing', WHY);
    component = mount(AudioSection, { target, props: { settings: defaultSettings() } });
    flushSync();
    expect(said()).toBe(WHY);
    expect(target.firstElementChild?.querySelector('[data-audio-broken]')).not.toBeNull();
    set('error', WHY);
    expect(said()).toBe(WHY);
    set('running', null);
    expect(said()).toBeNull();
  });

  it('is read out by a screen reader when it happens while the page is open', () => {
    set('running', null);
    component = mount(AudioSection, { target, props: { settings: defaultSettings() } });
    flushSync();
    const region = target.querySelector('[role="alert"]');
    expect(region?.textContent?.trim()).toBe('');
    set('missing', WHY);
    expect(target.querySelector('[role="alert"]')).toBe(region);
    expect(region?.textContent?.trim()).toBe(WHY);
  });

  it('says nothing of a Khairan that has no sound to capture, nor of what a meeting met', () => {
    // `khairan serve`: no helper, and no reason.
    set('missing', null);
    component = mount(AudioSection, { target, props: { settings: defaultSettings() } });
    flushSync();
    expect(said()).toBeNull();
    set('running', 'device_missing: Micro « Casque USB » introuvable : micro par défaut utilisé.');
    expect(said()).toBeNull();
  });
});
