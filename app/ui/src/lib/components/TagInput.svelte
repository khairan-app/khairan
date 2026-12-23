<script lang="ts" module>
  let lists = 0;
</script>

<script lang="ts">
  import { t } from '../i18n.svelte';
  import { refocusList } from '../ui.svelte';
  import { matchingTags } from '../tags';
  // Liste de mots éditable (Entrée ou virgule pour ajouter, ⌫ pour retirer le dernier).
  // With `suggestions`, the known words that match what is typed are offered below the field
  // (↑ ↓ to choose, Entrée to take one, Échap to close), and words compare without case.
  let {
    values = $bindable([]),
    placeholder,
    label,
    onadd,
    suggestions,
    maxlength = 100,
    compact = false,
  }: {
    values: string[];
    placeholder?: string;
    label: string;
    onadd?: (v: string) => boolean | Promise<boolean>;
    /** Known words to offer while typing (tags already used elsewhere). */
    suggestions?: string[];
    maxlength?: number;
    /** No frame until the field is focused (a meeting's header). */
    compact?: boolean;
  } = $props();
  let draft = $state('');
  let box: HTMLElement | undefined = $state();
  let field: HTMLInputElement | undefined = $state();
  const listId = `tag-suggestions-${++lists}`;
  let open = $state(false);
  let active = $state(-1);
  const offered = $derived(suggestions && open ? matchingTags(suggestions, draft, values) : []);
  const same = (a: string, b: string) => (suggestions ? a.toLowerCase() === b.toLowerCase() : a === b);

  function remove(i: number) {
    values = values.filter((_, j) => j !== i);
    // The focused button went with its word: focus the next word's, else the field.
    void refocusList(box, '[data-remove]', i, field);
  }

  async function add(word = draft) {
    const v = word.trim().replace(/,$/, '').trim();
    if (!v || values.some((x) => same(x, v))) {
      draft = '';
      return;
    }
    if (onadd && !(await onadd(v))) return;
    values = [...values, v];
    draft = '';
    active = -1;
  }
  function keydown(e: KeyboardEvent) {
    if (offered.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault();
      active = e.key === 'ArrowDown' ? Math.min(offered.length - 1, active + 1) : Math.max(-1, active - 1);
    } else if (e.key === 'Escape' && offered.length) {
      // Closes the list only: not the dialog or the selection around it.
      e.preventDefault();
      e.stopPropagation();
      open = false;
      active = -1;
    } else if (e.key === 'Enter' || e.key === ',') {
      e.preventDefault();
      add(e.key === 'Enter' && active >= 0 ? offered[active] : draft);
    } else if (e.key === 'Backspace' && !draft && values.length) {
      values = values.slice(0, -1);
    }
  }
  function typed() {
    open = true;
    active = -1;
  }
  function blur() {
    open = false;
    active = -1;
    add();
  }
</script>

<div class="wrap">
  <div class="tags" class:compact role="group" aria-label={label} bind:this={box}>
    {#each values as v, i (v)}
      <span class="tag">
        {v}
        <button type="button" data-remove aria-label={t('Retirer {v}', { v })} onclick={() => remove(i)}>×</button>
      </span>
    {/each}
    {#if suggestions}
      <input
        bind:this={field}
        bind:value={draft}
        onkeydown={keydown}
        oninput={typed}
        onfocus={typed}
        onblur={blur}
        {maxlength}
        placeholder={placeholder ?? t('Ajouter…')}
        aria-label={t('{label} : ajouter', { label })}
        role="combobox"
        aria-autocomplete="list"
        aria-expanded={offered.length > 0}
        aria-controls={listId}
        aria-activedescendant={active >= 0 ? `${listId}-${active}` : undefined}
      />
    {:else}
      <input bind:this={field} bind:value={draft} onkeydown={keydown} onblur={() => add()} {maxlength} placeholder={placeholder ?? t('Ajouter…')} aria-label={t('{label} : ajouter', { label })} />
    {/if}
  </div>
  {#if suggestions}
    <ul class="suggestions" id={listId} role="listbox" aria-label={t('Suggestions')} hidden={!offered.length}>
      {#each offered as s, i (s)}
        <!-- svelte-ignore a11y_click_events_have_key_events (chosen with the field's arrow keys and Enter, as a combobox does) -->
        <li
          id="{listId}-{i}"
          role="option"
          aria-selected={i === active}
          class:active={i === active}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => add(s)}
        >{s}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .wrap { position: relative; }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    min-height: 30px;
    border: 1px solid var(--field-border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow-xs);
    transition: border-color var(--t-fast) var(--ease), box-shadow var(--t-fast) var(--ease);
  }
  .tags:focus-within { border-color: var(--focus); box-shadow: var(--field-ring); }
  .tags.compact:not(:focus-within) { border-color: transparent; background: transparent; box-shadow: none; }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 22px;
    padding: 0 2px 0 8px;
    border-radius: 6px;
    background: var(--surface-2);
    box-shadow: inset 0 0 0 1px var(--line);
    font-size: 12px;
    font-weight: 500;
    animation: appear 120ms var(--ease);
  }
  .tag button {
    border: 0;
    background: none;
    color: var(--text-3);
    font-size: 14px;
    line-height: 1;
    width: 18px;
    height: 18px;
    border-radius: 5px;
    padding: 0;
    position: relative;
  }
  /* 24×24 px clickable (WCAG 2.5.8, #1263): 3 px around, short of the next word's « × ». */
  .tag button::after { content: ''; position: absolute; inset: -3px; }
  .tag button:hover { color: var(--text); background: var(--hover); }
  input {
    flex: 1;
    min-width: 90px;
    border: 0;
    outline: none;
    background: transparent;
    color: var(--text);
    font: inherit;
    padding: 0 5px;
  }
  input::placeholder { color: var(--text-3); }
  .suggestions {
    position: absolute;
    z-index: 20;
    left: 0;
    top: calc(100% + 4px);
    min-width: 180px;
    max-width: 100%;
    margin: 0;
    padding: 4px;
    list-style: none;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow-md);
  }
  .suggestions[hidden] { display: none; }
  .suggestions li { padding: 5px 8px; border-radius: 6px; font-size: 12.5px; cursor: pointer; overflow-wrap: anywhere; }
  .suggestions li:hover, .suggestions li.active { background: var(--hover); }
  .suggestions li.active { color: var(--accent-text); }
</style>
