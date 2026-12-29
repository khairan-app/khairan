import { mount } from 'svelte';
import '../lib/boot';
import App from '../App.svelte';
import { api, fakeBackend } from '../lib/api';
import { i18n } from '../lib/i18n.svelte';
import { href } from '../lib/router.svelte';
import { sourceRoute } from '../lib/sources';
import DemoBar from './DemoBar.svelte';
import { say } from './texts';
import { CYGNE, DAILY, RETRY_NOTE } from './world';

/** Shows the interface in `target`, under the bar that says what this is. */
export async function openDemo(target: HTMLElement): Promise<void> {
  await fakeBackend;
  const { decisions } = await api.getMeeting(DAILY);
  const source = decisions.find((d) => d.source)?.source;
  const { lang } = i18n;
  const steps = [
    { label: say(lang, 'stepReport'), href: href(`/meetings/${DAILY}`) },
    { label: say(lang, 'stepDecision'), href: href(source ? sourceRoute(DAILY, source) : `/meetings/${DAILY}`) },
    { label: say(lang, 'stepAction'), href: href(`/projects/${CYGNE}?tab=actions`) },
    { label: say(lang, 'stepNote'), href: href(`/notes/${RETRY_NOTE}`) },
  ];
  const bar = document.createElement('div');
  bar.id = 'demo-bar';
  target.before(bar);
  mount(DemoBar, { target: bar, props: { lang, steps } });
  mount(App, { target });
}
