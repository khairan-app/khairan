// The search of the Settings screen (#1320), shared by its field (in the header) and its results
// (in place of the section). It is not a setting: nothing here reaches the draft.

import { searchSettings, type Setting } from '../../lib/settingsIndex';
import { setQuery } from '../../lib/router.svelte';

export class SettingsSearch {
  query = $state('');
  /** The chosen result, from the top. */
  active = $state(0);
  /** Two letters or more: the results take the section's place. */
  on = $derived(this.query.trim().length >= 2);
  results = $derived(searchSettings(this.query));

  move(by: number) {
    const n = this.results.length;
    if (n) this.active = (this.active + by + n) % n;
  }

  /** Goes to the setting: the screen then reaches it (`setting` in the address). */
  choose(s: Setting | undefined) {
    if (!s) return;
    this.query = '';
    setQuery({ section: s.section, setting: s.id });
  }
}
