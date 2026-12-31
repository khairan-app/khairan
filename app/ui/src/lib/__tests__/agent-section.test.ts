import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { AgentInfo, CliLink, Settings, SkillStatus } from '../types';
import { createMockBackend } from '../mock';
import AgentSection from '../../routes/settings/AgentSection.svelte';

const mocks = vi.hoisted(() => ({ detectAgents: vi.fn(), stenoSkillStatus: vi.fn(), linkCli: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  // Every other call answers nothing: the agent list only needs the detection.
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

// Made-up settings and agents from the fake backend.
const backend = createMockBackend();
const settings = await backend.invoke<Settings>('get_settings');
const agents = await backend.invoke<AgentInfo[]>('detect_agents');

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('Settings → AI agent with an agent CLI that does not start', () => {
  it('shows its error and an error badge, not a version and “Installé”', async () => {
    const error = '« claude --version » a échoué : Error: Cannot find module x';
    mocks.detectAgents.mockResolvedValue(agents.map((a) => (a.id === 'claude-code' ? { ...a, version: null, error } : a)));
    component = mount(AgentSection, { target, props: { settings: structuredClone(settings) } });
    await settle();

    const row = (id: string) => target.querySelector(`label.agent[data-agent="${id}"]`)!;
    expect(row('claude-code').textContent).toContain(error);
    expect(row('claude-code').textContent).not.toContain('Installé');
    expect(row('claude-code').querySelector('.badge.err')?.textContent).toBe('Erreur');
    expect(row('codex').textContent).toContain('Installé');
    expect(row('codex').querySelector('.badge.err')).toBeNull();
  });
});

describe('Settings → AI agent with an agent that this system does not have', () => {
  const reason = 'pas encore disponible sous Windows : Khairan ne peut pas y garantir que Codex ne fait que lire';
  const row = (id: string) => target.querySelector(`label.agent[data-agent="${id}"]`)!;
  beforeEach(() => mocks.detectAgents.mockResolvedValue(agents.map((a) => (a.id === 'codex' ? { ...a, installed: false, version: null, error: reason } : a))));

  it('gives the reason alone, without calling it “Supporté” nor only “Non installé”', async () => {
    component = mount(AgentSection, { target, props: { settings: structuredClone(settings) } });
    await settle();

    expect(row('codex').textContent).toContain(reason);
    expect(row('codex').querySelectorAll('.badge')).toHaveLength(0);
    expect(row('claude-code').textContent).toContain('Supporté');
  });

  it('does not ask to install it when the settings of another computer had chosen it', async () => {
    const chosen = structuredClone(settings);
    chosen.agent.provider = 'codex';
    component = mount(AgentSection, { target, props: { settings: chosen } });
    await settle();

    expect(target.querySelector('.missing')?.textContent).toBe('Codex ne peut pas être utilisé sur cet ordinateur : choisissez un autre agent.');
  });
});

describe('Settings → AI agent, installed from the .dmg (macOS)', () => {
  const bundled: SkillStatus = {
    targets: [],
    mcp: [{ agent: 'Claude Code', registered: false }],
    manual: [],
    cli: '/Applications/Khairan.app/Contents/MacOS/khairan',
    offer_cli_link: true,
  };
  const link = '/Users/camille/.local/bin/khairan';

  it('makes the bundled command available in the Terminal and says what to add to the PATH', async () => {
    mocks.detectAgents.mockResolvedValue(agents);
    mocks.stenoSkillStatus.mockResolvedValueOnce(bundled).mockResolvedValue({ ...bundled, cli: link, offer_cli_link: false });
    const created: CliLink = { state: 'created', link, target: bundled.cli!, path_line: 'export PATH="$HOME/.local/bin:$PATH"', profile: '~/.zprofile' };
    mocks.linkCli.mockResolvedValue(created);
    component = mount(AgentSection, { target, props: { settings: structuredClone(settings) } });
    await settle();

    const button = [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Rendre disponible')!;
    expect(button).toBeTruthy();
    button.click();
    await settle();
    expect(mocks.linkCli).toHaveBeenCalledOnce();
    expect(target.textContent).toContain(`Commande disponible : ${link} → ${bundled.cli}`);
    expect(target.textContent).toContain('ajoutez cette ligne à ~/.zprofile');
    expect(target.querySelector('code')?.textContent).toBe('export PATH="$HOME/.local/bin:$PATH"');
    expect([...target.querySelectorAll('button')].some((b) => b.textContent?.trim() === 'Rendre disponible')).toBe(false);
  });

  it('reports a file already in the way and keeps the button', async () => {
    mocks.detectAgents.mockResolvedValue(agents);
    mocks.stenoSkillStatus.mockResolvedValue(bundled);
    mocks.linkCli.mockResolvedValue({ state: 'conflict', link, target: bundled.cli! } satisfies CliLink);
    component = mount(AgentSection, { target, props: { settings: structuredClone(settings) } });
    await settle();
    [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Rendre disponible')!.click();
    await settle();
    expect(target.textContent).toContain(`${link} existe déjà et n’est pas la commande de Khairan`);
    expect([...target.querySelectorAll('button')].some((b) => b.textContent?.trim() === 'Rendre disponible')).toBe(true);
  });

  it('offers nothing when the terminal already has the command', async () => {
    mocks.detectAgents.mockResolvedValue(agents);
    mocks.stenoSkillStatus.mockResolvedValue({ ...bundled, cli: link, offer_cli_link: false });
    component = mount(AgentSection, { target, props: { settings: structuredClone(settings) } });
    await settle();
    expect(target.textContent).not.toContain('Commande « khairan » dans le Terminal');
  });
});
