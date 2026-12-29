// The website's demo (#1663): the interface in a page, on made-up data. Built apart from the app
// (`vite.demo.config.ts`), from the language of the page it is in.
import { keepNothing } from './storage';

keepNothing(document.documentElement.lang === 'en' ? 'en' : 'fr');
// Loaded once the storages are replaced: the interface reads them as it loads.
void import('./start');
