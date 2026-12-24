import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Settings } from '../types';
import { defaultSettings } from '../mock-data';
import type { AgentInfo } from '../types';
import { navigate, router } from '../router.svelte';
import { dialogs, runToastAction, toasts } from '../ui.svelte';
import SettingsScreen from '../../routes/Settings.svelte';
import Dialogs from '../components/Dialogs.svelte';

// Every Settings section saves at once (#1268).

const mocks = vi.hoisted(() => ({
  getSettings: vi.fn(),
  saveSettings: vi.fn(),
  setUnsavedChanges: vi.fn(),
  listMeetings: vi.fn(),
  listeners: new Map<string, (p: unknown) => void>(),
  detectAgents: vi.fn(),
  listAudioDevices: vi.fn(async () => ({ inputs: [], outputs: [] })),
  checkWakeWord: vi.fn(),
}));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => (/^(list|detect)/.test(k) ? [] : null)) }),
  onEvent: (name: string, cb: (p: unknown) => void) => {
    mocks.listeners.set(name, cb);
    return () => mocks.listeners.delete(name);
  },
  onResync: () => () => {},
  openExternal: () => {},
}));

let target: HTMLElement;
let screen: ReturnType<typeof mount> | null = null;
let dialogHost: ReturnType<typeof mount>;
let stored: Settings;

/** Lets effects, saves and zero-delay timers run, without reaching the typing delay. */
async function settle(ms = 0) {
  for (let i = 0; i < 4; i++) {
    flushSync();
    await vi.advanceTimersByTimeAsync(i === 0 ? ms + 5 : 5);
  }
  flushSync();
}
/** Longer than the delay after the last key. */
const pause = () => settle(1000);

async function open(section: string) {
  navigate(`/settings?section=${section}`, { replace: true });
  screen = mount(SettingsScreen, { target });
  await settle();
}

const input = (id: string) => target.querySelector<HTMLInputElement>(`#${id}`)!;
/** One key: the field's new value, as the browser reports it. */
async function key(el: HTMLInputElement | HTMLTextAreaElement, value: string, after = 0) {
  if (document.activeElement !== el) el.focus();
  el.value = value;
  el.dispatchEvent(new Event('input', { bubbles: true }));
  await settle(after);
}
async function enter(el: HTMLElement) {
  el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  await settle();
}
async function leave(el: HTMLElement) {
  el.blur();
  await settle();
}
async function click(el: HTMLElement) {
  el.click();
  await settle();
}
const button = (label: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === label);
const toggle = (label: string) =>
  [...target.querySelectorAll<HTMLLabelElement>('label.toggle, label.arow')].find((l) => l.textContent?.includes(label))!.querySelector('input')!;
const dialog = () => target.querySelector<HTMLDialogElement>('dialog[open]');
async function answer(label: string) {
  [...dialog()!.querySelectorAll('button')].find((b) => b.textContent?.trim() === label)!.click();
  await settle();
}
const status = () => target.querySelector('[data-save-status]')?.textContent?.trim() ?? '';
const saves = () => mocks.saveSettings.mock.calls.length;
const sent = (i = saves() - 1) => mocks.saveSettings.mock.calls[i][0] as Settings;
async function outside(f: (s: Settings) => void) {
  f(stored);
  mocks.listeners.get('steno://settings')?.(structuredClone(stored));
  await settle();
}
/** What the core does to what it is given (only what these tests need). */
function cleaned(s: Settings): Settings {
  const out = structuredClone(s);
  out.profile.role = out.profile.role.trim();
  out.profile.name = out.profile.name.trim();
  out.report.templates = out.report.templates
    .filter((x) => x.name.trim())
    .map((x) => ({ ...x, id: x.id || `perso-${x.name.trim().toLowerCase()}`, name: x.name.trim() }));
  if (![...out.report.templates.map((x) => x.id), 'standard'].includes(out.report.default_template)) out.report.default_template = 'standard';
  return out;
}
/** A save the test answers itself; those left are answered after the test (saves go one by one). */
let waiting: (() => void)[] = [];
function slowSaves() {
  mocks.saveSettings.mockImplementation(
    (s: Settings) => new Promise<Settings>((resolve) => waiting.push(() => resolve(structuredClone((stored = cleaned(s)))))),
  );
  return async () => {
    waiting.shift()!();
    await settle();
  };
}

