// The quick capture window (#1179) must open fast: its page (`capture.html`) loads `Capture.svelte`
// alone, without the rest of the interface.
import { mount } from 'svelte';
import './lib/boot';
import './app.css';
import Capture from './routes/Capture.svelte';

mount(Capture, { target: document.getElementById('app')! });
