// A meeting page that only shows: nothing on it writes or calls an AI (the example meeting, #1317).
// Set once, by the page that shows it; the meeting page's parts read it to leave their controls out.
import { getContext, setContext } from 'svelte';

const KEY = Symbol('readOnly');
export const setReadOnly = (): void => void setContext(KEY, true);
/** At component initialisation, as any context. */
export const isReadOnly = (): boolean => getContext<boolean>(KEY) === true;
