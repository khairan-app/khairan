import path from 'node:path';
import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { asText, gathered, packagesOf } from './licences/collect.ts';

const at = (file: string) => path.join(import.meta.dirname, file);
const plain = (file: string) => file.replaceAll('\\', '/').replace(/\?.*$/, '');

/**
 * What the demo has instead of a module of the app: here, and nowhere in the app, whose own build
 * therefore neither holds the demo nor can become it. `from`: the file that imports it.
 */
const INSTEAD = [
  { from: 'src/lib/api.ts', module: './mock', use: 'src/demo/backend.ts' },
  { from: 'src/routes/Shell.svelte', module: './Live.svelte', use: 'src/demo/NotHere.svelte' },
  { from: 'src/routes/Shell.svelte', module: './Settings.svelte', use: 'src/demo/NotHere.svelte' },
];

function instead(): Plugin {
  const left = new Set(INSTEAD);
  return {
    name: 'khairan-demo-instead',
    enforce: 'pre',
    resolveId(source, importer) {
      const swap = importer && INSTEAD.find((s) => s.module === source && plain(importer) === plain(at(s.from)));
      if (!swap) return null;
      left.delete(swap);
      return at(swap.use);
    },
    // A module moved or renamed: the demo would show the app's own, without a word.
    buildEnd(error) {
      if (!error && left.size) this.error(`The demo replaces what is no longer imported: ${[...left].map((s) => `${s.module} in ${s.from}`).join(', ')}`);
    },
  };
}

/** The licences of what the pages hold, and of nothing else of the app. */
function licences(): Plugin {
  return {
    name: 'khairan-demo-licences',
    generateBundle(_, bundle) {
      const modules = Object.values(bundle).flatMap((file) => (file.type === 'chunk' ? file.moduleIds : []));
      const source = asText(gathered(packagesOf(modules)), 'The demo of Khairan holds what follows, each part under its own license. The texts come after the list.');
      this.emitFile({ type: 'asset', fileName: 'demo/third-party-licenses.txt', source });
    },
  };
}

// The website's demo (#1663): `demo/` in French and `en/demo/` in English, to be served as they are
// from the root of khairan.app. Everything is asked for from where the page is.
export default defineConfig({
  root: at('demo'),
  base: './',
  plugins: [instead(), svelte(), licences()],
  clearScreen: false,
  publicDir: false,
  build: {
    outDir: at('dist-demo'),
    emptyOutDir: true,
    assetsDir: 'demo/assets',
    target: 'safari16',
    sourcemap: false,
    chunkSizeWarningLimit: 600,
    // The polyfill would fetch the modules itself, which the pages forbid (`connect-src`).
    modulePreload: { polyfill: false },
    rolldownOptions: { input: [at('demo/demo/index.html'), at('demo/en/demo/index.html')] },
  },
});
