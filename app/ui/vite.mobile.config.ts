import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { licences } from './licences/collect.ts';

// The phone app's interface (`app/mobile`): one page, `mobile.html`, sharing `src/lib` with the
// desktop's.
export default defineConfig({
  base: './',
  plugins: [svelte(), licences('licences.json', (all) => JSON.stringify(all))],
  clearScreen: false,
  // Not the desktop's public files: a phone needs none of them.
  publicDir: false,
  server: { port: 5174, strictPort: true, host: '127.0.0.1' },
  build: {
    outDir: 'dist-mobile',
    emptyOutDir: true,
    target: ['safari26', 'chrome111'],
    sourcemap: false,
    chunkSizeWarningLimit: 600,
    rolldownOptions: { input: 'mobile.html' },
  },
});
