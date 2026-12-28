import { mount } from 'svelte';
import './lib/boot';
import { nativeVibrancy } from './lib/platform';
import { currentWindowLabel, mirrorsZoom, trackPageZoom } from './lib/pageZoom';
import './app.css';
import App from './App.svelte';
import { fakeBackend } from './lib/api';

// The macOS main window's page zoom, followed from the start like Tauri's zoom keys (`pageZoom.ts`).
if (mirrorsZoom(nativeVibrancy, currentWindowLabel())) trackPageZoom();

const show = () => mount(App, { target: document.getElementById('app')! });
// The tests speak to the fake backend as soon as the page shows something: it is there first.
if (fakeBackend) void fakeBackend.finally(show);
else show();