beforeEach(() => {
  vi.useFakeTimers();
  target = document.createElement('div');
  document.body.appendChild(target);
  HTMLDialogElement.prototype.showModal = function (this: HTMLDialogElement) {
    this.open = true;
  };
  HTMLDialogElement.prototype.close = function (this: HTMLDialogElement) {
    this.open = false;
  };
  stored = defaultSettings();
  mocks.listeners.clear();
  mocks.getSettings.mockReset().mockImplementation(async () => structuredClone(stored));
  // As the core does: the settings are announced to every window before the save is answered.
  mocks.saveSettings.mockReset().mockImplementation(async (s: Settings) => {
    stored = cleaned(s);
    mocks.listeners.get('steno://settings')?.(structuredClone(stored));
    return structuredClone(stored);
  });
  mocks.setUnsavedChanges.mockReset().mockResolvedValue(null);
  mocks.listMeetings.mockReset().mockResolvedValue([]);
  mocks.detectAgents.mockReset().mockResolvedValue(
    [['claude-code', 'Claude Code'], ['codex', 'Codex'], ['custom', 'Commande'], ['local', 'IA locale']].map(
      ([id, name]) => ({ id, name, installed: true, version: null, error: null, support: 'supported', efforts: [], lists_models: false, capabilities: { tool_deny_list: true, may_write_files: false } }) as unknown as AgentInfo,
    ),
  );
  toasts.list = [];
  dialogs.current = null;
  dialogHost = mount(Dialogs, { target });
});

afterEach(async () => {
  while (dialogs.current || waiting.length) {
    dialogs.current?.resolve(null);
    dialogs.current = null;
    waiting.shift()?.();
    await settle();
  }
  if (screen) await unmount(screen);
  screen = null;
  await unmount(dialogHost);
  await vi.runOnlyPendingTimersAsync();
  vi.useRealTimers();
  target.remove();
});

describe('saving at once', () => {
  it('has no Save button, and saves a switch at once', async () => {
    await open('profile');
    expect(button('Enregistrer')).toBeUndefined();
    const slash = toggle('Touche « / »');
    await click(slash);
    expect(saves()).toBe(1);
    expect(stored.profile.slash_search).toBe(false);
    expect(status()).toBe('Enregistré');
    expect(toasts.list).toEqual([]);
    await settle(4000);
    expect(status()).toBe('');
  });

  it('saves a list at once when a word is added with Enter or removed', async () => {
    await open('audio');
    const field = target.querySelector<HTMLInputElement>('input[aria-label="Vocabulaire : ajouter"]')!;
    await key(field, 'Vega');
    expect(saves()).toBe(0);
    await enter(field);
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await settle();
    expect(stored.audio.vocabulary).toContain('Vega');
    expect(saves()).toBe(1);
  });

  it('a word of 20 letters typed at normal speed saves once', async () => {
    await open('profile');
    const word = 'Développeuse mobiles';
    for (let i = 1; i <= word.length; i++) await key(input('p-role'), word.slice(0, i), 200);
    await pause();
    expect(word).toHaveLength(20);
    expect(saves()).toBe(1);
    expect(stored.profile.role).toBe(word);
  });

  it('saves what is typed at once when the field is left, on Enter and on ⌘S', async () => {
    await open('profile');
    await key(input('p-role'), 'Architecte');
    await leave(input('p-role'));
    expect(stored.profile.role).toBe('Architecte');
    await key(input('p-team'), 'VEGA');
    await enter(input('p-team'));
    expect(stored.profile.team).toBe('VEGA');
    await key(input('p-team'), 'LYRA');
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 's', metaKey: true }));
    await settle();
    expect(stored.profile.team).toBe('LYRA');
    expect(status()).toBe('Enregistré');
  });

  it('saves when the section changes and when the window is hidden', async () => {
    await open('profile');
    await key(input('p-role'), 'Architecte');
    navigate('/settings?section=privacy');
    await settle();
    expect(stored.profile.role).toBe('Architecte');
    navigate('/settings?section=profile');
    await settle();
    await key(input('p-team'), 'VEGA');
    // The window loses the focus: the field keeps it.
    input('p-team').dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    await settle();
    expect(stored.profile.team).toBe('VEGA');
  });

  it('leaves the screen at once, without asking, and saves', async () => {
    await open('profile');
    await key(input('p-role'), 'Architecte');
    navigate('/meetings');
    await settle();
    expect(dialog()).toBeNull();
    expect(router.route.path).toBe('/meetings');
    expect(stored.profile.role).toBe('Architecte');
  });
});

