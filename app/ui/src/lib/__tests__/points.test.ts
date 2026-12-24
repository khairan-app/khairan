// Points to raise (#1098) as the interface and the fake backend read them, like the core (`points.rs`).
import { describe, expect, it } from 'vitest';
import { plannedPoints } from '../points';
import type { Note } from '../types';

const note = (id: number, text: string): Note => ({ id, meeting_id: 'm', ts: '2026-11-24T09:50:00+01:00', text, source: 'user', at_s: null, kind: 'text', private: false });

describe('planned points', () => {
  it('gives a point the lines indented under it and its own later lines', () => {
    const notes = [note(1, '- [ ] Devis'), note(2, '  - le plafond'), note(3, '  - [ ] Caution'), note(4, '    - son montant'), note(5, '  - la date'), note(6, '- [ ] Livraison\nau quai nord'), note(7, 'Sans case'), note(8, '  dessous')];
    const points = plannedPoints(notes, { status: 'planned', started_at: '2026-11-24T10:00:00+01:00' });
    expect(points.map((p) => [p.text, p.details])).toEqual([
      ['Devis', ['  - le plafond', '  - la date']],
      ['Caution', ['    - son montant']],
      ['Livraison', ['au quai nord']],
    ]);
  });
});
