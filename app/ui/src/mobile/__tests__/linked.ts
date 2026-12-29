// A phone linked to a computer, as the core tells it: what the tests of its pages start from.
import type { DeviceSyncDevice, DeviceSyncElsewhere, DeviceSyncStatus } from '../../lib/types';

export const laptop = (o: Partial<DeviceSyncDevice> = {}): DeviceSyncDevice => ({ id: 'portable', name: 'MacBook de Camille', type: 'computer', state: 'up_to_date', via: 'wifi', last_at: '2026-11-26T14:00:00', error: null, version: 'same', answers: true, silent: false, ai: { report: [], question: [] }, ...o });
export const status = (o: Partial<DeviceSyncStatus> = {}): DeviceSyncStatus => ({
  name: 'iPhone de Camille',
  direct: { on: true, port: 47810, addresses: [], error: null },
  space: null,
  devices: [laptop()],
  progress: null,
  held: null,
  code: null,
  paused: null,
  files: { left: 0, bytes: 0, waits: null, any_network: false },
  elsewhere: [],
  ...o,
});
/** A meeting that the computer listens to: `meeting` is what the devices call it. */
export const there = (meeting: string, o: Partial<DeviceSyncElsewhere> = {}): DeviceSyncElsewhere => ({ meeting, device: 'portable', title: 'Point client Hublot', project_id: null, call_app: 'teams', started_at: '2026-11-26T13:52:56.000Z', state: 'listening', heard_at: null, asked: 0, here: null, ...o });
