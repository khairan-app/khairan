<script lang="ts">
  import { untrack } from 'svelte';
  import type { HTMLInputAttributes } from 'svelte/elements';

  /**
   * Whole-number field that can be emptied while typing (#472). The text is kept here: a
   * number typed in it is written to `value` right away (kept within `min` and `max`); an empty
   * or invalid text is not. What an emptied field stands for is the owner's to say
   * (`data-empty="saved"`: the Settings screen gives back the saved value, #1268).
   */
  let {
    value = $bindable(),
    min,
    max,
    ...rest
  }: { value: number | null; min: number; max?: number } & Omit<HTMLInputAttributes, 'value' | 'min' | 'max' | 'type'> = $props();

  const show = (v: number | null) => (v === null ? '' : String(v));
  let text = $state(untrack(() => show(value)));

  /** The number the text stands for, kept within the bounds; `null` when it is not a number. */
  function parse(s: string): number | null {
    if (s.trim() === '') return null;
    const n = Math.round(Number(s));
    if (!Number.isFinite(n)) return null;
    return Math.min(max ?? Infinity, Math.max(min, n));
  }

  let input: HTMLInputElement | undefined = $state();

  // A value changed elsewhere ("Annuler", settings saved elsewhere) replaces the text, unless
  // the text already stands for it (a number being typed) or the field is being retyped.
  $effect(() => {
    const v = value;
    untrack(() => {
      if (text === '' && input && document.activeElement === input) return;
      if (parse(text) !== v) text = show(v);
    });
  });

  function oninput(e: Event & { currentTarget: HTMLInputElement }) {
    text = e.currentTarget.value;
    const n = parse(text);
    if (n !== null) value = n;
  }
  function onchange() {
    text = show(value);
  }
</script>

<input bind:this={input} {...rest} data-empty="saved" type="number" {min} {max} step="1" value={text} {oninput} {onchange} />
