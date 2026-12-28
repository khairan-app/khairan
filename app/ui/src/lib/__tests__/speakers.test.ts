import { afterEach, describe, expect, it } from 'vitest';
import { speakerName } from '../components/speakers';
import { setLang } from '../i18n.svelte';

describe('the name of a speaker', () => {
  afterEach(() => setLang('fr'));
  const names = () => ['Moi', 'Eux', 'Salle', 'Eux-3', 'Inès'].map((label) => speakerName(label, []));

  it('is said in the language of the interface', () => {
    expect(names()).toEqual(['Moi', 'Eux', 'Salle', 'Intervenant 3', 'Inès']);
    setLang('en');
    // The words of the exports too (`export_label`).
    expect(names()).toEqual(['Me', 'Them', 'Room', 'Speaker 3', 'Inès']);
  });

  it('is the one the user gave, once there is one', () => {
    setLang('en');
    expect(speakerName('Salle', [{ label: 'Salle', display_name: 'Thomas' }])).toBe('Thomas');
  });
});
