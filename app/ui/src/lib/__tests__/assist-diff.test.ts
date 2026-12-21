import { describe, expect, it } from 'vitest';
import {
  appendExtractedActions,
  applySelectedLinks,
  buildEditedText,
  computeEditHunks,
  formatExtractedActions,
  replaceAnchored,
} from '../assistDiff';
import { parseAddress } from '../references';

describe('assistDiff', () => {
  it('computes lossless hunks and applies partial accept/reject preserving raw Markdown', () => {
    const original = [
      'Ligne 1 avec **gras**',
      'Ligne 2 inchangée avec [Projet Phare](steno:project/3)',
      'Ligne 3 a corriger',
    ].join('\n');
    const proposed = [
      'Ligne 1 avec **gras** et précision.',
      'Ligne 2 inchangée avec [Projet Phare](steno:project/3)',
      'Ligne 3 à corriger.',
    ].join('\n');

    const hunks = computeEditHunks(original, proposed);
    const changes = hunks.filter((h) => h.kind === 'change');
    expect(changes).toHaveLength(2);

    const allOn = Object.fromEntries(changes.map((h) => [h.id, true]));
    const allOff = Object.fromEntries(changes.map((h) => [h.id, false]));
    expect(buildEditedText(hunks, allOn)).toBe(proposed);
    expect(buildEditedText(hunks, allOff)).toBe(original);

    // Accept only the second hunk, reject the first.
    const onlySecond = { [changes[0].id]: false, [changes[1].id]: true };
    expect(buildEditedText(hunks, onlySecond)).toBe(
      [
        'Ligne 1 avec **gras**',
        'Ligne 2 inchangée avec [Projet Phare](steno:project/3)',
        'Ligne 3 à corriger.',
      ].join('\n'),
    );
  });

  it('handles pure line additions and deletions losslessly', () => {
    const original = 'un\ndeux\ntrois';
    const proposed = 'un\ntrois\nquatre';
    const hunks = computeEditHunks(original, proposed);
    const changes = hunks.filter((h) => h.kind === 'change');
    expect(changes).toHaveLength(2);
    expect(buildEditedText(hunks, { [changes[0].id]: true, [changes[1].id]: true })).toBe(proposed);
    expect(buildEditedText(hunks, { [changes[0].id]: false, [changes[1].id]: false })).toBe(original);
    // Keep "deux", also accept "quatre".
    expect(buildEditedText(hunks, { [changes[0].id]: false, [changes[1].id]: true })).toBe('un\ndeux\ntrois\nquatre');
  });

  it('replaces content-anchored selections and reports missing selections', () => {
    expect(replaceAnchored('Avant. Passage cible. Après.', 'Passage cible.', 'Passage clarifié.', true)).toEqual({
      next: 'Avant. Passage clarifié. Après.',
      found: true,
    });
    expect(replaceAnchored('Texte modifié.', 'Passage cible.', 'Passage clarifié.', true)).toEqual({
      next: 'Texte modifié.',
      found: false,
    });
  });

  it('replaces the selected occurrence of a repeated passage, never just the first one', () => {
    const body = 'À faire. Relire. Puis encore : À faire.';
    const second = body.lastIndexOf('À faire.');
    // Where the user selected it.
    expect(replaceAnchored(body, 'À faire.', 'Terminé.', true, second)).toEqual({
      next: 'À faire. Relire. Puis encore : Terminé.',
      found: true,
    });
    // The position no longer holds the passage (text typed before it) and it appears twice: refused.
    expect(replaceAnchored(`Note. ${body}`, 'À faire.', 'Terminé.', true, second)).toEqual({
      next: `Note. ${body}`,
      found: false,
      ambiguous: true,
    });
    // Unknown position (the proposal outlived the editor): only a single occurrence is replaced.
    expect(replaceAnchored(body, 'À faire.', 'Terminé.', true).ambiguous).toBe(true);
    expect(replaceAnchored('Relire. À faire.', 'À faire.', 'Terminé.', true)).toEqual({ next: 'Relire. Terminé.', found: true });
  });

  it('wraps links inside the selected occurrence of a repeated passage only', () => {
    const body = 'Projet Phare. Puis : Projet Phare.';
    const at = body.lastIndexOf('Projet Phare.');
    const links = [{ quote: 'Projet Phare', kind: 'project' as const, target: '7', title: 'Projet Phare' }];
    expect(applySelectedLinks(body, 'Projet Phare.', true, links, at).next).toBe('Projet Phare. Puis : [Projet Phare](steno:project/7).');
    expect(applySelectedLinks(body, 'Projet Phare.', true, links)).toEqual({ next: body, applied: 0, found: false, ambiguous: true });
  });

  it('wraps verified quotes into steno links while skipping existing links and code', () => {
    const body = [
      'Déjà lié : [Projet Phare](steno:project/7).',
      'Dans du code : `Projet Phare`.',
      '```\nProjet Phare\n```',
      'À lier : Projet Phare avec Claire Moreau.',
    ].join('\n');

    const res = applySelectedLinks(body, body, false, [
      { quote: 'Projet Phare', kind: 'project', target: '7', title: 'Projet Phare' },
      // A person's target is the core's normalized name (`text::normalize`): it keeps its spaces.
      { quote: 'Claire Moreau', kind: 'person', target: 'claire moreau', title: 'Claire Moreau' },
    ]);
    expect(res.found).toBe(true);
    expect(res.applied).toBe(2);
    expect(res.next).toContain('Déjà lié : [Projet Phare](steno:project/7).');
    expect(res.next).toContain('Dans du code : `Projet Phare`.');
    expect(res.next).toContain('```\nProjet Phare\n```');
    expect(res.next).toContain('À lier : [Projet Phare](steno:project/7) avec [Claire Moreau](steno:person/claire%20moreau).');
    // An address the editor and the core read back (no raw space).
    expect(parseAddress('steno:person/claire%20moreau')).toEqual({ kind: 'person', target: 'claire moreau' });
  });

  it('formats and appends extracted actions cleanly', () => {
    expect(
      formatExtractedActions([
        { text: 'Envoyer le devis', owner: 'Claire', due: '2026-12-22' },
        { text: 'Relire le contrat', owner: null, due: null },
      ]),
    ).toBe('- [ ] Envoyer le devis (Claire · 2026-12-22)\n- [ ] Relire le contrat');

    expect(appendExtractedActions('Notes du point.\n', [{ text: 'Envoyer le devis' }])).toBe(
      'Notes du point.\n\n- [ ] Envoyer le devis\n',
    );
  });
});
