<script lang="ts">
  // Review panel for a waiting remote agent assist proposal (#1101):
  // - Edit actions: raw-Markdown tracked changes with per-hunk Accept / Reject + Accept all / Reject all.
  // - Link action: tickable verified public references (`quote` → `steno:<kind>/<target>`).
  // - Extract actions: tickable checklist items (`- [ ] ...`).
  import Icon from '../../lib/components/Icon.svelte';
  import { untrack } from 'svelte';
  import { agentName } from '../../lib/agents';
  import { t } from '../../lib/i18n.svelte';
  import { buildEditedText, computeEditHunks, type EditHunk } from '../../lib/assistDiff';
  import type { AssistActionItem, AssistLinkSuggestion, LinkKind, MemoAssist, MemoAssistAction } from '../../lib/types';

  let {
    assist,
    stale = false,
    onApplyEdit,
    onApplyLinks,
    onApplyActions,
    onDismiss,
  }: {
    assist: MemoAssist;
    stale?: boolean;
    onApplyEdit: (edited: string) => void | Promise<void>;
    onApplyLinks: (links: AssistLinkSuggestion[]) => void | Promise<void>;
    onApplyActions: (actions: AssistActionItem[]) => void | Promise<void>;
    onDismiss: () => void | Promise<void>;
  } = $props();

  const isEdit = $derived(assist.action !== 'link' && assist.action !== 'extract_actions');
  const hunks = $derived<EditHunk[]>(isEdit ? computeEditHunks(assist.original, assist.text ?? assist.original) : []);
  const changeHunks = $derived(hunks.filter((h): h is Extract<EditHunk, { kind: 'change' }> => h.kind === 'change'));
  const links = $derived<AssistLinkSuggestion[]>(assist.links ?? []);
  const actions = $derived<AssistActionItem[]>(assist.actions ?? []);

  let acceptedHunks = $state<Record<number, boolean>>({});
  let tickedLinks = $state<Record<number, boolean>>({});
  let tickedActions = $state<Record<number, boolean>>({});

  // Reset per-item ticks whenever a new proposal arrives (defaults to all accepted / ticked).
  $effect(() => {
    void assist.created_at;
    void assist.action;
    const ch = changeHunks;
    const ls = links;
    const as = actions;
    untrack(() => {
      const nextHunks: Record<number, boolean> = {};
      for (const h of ch) nextHunks[h.id] = true;
      acceptedHunks = nextHunks;

      const nextLinks: Record<number, boolean> = {};
      ls.forEach((_, i) => (nextLinks[i] = true));
      tickedLinks = nextLinks;

      const nextActions: Record<number, boolean> = {};
      as.forEach((_, i) => (nextActions[i] = true));
      tickedActions = nextActions;
    });
  });

  const acceptedCount = $derived(changeHunks.filter((h) => acceptedHunks[h.id]).length);
  const selectedLinks = $derived(links.filter((_, i) => tickedLinks[i]));
  const selectedActions = $derived(actions.filter((_, i) => tickedActions[i]));

  function setAllHunks(on: boolean) {
    const next: Record<number, boolean> = {};
    for (const h of changeHunks) next[h.id] = on;
    acceptedHunks = next;
  }

  function setAllLinks(on: boolean) {
    const next: Record<number, boolean> = {};
    links.forEach((_, i) => (next[i] = on));
    tickedLinks = next;
  }

  function setAllActions(on: boolean) {
    const next: Record<number, boolean> = {};
    actions.forEach((_, i) => (next[i] = on));
    tickedActions = next;
  }

  function actionTitle(action: MemoAssistAction): string {
    switch (action) {
      case 'fix':
        return t('Corriger l’orthographe');
      case 'clarify':
        return t('Clarifier');
      case 'shorten':
        return t('Raccourcir');
      case 'expand':
        return t('Développer');
      case 'translate':
        return t('Traduire');
      case 'structure':
        return t('Structurer');
      case 'link':
        return t('Liens proposés');
      case 'extract_actions':
        return t('Actions extraites');
    }
  }

  function kindLabel(kind: LinkKind): string {
    switch (kind) {
      case 'meeting':
        return t('Réunion');
      case 'note':
        return t('Note');
      case 'project':
        return t('Projet');
      case 'person':
        return t('Personne');
      case 'extract':
        return t('Extrait');
      case 'action':
        return t('Action');
      case 'decision':
        return t('Décision');
    }
  }
</script>

