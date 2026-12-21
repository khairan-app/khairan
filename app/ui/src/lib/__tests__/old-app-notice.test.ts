import { flushSync, mount, tick, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { OldApp } from '../types';
import { toasts } from '../ui.svelte';
import OldAppNotice from '../components/OldAppNotice.svelte';

const mocks = vi.hoisted(() => ({ oldAppStatus: vi.fn(), trashOldApp: vi.fn(), dismissOldApp: vi.fn() }));
vi.mock('../api', () => ({
  isTauri: false,
  api: new Proxy({}, { get: (_, k: string) => (k in mocks ? mocks[k as keyof typeof mocks] : async () => null) }),
  onEvent: () => () => {},
  onResync: () => () => {},
}));

const idle: OldApp = { path: '/Applications/Steno.app', running: false };
const running: OldApp = { ...idle, running: true };

let component: ReturnType<typeof mount> | null = null;
let target: HTMLElement;
let closed: ReturnType<typeof vi.fn<() => void>>;

async function settle() {
  for (let i = 0; i < 6; i++) {
    await new Promise((r) => setTimeout(r, 0));
    flushSync();
  }
  await tick();
}

async function show(first: OldApp | null) {
  mocks.oldAppStatus.mockResolvedValueOnce(first);
  component = mount(OldAppNotice, { target, props: { onclosed: closed } });
  await settle();
}

const button = (name: string) => [...target.querySelectorAll('button')].find((b) => b.textContent?.trim() === name);
const notice = () => target.querySelector('[data-old-app]');

beforeEach(() => {
  target = document.createElement('div');
  document.body.appendChild(target);
  closed = vi.fn<() => void>();
  for (const m of Object.values(mocks)) m.mockReset();
  mocks.dismissOldApp.mockResolvedValue(null);
  toasts.list.length = 0;
});

afterEach(async () => {
  if (component) await unmount(component);
  component = null;
  target.remove();
});

describe('Sténo 1.x still installed (macOS)', () => {
  it('shows nothing when there is nothing to offer (Linux, Windows, dismissed)', async () => {
    await show(null);
    expect(notice()).toBeNull();
  });

  it('says the data stays and moves Sténo to the Trash only on a click', async () => {
    await show(idle);
    expect(notice()?.textContent).toContain('Sténo est encore installé');
    expect(notice()?.textContent).toContain('rien n’est supprimé');
    expect(notice()?.textContent).toContain('/Applications/Steno.app');
    expect(mocks.trashOldApp).not.toHaveBeenCalled();

    mocks.trashOldApp.mockResolvedValue(null);
    button('Mettre Sténo à la corbeille')!.click();
    await settle();
    expect(mocks.trashOldApp).toHaveBeenCalledTimes(1);
    expect(notice()).toBeNull();
    expect(closed).toHaveBeenCalled();
    expect(toasts.list.map((x) => x.text)).toEqual(['Sténo est dans la corbeille : vous pouvez l’y récupérer si besoin.']);
  });

  it('offers the next copy once one is in the Trash', async () => {
    await show(idle);
    const other: OldApp = { path: '/Users/sacha/Applications/Steno.app', running: false };
    mocks.trashOldApp.mockResolvedValue(other);
    button('Mettre Sténo à la corbeille')!.click();
    await settle();
    expect(notice()?.textContent).toContain(other.path);
    expect(closed).not.toHaveBeenCalled();
  });

  it('asks to quit a running Sténo first, never offers to move it, and checks again', async () => {
    await show(running);
    expect(button('Mettre Sténo à la corbeille')).toBeUndefined();
    expect(notice()?.querySelector('[role="status"]')?.textContent).toContain('quittez-le d’abord');

    mocks.oldAppStatus.mockResolvedValueOnce(running);
    button('Vérifier à nouveau')!.click();
    await settle();
    expect(notice()?.querySelector('[role="status"]')?.textContent).toContain('Sténo est toujours ouvert');
    expect(button('Mettre Sténo à la corbeille')).toBeUndefined();

    mocks.oldAppStatus.mockResolvedValueOnce(idle);
    button('Vérifier à nouveau')!.click();
    await settle();
    expect(button('Mettre Sténo à la corbeille')).toBeTruthy();
    expect(notice()?.querySelector('[role="status"]')?.textContent?.trim()).toBe('');
    expect(mocks.trashOldApp).not.toHaveBeenCalled();
  });

  it('keeps it when Sténo was opened in the meantime', async () => {
    await show(idle);
    mocks.trashOldApp.mockResolvedValue(running);
    button('Mettre Sténo à la corbeille')!.click();
    await settle();
    expect(notice()?.querySelector('[role="status"]')?.textContent).toContain('Sténo est toujours ouvert');
    expect(button('Vérifier à nouveau')).toBeTruthy();
    expect(toasts.list).toEqual([]);
  });

  it('« Plus tard » hides it for this run, « Ne plus demander » for good', async () => {
    await show(idle);
    button('Plus tard')!.click();
    await settle();
    expect(mocks.dismissOldApp).toHaveBeenCalledWith(false);
    expect(notice()).toBeNull();
    expect(closed).toHaveBeenCalledTimes(1);
    await unmount(component!);

    await show(idle);
    button('Ne plus demander')!.click();
    await settle();
    expect(mocks.dismissOldApp).toHaveBeenLastCalledWith(true);
    expect(notice()).toBeNull();
  });

  it('keeps the notice when moving fails, with the error', async () => {
    await show(idle);
    mocks.trashOldApp.mockRejectedValue(new Error('Sténo n’a pas pu être mis à la corbeille : refusé'));
    button('Mettre Sténo à la corbeille')!.click();
    await settle();
    expect(notice()).not.toBeNull();
    expect(toasts.list.map((x) => x.kind)).toEqual(['err']);
  });
});
