import { afterEach, describe, expect, it } from 'vitest';
import { exampleMeeting } from '../example/content';
import { i18n, showFrench, splitPlaceholders, t, tn } from '../i18n.svelte';
import { unbreakable } from '../unbreakable';

/** The thin space, and the whole one. */
const _ = '\u202f';
const W = '\u00a0';

describe('a text in French', () => {
  it('has no line that starts with a sign, or that parts a number from its unit', () => {
    expect(unbreakable('Où ? Ici : « Cygne » ; bien ! 45 %')).toBe(`Où${_}? Ici${W}: «${_}Cygne${_}»${_}; bien${_}! 45${W}%`);
    expect(unbreakable('De 14 h à 18 h, 30 min de pause, 488 Mo')).toBe(`De 14${W}h à 18${W}h, 30${W}min de pause, 488${W}Mo`);
    expect(unbreakable('Supprimer « {name} » ?')).toBe(`Supprimer «${_}{name}${_}»${_}?`);
    expect(unbreakable('environ {n} min d’enregistrement')).toBe(`environ {n}${W}min d’enregistrement`);
  });

  it('is otherwise as it was written', () => {
    for (const s of ['', 'Rien à dire.', 'Le 3 mars, 4 heures', '9:30, « ', 'https://example.com/?a=1', 'Trois  espaces', '3 minutes', '2 hommes', `Déjà${_}: fait`]) expect(unbreakable(s)).toBe(s);
  });
});

describe('the interface', () => {
  afterEach(() => {
    showFrench((s) => s);
    i18n.lang = 'fr';
  });

  it('shows French as it is asked to, and leaves what is put in it as it is', () => {
    showFrench(unbreakable);
    expect(t('Supprimer le dossier « {name} » ?', { name: 'Où : là ?' })).toBe(`Supprimer le dossier «${_}Où : là ?${_}»${_}?`);
    expect(tn(3, '{n} min', '{n} min')).toBe(`3${W}min`);
    expect(splitPlaceholders(t('Sur l’ordinateur, ouvrez {place}.'))).toEqual(['Sur l’ordinateur, ouvrez ', { key: 'place' }, '.']);
    i18n.lang = 'en';
    expect(t('Supprimer le dossier « {name} » ?', { name: 'Cygne' })).toBe('Delete folder “Cygne”?');
  });
});

describe('the example meeting', () => {
  it('has no line in French that starts with a sign, and no hour cut in two', () => {
    const { detail, segments } = exampleMeeting('fr', new Date(2026, 11, 26));
    const said = [detail.meeting.title, detail.report!.markdown, ...detail.notes.map((n) => n.text), ...detail.decisions.map((d) => d.text), ...detail.actions.map((a) => a.text), ...segments.map((s) => s.text)].join('\n');
    expect(said).toContain(`de 14${W}h à 18${W}h`);
    expect(said.match(/.{0,12} [:;?!»].{0,12}/g)).toBeNull();
  });
});
