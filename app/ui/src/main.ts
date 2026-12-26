import { mount } from 'svelte';
import { applyPlatformClasses, nativeVibrancy } from './lib/platform';
import { currentWindowLabel, mirrorsZoom, trackPageZoom } from './lib/pageZoom';
import { applyRememberedTheme } from './lib/themes';
import './app.css';
import App from './App.svelte';
import { fakeBackend, isTauri } from './lib/api';
import { showFrench } from './lib/i18n.svelte';
import { unbreakable } from './lib/unbreakable';

// Très tôt : `native-vibrancy` (Tauri sur macOS) rend la fenêtre transparente avant le premier rendu.
applyPlatformClasses();
// The macOS main window's page zoom, followed from the start like Tauri's zoom keys (`pageZoom.ts`).
if (mirrorsZoom(nativeVibrancy, currentWindowLabel())) trackPageZoom();
showFrench(unbreakable);
// The colour theme last saved on this computer, before the settings arrive (`setPrefs`).
applyRememberedTheme();

// Les erreurs de l'interface sont consignées dans le journal de l'app (logs/khairan.log).
if (isTauri) {
  const report = (message: string) => {
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('log_ui_error', { message: message.slice(0, 4000) }))
      .catch(() => {});
  };
  window.addEventListener('error', (e) => report(`${e.message} (${e.filename}:${e.lineno})\n${e.error?.stack ?? ''}`));
  window.addEventListener('unhandledrejection', (e) => report(`promesse rejetée : ${String(e.reason?.stack ?? e.reason)}`));
}

const show = () => mount(App, { target: document.getElementById('app')! });
// The tests speak to the fake backend as soon as the page shows something: it is there first.
if (fakeBackend) void fakeBackend.finally(show);
else show();
