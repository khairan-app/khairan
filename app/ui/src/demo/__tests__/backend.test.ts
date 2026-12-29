import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Backend } from '../../lib/api';
import { apiError } from '../../lib/errors';
import type { Lang } from '../../lib/i18n.svelte';
import { toasts } from '../../lib/ui.svelte';
import { ANSWERS, demoBackend, REFUSALS, WORKS } from '../backend';
import { DAILY } from '../world';

const API = readFileSync(join(__dirname, '../../lib/api.ts'), 'utf8');
/** Every command the interface may call. */
const COMMANDS = new Set([...API.matchAll(/\bcall<.*?>\(\s*'(\w+)'/g)].map((m) => m[1]));

const refusal = async (b: Backend, cmd: string, args?: Record<string, unknown>) => apiError(await b.invoke(cmd, args).then(() => 'answered', (e) => e));

afterEach(() => {
  toasts.list = [];
});

it('names only commands that the interface calls', () => {
  expect(COMMANDS.size).toBeGreaterThan(200);
  for (const cmd of [...WORKS, ...Object.keys(ANSWERS), ...Object.keys(REFUSALS)]) expect(COMMANDS, cmd).toContain(cmd);
});

it('answers, works or refuses: a command is in one list only', () => {
  const all = [...WORKS, ...Object.keys(ANSWERS), ...Object.keys(REFUSALS)];
  expect(all.length).toBe(new Set(all).size);
});

describe.each<Lang>(['fr', 'en'])('the backend of the demo (%s)', (lang) => {
  const b = demoBackend(lang, new Date('2027-01-13T14:20'));

  it('shows its own meetings, not those of the tests', async () => {
    const list = await b.invoke<{ id: string; title: string }[]>('list_meetings', { filter: {} });
    expect(list[0]).toMatchObject({ id: DAILY, title: lang === 'fr' ? 'Daily CYGNE' : 'CYGNE daily' });
    expect(await b.invoke('live_state')).toMatchObject({ state: 'idle', meeting: null, call: { active: false } });
  });

  it('keeps what is written while the page is open', async () => {
    const memo = await b.invoke<{ id: number }>('create_memo', { body: 'Milk' });
    expect(await b.invoke('get_memo', { id: memo.id })).toMatchObject({ body: 'Milk' });
  });

  it.each(['start_meeting', 'ask', 'import_recording', 'save_export', 'device_sync_new_code', 'request_permission', 'delete_all_data'])('says in one sentence that it does not do %s', async (cmd) => {
    const e = await refusal(b, cmd);
    expect(e.code).toBe('unavailable');
    expect(e.message).toMatch(lang === 'fr' ? /démo/ : /demo/);
  });

  it('refuses a command nobody thought of, rather than the fake backend answering it', async () => {
    expect((await refusal(b, 'wake_detect')).code).toBe('unavailable');
    expect((await refusal(b, 'not_a_command')).code).toBe('unavailable');
  });

  it('opens no made-up address, and says so', async () => {
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    await b.openExternal('https://git.example.com/cygne/ms-booking');
    expect(open).not.toHaveBeenCalled();
    expect(toasts.list.map((x) => x.text).join()).toMatch(lang === 'fr' ? /inventée/ : /made up/);
    await b.openExternal('https://github.com/khairan-app/khairan');
    expect(open).toHaveBeenCalledWith('https://github.com/khairan-app/khairan', '_blank', 'noopener');
  });

  it('has no update, no device and no agent to install', async () => {
    expect(await b.invoke('get_update_status')).toMatchObject({ latest: null });
    expect(await b.invoke('device_sync_status')).toMatchObject({ devices: [] });
    expect(await b.invoke('list_memo_sync_links')).toEqual([]);
  });
});

it('says what fails in English too', async () => {
  const b = demoBackend('en', new Date('2027-01-13T14:20'));
  const e = await refusal(b, 'get_memo', { id: 999 });
  expect(e.message).not.toMatch(/[éèà]|introuvable/);
});
