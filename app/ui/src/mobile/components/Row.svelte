<script lang="ts">
  // A line of a menu or of the settings: an icon, a name, a word below, and a value, a switch or an
  // arrow on the right.
  import Ico from './Ico.svelte';
  let {
    icon,
    label,
    sub,
    value,
    checked,
    danger = false,
    more = false,
    disabled = false,
    current,
    onclick,
  }: {
    icon?: string;
    label: string;
    sub?: string;
    value?: string | null;
    /** A switch, on or off. */
    checked?: boolean;
    danger?: boolean;
    /** The arrow of what opens something else. */
    more?: boolean;
    disabled?: boolean;
    /** What it opens is on screen, next to it. */
    current?: 'true';
    onclick: () => void;
  } = $props();
</script>

<button type="button" class="rw" class:dgr={danger} class:noic={!icon} {disabled} role={checked === undefined ? undefined : 'switch'} aria-checked={checked} aria-current={current} {onclick}>
  {#if icon}<i><Ico name={icon} size={19} stroke={1.8} /></i>{/if}
  <span><b>{label}</b>{#if sub}<small>{sub}</small>{/if}</span>
  {#if checked !== undefined}
    <i class="sw"></i>
  {:else if value || more}
    <span class="v">{#if value}<span>{value}</span>{/if}{#if more}<Ico name="chevron" size={16} stroke={2} />{/if}</span>
  {/if}
</button>
