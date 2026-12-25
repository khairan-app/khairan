// The backend of the phone app (`app/mobile`): every command of the core goes through one Tauri
// command, `core_call`, which holds the list of what a phone may ask. The phone's own commands
// (share sheet, calendar, appearance) are in `src/mobile/native.ts`.
import type { Backend } from './api';

/** What the backend needs of Tauri: `invoke`, `listen` and the address of an attached file. */
export type PhoneBridge = {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  listen: (name: string, cb: (payload: unknown) => void) => Promise<() => void>;
  fileUrl: (id: string, scheme: string) => string;
};

export function phoneBackend(bridge: PhoneBridge): Backend {
  return {
    invoke: (cmd, args) => bridge.invoke('core_call', { cmd, args: args ?? {} }),
    listen: (name, cb) => bridge.listen(name, cb as (payload: unknown) => void),
    // One page, one window: nothing to bring forward or to hide.
    openMain: async () => {},
    hideCurrent: async () => {},
    openExternal: (url) => bridge.invoke('open_url', { url }),
    // What this phone recorded: a computer's kept audio never comes here, and the core then has none.
    audioUrl: async (meetingId) => bridge.fileUrl(meetingId, 'stenoaudio'),
    memoFileUrl: async (id) => bridge.fileUrl(String(id), 'stenofile'),
  };
}

/** The bridge of the running app. */
export async function tauriBridge(): Promise<PhoneBridge> {
  const core = await import('@tauri-apps/api/core');
  const ev = await import('@tauri-apps/api/event');
  return {
    invoke: (cmd, args) => core.invoke(cmd, args),
    listen: (name, cb) => ev.listen(name, (e) => cb(e.payload)),
    fileUrl: (id, scheme) => core.convertFileSrc(id, scheme),
  };
}