<aside class="assist-pane" aria-label={t('Proposition de l’assistant')} data-memo-assist-panel>
  <header class="assist-head">
    <div class="row">
      <Icon name="agent" size={14} />
      <strong class="grow">{actionTitle(assist.action)}</strong>
      <span class="pill">{assist.selection ? t('Sélection') : t('Note entière')}</span>
      <span class="pill">{agentName(assist.agent)}</span>
    </div>
    {#if stale}
      <p class="assist-stale" role="status">{t('La note a été modifiée depuis cette proposition.')}</p>
    {/if}
    {#if isEdit && changeHunks.length > 0}
      <div class="assist-subbar">
        <span class="count">{t('{a}/{n} changements acceptés', { a: acceptedCount, n: changeHunks.length })}</span>
        <div class="row gap">
          <button type="button" class="btn ghost sm" data-assist-accept-all onclick={() => setAllHunks(true)}>{t('Tout accepter')}</button>
          <button type="button" class="btn ghost sm" data-assist-reject-all onclick={() => setAllHunks(false)}>{t('Tout rejeter')}</button>
        </div>
      </div>
    {/if}
  </header>

  <div class="assist-body scroll">
    {#if isEdit}
      {#if changeHunks.length === 0}
        <p class="assist-empty">{t('Aucune modification proposée.')}</p>
      {:else}
        <div class="diff-view" data-assist-diff>
          {#each hunks as h (h.id)}
            {#if h.kind === 'equal'}
              <pre class="diff-eq">{h.lines.join('\n')}</pre>
            {:else}
              {@const on = !!acceptedHunks[h.id]}
              <div class="diff-hunk" class:accepted={on} class:rejected={!on} data-assist-hunk={h.id}>
                <div class="diff-hunk-bar">
                  <span class="diff-state">{on ? t('Accepté') : t('Rejeté')}</span>
                  <div class="row gap">
                    <button
                      type="button"
                      class="hbtn"
                      class:active={on}
                      aria-pressed={on}
                      data-assist-hunk-accept={h.id}
                      onclick={() => (acceptedHunks = { ...acceptedHunks, [h.id]: true })}
                    >{t('Accepter')}</button>
                    <button
                      type="button"
                      class="hbtn"
                      class:active={!on}
                      aria-pressed={!on}
                      data-assist-hunk-reject={h.id}
                      onclick={() => (acceptedHunks = { ...acceptedHunks, [h.id]: false })}
                    >{t('Rejeter')}</button>
                  </div>
                </div>
                {#if h.removedLines.length > 0}
                  <pre class="diff-del">{h.removedLines.map((l) => `- ${l}`).join('\n')}</pre>
                {/if}
                {#if h.addedLines.length > 0}
                  <pre class="diff-add">{h.addedLines.map((l) => `+ ${l}`).join('\n')}</pre>
                {/if}
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    {:else if assist.action === 'link'}
      {#if links.length === 0}
        <p class="assist-empty">{t('Aucun lien pertinent trouvé dans vos éléments publics.')}</p>
      {:else}
        <ul class="check-list" data-assist-links>
          {#each links as link, i (`${link.kind}/${link.target}:${link.quote}`)}
            <li>
              <label class="check-item">
                <input
                  type="checkbox"
                  checked={!!tickedLinks[i]}
                  data-assist-link-check={i}
                  onchange={(e) => (tickedLinks = { ...tickedLinks, [i]: e.currentTarget.checked })}
                />
                <span class="check-body">
                  <span class="quote">« {link.quote} »</span>
                  <span class="target">
                    <span class="pill">{kindLabel(link.kind)}</span>
                    <strong>{link.title}</strong>
                  </span>
                  <code class="addr">steno:{link.kind}/{link.target}</code>
                </span>
              </label>
            </li>
          {/each}
        </ul>
      {/if}
    {:else}
      {#if actions.length === 0}
        <p class="assist-empty">{t('Aucune action trouvée dans ce texte.')}</p>
      {:else}
        <ul class="check-list" data-assist-actions>
          {#each actions as item, i (i)}
            <li>
              <label class="check-item">
                <input
                  type="checkbox"
                  checked={!!tickedActions[i]}
                  data-assist-action-check={i}
                  onchange={(e) => (tickedActions = { ...tickedActions, [i]: e.currentTarget.checked })}
                />
                <span class="check-body">
                  <span>{item.text}</span>
                  {#if item.owner || item.due}
                    <span class="target">
                      {#if item.owner}<span class="pill">{item.owner}</span>{/if}
                      {#if item.due}<span class="pill">{item.due}</span>{/if}
                    </span>
                  {/if}
                </span>
              </label>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>

  <footer class="assist-footer">
    {#if isEdit}
      <button
        type="button"
        class="btn primary sm"
        data-assist-apply
        disabled={acceptedCount === 0}
        onclick={() => void onApplyEdit(buildEditedText(hunks, acceptedHunks))}
      >{t('Appliquer')}</button>
    {:else if assist.action === 'link'}
      {#if links.length > 0}
        <button
          type="button"
          class="btn primary sm"
          data-assist-apply
          disabled={selectedLinks.length === 0}
          onclick={() => void onApplyLinks(selectedLinks)}
        >{t('Insérer les liens ({n})', { n: selectedLinks.length })}</button>
        <button
          type="button"
          class="btn ghost sm"
          onclick={() => setAllLinks(selectedLinks.length < links.length)}
        >{selectedLinks.length < links.length ? t('Tout cocher') : t('Tout décocher')}</button>
      {/if}
    {:else if actions.length > 0}
      <button
        type="button"
        class="btn primary sm"
        data-assist-apply
        disabled={selectedActions.length === 0}
        onclick={() => void onApplyActions(selectedActions)}
      >{t('Insérer ({n})', { n: selectedActions.length })}</button>
      <button
        type="button"
        class="btn ghost sm"
        onclick={() => setAllActions(selectedActions.length < actions.length)}
      >{selectedActions.length < actions.length ? t('Tout cocher') : t('Tout décocher')}</button>
    {/if}
    <button type="button" class="btn ghost sm" data-assist-dismiss onclick={() => void onDismiss()}>{t('Fermer')}</button>
  </footer>
</aside>

<style>
  .assist-pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    border-left: 1px solid var(--line);
    background: var(--bg);
  }
  .assist-head {
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
    font-size: var(--fs-meta);
  }
  .assist-head .row { gap: 6px; align-items: center; }
  .assist-subbar { display: flex; align-items: center; justify-content: space-between; gap: 8px; flex-wrap: wrap; }
  .count { color: var(--text-2); font-size: var(--fs-micro); }
  .gap { gap: 4px; }
  .assist-stale { margin: 0; color: var(--warn-text); font-size: var(--fs-micro); }
  .assist-body { flex: 1; min-height: 0; padding: 12px 16px; }
  .assist-empty { margin: 0; color: var(--text-2); font-size: var(--fs-meta); }

  .diff-view { display: flex; flex-direction: column; gap: 8px; }
  .diff-eq,
  .diff-del,
  .diff-add {
    margin: 0;
    padding: 6px 8px;
    font-family: var(--mono);
    font-size: var(--fs-micro);
    line-height: 1.5;
    white-space: pre-wrap;
    word-break: break-word;
  }
  .diff-eq { color: var(--text-2); }
  .diff-hunk {
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
    background: var(--surface);
  }
  .diff-hunk.rejected { opacity: 0.7; }
  .diff-hunk-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 8px;
    background: var(--surface-2);
    border-bottom: 1px solid var(--line);
    font-size: var(--fs-micro);
  }
  .diff-state { color: var(--text-2); font-weight: 500; }
  .hbtn {
    border: 1px solid var(--line);
    border-radius: 4px;
    background: var(--surface);
    color: var(--text-2);
    font: inherit;
    font-size: var(--fs-micro);
    padding: 2px 7px;
    cursor: pointer;
  }
  .hbtn.active {
    background: var(--accent-soft-2);
    border-color: var(--accent-line);
    color: var(--accent-text);
    font-weight: 600;
  }
  .diff-del {
    background: var(--err-soft);
    color: var(--err-text);
  }
  .diff-hunk.accepted .diff-del { text-decoration: line-through; }
  .diff-add {
    background: var(--ok-soft, rgba(22, 163, 74, 0.12));
    color: var(--ok-text, var(--text));
  }
  .diff-hunk.rejected .diff-add { text-decoration: line-through; }

  .check-list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 8px; }
  .check-item {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 10px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: var(--surface);
    cursor: pointer;
    font-size: var(--fs-meta);
  }
  .check-item input { margin-top: 3px; }
  .check-body { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .quote { color: var(--text); font-weight: 500; }
  .target { display: inline-flex; align-items: center; gap: 6px; flex-wrap: wrap; font-size: var(--fs-micro); color: var(--text-2); }
  .addr { font-family: var(--mono); font-size: var(--fs-micro); color: var(--text-3); word-break: break-all; }

  .assist-footer {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    background: var(--surface);
  }
  @media (max-width: 820px) {
    .assist-pane { border-left: 0; border-top: 1px solid var(--line); }
  }
</style>
