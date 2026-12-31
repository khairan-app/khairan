<script lang="ts">
  // First-launch assistant (PLAN §14): three steps, then one optional page (#1318).
  import { onMount, tick } from 'svelte';
  import { api } from '../lib/api';
  import { prefs, setPrefs } from '../lib/prefs.svelte';
  import { navigate } from '../lib/router.svelte';
  import type { AgentInfo, AgentTier, Connector, Repo, Settings, TestAgentResult, WakeCheck } from '../lib/types';
  import { debounce, stripLeadingIcon } from '../lib/format';
  import { toast, toastError } from '../lib/ui.svelte';
  import Logo from '../lib/Logo.svelte';
  import Icon from '../lib/components/Icon.svelte';
  import Translated from '../lib/components/Translated.svelte';
  import AgentLogo from '../lib/components/AgentLogo.svelte';
  import DiskReadWarning from '../lib/components/DiskReadWarning.svelte';
  import NoAgentHelp from '../lib/components/NoAgentHelp.svelte';
  import { agentProblem, resolveTierAgent, sortAgents, TIER_ROWS } from '../lib/agents';
  import { isDownloading } from '../lib/localModels.svelte';
  import { connectorStatus } from '../lib/connectors';
  import { upsertById } from '../lib/group';
  import WakeTest from './settings/WakeTest.svelte';
  import Permissions from '../lib/components/Permissions.svelte';
  import { t, tk, tn } from '../lib/i18n.svelte';
  import { isLinux, isWindows } from '../lib/platform';
  import DesktopShortcuts from '../lib/components/DesktopShortcuts.svelte';

  const STEPS = [
    // Linux : pas de droits à accorder ; l'étape montre le son et les raccourcis du bureau.
    { id: 'permissions', label: isLinux ? tk('Son et raccourcis') : isWindows ? tk('Micro et son') : tk('Permissions macOS'), icon: 'shield' },
    { id: 'agent', label: tk('Agent IA'), icon: 'agent' },
    { id: 'wake', label: tk('Mot d’appel'), icon: 'mic' },
  ] as const;
  // What only speaks to developers: one page after the steps, not counted among them.
  const EXTRAS = STEPS.length;
  const EXTRAS_PAGE = { id: 'extras', label: tk('Relier Khairan à votre code et à vos outils'), icon: 'link2' } as const;

  let step = $state(0);
  const current = $derived(step === EXTRAS ? EXTRAS_PAGE : STEPS[step]);
  let settings = $state<Settings | null>(null);
  let agents = $state<AgentInfo[]>([]);
  // « No agent » is only said once a detection has answered: not while it runs, nor when it failed.
  let detection = $state<'running' | 'done' | 'failed'>('running');
  let redetecting = $state(false);
  let detected: Promise<boolean> = Promise.resolve(false);
  /** The choice made before « Télécharger et utiliser », put back on « Annuler ». */
  let localBefore: { summary: AgentTier; model: string } | null = null;
  let testResult = $state<TestAgentResult | null>(null);
  let testing = $state(false);
  let repos = $state<Repo[]>([]);
  let connectors = $state<Connector[]>([]);
  let refreshing = $state(false);
  let wake = $state<WakeCheck | null>(null);
  let wakeTesting = $state(false);
  let saving = $state(false);
  let pane = $state<HTMLElement>();
  let scrollArea = $state<HTMLElement>();

  /**
   * Shows step `i` and moves the focus to its heading (WCAG 2.4.3): the button pressed may be
   * gone (« Précédent » on the second step) or left below content that just changed.
   */
  async function goTo(i: number) {
    step = i;
    await tick();
    // The steps share one scrolling area: the new one opens at its top.
    if (scrollArea) scrollArea.scrollTop = 0;
    const h = pane?.querySelector<HTMLElement>('h1');
    h?.setAttribute('tabindex', '-1');
    h?.focus();
  }

  // Error from reading the settings: the steps need them, so the pane offers a retry or a skip.
  let loadError = $state<string | null>(null);
  let loading = $state(false);

  async function loadSettings() {
    loading = true;
    try {
      settings = await api.getSettings();
      // Asked here, ticked by default: saving this step registers Khairan to start at login.
      settings.profile.launch_at_login ??= true;
      loadError = null;
    } catch (e) {
      loadError = e instanceof Error ? e.message : String(e);
    } finally {
      loading = false;
    }
  }

  // The three reads are independent: a failing (or slow) agent CLI neither hides the
  // repositories nor holds back the steps.
  onMount(() => {
    loadSettings();
    detected = detect();
    api.listRepos().then((r) => (repos = r), toastError);
  });

  /** `false` when the detection failed. */
  async function detect(): Promise<boolean> {
    try {
      agents = await api.detectAgents();
      detection = 'done';
      return true;
    } catch (e) {
      // A detection that fails after an answer keeps that answer.
      if (detection === 'running') detection = 'failed';
      toastError(e);
      return false;
    }
  }

  /** A program on this computer: the local AI, offered on its own, is not one. */
  const noAgent = $derived(detection === 'done' && !agents.some((a) => a.installed && a.id !== 'local'));

  /** The local AI alone, for everything: it reads no code. */
  const localOnly = $derived(
    !!settings && TIER_ROWS.every((r) => resolveTierAgent(settings!.agent.tiers[r.id], settings!.agent.provider) === 'local'),
  );
  // Offered unless we know nothing can read code; a page already open does not vanish under the user.
  const showExtras = $derived(step === EXTRAS || (!noAgent && !localOnly));

  async function detectAgain() {
    redetecting = true;
    detected = detect();
    const answered = await detected;
    redetecting = false;
    // The button pressed is gone with the panel: back to the step's heading.
    if (!noAgent) await goTo(step);
    return answered;
  }

  async function chooseLocal(model: string) {
    if (!settings) return;
    const tiers = settings.agent.tiers;
    if (tiers.summary.agent !== 'local') localBefore = { summary: $state.snapshot(tiers.summary), model: settings.agent.local_model };
    settings.agent.local_model = model;
    tiers.summary = { agent: 'local', model: '', effort: '' };
    await persist().catch(toastError);
  }

  async function undoLocal() {
    if (!settings || !localBefore) return;
    settings.agent.tiers.summary = localBefore.summary;
    settings.agent.local_model = localBefore.model;
    localBefore = null;
    await persist().catch(toastError);
  }

  /**
   * The last word of the assistant. A summary needs the agent of « Compte rendu » installed, or
   * the local AI with its model; without them, say it, with the way to Settings (#1309).
   */
  async function announceReady(s: Settings) {
    await detected;
    const ready = () => toast(t('Khairan est prêt.'));
    if (detection !== 'done') return ready();
    const id = resolveTierAgent(s.agent.tiers.summary, s.agent.provider);
    if (id !== 'local' && agents.some((a) => a.id === id && a.installed)) return ready();
    if (id === 'local') {
      const local = await api.localModelStatus().catch(() => null);
      if (!local) return ready();
      const model = local.models.find((m) => m.id === local.active);
      if (model?.installed && local.helper) return ready();
      if (model && local.download?.model === model.id && isDownloading(local.download)) {
        toast(t('Khairan est prêt. L’IA locale rédigera les comptes rendus une fois le modèle téléchargé : Réglages → Agent IA → IA locale.'));
        return;
      }
    }
    toast(t('Khairan est prêt. Pour les comptes rendus, il faut encore un agent IA ou l’IA locale.'), 'info', {
      action: { label: t('Ouvrir les Réglages'), run: () => navigate('/settings?section=agent') },
      duration: 20_000,
    });
  }

  async function testAgent() {
    if (!settings) return;
    testing = true;
    testResult = null;
    try {
      testResult = await api.testAgent(settings.agent.provider);
    } catch (e) {
      testResult = { ok: false, message: e instanceof Error ? e.message : String(e), duration_ms: 0 };
    } finally {
      testing = false;
    }
  }
  async function addRepo() {
    try {
      const p = await api.pickFolder();
      if (!p) return;
      const r = await api.addRepo(p);
      // A folder already listed comes back as its existing entry (#479).
      if (!upsertById(repos, r)) toast(t('« {label} » est déjà dans la liste.', { label: r.label }));
    } catch (e) {
      toastError(e);
    }
  }
  async function removeRepo(r: Repo) {
    try {
      await api.removeRepo(r.id);
      repos = repos.filter((x) => x.id !== r.id);
    } catch (e) {
      toastError(e);
    }
  }
  async function refreshConnectors() {
    refreshing = true;
    try {
      connectors = await api.refreshConnectors();
    } catch (e) {
      toastError(e);
    } finally {
      refreshing = false;
    }
  }
  async function setConnector(c: Connector, on: boolean) {
    try {
      Object.assign(c, await api.updateConnector(c.id, on, on));
    } catch (e) {
      toastError(e);
    }
  }

  const checkWake = debounce(async (w: string) => {
    try {
      wake = await api.checkWakeWord(w, settings?.voice.strict ?? false);
    } catch {}
  }, 350);
  $effect(() => {
    if (settings && current.id === 'wake') checkWake(settings.voice.wake_word);
  });
  // Detected once, when the page is first shown (the agent CLI runs each time); « Rafraîchir »
  // asks again. Not keyed on an empty list: an agent with no MCP server answers [] (issue #451).
  // Without any agent there is nobody to ask: only once one is found (#1309).
  let connectorsAsked = false;
  $effect(() => {
    if (current.id === 'extras' && !noAgent && !connectorsAsked) {
      connectorsAsked = true;
      refreshConnectors();
    }
  });

  async function persist() {
    if (!settings) return;
    settings = await api.saveSettings($state.snapshot(settings) as Settings);
    setPrefs(settings);
  }

  async function next() {
    saving = true;
    try {
      await persist();
      if (step < STEPS.length - 1) await goTo(step + 1);
      else {
        await api.completeOnboarding();
        navigate('/today');
        // Not awaited: a slow detection does not hold the user in the assistant.
        if (settings) void announceReady($state.snapshot(settings) as Settings);
      }
    } catch (e) {
      toastError(e);
    } finally {
      saving = false;
    }
  }

  /** Saves the last step, as « Suivant » does, then opens the optional page. */
  async function openExtras() {
    saving = true;
    try {
      await persist();
      await goTo(EXTRAS);
    } catch (e) {
      toastError(e);
    } finally {
      saving = false;
    }
  }

  /** Passer l'assistant : il ne se rouvrira pas (tout reste réglable dans les Réglages). */
  async function skip() {
    try {
      await persist();
      await api.completeOnboarding();
    } catch (e) {
      toastError(e);
    }
    navigate('/today');
  }

  async function openWakeTest() {
    try {
      await persist();
      wakeTesting = true;
    } catch (e) {
      toastError(e);
    }
  }

  // Claude Code et Codex toujours proposés ; Antigravity, Grok et les autres s'ils sont
  // détectés (ou déjà choisis). Ordre : agents mis en avant d'abord.
  const ALWAYS = ['claude-code', 'codex'];
  const obAgents = $derived(sortAgents(agents).filter((a) => ALWAYS.includes(a.id) || a.installed || a.id === settings?.agent.provider));

  async function modelsLater(e: MouseEvent) {
    e.preventDefault();
    try {
      await persist();
    } catch {
      // Rien de bloquant : on ouvre quand même les Réglages.
    }
    navigate('/settings?section=agent');
  }

  const blockable = $derived(connectors.filter((c) => c.write_blockable));
  const hiddenCount = $derived(connectors.length - blockable.length);
