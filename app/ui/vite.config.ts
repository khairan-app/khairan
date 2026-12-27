import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { asText, licences, LICENCES_FILE } from './licences/collect.ts';

// Tauri charge `dist/` en local (base relative) ; en dev, l'URL est fixe.
export default defineConfig({
  base: './',
  plugins: [
    svelte(),
    // For the packages, not for the page: each of them carries this file (`tauri.conf.json`, and the workflows for Windows).
    licences(LICENCES_FILE, (all) => asText(all, 'The programs of Khairan hold what follows, each part under its own license. The texts come after the list.\nThe models are not in this package: see NOTICE.md.')),
  ],
  clearScreen: false,
  server: { port: 5173, strictPort: true, host: '127.0.0.1' },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'safari16',
    sourcemap: false,
    chunkSizeWarningLimit: 600,
    // `capture.html`: the quick capture window's own page (#1179).
    rollupOptions: { input: ['index.html', 'capture.html'] },
  },
});
