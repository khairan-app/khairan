<script lang="ts" module>
  // Settings → Help (#1326): documentation, shortcuts, installation check, report a problem.
  import type { Lang } from '../../lib/i18n.svelte';
  import { tk } from '../../lib/i18n.svelte';

  const REPO = 'https://github.com/khairan-app/khairan';

  /** Pages and anchors of the READMEs on `main` (`help-section.test.ts` checks the anchors). */
  export function helpLinks(lang: Lang): { readme: string; faq: string } {
    const readme = lang === 'fr' ? `${REPO}/blob/main/README.fr.md` : REPO;
    return { readme, faq: `${readme}#faq` };
  }

  /**
   * The note editor's formatting keys (`formatKeymap`, not imported: it would pull the editor in
   * here). `help-section.test.ts` fails when one is added there and not here.
   */
  const NOTE_FORMAT = [
    { key: 'Mod-b', letter: 'B', label: tk('Gras') },
    { key: 'Mod-i', letter: 'I', label: tk('Italique') },
    { key: 'Mod-e', letter: 'E', label: tk('Code') },
    { key: 'Mod-k', letter: 'K', label: tk('Insérer un lien') },
  ];
  export const NOTE_FORMAT_KEYS = NOTE_FORMAT.map((f) => f.key);
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { api, openExternal } from '../../lib/api';
  import DesktopShortcuts from '../../lib/components/DesktopShortcuts.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { i18n, t, tn } from '../../lib/i18n.svelte';
  import { formatShortcut } from '../../lib/listening';
  import { isLinux, isMac, isWindows, modKey, platform } from '../../lib/platform';
  import { href } from '../../lib/router.svelte';
  import { MAIN_SECTIONS } from '../../lib/sections';
  import { offeredShortcuts } from '../../lib/shortcuts';
  import type { DoctorItem, Settings } from '../../lib/types';
  import { version } from '../../../package.json';

  let { settings }: { settings: Settings } = $props();

  const links = $derived(helpLinks(i18n.lang));
  function follow(e: MouseEvent, url: string) {
    e.preventDefault();
    void openExternal(url);
  }

  // ---- Shortcuts ----
  const mac = modKey === '⌘';
  const mod = (k: string) => `${modKey}${k}`;
  const shift = (k: string) => (mac ? `⇧${k}` : `${t('Maj')}+${k}`);

  /** Keys written by hand, after the handlers: `App.svelte`, `Shell.svelte`, `Settings.svelte`,
   *  `LiveNotepad.svelte`, the note editor (`noteEditor.ts`, `noteTools.ts`, `referenceMenu.ts`). */
  const groups = $derived([
    {
      title: t('Dans Khairan'),
      rows: [
        [t('Palette de commandes'), mod('K')],
        [MAIN_SECTIONS.map((s) => t(s.label)).join(', '), `${mod('1')} – ${mod(String(MAIN_SECTIONS.length))}`],
        [t('Nouvelle note (hors d’un champ de saisie)'), mod('N')],
        [t('Réglages'), mod(',')],
        [t('Afficher ou réduire la barre latérale'), mod('\\')],
        ...((settings.profile.slash_search ?? true) ? [[t('Recherche (hors d’un champ de saisie)'), '/']] : []),
        [t('Enregistrer les réglages'), mod('S')],
        [t('Quitter le champ de saisie'), t('Échap')],
        [t('Agrandir, réduire, taille normale'), `${mod('+')}, ${mod('−')}, ${mod('0')}`],
        [t('Marquer ce moment (pendant l’écoute)'), mod(shift('M'))],
      ],
    },
    {
      title: t('Dans une note'),
      rows: [
        ...NOTE_FORMAT.map((f) => [t(f.label), mod(f.letter)]),
        [t('Imbriquer ou remonter un élément de liste'), `Tab, ${shift('Tab')}`],
        [t('Cocher une tâche, ouvrir un lien vers une note'), mod(mac ? '↩' : t('Entrée'))],
        [t('Rechercher dans la note, remplacer'), isMac ? `${mod('F')}, ⌥${mod('F')}` : `${mod('F')}, ${mod('H')}`],
        [t('Menu de mise en forme'), '/'],
        [t('Lien vers une note'), '[['],
        [t('Mentionner une personne, une réunion…'), '@'],
      ],
    },
  ]);

  // ---- Installation check ----
  let checking = $state(false);
  let checks = $state<DoctorItem[] | null>(null);
  let failure = $state<string | null>(null);

  async function check() {
    checking = true;
    checks = null;
    failure = null;
    try {
      checks = await api.doctor();
    } catch (e) {
      failure = e instanceof Error ? e.message : String(e);
    } finally {
      checking = false;
    }
  }

  const STATE = {
    ok: { label: tk('OK'), icon: 'check', badge: 'ok' },
    warn: { label: tk('À vérifier'), icon: 'warn', badge: 'warn' },
    error: { label: tk('Erreur'), icon: 'x', badge: 'err' },
  } as const;
  const stateOf = (status: string) => STATE[status as keyof typeof STATE] ?? STATE.warn;

  const summary = $derived.by(() => {
    if (checking) return t('Vérification en cours…');
    if (!checks) return '';
    const errors = checks.filter((c) => c.status === 'error').length;
    const warnings = checks.filter((c) => c.status !== 'error' && c.status !== 'ok').length;
    const parts = [
      ...(errors ? [tn(errors, '{n} erreur', '{n} erreurs')] : []),
      ...(warnings ? [tn(warnings, '{n} point à vérifier', '{n} points à vérifier')] : []),
    ];
    return parts.length ? t('Vérification terminée : {result}.', { result: parts.join(', ') }) : t('Vérification terminée : tout va bien.');
  });

  // ---- Report a problem ----
  // Only the version and the platform go into the address: never a log, a path or a line of the
  // check. The system version is not known to the interface, so it is left to the user.
  let fromSources = $state<boolean | null>(null);
  // An Intel Mac runs a build from source, and the form's only Mac option is Apple Silicon.
  let appleSilicon = $state(false);
  onMount(() => {
    if (isLinux)
      api
        .getUpdateStatus()
        .then((s) => (fromSources = !!s.source_dir))
        .catch(() => {});
    if (platform === 'macos')
      api
        .localModelStatus()
        .then((s) => (appleSilicon = s.machine.apple_silicon))
        .catch(() => {});
  });

  /** The bug form's `platform` option for this computer (`.github/ISSUE_TEMPLATE/bug_report.yml`). */
  function formPlatform(): string | null {
    if (platform === 'macos') return appleSilicon ? 'macOS (Apple Silicon)' : null;
    if (isWindows) return 'Windows';
    if (!isLinux || fromSources === null) return null;
    return fromSources ? 'Linux (built from source)' : 'Linux (Debian or Ubuntu, .deb package)';
  }

  function report() {
    const query = new URLSearchParams({ template: 'bug_report.yml', version });
    const system = formPlatform();
    if (system) query.set('platform', system);
    void openExternal(`${REPO}/issues/new?${query}`);
  }
