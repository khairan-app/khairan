<script lang="ts">
  // A page per participant (#1035): the meetings a person was in, the actions they still owe and
  // the decisions of those meetings, from what the meetings already hold (calendar guests, named
  // speakers, action owners). Built by the core on the computer: no AI, nothing sent, no lookup
  // elsewhere. Confidential meetings are listed (the page stays here).
  import { onMount, tick } from 'svelte';
  import { api, onEvent } from '../lib/api';
  import { actionChange, onActionUndone } from '../lib/actionUndo';
  import EditButton from '../lib/components/EditButton.svelte';
  import ItemEditor from '../lib/components/ItemEditor.svelte';
  import { Corrections } from '../lib/corrections.svelte';
  import { ownerName } from '../lib/components/speakers';
  import { href, navigate } from '../lib/router.svelte';
  import type { Action, Person, PersonSummary } from '../lib/types';
  import { dayLabel, debounce, longDate, time } from '../lib/format';
  import { confirmDialog, refocusList, toast, toastError } from '../lib/ui.svelte';
  import DueDate from '../lib/components/DueDate.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Backlinks from '../lib/components/Backlinks.svelte';
  import { initial } from '../lib/components/speakers';
  import { PERSON_ROLE } from '../lib/people';
  import { projects, loadProjects } from '../lib/projects.svelte';
  import { t, tn } from '../lib/i18n.svelte';

  let { personKey }: { personKey: string } = $props();

  let person = $state<Person | null>(null);
  let loaded = $state(false);
  let error = $state<string | null>(null);

  let seq = 0;
  async function load() {
    const mine = ++seq;
    try {
      const p = await api.getPerson(personKey);
      if (mine !== seq) return;
      person = p;
      error = null;
      // A merged spelling opens its person's page: the address follows.
      if (p && p.key !== personKey) navigate(`/people/${encodeURIComponent(p.key)}`, { replace: true });
    } catch (e) {
      if (mine !== seq) return;
      if (person) toastError(e);
      else error = e instanceof Error ? e.message : String(e);
    } finally {
      if (mine === seq) loaded = true;
    }
  }

  $effect(() => {
    void personKey;
    load();
  });
  const corrections = new Corrections(load);
  onMount(() => {
    if (!projects.loaded) loadProjects();
    const offs = [
      onEvent('steno://meetings', () => load()),
      onActionUndone(async (id) => {
        await load();
        await refocusList(actionList, `input[data-action="${id}"]`, 0);
      }),
    ];
    return () => offs.forEach((off) => off());
  });

  const projectName = (id: number | null | undefined) => (id ? projects.list.find((p) => p.id === id)?.name : undefined);
  const merged = $derived(person?.spellings.filter((s) => s.merged) ?? []);
  const others = $derived(person?.spellings.filter((s) => !s.merged && s.name !== person?.name) ?? []);
  const last = $derived(person?.meetings[0]);

  // ---- Actions: ticked as on the Decisions & actions page ----
  let announcement = $state('');
  async function announce(message: string) {
    announcement = '';
    await tick();
    announcement = message;
  }
  let actionList: HTMLUListElement | undefined = $state();
  async function toggle(a: Action, done: boolean) {
    const offerUndo = actionChange(a, done);
    try {
      await api.setActionStatus(a.id, done ? 'done' : 'open');
      a.status = done ? 'done' : 'open';
      // The row stays in view: reopening needs no message, the status region says it.
      if (done) {
        announcement = '';
        offerUndo();
      } else announce(t('Action rouverte.'));
    } catch (e) {
      toastError(e);
    }
  }

  // ---- Merge: the same person under another spelling ----
  let merging = $state(false);
  let query = $state('');
  let found = $state<PersonSummary[]>([]);
  let field: HTMLInputElement | undefined = $state();
  let findSeq = 0;
  async function find() {
    const mine = ++findSeq;
    const q = query.trim();
    if (!q) {
      found = [];
      return;
    }
    try {
      const list = await api.findPeople(q);
      if (mine === findSeq) found = list.filter((p) => p.key !== person?.key);
    } catch (e) {
      if (mine === findSeq) toastError(e);
    }
  }
  const findSoon = debounce(find, 150);
  async function openMerge() {
    merging = true;
    query = '';
    found = [];
    await tick();
    field?.focus();
  }
  async function merge(other: PersonSummary) {
    if (!person) return;
    const ok = await confirmDialog({
      title: t('Fusionner « {other} » avec « {name} » ?', { other: other.name, name: person.name }),
      message: t('Leurs réunions, actions et décisions seront réunies sur cette page. Vous pourrez les séparer à nouveau.'),
      confirm: t('Fusionner'),
    });
    if (!ok) return;
    try {
      person = await api.mergePeople(person.key, other.key);
      merging = false;
      toast(t('« {other} » est réuni à « {name} ».', { other: other.name, name: person.name }));
    } catch (e) {
      toastError(e);
    }
  }
  async function separate(key: string, name: string) {
    try {
      await api.separatePerson(key);
      toast(t('« {name} » a de nouveau sa propre page.', { name }));
      await load();
    } catch (e) {
      toastError(e);
    }
  }
