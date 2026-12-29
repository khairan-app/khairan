import '../app.css';
import { mount, unmount } from 'svelte';
import { i18n } from '../lib/i18n.svelte';
import { applyRememberedTheme } from '../lib/themes';
import SmallScreen from './SmallScreen.svelte';

const target = document.getElementById('app')!;
/** Under this width the interface has no room, the app's window neither. */
const small = window.matchMedia('(max-width: 859px)');

async function open(): Promise<void> {
  const { openDemo } = await import('./open');
  await openDemo(target);
}

if (!small.matches) void open();
else {
  applyRememberedTheme();
  let shown: Record<string, unknown> | null = null;
  const leave = () => {
    if (!shown) return;
    small.removeEventListener('change', onWider);
    void unmount(shown);
    shown = null;
    void open();
  };
  const onWider = () => {
    if (!small.matches) leave();
  };
  small.addEventListener('change', onWider);
  shown = mount(SmallScreen, { target, props: { lang: i18n.lang, onopen: leave } });
}
