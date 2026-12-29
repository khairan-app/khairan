// The demo's own words, in both languages side by side: they are not in the interface's dictionary
// (`lib/i18n/en`), which the app carries.
import type { Lang } from '../lib/i18n.svelte';

type Text = [fr: string, en: string];

const TEXTS = {
  // What the demo does not do, in one sentence (`REFUSALS` in `backend.ts`).
  listen: ['La démo n’écoute rien et ne demande jamais le micro : c’est l’app installée qui le fait.', 'The demo listens to nothing and never asks for your microphone: the installed app does.'],
  ai: ['La démo n’appelle aucune IA : dans l’app, c’est l’agent que vous avez choisi qui répond.', 'The demo calls no AI: in the app, the agent you picked answers.'],
  read: ['La démo n’ouvre aucun de vos fichiers : l’app, elle, sait les importer.', 'The demo opens none of your files: the app can import them.'],
  write: ['La démo n’écrit aucun fichier sur votre ordinateur : l’app, elle, sait les enregistrer.', 'The demo writes no file on your computer: the app can save them.'],
  sync: ['La démo n’est reliée à aucun appareil ni à aucun dossier : cela se règle dans l’app.', 'The demo is linked to no device and no folder: you set that up in the app.'],
  computer: ['La démo ne change rien sur votre ordinateur : cela se règle dans l’app.', 'The demo changes nothing on your computer: you set that up in the app.'],
  other: ['La démo ne fait pas cela : l’app, si.', 'The demo does not do that: the app does.'],
  failed: ['Cela n’a pas marché dans la démo.', 'That did not work in the demo.'],
  madeUpLink: ['Cette adresse est inventée, comme le reste de la démo : elle ne mène nulle part.', 'This address is made up, like the rest of the demo: it leads nowhere.'],

  // The bar above the interface.
  bar: ['À propos de cette démo', 'About this demo'],
  demo: ['Démo', 'Demo'],
  promise: ['Tout est inventé. Rien n’est gardé ni envoyé.', 'Everything is made up. Nothing is kept or sent.'],
  start: ['À voir', 'Where to start'],
  stepReport: ['Un compte rendu', 'A summary'],
  stepDecision: ['Une décision et ses phrases', 'A decision and its sentences'],
  stepAction: ['Une action vérifiée dans le code', 'An action checked in the code'],
  stepNote: ['Une note qui cite la réunion', 'A note citing the meeting'],
  install: ['Installer Khairan', 'Install Khairan'],
  otherLanguage: ['English', 'Français'],

  // In place of a screen that needs the computer.
  liveTitle: ['En direct', 'Live'],
  live: [
    'Pendant un appel, l’app écrit ici ce que chacun dit, au fil de l’eau. Vous y prenez des notes et posez une question à voix haute. La démo n’écoute rien et ne demande jamais le micro.',
    'During a call, the app writes here what each person says, as they say it. You take notes and ask a question out loud. The demo listens to nothing and never asks for your microphone.',
  ],
  liveInstead: ['Voir une réunion terminée', 'See a finished meeting'],
  settingsTitle: ['Réglages', 'Settings'],
  settings: [
    'Dans l’app, vous choisissez ici votre agent IA, les dépôts qu’il peut lire, la durée de conservation, les raccourcis et les appareils reliés. La démo n’a rien à régler.',
    'In the app, this is where you pick your AI agent, the repositories it may read, how long things are kept, the shortcuts and the linked devices. The demo has nothing to set.',
  ],
  settingsInstead: ['Revenir à Aujourd’hui', 'Back to Today'],

  // On a screen too small for the interface.
  smallTitle: ['Cette démo demande un écran plus large', 'This demo needs a wider screen'],
  small: ['Elle montre la vraie interface de Khairan pour ordinateur. Ouvrez cette page sur un ordinateur pour l’essayer.', 'It shows the real interface of Khairan for computers. Open this page on a computer to try it.'],
  film: ['Le parcours de la démo, en images', 'What the demo shows, on film'],
  openAnyway: ['L’ouvrir quand même', 'Open it anyway'],
  home: ['Voir ce que fait Khairan', 'See what Khairan does'],
} satisfies Record<string, Text>;

export type DemoText = keyof typeof TEXTS;

export const say = (lang: Lang, key: DemoText): string => TEXTS[key][lang === 'en' ? 1 : 0];
