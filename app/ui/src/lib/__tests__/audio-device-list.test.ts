import { flushSync, mount, unmount } from 'svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { live } from '../live.svelte';
import { defaultSettings } from '../mock-data';
import type { AudioDevice, LiveState } from '../types';
import InputDevice from '../../routes/settings/InputDevice.svelte';
import VoiceSection from '../../routes/settings/VoiceSection.svelte';

// The program that lists the microphones and the loudspeakers may be away, then back, while the settings are open: it runs a
// moment before it has its lists, and an empty one does not mean yet that nothing is plugged in.

type Lists = { inputs: AudioDevice[]; outputs: AudioDevice[] };
const answers = vi.hoisted(() => ({ devices: { inputs: [], outputs: [] } as Lists, asked: 0, late: null as ((lists: Lists) => void)[] | null }));
vi.mock('../api', () => ({
  isTauri: true,
  api: new Proxy({}, {
    get: (_, k) => async () => {
      if (k !== 'listAudioDevices') return null;
      answers.asked += 1;
      const { late } = answers;
      return late ? new Promise<Lists>((answer) => late.push(answer)) : structuredClone(answers.devices);
    },
  }),
  onEvent: () => () => {},
}));

const desk: AudioDevice = { id: 'desk', name: 'Micro de bureau', default: true, transport: 'usb' };
const speakers: AudioDevice = { id: 'speakers', name: 'Haut-parleurs', default: true, transport: 'builtin' };
const AWAY = 'Liste indisponible pour l’instant.';
const NONE = 'Aucun micro branché.';

let component: ReturnType<typeof mount> | undefined;
let target: HTMLElement;
const before = { ...live.s };

beforeEach(() => {
  vi.useFakeTimers();
  answers.devices = { inputs: [], outputs: [] };
  answers.asked = 0;
  answers.late = null;
  target = document.createElement('div');
  document.body.appendChild(target);
});

afterEach(() => {
  if (component) unmount(component);
  component = undefined;
  target.remove();
  live.s = { ...before };
  vi.useRealTimers();
});

const program = (sidecar: LiveState['sidecar']) => {
  live.s = { ...live.s, sidecar };
  flushSync();
};
const later = async (ms: number) => {
  await vi.advanceTimersByTimeAsync(ms);
  flushSync();
};
const said = () => target.textContent ?? '';

describe('the lists of microphones and loudspeakers in the settings', () => {
  it('come by themselves once the program that makes them is back', async () => {
    program('missing');
    component = mount(InputDevice, { target, props: { settings: defaultSettings() } });
    await later(0);
    expect(said()).toContain(AWAY);

    program('running');
    await later(0);
    expect(said()).toContain(AWAY);
    expect(said()).not.toContain(NONE);
    answers.devices = { inputs: [desk], outputs: [speakers] };
    await later(1000);
    expect(said()).toContain('Micro de bureau');
    expect(said()).not.toContain(AWAY);

    // Listed: nothing more is asked, whatever the sound levels that come meanwhile.
    const { asked } = answers;
    for (let i = 0; i < 5; i++) program('running');
    await later(10_000);
    expect(answers.asked).toBe(asked);
  });

  it('say at once that no microphone is plugged in when the loudspeakers are listed', async () => {
    answers.devices = { inputs: [], outputs: [speakers] };
    program('running');
    component = mount(InputDevice, { target, props: { settings: defaultSettings() } });
    await later(0);
    expect(said()).toContain(NONE);
  });

  it('are those of the last answer asked for, whatever the order in which they come', async () => {
    const late: ((lists: Lists) => void)[] = [];
    answers.late = late;
    program('missing');
    component = mount(InputDevice, { target, props: { settings: defaultSettings() } });
    await later(0);
    answers.late = null;
    answers.devices = { inputs: [desk], outputs: [speakers] };
    program('running');
    await later(0);
    expect(said()).toContain('Micro de bureau');
    expect(late).toHaveLength(1);
    for (const answer of late) answer({ inputs: [], outputs: [] });
    await later(0);
    expect(said()).toContain('Micro de bureau');
  });

  it('say that nothing is plugged in on a computer that has no sound at all, after a few seconds', async () => {
    program('running');
    component = mount(InputDevice, { target, props: { settings: defaultSettings() } });
    await later(0);
    expect(said()).toContain(AWAY);
    await later(4000);
    expect(said()).toContain(AWAY);
    await later(6000);
    expect(said()).toContain(NONE);
    const { asked } = answers;
    await later(10_000);
    expect(answers.asked).toBe(asked);
    program('error');
    await later(0);
    expect(said()).toContain(AWAY);
  });

  it('are the same for the sound of a command', async () => {
    const settings = defaultSettings();
    settings.voice.feedback = 'system';
    program('missing');
    component = mount(VoiceSection, { target, props: { settings, ensureSaved: async () => {} } });
    await later(0);
    expect(said()).toContain(AWAY);
    answers.devices = { inputs: [desk], outputs: [speakers] };
    program('running');
    await later(0);
    expect(said()).toContain('Haut-parleurs');
    expect(said()).not.toContain(AWAY);
  });
});
