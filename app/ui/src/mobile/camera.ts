// The camera that reads the code of a computer. An iPhone shows it behind the page and reads the codes itself; on Android
// the page shows it and hands its pictures to the app (`app/mobile/src/code.rs`). In a browser: `?camera=denied|none`,
// and a code comes as an event.
import { isTauri } from '../lib/api';
import { readCode, startScan, stopScan } from './native';
import { isAndroid } from './system.svelte';

export type Camera = { state: 'on' | 'denied' | 'none'; close: () => void };

/** Side of the picture read: a code of 4 cm seen from 20 cm, where a camera focuses, then has 5 points for each of its
 * squares. Half of it is not enough. */
const SIDE = 1024;
const PICTURE = { width: { ideal: 1920 }, height: { ideal: 1080 } };
const EVERY_MS = 200;

/** Tells `seen` each text read, again and again while the code stays in view. */
export async function openCamera(video: HTMLVideoElement, seen: (text: string) => void): Promise<Camera> {
  if (!isTauri) return inABrowser(seen);
  return isAndroid ? onAndroid(video, seen) : onAnIPhone(seen);
}

async function onAnIPhone(seen: (text: string) => void): Promise<Camera> {
  const { listen } = await import('@tauri-apps/api/event');
  const off = await listen<string>('phone://code', (e) => seen(e.payload));
  const allowed = await startScan();
  if (allowed !== 'granted') {
    off();
    return { state: allowed === 'none' ? 'none' : 'denied', close: () => {} };
  }
  const root = document.documentElement.classList;
  root.add('see-through');
  return {
    state: 'on',
    close() {
      off();
      root.remove('see-through');
      void stopScan().catch(() => {});
    },
  };
}

/**
 * A camera behind the phone that can focus. The first one the system gives is often the widest, which many phones build
 * without any focus: a code held near stays blurred.
 */
export async function cameraBehind(devices: Pick<MediaDevices, 'getUserMedia' | 'enumerateDevices'>): Promise<MediaStream> {
  const open = (which: MediaTrackConstraints) => devices.getUserMedia({ video: { ...which, ...PICTURE }, audio: false });
  const given = await open({ facingMode: 'environment' });
  if (focuses(given)) return given;
  // Named once the camera is allowed: « camera2 0, facing back » is the main one, the others follow.
  const first = given.getVideoTracks()[0]?.getSettings().deviceId;
  const behind = (await devices.enumerateDevices())
    .filter((d) => d.kind === 'videoinput' && d.deviceId && /back/i.test(d.label))
    .sort((a, b) => a.label.localeCompare(b.label, 'en'));
  if (!behind.some((d) => d.deviceId !== first)) return given;
  // One camera is open at a time.
  stop(given);
  for (const known of [true, false]) {
    for (const { deviceId } of behind) {
      if (known && deviceId === first) continue;
      const stream = await open({ deviceId: { exact: deviceId } }).catch(() => null);
      if (stream && (!known || focuses(stream))) return stream;
      if (stream) stop(stream);
    }
  }
  return open({ facingMode: 'environment' });
}
const focuses = (stream: MediaStream) => (stream.getVideoTracks()[0]?.getCapabilities?.() as { focusMode?: string[] } | undefined)?.focusMode?.includes('continuous') ?? false;
const stop = (stream: MediaStream) => stream.getTracks().forEach((track) => track.stop());

async function onAndroid(video: HTMLVideoElement, seen: (text: string) => void): Promise<Camera> {
  let stream: MediaStream;
  try {
    stream = await cameraBehind(navigator.mediaDevices);
  } catch (e) {
    return { state: e instanceof DOMException && e.name === 'NotAllowedError' ? 'denied' : 'none', close: () => {} };
  }
  video.srcObject = stream;
  void video.play().catch(() => {});
  const canvas = new OffscreenCanvas(SIDE, SIDE);
  const draw = canvas.getContext('2d', { willReadFrequently: true });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let open = true;
  async function look() {
    const side = Math.min(video.videoWidth, video.videoHeight);
    if (draw && side) {
      draw.drawImage(video, (video.videoWidth - side) / 2, (video.videoHeight - side) / 2, side, side, 0, 0, SIDE, SIDE);
      const text = await readCode(SIDE, grey(draw.getImageData(0, 0, SIDE, SIDE).data)).catch(() => null);
      if (text && open) seen(text);
    }
    if (open) timer = setTimeout(() => void look(), EVERY_MS);
  }
  void look();
  return {
    state: 'on',
    close() {
      open = false;
      clearTimeout(timer);
      stop(stream);
      video.srcObject = null;
    },
  };
}

/** One byte of grey for each pixel, in base64. */
export function grey(rgba: Uint8ClampedArray): string {
  const out = new Uint8Array(rgba.length / 4);
  for (let i = 0; i < out.length; i++) out[i] = (rgba[4 * i] * 77 + rgba[4 * i + 1] * 150 + rgba[4 * i + 2] * 29) >> 8;
  let text = '';
  for (let i = 0; i < out.length; i += 0x8000) text += String.fromCharCode(...out.subarray(i, i + 0x8000));
  return btoa(text);
}

function inABrowser(seen: (text: string) => void): Camera {
  const forced = new URLSearchParams(location.search).get('camera');
  if (forced === 'denied' || forced === 'none') return { state: forced, close: () => {} };
  const read = (e: Event) => seen((e as CustomEvent<string>).detail);
  window.addEventListener('codeseen', read);
  return { state: 'on', close: () => window.removeEventListener('codeseen', read) };
}