describe('typing is never disturbed', () => {
  it('keeps the spaces and what was typed since the request left; cleaned once the field is left', async () => {
    await open('profile');
    const answerSave = slowSaves();
    const field = input('p-role');
    await key(field, 'Chef ', 1000);
    expect(saves()).toBe(1);
    await key(field, 'Chef de');
    await answerSave();
    expect(field.value).toBe('Chef de');
    expect(document.activeElement).toBe(field);
    await pause();
    expect(saves()).toBe(2);
    await answerSave();
    expect(field.value).toBe('Chef de');
  });

  it('does not rewrite the focused field with the cleaned value', async () => {
    await open('profile');
    const field = input('p-role');
    await key(field, 'Chef ', 1000);
    expect(stored.profile.role).toBe('Chef');
    expect(field.value).toBe('Chef ');
    await pause();
    expect(saves()).toBe(1);
    await leave(field);
    expect(field.value).toBe('Chef');
    expect(saves()).toBe(1);
  });

  it('two fast changes while a save is in flight go together in the next one', async () => {
    await open('profile');
    const answerSave = slowSaves();
    await click(toggle('Touche « / »'));
    await click(toggle('à l’ouverture de session'));
    await key(input('p-team'), 'VEGA');
    await leave(input('p-team'));
    expect(saves()).toBe(1);
    await answerSave();
    expect(saves()).toBe(2);
    expect(sent().profile.team).toBe('VEGA');
    await answerSave();
    expect(stored.profile.slash_search).toBe(false);
    expect(stored.profile.team).toBe('VEGA');
  });

  it('says « Enregistrement… » only when it lasts', async () => {
    await open('profile');
    const answerSave = slowSaves();
    await click(toggle('Touche « / »'));
    expect(status()).toBe('');
    await settle(700);
    expect(status()).toBe('Enregistrement…');
    await answerSave();
    expect(status()).toBe('Enregistré');
  });

  it('keeps an unnamed custom format until it has a name', async () => {
    stored.report.templates = [];
    await open('reports');
    await click(button('Nouveau format')!);
    const name = target.querySelector<HTMLInputElement>('input[aria-label="Nom du format"]')!;
    expect(name).not.toBeNull();
    await key(name, 'Note', 1000);
    expect(stored.report.templates.map((x) => x.id)).toEqual(['perso-note']);
    await leave(name);
    // Emptied while retyping: the saved name and its instructions stay.
    await key(name, '', 1000);
    expect(stored.report.templates.map((x) => x.name)).toEqual(['Note']);
    expect(name.value).toBe('');
  });
});

