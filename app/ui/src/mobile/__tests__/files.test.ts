import { beforeEach, describe, expect, it, vi } from 'vitest';

const native = vi.hoisted(() => ({ openAttachedFile: vi.fn(), saveAttachedFile: vi.fn(), shareAttachedFile: vi.fn() }));
const ui = vi.hoisted(() => ({ confirmDialog: vi.fn(), selectDialog: vi.fn(), toast: vi.fn() }));
const system = vi.hoisted(() => ({ isAndroid: false }));
vi.mock('../native', () => native);
vi.mock('../../lib/ui.svelte', () => ui);
vi.mock('../system.svelte', () => system);

import { showFile } from '../files';

const archive = { id: 7, name: 'maquettes-cygne.zip' };

describe('a file attached to a note, touched', () => {
  beforeEach(() => {
    vi.resetAllMocks();
    native.openAttachedFile.mockResolvedValue(false);
    system.isAndroid = false;
  });

  it('is shown by the system when it can be, and nothing is asked', async () => {
    native.openAttachedFile.mockResolvedValue(true);
    await showFile({ id: 3, name: 'plan.pdf' });
    expect(ui.confirmDialog).not.toHaveBeenCalled();
    expect(ui.selectDialog).not.toHaveBeenCalled();
    expect(native.shareAttachedFile).not.toHaveBeenCalled();
  });

  it('goes to the share sheet of the iPhone once the user says so', async () => {
    ui.confirmDialog.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    await showFile(archive);
    expect(native.shareAttachedFile).not.toHaveBeenCalled();
    await showFile(archive);
    expect(native.shareAttachedFile).toHaveBeenCalledExactlyOnceWith(7);
  });

  it('is saved or sent on Android, and a change of mind says nothing', async () => {
    system.isAndroid = true;
    ui.selectDialog.mockResolvedValueOnce('send').mockResolvedValueOnce(null).mockResolvedValue('save');
    native.saveAttachedFile.mockResolvedValueOnce(false).mockResolvedValueOnce(true);
    await showFile(archive);
    expect(native.shareAttachedFile).toHaveBeenCalledExactlyOnceWith(7);
    await showFile(archive);
    expect(native.saveAttachedFile).not.toHaveBeenCalled();
    await showFile(archive);
    expect(ui.toast).not.toHaveBeenCalled();
    await showFile(archive);
    expect(ui.toast).toHaveBeenCalledOnce();
  });
});
