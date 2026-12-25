import { describe, expect, it } from 'vitest';
import { agentProblem } from '../agents';

describe('agentProblem (#1424)', () => {
  // The core's sentences (`agents/mod.rs`), and their translation (`i18n_messages.rs`).
  it('says nothing more for a program the core did not find, in either language', () => {
    expect(agentProblem({ installed: false, error: '« claude » introuvable dans le PATH' })).toBeNull();
    expect(agentProblem({ installed: false, error: '“claude” not found in PATH' })).toBeNull();
  });

  it('keeps the error of an installed agent that fails, and other reasons', () => {
    const failing = '« claude --version » a échoué : Error: Cannot find module x';
    expect(agentProblem({ installed: true, error: failing })).toBe(failing);
    expect(agentProblem({ installed: false, error: 'aucune commande saisie' })).toBe('aucune commande saisie');
    expect(agentProblem({ installed: false, error: 'no command entered' })).toBe('no command entered');
    expect(agentProblem({ installed: false, error: '“/opt/tools/agent” not found' })).toBe('“/opt/tools/agent” not found');
    expect(agentProblem({ installed: false, error: null })).toBeNull();
  });
});
