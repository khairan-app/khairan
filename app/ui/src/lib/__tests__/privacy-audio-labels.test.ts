import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { setLang } from '../i18n.svelte';
import { defaultSettings } from '../mock-data';
import PrivacySection from '../../routes/settings/PrivacySection.svelte';

// Settings → Privacy (#1285): the first audio setting keeps the temporary working files of each
// meeting, which are not the recordings the user can play back. Its title says what it deletes,
// its hint says the files cannot be played back, and the playback setting, the one named
// "Conserver l’audio", comes first. Runs on the fake backend (no `vi.mock` of the API).

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
  setLang('fr');
});

async function show(lang: 'fr' | 'en') {
  setLang(lang);
  component = mount(PrivacySection, { target, props: { settings: defaultSettings() } });
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

const rows = () => [...target.querySelectorAll<HTMLElement>('.field')];
const titleOf = (row: Element) => {
  const label = row.querySelector(':scope > .field-label');
  const hint = label?.querySelector('.hint')?.textContent ?? '';
  return (label?.textContent ?? '').replace(hint, '').trim();
};

describe('the audio settings of Settings → Privacy (#1285)', () => {
  it('lists the temporary audio files after the playback setting', async () => {
    await show('fr');
    const titles = rows().map(titleOf);
    const playback = titles.indexOf('Réécoute des réunions');
    expect(playback).toBeGreaterThanOrEqual(0);
    expect(titles.indexOf('Fichiers audio temporaires')).toBeGreaterThan(playback);
  });

  it('names the deletion delay of the temporary files, not the recordings', async () => {
    await show('fr');
    const temporary = rows().find((r) => titleOf(r) === 'Fichiers audio temporaires')!;
    // The control's own text: the delay, with 0 meaning as soon as processing ends.
    expect(temporary.querySelector('label.row')?.textContent?.trim()).toMatch(/^Supprimer après .* jours/);
    expect(temporary.querySelector('label.row')?.textContent).not.toContain('Conserver l’audio');
  });

  it('says the temporary files cannot be played back, and where playback is set', async () => {
    await show('fr');
    const temporary = rows().find((r) => titleOf(r) === 'Fichiers audio temporaires')!;
    const hint = temporary.querySelector(':scope > .field-label .hint')?.textContent ?? '';
    expect(hint).toContain('Ils ne se réécoutent pas');
    expect(hint).toContain('« Conserver l’audio des nouvelles réunions »');
    expect(hint).not.toContain('tampon');
  });

  it('keeps "Conserver l’audio" for the recordings the user can play back', async () => {
    await show('fr');
    const playback = rows().find((r) => titleOf(r) === 'Réécoute des réunions')!;
    expect(playback.textContent).toContain('Conserver l’audio des nouvelles réunions');
  });

  it('has the same names in English', async () => {
    await show('en');
    const titles = rows().map(titleOf);
    expect(titles).toContain('Temporary audio files');
    expect(titles).toContain('Meeting playback');
    const temporary = rows().find((r) => titleOf(r) === 'Temporary audio files')!;
    expect(temporary.querySelector('label.row')?.textContent).toContain('Delete after');
  });
});
