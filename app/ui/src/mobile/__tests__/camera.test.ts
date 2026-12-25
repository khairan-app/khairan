// The camera that reads the code of a computer: one that can focus, whatever the system gives first.
import { expect, test } from 'vitest';
import { cameraBehind } from '../camera';

type Made = { label: string; focus: string[] | undefined; back?: boolean };
/** The cameras of a phone, in the order the system lists them. `named`: it tells their names. */
function phone(cameras: Made[], { named = true, broken = '' } = {}) {
  const opened: string[] = [];
  const running = new Set<string>();
  const asked: MediaTrackConstraints[] = [];
  const devices = {
    getUserMedia: async ({ video }: { video: MediaTrackConstraints }) => {
      asked.push(video);
      const exact = (video.deviceId as { exact: string } | undefined)?.exact;
      const c = exact ? cameras.find((x) => x.label === exact) : cameras.find((x) => x.back !== false);
      if (!c || c.label === broken) throw new DOMException('gone', 'NotReadableError');
      expect(running.size, 'one camera at a time').toBe(0);
      opened.push(c.label);
      running.add(c.label);
      const track = { stop: () => running.delete(c.label), getSettings: () => ({ deviceId: c.label }), getCapabilities: () => ({ focusMode: c.focus }) };
      return { label: c.label, getTracks: () => [track], getVideoTracks: () => [track] };
    },
    enumerateDevices: async () => cameras.map((c) => ({ kind: 'videoinput', deviceId: named ? c.label : '', label: named ? c.label : '' })),
  };
  const choose = async () => ((await cameraBehind(devices as unknown as MediaDevices)) as unknown as { label: string }).label;
  return { choose, opened, running, asked };
}
const FOCUS = ['manual', 'continuous'];
const front = (n: number) => ({ label: `camera2 ${n}, facing front`, focus: FOCUS, back: false });
const back = (n: number, focus: string[] | undefined) => ({ label: `camera2 ${n}, facing back`, focus });

test('the widest camera, which does not focus, leaves its place to the main one', async () => {
  const p = phone([front(3), back(2, ['none']), front(1), back(0, FOCUS)]);
  expect(await p.choose()).toBe('camera2 0, facing back');
  // The one in front of the phone was never opened, and one camera only is left open.
  expect(p.opened).toEqual(['camera2 2, facing back', 'camera2 0, facing back']);
  expect([...p.running]).toEqual(['camera2 0, facing back']);
});

test('the main camera comes before the one that sees far', async () => {
  const p = phone([back(10, FOCUS), back(2, ['none']), back(0, FOCUS)].sort((a) => (a.focus === FOCUS ? 1 : -1)));
  expect(await p.choose()).toBe('camera2 0, facing back');
});

test('a camera that focuses is kept as it comes', async () => {
  const p = phone([back(0, FOCUS), back(2, ['none'])]);
  expect(await p.choose()).toBe('camera2 0, facing back');
  expect(p.opened).toHaveLength(1);
});

test('a phone that does not say which camera focuses gives its main one', async () => {
  const p = phone([back(2, undefined), front(1), back(0, undefined)]);
  expect(await p.choose()).toBe('camera2 0, facing back');
});

test('no other camera, or none that opens: the first one is given back', async () => {
  expect(await phone([back(0, ['none']), front(1)]).choose()).toBe('camera2 0, facing back');
  expect(await phone([back(2, ['none']), back(0, FOCUS)], { named: false }).choose()).toBe('camera2 2, facing back');
  const p = phone([back(2, ['none']), back(0, FOCUS)], { broken: 'camera2 0, facing back' });
  expect(await p.choose()).toBe('camera2 2, facing back');
  expect([...p.running]).toEqual(['camera2 2, facing back']);
});

test('the picture asked for is fine enough for a code seen from 20 cm', async () => {
  const p = phone([back(2, ['none']), back(0, FOCUS)]);
  await p.choose();
  for (const video of p.asked) expect(video).toMatchObject({ width: { ideal: 1920 }, height: { ideal: 1080 } });
});
