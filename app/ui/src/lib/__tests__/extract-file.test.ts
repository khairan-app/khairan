// An extract shared as a file (#947) outside the app: downloaded with today's extension (`.khairan`),
// as the app's save window proposes it. Invented data only.
import { afterEach, describe, expect, it } from 'vitest';
import { api } from '../api';
import { saveExtractFile } from '../extracts';
import { SHARE_EXTENSION } from '../stenoFiles.svelte';

const original = { create: URL.createObjectURL, revoke: URL.revokeObjectURL };
afterEach(() => Object.assign(URL, { createObjectURL: original.create, revokeObjectURL: original.revoke }));

describe('an extract shared as a file', () => {
  it('is downloaded as a .khairan file', async () => {
    const names: string[] = [];
    Object.assign(URL, { createObjectURL: () => 'blob:synthetic', revokeObjectURL: () => {} });
    const click = HTMLAnchorElement.prototype.click;
    HTMLAnchorElement.prototype.click = function (this: HTMLAnchorElement) {
      names.push(this.download);
    };
    try {
      const first = (await api.listMeetings()).find((m) => !m.confidential)!;
      const segments = await api.getTranscript(first.id, false);
      const said = segments.filter((s) => !s.private && !s.is_echo).slice(0, 2).map((s) => s.id);
      const e = await api.createExtract(first.id, { segmentIds: said }, 'Le parapluie');
      const name = await saveExtractFile(e);
      expect(SHARE_EXTENSION).toBe('khairan');
      expect(name).toBe(`${first.id}-le-parapluie.khairan`);
      expect(names).toEqual([name]);
    } finally {
      HTMLAnchorElement.prototype.click = click;
    }
  });
});
