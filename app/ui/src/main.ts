import { mount } from 'svelte';
import './lib/boot';
import { nativeVibrancy } from './lib/platform';
import { currentWindowLabel, mirrorsZoom, trackPageZoom } from './lib/pageZoom';
import './app.css';
import App from './App.svelte';

// The macOS main window's page zoom, followed from the start like Tauri's zoom keys (`pageZoom.ts`).
if (mirrorsZoom(nativeVibrancy, currentWindowLabel())) trackPageZoom();

const app = mount(App, { target: document.getElementById('app')! });

export default app;
