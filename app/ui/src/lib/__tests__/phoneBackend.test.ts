import { describe, expect, it, vi } from 'vitest';
import { phoneBackend, type PhoneBridge } from '../phoneBackend';

const bridge = () => ({
  invoke: vi.fn(async () => 'answer') as unknown as PhoneBridge['invoke'] & ReturnType<typeof vi.fn>,
  listen: vi.fn(async () => () => {}),
  fileUrl: (id: string, scheme: string) => `${scheme}://localhost/${id}`,
});

describe('the backend of the phone app', () => {
  it('sends every command of the core through the one that holds the list', async () => {
    const b = bridge();
    expect(await phoneBackend(b).invoke('get_memo', { id: 3 })).toBe('answer');
    await phoneBackend(b).invoke('list_projects');
    expect(b.invoke.mock.calls).toEqual([
      ['core_call', { cmd: 'get_memo', args: { id: 3 } }],
      ['core_call', { cmd: 'list_projects', args: {} }],
    ]);
  });

  it('opens a link outside, serves an attached file and the sound of a meeting', async () => {
    const b = bridge();
    await phoneBackend(b).openExternal('https://example.com');
    expect(b.invoke).toHaveBeenCalledWith('open_url', { url: 'https://example.com' });
    expect(await phoneBackend(b).memoFileUrl(12)).toBe('stenofile://localhost/12');
    expect(await phoneBackend(b).audioUrl('2026-11-26-atelier')).toBe('stenoaudio://localhost/2026-11-26-atelier');
  });
});
