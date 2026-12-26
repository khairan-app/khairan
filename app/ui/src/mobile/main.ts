import { mount } from 'svelte';
import { isTauri } from '../lib/api';
import { showFrench } from '../lib/i18n.svelte';
import { applyRememberedTheme } from '../lib/themes';
import { unbreakable } from '../lib/unbreakable';
import '../app.css';
import './mobile.css';
import { startClock } from './clock.svelte';
import { startSystem } from './system.svelte';
import Mobile from './Mobile.svelte';

// The colour theme last saved on this phone, before the settings arrive.
applyRememberedTheme();
showFrench(unbreakable);
startSystem();
startClock();

if (isTauri) {
  // The errors of the page go to the app's log, as on a computer.
  const report = (message: string) => {
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('core_call', { cmd: 'log_ui_error', args: { message: message.slice(0, 4000) } }))
      .catch(() => {});
  };
  // The browser says a size changed while it was measured: nothing failed.
  const noise = (message: string) => message.startsWith('ResizeObserver loop');
  window.addEventListener('error', (e) => void (noise(e.message) || report(`${e.message} (${e.filename}:${e.lineno})\n${e.error?.stack ?? ''}`)));
  window.addEventListener('unhandledrejection', (e) => report(`unhandled rejection: ${String(e.reason?.stack ?? e.reason)}`));
}

export default mount(Mobile, { target: document.getElementById('app')! });
