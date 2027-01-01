<script lang="ts">
  // Windows and Linux, Settings: the calendar files and https addresses whose meetings Khairan lists. A private address is a
  // secret: once saved, the core gives back an id and its computer's name when it is sure, never the address, and the field is
  // emptied. On Linux, what the user wrote by hand in `calendars.txt` is listed too, and is theirs alone to change.
  import { onMount, tick } from 'svelte';
  import { api } from '../api';
  import { isLinux, isWindows } from '../platform';
  import { apiError } from '../errors';
  import { t, tk } from '../i18n.svelte';
  import type { CalendarSource } from '../types';
  import { confirmDialog, toastError } from '../ui.svelte';
  import Icon from './Icon.svelte';

  const STATES: Record<string, { label: string; badge: string; hint?: string }> = {
    ok: { label: tk('Lu'), badge: 'ok' },
    pending: { label: tk('Lecture en cours'), badge: 'warn' },
    unreadable: { label: tk('Illisible'), badge: 'err', hint: tk('Ce n’est pas un calendrier .ics lisible (64 Mo au plus), ou le fichier n’est plus là.') },
    unreachable: { label: tk('Injoignable'), badge: 'err', hint: tk('Khairan réessaiera. Sa dernière copie, s’il en a une, reste affichée.') },
    refused: { label: tk('Non accepté'), badge: 'err', hint: tk('Seuls un fichier de cet ordinateur et une adresse en https:// sont lus.') },
  };

  let sources = $state<CalendarSource[] | null>(null);
  let entry = $state('');
  let error = $state('');
  let said = $state('');
  let busy = $state(false);
  let input = $state<HTMLInputElement>();

  // A calendar still being fetched, or that nothing was said of yet, is asked about again, a few times; then by hand.
  const AGAIN_MS = 3000;
  const TIMES = 10;
  /** The retries are spent and a state is still to come. */
  let stale = $state(false);
  /** The last reading of the list failed: what is shown, if anything, may be out of date. */
  let failed = $state(false);
  let again = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let mounted = false;
  /** Only the last answer is shown: an older one may name a calendar that was removed since. */
  let asked = 0;
  /** Linux: the calendar just removed that is still listed, since the user also wrote it by hand. */
  let kept = $state<string | null>(null);
  const KEPT = tk('Retiré des Réglages. Il reste dans cette liste, car il est aussi écrit dans votre fichier calendars.txt.');

  const nameOf = (s: CalendarSource) => s.name ?? s.label ?? (s.kind === 'refused' ? t('Entrée refusée') : t('Calendrier sans nom'));
  const kindOf = (s: CalendarSource) => {
    if (s.kind === 'list') return t('Votre liste écrite à la main');
    if (s.label) return s.kind === 'file' ? t('Fichier {name}', { name: s.label }) : t('Adresse sur {host}', { host: s.label });
    // Added here or not: the core keeps its computer's name to itself when it may be a piece of a password.
    if (s.kind === 'address') return t('Adresse https://');
    // Settings never writes a line that is refused: on Windows, where the user may write in the same list, it is theirs.
    if (s.by_hand || (isWindows && s.kind === 'refused')) return t('Ligne écrite à la main dans calendars.txt');
    return s.kind === 'file' ? t('Fichier .ics') : t('Ligne non reconnue');
  };

  async function read() {
    clearTimeout(timer);
    const mine = ++asked;
    try {
      const list = await api.listCalendarSources();
      if (!mounted || mine !== asked) return;
      sources = list;
      failed = false;
      const waiting = list.some((s) => !s.state || s.state === 'pending');
      stale = waiting && again >= TIMES;
      if (waiting && again++ < TIMES) timer = setTimeout(read, AGAIN_MS);
    } catch (e) {
      if (!mounted || mine !== asked) return;
      failed = true;
      toastError(e);
    }
  }

  onMount(() => {
    mounted = true;
    void read();
    return () => {
      mounted = false;
      clearTimeout(timer);
    };
  });

  function readAgain() {
    stale = false;
    failed = false;
    again = 0;
    void read();
  }

  async function add(source: string) {
    if (busy) return;
    busy = true;
    error = '';
    said = '';
    try {
      const list = await api.addCalendarSource(source);
      sources = list;
      entry = '';
      kept = null;
      said = t('Calendrier ajouté.');
      again = 0;
      void read();
    } catch (e) {
      // The core never repeats what was typed.
      error = apiError(e).message;
      await tick();
      input?.focus();
    } finally {
      busy = false;
    }
  }

  async function pick() {
    try {
      const path = await api.pickCalendarFile();
      if (path) await add(path);
    } catch (e) {
      toastError(e);
    }
  }

  async function remove(s: CalendarSource) {
    const name = nameOf(s);
    const confirmed = await confirmDialog({
      title: t('Retirer « {name} » ?', { name }),
      message: t('Ses réunions ne seront plus proposées. Rien n’est changé dans le calendrier lui-même.'),
      confirm: t('Retirer'),
      danger: true,
    });
    if (!confirmed) return;
    try {
      sources = await api.removeCalendarSource(s.id);
      kept = sources.some((left) => left.id === s.id) ? s.id : null;
      said = kept ? t(KEPT) : t('Calendrier retiré.');
      again = 0;
      void read();
      await tick();
      input?.focus();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<section class="cals" data-setting="calendars" aria-labelledby="calendars-title">
  <h2 class="group-title" id="calendars-title">{t('Calendriers')}</h2>
  <p class="muted">{t('Vos réunions à venir paraissent dans « Aujourd’hui » et « Réunions », avec les invités. Khairan lit ces calendriers et n’y écrit rien.')}{#if isLinux}{' '}{t('Ceux de GNOME (Agenda, Evolution, comptes en ligne) sont lus d’eux-mêmes : ajoutez ici les autres.')}{/if}</p>

  {#if sources === null}
    <p class="small muted">{failed ? t('La liste des calendriers n’a pas pu être lue.') : t('Lecture des calendriers…')}</p>
  {:else if sources.length === 0}
    <p class="small muted">{t('Aucun calendrier ajouté.')}</p>
  {:else}
    <ul class="list">
      {#each sources as s (s.id)}
        {@const state = s.state ? STATES[s.state] : undefined}
        <li>
          <span class="icon" aria-hidden="true"><Icon name="calendar" size={16} /></span>
          <div class="grow">
            <p class="head">
              <strong>{nameOf(s)}</strong>
              {#if state}<span class="badge {state.badge}">{t(state.label)}</span>{/if}
              {#if s.by_hand && s.kind !== 'list'}<span class="badge">{t('Écrit à la main')}</span>{/if}
            </p>
            <p class="small muted">{kindOf(s)}</p>
            {#if s.kind === 'list'}
              <p class="small hint">{t('Ce fichier doit être un texte en UTF-8 de 64 Ko au plus. Les calendriers ajoutés ici sont lus quand même.')}</p>
            {:else if state?.hint}<p class="small hint">{t(state.hint)}</p>{/if}
            {#if s.id === kept}<p class="small hint">{t(KEPT)}</p>{/if}
          </div>
          {#if !s.by_hand}
            <button class="btn ghost sm" onclick={() => remove(s)} aria-label={t('Retirer « {name} »', { name: nameOf(s) })}>{t('Retirer')}</button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if sources.some((s) => s.by_hand)}
      <p class="small muted">{t('Ce qui est écrit à la main se change dans votre fichier calendars.txt, dans le dossier de données de Khairan, qui n’y touche jamais.')}</p>
    {/if}
  {/if}

  {#if stale || failed}
    <button class="btn ghost sm" type="button" onclick={readAgain}>{t('Rafraîchir')}</button>
  {/if}

  <form
    onsubmit={(e) => {
      e.preventDefault();
      void add(entry);
    }}
  >
    <label for="calendar-entry">{t('Adresse https:// ou chemin d’un fichier .ics')}</label>
    <div class="row">
      <input
        id="calendar-entry"
        bind:this={input}
        bind:value={entry}
        type="text"
        class="input"
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        aria-invalid={error ? 'true' : undefined}
        aria-describedby={error ? 'calendar-error calendar-help' : 'calendar-help'}
      />
      <button class="btn primary" type="submit" disabled={busy}>{t('Ajouter')}</button>
      <button class="btn" type="button" disabled={busy} onclick={pick}>{t('Choisir un fichier…')}</button>
    </div>
    <p id="calendar-error" class="small err" role="alert">{error}</p>
    <p id="calendar-help" class="small muted">
      {t('Google Agenda : « Adresse secrète au format iCal », dans les paramètres de l’agenda. Outlook : le lien ICS d’un calendrier publié. Cette adresse donne accès à votre agenda : Khairan la garde sur cet ordinateur et ne l’affiche plus.')}
    </p>
  </form>
  <p class="sr-only" role="status">{said}</p>
</section>

<style>
  /* Positioned, so that the hidden status line stays in the section: out of it, it made the whole page scroll. */
  .cals { position: relative; margin-top: 24px; }
  .list { list-style: none; margin: 10px 0; padding: 4px 0; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
  .list li { display: flex; align-items: flex-start; gap: 12px; padding: 12px 14px; border-top: 1px solid var(--line); }
  .list li:first-child { border-top: 0; }
  .grow { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .head { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .icon { color: var(--text-2); margin-top: 2px; flex: none; }
  .hint { color: var(--text-2); }
  form { margin-top: 14px; display: flex; flex-direction: column; gap: 6px; }
  .row { display: flex; gap: 8px; flex-wrap: wrap; }
  .row input { flex: 1 1 16rem; min-width: 0; }
  .err { color: var(--err); }
  .err:empty { display: none; }
</style>