</script>

<h2 class="group-title">{t('Documentation')}</h2>
<div class="card box links">
  <a href={links.readme} onclick={(e) => follow(e, links.readme)}>{t('Documentation')}</a>
  <a href={links.faq} onclick={(e) => follow(e, links.faq)}>{t('Questions fréquentes')}</a>
</div>

<h2 class="group-title">{t('Installation')}</h2>
<div class="card box">
  <p class="muted">{t('Contrôle le micro, la capture audio, les modèles, l’agent IA et la lecture seule. Rien n’est lancé tant que vous ne cliquez pas.')}</p>
  <div><button class="btn" onclick={check} disabled={checking}><Icon name="checkcircle" size={14} />{t('Vérifier l’installation')}</button></div>
  <p class="small muted" role="status">{summary}</p>
  {#if failure}
    <p class="small failure" role="alert"><Icon name="warn" size={13} />{t('La vérification a échoué : {error}', { error: failure })}</p>
  {/if}
  {#if checks}
    <ul class="checks">
      {#each checks as c, i (i)}
        {@const s = stateOf(c.status)}
        <li data-check>
          <span class="badge {s.badge}"><Icon name={s.icon} size={12} stroke={2} />{t(s.label)}</span>
          <div class="grow">
            <p><strong>{c.name}</strong></p>
            <p class="small muted">{c.message}</p>
            {#if c.fix}<p class="small"><strong>{t('À faire :')}</strong> {c.fix}</p>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<h2 class="group-title">{t('Un problème ?')}</h2>
<div class="card box">
  <p class="muted">{t('Le formulaire s’ouvre dans votre navigateur, sur une page publique. Khairan n’envoie rien de lui-même : n’y mettez aucun contenu d’une vraie réunion.')}</p>
  <div><button class="btn" onclick={report}><Icon name="flag" size={14} />{t('Signaler un problème')}</button></div>
</div>

<h2 class="group-title">{t('Raccourcis clavier')}</h2>
<div class="card box">
  <h3>{t('Raccourcis globaux')}</h3>
  <dl>
    {#each offeredShortcuts() as s (s.id)}
      {@const keys = formatShortcut(settings.audio.shortcuts[s.id])}
      <div class="sc" data-shortcut><dt>{t(s.label)}</dt><dd>{#if keys}<kbd>{keys}</kbd>{:else}<span class="faint">{t('Désactivé')}</span>{/if}</dd></div>
    {/each}
  </dl>
  <p class="small"><a href={href('/settings?section=audio')}>{t('Modifier les raccourcis')}</a></p>
  <DesktopShortcuts shortcuts={settings.audio.shortcuts} />
  {#each groups as g (g.title)}
    <h3>{g.title}</h3>
    <dl>
      {#each g.rows as [label, keys] (label)}
        <div class="sc" data-shortcut><dt>{label}</dt><dd><kbd>{keys}</kbd></dd></div>
      {/each}
    </dl>
  {/each}
</div>

<style>
  .group-title { margin: 28px 0 10px 4px; font-size: var(--fs-meta); font-weight: 600; color: var(--text-2); letter-spacing: 0.01em; }
  .box { padding: 14px 16px; display: flex; flex-direction: column; gap: 10px; }
  .links { flex-direction: row; flex-wrap: wrap; gap: 8px 20px; }
  h3 { margin-top: 6px; font-size: var(--fs-body); font-weight: 600; }
  h3:first-child { margin-top: 0; }
  dl { margin: 0; }
  .sc { display: flex; justify-content: space-between; align-items: baseline; gap: 16px; padding: 5px 0; border-top: 1px solid var(--line); }
  .sc:first-child { border-top: 0; }
  dt { color: var(--text-2); min-width: 0; }
  dd { margin: 0; flex: none; }
  kbd { font-family: var(--font); }
  .checks { list-style: none; margin: 0; padding: 0; }
  .checks li { display: flex; align-items: flex-start; gap: 12px; padding: 10px 0; border-top: 1px solid var(--line); }
  .checks .badge { display: inline-flex; align-items: center; gap: 4px; flex: none; min-width: 92px; justify-content: center; }
  .checks .grow { min-width: 0; line-height: 1.45; overflow-wrap: anywhere; }
  .failure { display: flex; gap: 6px; align-items: flex-start; color: var(--err); }
</style>
