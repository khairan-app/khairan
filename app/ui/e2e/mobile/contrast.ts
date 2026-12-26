/** A text or an icon on the screen. */
export type Ink = { x: number; y: number; w: number; h: number; color: string; opacity: number; large: boolean; what: string };

/** Run in the page: the contrast of each ink with the picture of the screen without its texts. */
export async function sharpEnough([png, inks]: readonly [string, Ink[]]): Promise<string[]> {
  const bytes = Uint8Array.from(atob(png), (c) => c.charCodeAt(0));
  const img = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
  const g = new OffscreenCanvas(img.width, img.height).getContext('2d', { willReadFrequently: true })!;
  g.drawImage(img, 0, 0);
  const lin = (v: number) => ((v /= 255) <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  const lum = (c: number[]) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
  const rgba = (s: string) => {
    const n = (s.match(/[\d.]+/g) ?? []).map(Number);
    const k = s.startsWith('color(') ? 255 : 1;
    return [n[0] * k, n[1] * k, n[2] * k, n[3] ?? 1];
  };
  const low = new Set<string>();
  for (const t of inks) {
    const ink = rgba(t.color);
    const all: number[] = [];
    for (let i = 0; i < 12; i++) {
      for (let j = 0; j < 5; j++) {
        const x = Math.round(t.x + (t.w * (i + 0.5)) / 12);
        const y = Math.round(t.y + (t.h * (j + 0.5)) / 5);
        if (x < 0 || y < 0 || x >= img.width || y >= img.height) continue;
        const d = g.getImageData(x, y, 1, 1).data;
        const k = ink[3] * t.opacity;
        const [L, M] = [lum([0, 1, 2].map((n) => ink[n] * k + d[n] * (1 - k))), lum([...d])].sort((a, b) => b - a);
        all.push((L + 0.05) / (M + 0.05));
      }
    }
    all.sort((a, b) => a - b);
    const ratio = all[Math.floor(all.length / 10)];
    if (ratio !== undefined && ratio < (t.large ? 3 : 4.5)) low.add(`${ratio.toFixed(2)} ${t.what} ${t.color}`);
  }
  return [...low];
}