</script>

<div class="page scroll">
  <div class="inner">
    <a class="back small" href={href('/meetings')}><Icon name="arrowright" size={12} />{t('Réunions')}</a>
    {#if person}
      <header class="head row">
        <span class="avatar lg" aria-hidden="true">{initial(person.name)}</span>
        <div class="grow">
          <h1>{person.name}</h1>
          <p class="muted small tnum">
            {tn(person.meetings.length, '{n} réunion', '{n} réunions')}{#if last}<span class="sep">·</span>{t('dernière le {date}', { date: longDate(last.started_at) })}{/if}
          </p>
        </div>
        {#if !merging}
          <button class="btn sm" onclick={openMerge}><Icon name="users" size={13} />{t('Même personne qu’un autre nom…')}</button>
        {/if}
      </header>

      {#if merged.length || others.length}
        <div class="spellings small">
          <span class="faint">{t('Aussi écrit :')}</span>
          {#each others as s (s.key)}<span class="chip">{s.name}</span>{/each}
          {#each merged as s (s.key)}
            <span class="chip">
              {s.name}
              <button class="btn ghost sm icon" onclick={() => separate(s.key, s.name)} title={t('Séparer : « {name} » retrouve sa propre page', { name: s.name })} aria-label={t('Séparer « {name} »', { name: s.name })}><Icon name="x" size={11} /></button>
            </span>
          {/each}
        </div>
      {/if}

      {#if merging}
        <section class="merge" aria-labelledby="merge-title">
          <h2 id="merge-title" class="label">{t('Réunir un autre nom à « {name} »', { name: person.name })}</h2>
          <p class="faint small">{t('Le même nom écrit autrement (« L. Martin », une adresse…) : ses réunions rejoignent cette page.')}</p>
          <div class="row mrow">
            <input
              bind:this={field}
              class="input grow"
              type="search"
              bind:value={query}
              oninput={findSoon}
              maxlength={200}
              placeholder={t('Nom tel qu’il apparaît dans une réunion')}
              aria-label={t('Nom à réunir')}
              onkeydown={(e) => e.key === 'Escape' && (merging = false)}
            />
            <button class="btn sm" onclick={() => (merging = false)}>{t('Annuler')}</button>
          </div>
          <p class="sr-only" role="status">{query.trim() ? tn(found.length, '{n} personne trouvée', '{n} personnes trouvées') : ''}</p>
          {#if found.length}
            <ul class="found">
              {#each found as p (p.key)}
                <li>
                  <button class="hit" onclick={() => merge(p)}>
                    <span class="avatar xs" aria-hidden="true">{initial(p.name)}</span>
                    <span class="grow">{p.name}</span>
                    <span class="faint small tnum">{tn(p.meetings, '{n} réunion', '{n} réunions')} · {dayLabel(p.last_met)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          {:else if query.trim()}
            <p class="faint small">{t('Personne d’autre ne porte ce nom dans vos réunions.')}</p>
          {/if}
        </section>
      {/if}

      <p class="sr-only" role="status">{announcement}</p>

      <section aria-labelledby="p-actions">
        <h2 id="p-actions" class="label">{t('Actions en attente')} <span class="faint tnum">{person.open_actions.length}</span></h2>
        {#if person.open_actions.length}
          <ul class="list" bind:this={actionList}>
            {#each person.open_actions as a (a.id)}
              <li class:done={a.status === 'done'}>
                {#if corrections.editing === `action-${a.id}`}
                  <ItemEditor kind="action" text={a.text} owner={a.owner ? ownerName(a) : ''} due={a.due}
                    onsave={(change) => corrections.saveAction(a.id, change)} oncancel={() => corrections.close()} onremove={() => corrections.removeAction(a.id)} />
                {:else}
                <input class="tick" data-action={a.id} type="checkbox" checked={a.status === 'done'} onchange={(e) => toggle(a, e.currentTarget.checked)} aria-label={t('Fait : {text}', { text: a.text })} />
                <div class="grow">
                  <p class="txt">{a.text}</p>
                  <p class="sub small">
                    <a href={href(`/meetings/${a.meeting_id}`)}><Icon name="meetings" size={12} />{a.meeting_title ?? t('Réunion sans titre')}</a>
                    {#if a.meeting_started_at}<span class="sep">·</span>{dayLabel(a.meeting_started_at)}{/if}
                  </p>
                </div>
                <DueDate action={a} />
                <EditButton key="action-{a.id}" text={a.text} onclick={() => corrections.open(`action-${a.id}`)} />
                {/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="faint small none">{t('Aucune action en attente.')}</p>
        {/if}
      </section>

      <section aria-labelledby="p-meetings">
        <h2 id="p-meetings" class="label">{t('Réunions')} <span class="faint tnum">{person.meetings.length}</span></h2>
        <ul class="list">
          {#each person.meetings as m (m.id)}
            <li>
              <a class="mrow-link row grow" href={href(`/meetings/${m.id}`)}>
                <span class="gic" aria-hidden="true"><Icon name="meetings" size={14} /></span>
                <span class="grow">
                  <span class="mtitle">{m.title ?? t('Réunion sans titre')}</span>
                  <span class="sub small">
                    <span class="tnum">{dayLabel(m.started_at)} · {time(m.started_at)}</span>
                    {#if projectName(m.project_id)}<span class="sep">·</span><Icon name="project" size={11} />{projectName(m.project_id)}{/if}
                    <span class="sep">·</span>{m.roles.map((r) => t(PERSON_ROLE[r])).join(', ')}
                  </span>
                </span>
                {#if m.confidential}<span class="badge warn"><Icon name="lock" size={11} /> {t('Confidentielle')}</span>{/if}
              </a>
            </li>
          {/each}
        </ul>
      </section>

      <section aria-labelledby="p-decisions">
        <h2 id="p-decisions" class="label">{t('Décisions de ces réunions')} <span class="faint tnum">{person.decisions.length}</span></h2>
        {#if person.decisions.length}
          <ul class="list">
            {#each person.decisions as d (d.id)}
              <li class:replaced={!!d.replaced_in}>
                {#if corrections.editing === `decision-${d.id}`}
                  <ItemEditor kind="decision" text={d.text} onsave={(change) => corrections.saveDecision(d.id, change)} oncancel={() => corrections.close()} />
                {:else}
                <span class="bullet" aria-hidden="true"><Icon name={d.replaced_in ? 'swap' : 'check'} size={11} stroke={2.2} /></span>
                <div class="grow">
                  <p class="txt">{d.text}</p>
                  <p class="sub small"><a href={href(`/meetings/${d.meeting_id}`)}><Icon name="meetings" size={12} />{d.meeting_title ?? t('Réunion sans titre')}</a><span class="sep">·</span>{dayLabel(d.created_at)}</p>
                  {#if d.replaced_in}<p class="sub small">{t('Remplacée par : {text}', { text: d.replaced_by ?? '' })}</p>{/if}
                </div>
                <EditButton key="decision-{d.id}" text={d.text} onclick={() => corrections.open(`decision-${d.id}`)} />
                {/if}
              </li>
            {/each}
          </ul>
        {:else}
          <p class="faint small none">{t('Aucune décision dans ces réunions.')}</p>
        {/if}
      </section>

      <Backlinks kind="person" target={person.key} />

      <p class="faint tiny about">
        {t('Réuni sur cet ordinateur à partir des invités du calendrier, des intervenants nommés et des responsables d’actions de vos réunions. Rien n’est envoyé, aucune IA n’est appelée.')}
      </p>
    {:else if error}
      <div class="empty"><Icon name="warn" size={24} stroke={1.5} /><p>{error}</p></div>
    {:else if loaded}
      <h1 class="sr-only">{t('Personne')}</h1>
      <div class="empty">
        <Icon name="user" size={24} stroke={1.5} />
        <p>{t('Aucune réunion ne mentionne ce nom.')}</p>
        <p class="small">{t('Une personne apparaît ici quand elle est invitée à une réunion, nommée comme intervenant ou responsable d’une action.')}</p>
      </div>
    {/if}
  </div>
</div>

<style>
  .page { height: 100%; }
  .inner { max-width: 900px; padding: 24px 40px 56px; display: flex; flex-direction: column; gap: 18px; }
  .back { display: inline-flex; align-items: center; gap: 5px; color: var(--text-3); text-decoration: none; align-self: flex-start; }
  .back :global(.icon) { transform: rotate(180deg); }
  .back:hover { color: var(--accent-text); }
  .head { gap: 14px; align-items: center; }
  .head p { margin-top: 2px; }
  .avatar.lg { width: 44px; height: 44px; font-size: 18px; flex: none; }
  .avatar.xs { width: 20px; height: 20px; font-size: var(--fs-micro); flex: none; }
  .sep { margin: 0 6px; }
  .spellings { display: flex; flex-wrap: wrap; gap: 6px; align-items: center; margin-top: -8px; }
  .chip { display: inline-flex; align-items: center; gap: 2px; height: 24px; padding: 0 4px 0 10px; border-radius: var(--r-pill); background: var(--surface-2); color: var(--text-2); }
  .chip:not(:has(button)) { padding-right: 10px; }
  .merge { display: flex; flex-direction: column; gap: 8px; padding: 14px 16px; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
  .merge p { margin: 0; }
  .mrow { gap: 8px; }
  .found { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .hit { display: flex; align-items: center; gap: 10px; width: 100%; padding: 7px 8px; border: 0; border-radius: 8px; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; }
  .hit:hover, .hit:focus-visible { background: var(--hover); }
  section .label { margin-bottom: 8px; }
  .none { margin: 0; }
  .list {
    list-style: none;
    margin: 0;
    padding: 4px 0;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-sm);
    overflow: hidden;
  }
  .list li { display: flex; align-items: flex-start; gap: 14px; padding: 11px 16px; border-top: 1px solid var(--line); }
  .list li:first-child { border-top: 0; }
  .list li:has(> .mrow-link) { padding: 0; }
  .mrow-link { gap: 12px; padding: 10px 16px; text-decoration: none; color: inherit; align-items: center; }
  .mrow-link:hover { background: var(--hover); }
  .mtitle { display: block; font-weight: 600; }
  .gic { width: 26px; height: 26px; border-radius: 8px; display: grid; place-items: center; background: var(--accent-soft); color: var(--accent-text); flex: none; }
  .txt { font-size: var(--fs-body); line-height: 1.45; }
  li.done .txt { color: var(--text-3); text-decoration: line-through; }
  li.replaced .txt { color: var(--text-3); text-decoration: line-through; }
  li.replaced .bullet { background: var(--surface-2); color: var(--text-3); }
  .sub { color: var(--text-3); margin-top: 3px; display: flex; align-items: center; gap: 0; flex-wrap: wrap; }
  .sub :global(.icon) { margin-right: 4px; }
  .sub a { color: var(--text-2); text-decoration: none; display: inline-flex; align-items: center; gap: 5px; }
  .sub a:hover { color: var(--accent-text); }
  .bullet { width: 20px; height: 20px; border-radius: 50%; display: grid; place-items: center; background: var(--ok-soft); color: var(--ok); flex: none; margin-top: 1px; }
  .about { margin-top: 4px; }
</style>
