// What every page of the interface does before it mounts (`main.ts`, `capture-main.ts`).
import { applyPlatformClasses } from './platform';
import { applyRememberedTheme } from './themes';
import { isTauri } from './api';
import { showFrench } from './i18n.svelte';
import { unbreakable } from './unbreakable';

// Très tôt : `native-vibrancy` (Tauri sur macOS) rend la fenêtre transparente avant le premier rendu.
applyPlatformClasses();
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