describe('a refused value and a failed save', () => {
  it('keeps the refused value with its reason, and saves the other settings', async () => {
    await open('voice');
    await key(input('wake'), '', 1000);
    expect(saves()).toBe(0);
    expect(target.querySelector('[data-field-error]')?.textContent).toContain('ne peut pas être vide');
    await click(toggle('Exiger un préfixe'));
    expect(saves()).toBe(1);
    expect(sent().voice.wake_word).toBe('Khairan');
    expect(input('wake').value).toBe('');
    await key(input('wake'), 'Greffier', 1000);
    expect(stored.voice.wake_word).toBe('Greffier');
    expect(target.querySelector('[data-field-error]')).toBeNull();
  });

  it('a value the core refuses does not block the others', async () => {
    await open('profile');
    mocks.saveSettings.mockImplementation(async (s: Settings) => {
      if (s.profile.jira_key_pattern.includes('(?')) throw new Error('motif des clés Jira invalide');
      return structuredClone((stored = cleaned(s)));
    });
    await key(input('p-jira'), '(?<x', 1000);
    expect(target.querySelector('[data-field-error]')?.textContent).toContain('motif des clés Jira invalide');
    expect(input('p-jira').value).toBe('(?<x');
    await click(toggle('Touche « / »'));
    expect(stored.profile.slash_search).toBe(false);
    expect(stored.profile.jira_key_pattern).not.toBe('(?<x');
  });

  it('leaving with a refused value asks once: go back or drop it', async () => {
    await open('voice');
    await key(input('wake'), '', 1000);
    navigate('/meetings');
    await settle();
    expect(dialog()?.textContent).toContain('Cette valeur n’est pas enregistrée');
    await answer('Annuler');
    expect(router.route.path).toBe('/settings');
    expect(input('wake').value).toBe('');
    navigate('/meetings');
    await settle();
    await answer('Abandonner la valeur');
    expect(router.route.path).toBe('/meetings');
    expect(saves()).toBe(0);
  });

  it('a failed save keeps the change, offers « Réessayer » and does not retry on its own', async () => {
    await open('profile');
    mocks.saveSettings.mockRejectedValue(new Error('base occupée'));
    await key(input('p-role'), 'Architecte', 1000);
    const tried = saves();
    await settle(60_000);
    expect(saves()).toBe(tried);
    expect(input('p-role').value).toBe('Architecte');
    expect(target.querySelector('[data-save-failed]')?.textContent).toContain('base occupée');
    mocks.saveSettings.mockImplementation(async (s: Settings) => structuredClone((stored = cleaned(s))));
    await click(button('Réessayer')!);
    expect(stored.profile.role).toBe('Architecte');
    expect(target.querySelector('[data-save-failed]')).toBeNull();
    expect(status()).toBe('Enregistré');
  });

  it('does not say « Enregistré » beside a save that just failed', async () => {
    await open('profile');
    await key(input('p-role'), 'Architecte', 1000);
    expect(status()).toBe('Enregistré');
    mocks.saveSettings.mockRejectedValue(new Error('base occupée'));
    await key(input('p-team'), 'VEGA', 1000);
    expect(target.querySelector('[data-save-failed]')).not.toBeNull();
    expect(status()).toBe('');
  });

  it('says why an empty wake word is not saved once, not twice', async () => {
    mocks.checkWakeWord.mockImplementation(async (word: string) => ({ warnings: [], errors: word.trim() ? [] : ['Le mot d’appel ne peut pas être vide.'], syllables: 1, history_count: 0, meetings_scanned: 0 }));
    await open('voice');
    await key(input('wake'), '', 1000);
    expect(target.textContent!.split('ne peut pas être vide')).toHaveLength(2);
  });
});

describe('changed elsewhere meanwhile', () => {
  it('keeps what is being typed and takes the other fields', async () => {
    await open('profile');
    await key(input('p-role'), 'Archi');
    await outside((s) => (s.profile.team = 'VEGA'));
    expect(input('p-role').value).toBe('Archi');
    expect(input('p-team').value).toBe('VEGA');
    await pause();
    expect(sent().profile.team).toBe('VEGA');
    expect(sent().profile.role).toBe('Archi');
    expect(target.querySelector('[data-settings-conflict]')).toBeNull();
  });
});

