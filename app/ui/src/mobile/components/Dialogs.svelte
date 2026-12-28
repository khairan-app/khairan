<script lang="ts">
  // The questions the shared code asks (`confirmDialog`, `promptDialog`, `selectDialog`…), as sheets.
  import { tick } from 'svelte';
  import { dialogs, type DialogReq } from '../../lib/ui.svelte';
  import { t } from '../../lib/i18n.svelte';
  import Ico from './Ico.svelte';
  import Sheet from './Sheet.svelte';

  const d = $derived(dialogs.current);
  const lines = $derived(d?.message?.split('\n') ?? []);
  let value = $state('');
  let seen: DialogReq | null = null;
  $effect.pre(() => {
    if (d && d !== seen) value = d.input?.value ?? d.choices?.value ?? '';
    seen = d;
  });
  function done(v: string | boolean | null) {
    const asked = dialogs.current;
    dialogs.current = null;
    asked?.resolve(v);
  }
  // Once the sheet is where it goes: what is moved in the page loses the focus.
  const focus = (el: HTMLInputElement) =>
    void tick().then(() => {
      el.focus();
      el.select();
    });
</script>

{#if d}
  {#key d}
    <Sheet title={d.title} onclose={() => done(null)}>
      {#if d.message}<div class="msg" class:long={lines.length > 1}>{#each lines as line, i (i)}<p class="pp">{line}</p>{/each}</div>{/if}
      {#if d.choices}
        <!-- One tap chooses: a list with a button below it would ask twice. -->
        <div class="cd" role="radiogroup" aria-label={d.choices.label}>
          {#each d.choices.options as o (o.value)}
            <button type="button" class="rw noic" role="radio" aria-checked={o.value === d.choices.value} disabled={o.disabled} onclick={() => done(o.value)}>
              <b>{o.label}</b>{#if o.value === d.choices.value}<span class="ok"><Ico name="check" size={20} stroke={2.2} /></span>{/if}
            </button>
          {/each}
        </div>
      {:else}
        <form onsubmit={(e) => { e.preventDefault(); done(d.input ? value : true); }}>
          {#if d.input}
            <span class="boxed"><input class="inp" bind:value placeholder={d.input.placeholder} aria-label={d.input.label ?? d.title} enterkeyhint="done" autocomplete="off" use:focus /></span>
          {/if}
          <button type="submit" class="bt big wide" class:red={d.danger} class:pri={!d.danger}>{d.confirm}</button>
          {#if d.alternative}<button type="button" class="bt big wide" onclick={() => done(false)}>{d.alternative}</button>{/if}
          <button type="button" class="bt big wide" onclick={() => done(null)}>{t('Annuler')}</button>
        </form>
      {/if}
    </Sheet>
  {/key}
{/if}

<style>
  .msg { display: grid; gap: 9px; margin-bottom: 14px; text-align: center; }
  /* Several lines are read, not glanced at. */
  .msg.long { margin-bottom: 20px; text-align: start; }
  .rw b { white-space: pre-wrap; }
  .ok { display: grid; color: var(--accent-text); }
</style>