</script>

<div class="ob">
  <aside class="rail">
    <div class="brand"><span class="btile"><Logo size={40} tile icon={prefs.appIcon} /></span><div class="said"><strong>Khairan</strong><p class="tiny">{t('Premier lancement')}</p></div></div>
    <div class="prog" role="progressbar" aria-label={t('Progression')} aria-valuemin={1} aria-valuemax={STEPS.length} aria-valuenow={Math.min(step + 1, STEPS.length)}>
      <span style="width: {(Math.min(step + 1, STEPS.length) / STEPS.length) * 100}%"></span>
    </div>
    <ol class="steps">
      {#each STEPS as s, i (s.id)}
        <li class:cur={i === step} class:done={i < step}>
          <button onclick={() => (i <= step ? goTo(i) : null)} disabled={i > step} aria-current={i === step ? 'step' : undefined} title={t(s.label)}>
            <span class="num">{#if i < step}<Icon name="check" size={12} stroke={2} />{:else}{i + 1}{/if}</span>
            <span class="said">{t(s.label)}</span>
          </button>
        </li>
      {/each}
      {#if showExtras}
        <li class="extras" class:cur={step === EXTRAS}>
          <button onclick={openExtras} disabled={step < STEPS.length - 1 || saving} aria-current={step === EXTRAS ? 'step' : undefined} title={t(EXTRAS_PAGE.label)}>
            <span class="num"><Icon name={EXTRAS_PAGE.icon} size={12} stroke={2} /></span>
            <span class="said">{t(EXTRAS_PAGE.label)}<span class="opt tiny">{t('Facultatif')}</span></span>
          </button>
        </li>
      {/if}
    </ol>
    <p class="tiny note said">{t('Tout reste sur cet ordinateur. Vous pourrez tout modifier dans les Réglages.')}</p>
  </aside>

  <main class="pane" bind:this={pane}>
    <!-- The steps scroll in their own area: the buttons below it never cover the content (#1282). -->
    <div class="scroll-area scroll" bind:this={scrollArea}>
    {#if settings}
      <div class="inner">
        {#key step}<span class="illus" aria-hidden="true"><Icon name={current.icon} size={24} stroke={1.6} /></span>{/key}
        <p class="label">{step === EXTRAS ? t('Facultatif') : t('Étape {n} sur {total}', { n: step + 1, total: STEPS.length })}</p>

        {#if current.id === 'permissions' && isLinux}
          <h1>{t('Son et raccourcis')}</h1>
          <p class="lead">{t('Khairan capte votre micro et le son de l’app de l’appel (Teams, Slack, Zoom…) par le serveur son, sans autorisation à accorder. Il n’écoute que lorsque vous démarrez l’écoute.')}</p>
          <Permissions />
          <DesktopShortcuts shortcuts={settings.audio.shortcuts} />
          <p class="small faint">{t('Vous retrouverez ces informations dans Réglages → Son et raccourcis.')}</p>
        {:else if current.id === 'permissions' && isWindows}
          <h1>{t('Micro et son')}</h1>
          <p class="lead">{t('Khairan capte votre micro et le son de l’app de l’appel (Teams, Slack, Zoom…). Windows demande seulement que les applications de bureau aient accès au micro. Il n’écoute que lorsque vous démarrez l’écoute.')}</p>
          <Permissions />
          <p class="small faint">{t('Vous retrouverez ces informations dans Réglages → Micro et son.')}</p>
        {:else if current.id === 'permissions'}
          <h1>{t('Permissions macOS')}</h1>
          <p class="lead">{t('Khairan a besoin du micro et de l’audio du système (pour entendre l’app de l’appel : Teams, Slack, Zoom…) ; l’accessibilité lui permet de lire le titre de l’appel. Il n’écoute que lorsque vous démarrez l’écoute.')}</p>
          <Permissions />
          <p class="small faint">{t('Vous retrouverez ces droits dans Réglages → Permissions.')}</p>

        {:else if current.id === 'agent'}
          <h1>{t('Agent IA')}</h1>
          {#if noAgent}
            <NoAgentHelp {settings} detecting={redetecting} ondetect={detectAgain} onuselocal={chooseLocal} onundolocal={undoLocal} oncontinue={next} />
          {:else}
            <p class="lead">{t('Choisissez l’agent IA déjà connecté à votre abonnement. Khairan ne l’appelle que sur demande et en fin de réunion.')}</p>
            <div class="choices" role="radiogroup" aria-label={t('Agent IA')}>
              {#each obAgents as a (a.id)}
                <label class="choice" class:sel={settings.agent.provider === a.id} class:off={!a.installed || !!a.error}>
                  <input type="radio" name="ob-agent" value={a.id} bind:group={settings.agent.provider} disabled={!a.installed || !!a.error} />
                  <AgentLogo id={a.id} name={a.name} size={20} />
                  <span class="grow"><strong>{a.name}</strong> <span class="faint small">{agentProblem(a) ?? (a.installed ? (a.version ?? t('installé')) : t('non installé'))}</span></span>
                  <!-- « Supporté » beside the reason why it cannot be chosen would say the contrary. -->
                  {#if !agentProblem(a)}<span class="badge {a.support === 'supported' ? 'ok' : a.support === 'experimental' ? 'warn' : ''}">{a.support === 'supported' ? t('Supporté') : a.support === 'experimental' ? t('Expérimental') : t('Générique')}</span>{/if}
                </label>
              {/each}
            </div>
            <DiskReadWarning agent={settings.agent.provider} {agents} />
            <div class="row">
              {#if detection !== 'running'}
                <button class="btn" onclick={testAgent} disabled={testing}>{testing ? t('Test en cours…') : t('Tester l’agent')}</button>
              {:else}
                <span class="faint small">{t('Détection des agents installés…')}</span>
              {/if}
              <!-- Always in the page, so that the result arriving in it is announced (issue #299). -->
              <span class="small res" class:okc={testResult?.ok} class:errc={testResult && !testResult.ok} role="status">{#if testResult}<Icon name={testResult.ok ? 'check' : 'x'} size={13} stroke={2} />{testResult.message}{/if}</span>
            </div>
            <p class="small faint later"><Icon name="info" size={13} /><span>{t('Modèle et niveau de réflexion se règlent pour les recherches, le compte rendu et les notes.')} <a href="#/settings?section=agent" onclick={modelsLater}>{t('Choisir les modèles plus tard dans Réglages')}</a></span></p>
          {/if}
          <!-- The name goes to the agent in its instructions, and signs the .khairan files shared (#1319). -->
          <div class="name">
            <label for="ob-name">{t('Votre nom')}</label>
            <input id="ob-name" class="input wake" autocomplete="off" bind:value={settings.profile.name} aria-describedby="ob-name-hint" />
            <p class="small faint" id="ob-name-hint">{t('Facultatif. Votre agent IA le reçoit pour savoir qui vous êtes, et les fichiers .khairan que vous partagez le portent.')}</p>
          </div>

        {:else if current.id === 'wake'}
          <h1>{t('Mot d’appel')}</h1>
          <p class="lead"><Translated text={t('Pendant l’écoute, dites « {word}, cherche… » pour lancer une recherche, et « {word}, arrête l’écoute » pour terminer la réunion. Seul votre micro peut le déclencher.')}>{#snippet word()}<strong>{settings?.voice.wake_word || '…'}</strong>{/snippet}</Translated></p>
          <div class="row">
            <input class="input lg wake" bind:value={settings.voice.wake_word} aria-label={t('Mot d’appel')} />
            <button class="btn" onclick={openWakeTest} disabled={!!wake?.errors.length} aria-describedby="ob-wake-checks"><Icon name="mic" size={14} />{t('Tester…')}</button>
          </div>
          <!-- Recomputed as the user types: announced, and they say why "Tester…" is disabled (issue #299). -->
          <div class="msgs" id="ob-wake-checks" aria-live="polite">
            {#if wake}
              {#each wake.errors as e}<p class="errc small">✕ {stripLeadingIcon(e)}</p>{/each}
              {#each wake.warnings as w}<p class="warnc small">⚠ {stripLeadingIcon(w)}</p>{/each}
              {#if !wake.errors.length && !wake.warnings.length}<p class="okc small">✓ {t('Aucun risque repéré.')}</p>{/if}
            {/if}
          </div>
          <label class="check strict"><input class="switch" type="checkbox" role="switch" bind:checked={settings.voice.strict} /> {t('Mode strict (exiger « OK {w} »)', { w: settings.voice.wake_word })}</label>
          {#if showExtras}
            <div class="offer">
              <p class="small">{t('Facultatif, et possible plus tard dans les Réglages : si vous écrivez du code, Khairan peut le consulter, avec vos outils de travail, pour répondre à vos questions.')}</p>
              <button class="btn" onclick={openExtras} disabled={saving}>{t(EXTRAS_PAGE.label)}</button>
            </div>
          {/if}

        {:else}
          <h1>{t(EXTRAS_PAGE.label)}</h1>
          <section class="part">
            <h2>{t('Dépôts lisibles')}</h2>
            <p class="lead">{t('Les dossiers de code que l’agent peut lire (jamais modifier) pour répondre à vos questions.')}</p>
            <ul class="repos">
              {#each repos as r (r.id)}
                <li><Icon name="folder" size={15} /><strong>{r.label}</strong><span class="faint small mono grow ellipsis">{r.path}</span><button class="btn ghost sm icon" onclick={() => removeRepo(r)} aria-label={t('Retirer {label}', { label: r.label })}><Icon name="x" size={13} /></button></li>
              {:else}
                <li class="faint">{t('Aucun dossier pour l’instant (facultatif).')}</li>
              {/each}
            </ul>
            <button class="btn" onclick={addRepo}><Icon name="plus" size={14} />{t('Ajouter un dossier…')}</button>
          </section>
          <section class="part">
            <h2>{t('Connecteurs')}</h2>
            <p class="lead">{t('Serveurs MCP de votre agent (Jira, Datadog…). Seuls ceux dont l’écriture peut être bloquée sont proposés.')}</p>
            {#if noAgent}
              <p class="faint">{t('Les connecteurs viennent de votre agent IA. Sans agent, il n’y a rien à régler ici.')}</p>
            {:else}
              <ul class="repos">
                {#each blockable as c (c.id)}
                  <li>
                    <label class="check toggle grow"><span><Icon name="plug" size={14} /> <strong>{c.name}</strong> <span class="faint small">{connectorStatus(c.status).label}</span></span><input class="switch" type="checkbox" role="switch" checked={c.use_live || c.use_correlation} onchange={(e) => setConnector(c, e.currentTarget.checked)} /></label>
                  </li>
                {:else}
                  <li class="faint">{refreshing ? t('Détection…') : t('Aucun connecteur activable.')}</li>
                {/each}
              </ul>
              {#if hiddenCount}<p class="faint small">{tn(hiddenCount, '{n} connecteur masqué : l’agent ne sait pas bloquer leurs outils d’écriture.', '{n} connecteurs masqués : l’agent ne sait pas bloquer leurs outils d’écriture.')}</p>{/if}
              <button class="btn" onclick={refreshConnectors} disabled={refreshing}><Icon name="refresh" size={14} />{t('Rafraîchir')}</button>
            {/if}
          </section>
          <section class="part">
            <h2>{t('Vérification avec le code et les outils')}</h2>
            <p class="lead">{t('Après le compte rendu, Khairan peut le croiser avec le code et les connecteurs pour repérer les contradictions.')}</p>
            <div class="choices" role="radiogroup" aria-label={t('Mode de vérification avec le code et les outils')}>
              {#each [['off', t('Désactivée'), t('Jamais.')], ['on_demand', t('À la demande'), t('Bouton « Vérifier avec le code » sur chaque compte rendu. Recommandé.')], ['auto', t('Automatique'), t('Après chaque réunion. Consomme davantage de quota.')]] as [v, l, h]}
                <label class="choice" class:sel={settings.correlation.mode === v}>
                  <input type="radio" name="ob-corr" value={v} bind:group={settings.correlation.mode} />
                  <span class="grow"><strong>{l}</strong><span class="faint small block">{h}</span></span>
                </label>
              {/each}
            </div>
          </section>
        {/if}
        {#if current.id === 'permissions'}
          <label class="check toggle login">
            <span>{t('Ouvrir Khairan à l’ouverture de session')}<span class="faint small block">{isLinux ? t('Khairan démarre dans la barre d’état, sans fenêtre. Il n’écoute que lorsque vous démarrez l’écoute.') : isWindows ? t('Khairan démarre dans la zone de notification, sans fenêtre. Il n’écoute que lorsque vous démarrez l’écoute.') : t('Khairan démarre dans la barre des menus, sans fenêtre. Il n’écoute que lorsque vous démarrez l’écoute.')}</span></span>
            <input class="switch" type="checkbox" role="switch" bind:checked={settings.profile.launch_at_login} />
          </label>
        {/if}
      </div>
    {:else if loadError}
      <div class="empty full" role="alert">
        <Icon name="warn" size={28} />
        <h2>{t('Impossible de lire les réglages')}</h2>
        <p class="mono small">{loadError}</p>
        <p>{t('Réessayez, ou passez l’assistant : il ne se rouvrira pas et rien ne sera enregistré. Tout se règle ensuite dans les Réglages.')}</p>
        <div class="row">
          <button class="btn primary" onclick={loadSettings} disabled={loading}>{t('Réessayer')}</button>
          <button class="btn ghost" onclick={skip}>{t('Passer l’assistant')}</button>
        </div>
      </div>
    {/if}
    </div>
    {#if settings}
      <!-- « Passer l’assistant » leaves the whole assistant, so it stays apart from « Précédent » and « Suivant » (#1281). -->
      <div class="nav-bar">
        <div class="nav row">
          <button class="btn ghost" onclick={skip}>{t('Passer l’assistant')}</button>
          <span class="grow"></span>
          {#if step > 0}<button class="btn" onclick={() => goTo(step - 1)}>{t('Précédent')}</button>{/if}
          <button class="btn primary nextbtn" onclick={next} disabled={saving}>{step >= STEPS.length - 1 ? t('Terminer') : t('Suivant')}{#if step < STEPS.length - 1}<Icon name="chevron" size={14} stroke={2} />{/if}</button>
        </div>
      </div>
    {/if}
  </main>
</div>

{#if wakeTesting && settings}
  <WakeTest bind:settings onclose={() => (wakeTesting = false)} />
{/if}

<style>
  /* No higher than the window, whatever its two sides hold: they scroll, and the buttons stay in sight. */
  .ob { display: grid; grid-template-columns: 264px 1fr; grid-template-rows: minmax(0, 1fr); height: 100%; background: var(--side-bg); }
  .rail { color: var(--side-text); padding: 32px 18px 22px; display: flex; flex-direction: column; gap: 22px; overflow-y: auto; }
  .brand { display: flex; align-items: center; gap: 12px; padding: 0 6px; }
  .btile { display: grid; border-radius: 10px; box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.08), 0 4px 14px rgba(0, 0, 0, 0.3); }
  .brand strong { font-size: 16px; color: #f3f4f8; }
  .brand p { color: var(--side-text-2); }
  .prog { flex: none; height: 4px; margin: 0 6px; border-radius: 2px; background: rgba(255, 255, 255, 0.08); overflow: hidden; }
  .prog span { display: block; height: 100%; border-radius: 2px; background: linear-gradient(90deg, var(--side-accent-strong), var(--side-accent)); transition: width 240ms var(--ease); }
  .steps { list-style: none; padding: 0; margin: 0; display: flex; flex-direction: column; gap: 2px; flex: 1; }
  .steps button {
    all: unset;
    display: flex;
    align-items: center;
    gap: 11px;
    width: 100%;
    box-sizing: border-box;
    height: 36px;
    padding: 0 10px;
    border-radius: 9px;
    color: var(--side-text-3);
    font-weight: 500;
    transition: background var(--t-fast) var(--ease), color var(--t-fast) var(--ease);
  }
  .steps button:not(:disabled):hover { background: var(--side-hover); }
  .steps button:focus-visible { outline: 2px solid var(--side-accent); }
  .steps .cur button { background: var(--side-active); color: #fff; box-shadow: inset 0 0 0 1px rgba(255, 255, 255, 0.04); }
  .steps .done button { color: var(--side-text); }
  .num { width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center; font-size: var(--fs-micro); font-weight: 600; box-shadow: inset 0 0 0 1.5px rgba(255, 255, 255, 0.18); flex: none; font-variant-numeric: tabular-nums; transition: background var(--t) var(--ease); }
  .cur .num { background: var(--side-accent-strong); color: var(--side-3); box-shadow: 0 0 0 4px color-mix(in srgb, var(--side-accent-strong) 20%, transparent); }
  .done .num { background: color-mix(in srgb, var(--side-accent-strong) 22%, transparent); color: color-mix(in srgb, var(--side-accent) 40%, var(--side-accent-text)); box-shadow: none; }
  .steps .extras { margin-top: 10px; }
  /* Not a step still to come: once it can be opened, as readable as a done one. */
  .steps .extras:not(.cur) button:not(:disabled) { color: var(--side-text); }
  .steps .extras button { height: auto; min-height: 36px; padding-block: 7px; line-height: 1.35; }
  .opt { display: block; color: var(--side-text-2); font-weight: 500; }
  .steps .cur .opt { color: inherit; }
  .note { color: var(--side-text-2); padding: 0 6px; line-height: 1.5; }
  .pane { background: var(--surface); margin: 8px 8px 8px 0; border-radius: 12px; box-shadow: var(--content-ring); display: flex; flex-direction: column; overflow: hidden; }
  .scroll-area { flex: 1; min-height: 0; }
  .inner { max-width: 640px; padding: 64px 56px 48px; display: flex; flex-direction: column; gap: 16px; }
  .illus {
    width: 52px;
    height: 52px;
    border-radius: 15px;
    display: grid;
    place-items: center;
    color: var(--accent-text);
    background: linear-gradient(180deg, var(--accent-soft-2), var(--accent-soft));
    box-shadow: inset 0 0 0 1px var(--accent-line);
    margin-bottom: 4px;
    animation: appear 200ms var(--ease);
  }
  .inner h1 { font-size: 26px; margin-top: -8px; }
  /* Focused by goTo() to read the new step; not a control, so no focus ring. */
  .inner h1:focus { outline: none; }
  .part { display: flex; flex-direction: column; gap: 12px; }
  .part + .part { border-top: 1px solid var(--line); padding-top: 16px; }
  .part h2 { margin: 0; font-size: 16px; }
  .part > :global(.btn) { align-self: flex-start; }
  .offer { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; border-top: 1px solid var(--line); padding-top: 16px; }
  .offer p { color: var(--text-2); line-height: 1.5; }
  .lead { color: var(--text-2); font-size: 14.5px; line-height: 1.6; }
  .repos { list-style: none; margin: 0; padding: 4px 0; border: 1px solid var(--line); border-radius: var(--radius-lg); background: var(--surface); box-shadow: var(--shadow-sm); }
  .repos li { display: flex; align-items: flex-start; gap: 12px; padding: 10px 14px; border-top: 1px solid var(--line); animation: appear var(--t) var(--ease) both; }
  .repos li { align-items: center; }
  .repos li:first-child { border-top: 0; }
  .choices { display: flex; flex-direction: column; gap: 6px; }
  .choice { display: flex; align-items: center; gap: 12px; padding: 12px 14px; border: 1px solid var(--line); border-radius: 10px; transition: border-color var(--t-fast) var(--ease), background var(--t-fast) var(--ease); }
  .choice:hover:not(.off) { border-color: var(--line-strong); }
  .choice.sel { background: var(--accent-soft); border-color: var(--accent-line); box-shadow: 0 0 0 1px var(--accent-line); }
  /* Greyed, except for the reason why it cannot be chosen: that one is there to be read. */
  .choice.off > :global(:not(.grow)), .choice.off strong { opacity: 0.55; }
  .block { display: block; margin-top: 2px; }
  .wake { width: 260px; font-weight: 600; }
  .name { display: flex; flex-direction: column; align-items: flex-start; gap: 6px; border-top: 1px solid var(--line); padding-top: 16px; }
  .name label { font-weight: 600; }
  .msgs { display: flex; flex-direction: column; gap: 3px; }
  .res { display: inline-flex; align-items: center; gap: 6px; }
  .okc { color: var(--ok); }
  .errc { color: var(--err); }
  .warnc { color: var(--warn); }
  .strict { gap: 10px; }
  .login { gap: 16px; }
  .later { display: flex; align-items: flex-start; gap: 7px; line-height: 1.5; }
  .later :global(.icon) { margin-top: 3px; flex: none; }
  .later a { color: var(--accent-text); font-weight: 500; }
  .inner > :global(.btn) { align-self: flex-start; }
  .nav-bar { flex: none; border-top: 1px solid var(--line); }
  /* Same width and inset as the step's content (.inner), so the buttons line up with it. */
  .nav { max-width: 640px; padding: 14px 56px; gap: 8px; }
  .nextbtn { min-width: 112px; gap: 4px; }
  .empty.full { height: 100%; }
  .empty .row { gap: 8px; margin-top: 8px; }

  /* Short window (the smallest is 560 px): the room comes from above the title, so the end of the
     last step is read without scrolling (#1424). */
  @media (max-height: 640px) {
    .inner { padding-top: 14px; }
    .illus { width: 28px; height: 28px; border-radius: 9px; }
  }
  /* Narrow window (text zoomed in), as the app's sidebar (`sidebar.ts`): the steps keep their numbers, and their names for
     whoever hears the page or points at them. The step in use has its name as its title. */
  @media (max-width: 820px) {
    .ob { grid-template-columns: 76px 1fr; }
    .rail { position: relative; padding-inline: 10px; } /* holds the hidden names: they would make the page scroll */
    .brand, .steps button { justify-content: center; padding-inline: 0; }
    .said { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  }
  /* Narrower still: the room comes from the sides, and the buttons may take two lines. */
  @media (max-width: 680px) {
    .inner, .nav { padding-inline: 24px; }
    .nav { flex-wrap: wrap; }
    .nextbtn { margin-left: auto; }
  }
</style>