describe('confirmations', () => {
  it('keeps a change made elsewhere while the question was open', async () => {
    stored.privacy.transcript_retention_days = 90;
    await open('privacy');
    await key(input('transcript-ret'), '30');
    await leave(input('transcript-ret'));
    await outside((s) => (s.profile.team = 'VEGA'));
    await answer('Raccourcir');
    expect(stored.profile.team).toBe('VEGA');
    expect(stored.privacy.transcript_retention_days).toBe(30);
  });

  const radio = (id: string) => target.querySelector<HTMLInputElement>(`input[type="radio"][value="${id}"]`)!;

  it('asks before the text goes to another agent; refusing puts the choice back', async () => {
    stored.agent.provider = 'claude-code';
    await open('agent');
    const select = target.querySelector<HTMLSelectElement>('#quota-backup')!;
    select.append(new Option('Codex', 'codex'));
    const choose = async (v: string) => {
      select.value = v;
      select.dispatchEvent(new Event('change', { bubbles: true }));
      await settle();
    };
    await choose('codex');
    expect(dialog()?.textContent).toContain('Codex');
    expect(saves()).toBe(0);
    await answer('Annuler');
    expect(select.value).toBe('');
    expect(saves()).toBe(0);
    await choose('codex');
    await answer('Envoyer à cet agent');
    expect(stored.agent.quota_backup).toBe('codex');
    // Back to none, or to the local AI: no question.
    await choose('');
    expect(dialog()).toBeNull();
    expect(stored.agent.quota_backup).toBe('');
  });

  it('asks before transcripts are kept less long, not when longer', async () => {
    stored.privacy.transcript_retention_days = 90;
    await open('privacy');
    const field = input('transcript-ret');
    await key(field, '3', 1000);
    // Still typing « 30 »: nothing asked yet.
    expect(dialog()).toBeNull();
    expect(saves()).toBe(0);
    await key(field, '30', 1000);
    await leave(field);
    expect(dialog()?.textContent).toContain('30');
    await answer('Annuler');
    expect(field.value).toBe('90');
    expect(saves()).toBe(0);
    await key(field, '30');
    await enter(field);
    await answer('Raccourcir');
    expect(stored.privacy.transcript_retention_days).toBe(30);
    await key(field, '365');
    await leave(field);
    expect(dialog()).toBeNull();
    expect(stored.privacy.transcript_retention_days).toBe(365);
  });

  it('the custom command is saved only when left or on Enter; a new program asks', async () => {
    stored.agent.provider = 'custom';
    stored.agent.custom_command = 'mon-agent --print';
    await open('agent');
    const field = input('custom-cmd');
    await key(field, 'mon-agent --print --fast', 5000);
    expect(saves()).toBe(0);
    await enter(field);
    expect(dialog()).toBeNull();
    expect(stored.agent.custom_command).toBe('mon-agent --print --fast');
    await key(field, 'autre-agent --print', 5000);
    field.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    await settle(5000);
    expect(stored.agent.custom_command).toBe('mon-agent --print --fast');
    await leave(field);
    expect(dialog()?.textContent).toContain('autre-agent');
    await answer('Annuler');
    expect(field.value).toBe('mon-agent --print --fast');
    await key(field, 'brouillon');
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await settle();
    expect(field.value).toBe('mon-agent --print --fast');
  });

  it('a click that leaves the focus in the command field does not save it', async () => {
    stored.agent.provider = 'custom';
    stored.agent.custom_command = 'mon-agent --print';
    await open('agent');
    await key(input('custom-cmd'), 'mon-agent --pr');
    await click(target.querySelector<HTMLLabelElement>('label[for="custom-cmd"]')!);
    input('custom-cmd').dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    await settle(5000);
    expect(stored.agent.custom_command).toBe('mon-agent --print');
  });

  it('choosing the custom agent then entering its first command asks once', async () => {
    stored.agent.provider = 'claude-code';
    stored.agent.custom_command = '';
    mocks.saveSettings.mockImplementation(async (s: Settings) => structuredClone((stored = cleaned(s))));
    await open('agent');
    await click(radio('custom'));
    // No command yet: nothing can receive the text.
    expect(dialog()).toBeNull();
    expect(stored.agent.provider).toBe('custom');
    await key(input('custom-cmd'), 'mon-agent --print');
    await leave(input('custom-cmd'));
    expect(dialog()?.textContent).toContain('mon-agent');
    await answer('Envoyer à cet agent');
    expect(stored.agent.custom_command).toBe('mon-agent --print');
    expect(dialog()).toBeNull();
    // Another agent again: asked again.
    await click(radio('claude-code'));
    expect(dialog()?.textContent).toContain('Claude');
  });

  it('asks for another agent, and a refusal puts it back with its models; not for the local AI', async () => {
    stored.agent.provider = 'claude-code';
    stored.agent.tiers.search.model = 'sonnet';
    await open('agent');
    await click(radio('codex'));
    expect(dialog()?.textContent).toContain('Codex');
    expect(saves()).toBe(0);
    await answer('Annuler');
    expect(radio('claude-code').checked).toBe(true);
    expect(saves()).toBe(0);
    await click(radio('local'));
    expect(dialog()).toBeNull();
    expect(stored.agent.provider).toBe('local');
  });
});

