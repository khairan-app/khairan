// Settings → Profil starts with who the user is (#1319): « Nom », « Rôle » and « Équipe », with
// their explanation, before the language and the appearance.
import { flushSync, mount, unmount } from 'svelte';
import { expect, it } from 'vitest';
import type { Settings } from '../types';
import { createMockBackend } from '../mock';
import ProfileSection from '../../routes/settings/ProfileSection.svelte';

const settings = await createMockBackend().invoke<Settings>('get_settings');

it('puts « Nom », « Rôle » and « Équipe » first, under their explanation', async () => {
  const target = document.createElement('div');
  document.body.appendChild(target);
  const component = mount(ProfileSection, { target, props: { settings: structuredClone(settings) } });
  flushSync();
  expect(target.firstElementChild?.textContent).toContain('Aide l’agent à rédiger les comptes rendus');
  const titles = [...target.querySelectorAll('.field-label > :first-child')].map((el) => el.textContent?.trim());
  expect(titles.slice(0, 5)).toEqual(['Nom', 'Rôle', 'Équipe', 'Langue', 'Apparence']);
  expect(titles.at(-1)).toBe('Motif des clés Jira');
  await unmount(component);
  target.remove();
});
