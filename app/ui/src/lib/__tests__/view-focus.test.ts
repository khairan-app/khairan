import { afterEach, describe, expect, it } from 'vitest';
import { parseHash } from '../router.svelte';
import { setLang } from '../i18n.svelte';
import { documentTitle, focusView } from '../viewFocus';

afterEach(() => {
  setLang('fr');
  document.body.innerHTML = '';
});

// WCAG 2.4.2: each screen gives the window its own title.
describe('documentTitle', () => {
  it('names the main section, in the interface language', () => {
    expect(documentTitle(parseHash('#/projects'))).toBe('Projets — Khairan');
    expect(documentTitle(parseHash('#/meetings/daily-cygne?tab=report'))).toBe('Réunions — Khairan');
    expect(documentTitle(parseHash(''))).toBe('Aujourd’hui — Khairan');
    expect(documentTitle(parseHash('#/search'))).toBe('Recherche — Khairan');
    setLang('en');
    expect(documentTitle(parseHash('#/projects'))).toBe('Projects — Khairan');
  });

  it('names the settings page being shown', () => {
    expect(documentTitle(parseHash('#/settings'))).toBe('Agent IA — Khairan');
    expect(documentTitle(parseHash('#/settings?section=privacy'))).toBe('Confidentialité — Khairan');
    expect(documentTitle(parseHash('#/settings?section=nope'))).toBe('Réglages — Khairan');
  });

  it('falls back to the home, as the router does, for an unknown section', () => {
    expect(documentTitle(parseHash('#/nowhere'))).toBe('Aujourd’hui — Khairan');
  });
});

// WCAG 2.4.3: after a change of screen, focus goes to the new view's heading.
describe('focusView', () => {
  it('focuses the first heading of the view, made focusable', () => {
    document.body.innerHTML = '<button id="b">x</button><div id="v"><p>…</p><h1>Projets</h1><h1>Autre</h1></div>';
    (document.getElementById('b') as HTMLElement).focus();
    focusView(document.getElementById('v'));
    const h1 = document.querySelector('h1') as HTMLElement;
    expect(document.activeElement).toBe(h1);
    expect(h1.getAttribute('tabindex')).toBe('-1');
  });

  it('focuses the view itself when it has no heading', () => {
    document.body.innerHTML = '<div id="v"><p>…</p></div>';
    const v = document.getElementById('v') as HTMLElement;
    focusView(v);
    expect(document.activeElement).toBe(v);
    expect(v.getAttribute('tabindex')).toBe('-1');
  });

  it('leaves the focus where the view put it (Search focuses its field)', () => {
    document.body.innerHTML = '<div id="v"><h1>Recherche</h1><input id="q"></div>';
    const q = document.getElementById('q') as HTMLInputElement;
    q.focus();
    focusView(document.getElementById('v'));
    expect(document.activeElement).toBe(q);
  });

  it('does not take the focus away from a text field', () => {
    document.body.innerHTML = '<input id="q"><div id="v"><h1>Recherche</h1></div>';
    const q = document.getElementById('q') as HTMLInputElement;
    q.focus();
    focusView(document.getElementById('v'));
    expect(document.activeElement).toBe(q);
  });

  it('does nothing without a view', () => {
    expect(() => focusView(null)).not.toThrow();
  });
});