describe('« Annuler » in the toast', () => {
  const undo = async () => {
    runToastAction(toasts.list.find((x) => x.action)!.id);
    await settle();
  };
  const template = { id: 'perso-note', name: 'Note', instructions: 'Trois puces.' };

  it('puts a deleted format back at its place, as the default if it was, keeping later changes', async () => {
    stored.report.templates = [{ id: 'perso-a', name: 'A', instructions: '' }, template, { id: 'perso-z', name: 'Z', instructions: '' }];
    stored.report.default_template = 'perso-note';
    await open('reports');
    await click(target.querySelector<HTMLButtonElement>('button[aria-label="Supprimer le format Note"]')!);
    expect(dialog()).toBeNull();
    expect(stored.report.templates).toHaveLength(2);
    expect(toasts.list[0].text).toBe('Format supprimé.');
    await click(toggle('à l’arrêt'));
    await undo();
    expect(stored.report.templates.map((x) => x.id)).toEqual(['perso-a', 'perso-note', 'perso-z']);
    expect(stored.report.templates[1]).toEqual(template);
    expect(stored.report.default_template).toBe('perso-note');
    expect(stored.report.ask_context_on_stop).toBe(!defaultSettings().report.ask_context_on_stop);
  });

  it('works after the screen is left', async () => {
    stored.report.templates = [template];
    await open('reports');
    await click(target.querySelector<HTMLButtonElement>('button[aria-label="Supprimer le format Note"]')!);
    await unmount(screen!);
    screen = null;
    stored.profile.team = 'VEGA';
    await undo();
    expect(stored.report.templates).toEqual([template]);
    expect(stored.profile.team).toBe('VEGA');
  });

  it('gives back a custom consent message, only when one was replaced', async () => {
    stored.privacy.consent_message = 'Cette réunion est transcrite par mes soins.';
    await open('privacy');
    await click(button('Revenir au message par défaut')!);
    expect(stored.privacy.consent_message).not.toContain('mes soins');
    await undo();
    expect(stored.privacy.consent_message).toContain('mes soins');
    toasts.list = [];
    await click(button('Revenir au message par défaut')!);
    toasts.list = [];
    await click(button('Revenir au message par défaut')!);
    expect(toasts.list).toEqual([]);
  });

  it('gives back an excluded title removed with its cross or Backspace', async () => {
    stored.privacy.excluded_titles = ['RH', 'médical'];
    await open('privacy');
    await click(target.querySelector<HTMLButtonElement>('button[aria-label="Retirer RH"]')!);
    expect(stored.privacy.excluded_titles).toEqual(['médical']);
    expect(toasts.list[0].text).toContain('RH');
    await undo();
    expect(stored.privacy.excluded_titles).toEqual(['RH', 'médical']);
    const field = target.querySelector<HTMLInputElement>('input[aria-label="Titres exclus : ajouter"]')!;
    field.focus();
    field.dispatchEvent(new KeyboardEvent('keydown', { key: 'Backspace', bubbles: true }));
    await settle();
    expect(stored.privacy.excluded_titles).toEqual(['RH']);
    await undo();
    expect(stored.privacy.excluded_titles).toEqual(['RH', 'médical']);
  });
});

describe('a number emptied then left', () => {
  /** Tab away: the browser reports the change, then the focus goes. */
  async function tabAway(el: HTMLInputElement) {
    el.dispatchEvent(new Event('change', { bubbles: true }));
    await settle();
    await leave(el);
  }

  for (const [id, path, from, to] of [
    ['transcript-ret', 'transcript_retention_days', 90, 365],
    ['audio-ret', 'audio_retention_days', 7, 30],
  ] as const) {
    it(`${id}: keeps the value saved since the field was entered`, async () => {
      stored.privacy[path] = from;
      await open('privacy');
      await key(input(id), String(to), 1000);
      expect(stored.privacy[path]).toBe(to);
      await key(input(id), '');
      await tabAway(input(id));
      expect(input(id).value).toBe(String(to));
      expect(stored.privacy[path]).toBe(to);
      expect(dialog()).toBeNull();
    });

    it(`${id}: emptied without a pause, nothing saved changes`, async () => {
      stored.privacy[path] = from;
      await open('privacy');
      await key(input(id), String(to));
      await key(input(id), '', 1000);
      input(id).dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
      await tabAway(input(id));
      expect(input(id).value).toBe(String(from));
      expect(saves()).toBe(0);
      expect(dialog()).toBeNull();
    });
  }

  it('emptied while the number is still being saved, that number stays', async () => {
    stored.privacy.transcript_retention_days = 90;
    await open('privacy');
    const answerSave = slowSaves();
    await key(input('transcript-ret'), '365', 1000);
    await key(input('transcript-ret'), '');
    await tabAway(input('transcript-ret'));
    await answerSave();
    expect(input('transcript-ret').value).toBe('365');
    expect(stored.privacy.transcript_retention_days).toBe(365);
    expect(saves()).toBe(1);
    expect(dialog()).toBeNull();
  });

  it('after « Conserver indéfiniment » is turned off, leaving the field empty keeps forever', async () => {
    stored.privacy.transcript_retention_days = null;
    await open('privacy');
    await click(toggle('Conserver indéfiniment'));
    await key(input('transcript-ret'), '', 1000);
    await tabAway(input('transcript-ret'));
    expect(toggle('Conserver indéfiniment').checked).toBe(true);
    expect(saves()).toBe(0);
    expect(dialog()).toBeNull();
  });
});
