// The camera that reads the code of a computer. An iPhone shows it behind the page and reads the codes itself; on Android
// the page shows it and hands its pictures to the app (`app/mobile/src/code.rs`). In a browser: `?camera=denied|none`,
// and a code comes as an event.
import { isTauri } from '../lib/api';
import { readCode, startScan, stopScan } from './native';
import { isAndroid } from './system.svelte';

export type Camera = { state: 'on' | 'denied' | 'none'; close: () => void };

/** Side of the picture read: enough for a code that fills half of it. */
const SIDE = 512;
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

async function onAndroid(video: HTMLVideoElement, seen: (text: string) => void): Promise<Camera> {
  let stream: MediaStream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: 'environment', width: { ideal: 1280 }, height: { ideal: 720 } }, audio: false });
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
      for (const track of stream.getTracks()) track.stop();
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
