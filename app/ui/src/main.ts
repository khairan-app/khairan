import { mount } from 'svelte';
import './lib/boot';
import { isWindows, nativeVibrancy } from './lib/platform';
import { initPageDrag } from './lib/pageDrag';
import { currentWindowLabel, mirrorsZoom, trackPageZoom } from './lib/pageZoom';
import './app.css';
import App from './App.svelte';
import { fakeBackend } from './lib/api';

// The macOS main window's page zoom, followed from the start like Tauri's zoom keys (`pageZoom.ts`).
if (mirrorsZoom(nativeVibrancy, currentWindowLabel())) trackPageZoom();
if (isWindows) initPageDrag();

const show = () => mount(App, { target: document.getElementById('app')! });
// The tests speak to the fake backend as soon as the page shows something: it is there first.
if (fakeBackend) void fakeBackend.finally(show);
else show();
