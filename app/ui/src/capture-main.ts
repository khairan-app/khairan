// The quick capture window (#1179) must open fast: its page (`capture.html`) loads `Capture.svelte`
// alone, without the rest of the interface.
import { mount } from 'svelte';
import './lib/boot';
import './app.css';
import { fakeBackend, isTauri } from './lib/api';
import { initBrowserKeys } from './lib/browserKeys';
import { isWindows } from './lib/platform';
import Capture from './routes/Capture.svelte';

// As in `main.ts`.
if (isWindows && isTauri && !import.meta.env.DEV) initBrowserKeys();

const show = () => mount(Capture, { target: document.getElementById('app')! });
// As in `main.ts`: the fake backend is there before the page shows something.
if (fakeBackend) void fakeBackend.finally(show);
else show();
