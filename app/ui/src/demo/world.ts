// What the website's demo shows (#1663): the made-up notes, meetings and projects of Camille, a
// developer at a bike-sharing company. Every text is in both languages, side by side: French, then
// English. Nothing here is real, and no address leads anywhere (`example.com`).
//
// The days follow the visitor's: the daily meeting is today's, already over whatever the hour, and
// the others were held on the last working days.
import { inWords } from '../lib/format';
import { defaultSettings, iso, nextIds, type MeetingStore, type MockWorld } from '../lib/mock-data';
import type { Lang } from '../lib/i18n.svelte';
import type { Action, ActionCheck, Decision, ItemSource, Meeting, Memo, Note, ReportRef, Request, Segment } from '../lib/types';

type Text = [fr: string, en: string];

export const DAILY = 'daily-cygne';
const PLANNING = 'sprint-cygne';
const REVIEW = 'export-brindille';
const HUDDLE = 'huddle-flotte';
const CLIENT = 'point-brindille';
const ONE_TO_ONE = 'tete-a-tete';

export const CYGNE = 1;
const BRINDILLE = 2;

/** The note that cites the daily meeting, and one of its decisions. */
export const RETRY_NOTE = 1;

const ME = 'Moi';
const [MARIE, KARIM] = ['Eux-1', 'Eux-2'];
const [SOPHIE, HUGO] = ['Eux-1', 'Eux-2'];
const INES = 'Eux-1';

const CODE = 'https://git.example.com/cygne/ms-booking';
const TICKETS = 'https://tickets.example.com/browse';

const MINUTE = 60_000;

/** `minutes` after `d`. */
const after = (d: Date, minutes: number) => new Date(d.getTime() + minutes * MINUTE);

/** The working day `n` working days before `now`, at `h`:`m`. */
function workday(now: Date, n: number, h: number, m: number): Date {
  const d = new Date(now.getFullYear(), now.getMonth(), now.getDate(), h, m);
  for (let left = n; left > 0; ) {
    d.setDate(d.getDate() - 1);
    if (d.getDay() % 6 !== 0) left -= 1;
  }
  return d;
}

/** Today at 9:30, or earlier when it is not 10:15 yet: over for a while, and never before midnight. */
function dailyStart(now: Date): Date {
  const usual = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 9, 30);
  const latest = after(now, -45);
  if (latest >= usual) return usual;
  latest.setMinutes(Math.floor(latest.getMinutes() / 15) * 15, 0, 0);
  const midnight = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  return latest > midnight ? latest : midnight;
}

/** What comes next today: at 16:30, or in an hour or so once that is past; tomorrow late in the evening. */
function nextStart(now: Date): Date {
  const usual = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 16, 30);
  if (after(now, 15) < usual) return usual;
  const soon = after(now, 75);
  soon.setMinutes(Math.floor(soon.getMinutes() / 30) * 30, 0, 0);
  return soon.getDate() === now.getDate() ? soon : new Date(now.getFullYear(), now.getMonth(), now.getDate() + 1, 10, 0);
}

type Said = [at: number, who: string, fr: string, en: string, more?: { private?: boolean; request?: string }];

const DAILY_SAID: Said[] = [
  [8, MARIE, 'Bonjour à tous, on commence le daily. Je partage le tableau du sprint.', 'Morning everyone, let’s start the daily. I’m sharing the sprint board.'],
  [41, ME, 'Salut. Hier j’ai terminé la migration de ms-booking vers le nouveau client HTTP, c’est en revue sur APP-1234.', 'Hi. Yesterday I finished moving ms-booking to the new HTTP client, it’s in review on APP-1234.'],
  [92, KARIM, 'De mon côté je suis toujours bloqué sur APP-1251 : le script de migration des stations plante en recette.', 'I’m still stuck on APP-1251: the script that migrates the stations crashes in staging.'],
  [138, MARIE, 'Tu as regardé les logs ? Il y avait des timeouts sur ms-booking hier soir.', 'Did you check the logs? There were timeouts on ms-booking last night.'],
  [167, KARIM, 'Pas encore, la description du ticket ne donne pas l’heure exacte.', 'Not yet, the ticket doesn’t say exactly when.'],
  [195, ME, 'Khairan, cherche les erreurs sur ms-booking depuis hier soir.', 'Khairan, find the errors on ms-booking since last night.', { request: 'demo-errors' }],
  [232, MARIE, 'Merci. Pendant ce temps : le support demande quand ms-booking passe en production.', 'Thanks. Meanwhile: support is asking when ms-booking goes to production.'],
  [268, ME, 'Il faut que je pense à relancer Thomas pour mon entretien annuel.', 'I must remember to ask Thomas about my yearly review.', { private: true }],
  [331, KARIM, 'Sur APP-1251, je propose que le script avance par pages de 500 au lieu de tout charger.', 'On APP-1251, I suggest the script works in pages of 500 instead of loading everything.'],
  [372, ME, 'Ça me paraît raisonnable. On garde les pages de 500 et on ajoute une reprise sur erreur.', 'Sounds reasonable. Let’s go with pages of 500 and add a retry on errors.'],
  [418, MARIE, 'Donc c’est décidé : des pages de 500 pour les stations, avec reprise. Je le note dans le ticket.', 'So that’s decided: pages of 500 for the stations, with a retry. I’ll write it in the ticket.'],
  [540, ME, 'Khairan a trouvé 37 timeouts sur ms-booking entre 22 h et 23 h, tous sur l’appel au service des stations.', 'Khairan found 37 timeouts on ms-booking between 10 and 11 pm, all on the call to the station service.'],
  [588, KARIM, 'Ça colle avec mon plantage. Je regarde ça juste après.', 'That matches my crash. I’ll look into it right after this.'],
  [637, ME, 'Je prends la reprise sur erreur dans ms-booking, je m’en occupe d’ici deux jours.', 'I’ll take the retry in ms-booking, I’ll have it done within two days.'],
  [702, MARIE, 'Parfait. Karim, tu mets à jour APP-1251 avec ce que Khairan a trouvé ?', 'Great. Karim, can you update APP-1251 with what Khairan found?'],
  [741, KARIM, 'Oui, je le fais aujourd’hui.', 'Yes, I’ll do it today.'],
  [798, ME, 'Khairan, note : vérifier le quota de l’API des stations avec l’équipe plateforme.', 'Khairan, take a note: check the quota of the station API with the platform team.', { request: 'demo-note' }],
  [866, MARIE, 'Dernier point : la mise en production de ms-booking est prévue la semaine prochaine, sauf blocage.', 'Last thing: ms-booking goes to production next week, unless something blocks it.'],
  [930, MARIE, 'Merci tout le monde, bonne journée.', 'Thanks everyone, have a good day.'],
];

const PLANNING_SAID: Said[] = [
  [12, MARIE, 'On prépare le prochain sprint. La mise en production de ms-booking passe avant le reste.', 'Let’s plan the next sprint. Getting ms-booking to production comes before the rest.'],
  [70, ME, 'Il reste la migration vers le nouveau client HTTP. Je la prends, c’est trois points.', 'The move to the new HTTP client is still to do. I’ll take it, three points.'],
  [152, KARIM, 'Moi, je prends le script de migration des stations, APP-1251.', 'I’ll take the script that migrates the stations, APP-1251.'],
  [214, MARIE, 'On le découpe comment ? Il y a quarante mille stations.', 'How do we split it? There are forty thousand stations.'],
  [265, KARIM, 'Par pages de mille, ça devrait passer.', 'Pages of one thousand should do.'],
  [301, ME, 'D’accord pour mille, on ajustera si besoin.', 'Fine with one thousand, we’ll adjust if needed.'],
  [480, MARIE, 'Et il faut prévenir le support avant la mise en production, je m’en charge.', 'And support has to know before we go to production, I’ll see to it.'],
  [655, KARIM, 'Qui regarde le tableau de bord des erreurs pendant la bascule ?', 'Who watches the error dashboard during the switch?'],
  [702, ME, 'On en reparle avant la bascule.', 'Let’s come back to it before the switch.'],
  [1490, MARIE, 'Très bien, on a notre sprint.', 'Good, that’s our sprint.'],
];

const REVIEW_SAID: Said[] = [
  [12, SOPHIE, 'L’objectif, c’est de décider comment on envoie les trajets à Brindille pour leur comptabilité.', 'The aim is to decide how we send the rides to Brindille for their accounts.'],
  [96, HUGO, 'Leur API est limitée à dix appels par seconde, elle ne tiendra pas la reprise de l’historique.', 'Their API is limited to ten calls a second, it won’t cope with the past rides.'],
  [188, ME, 'On pourrait déposer un fichier chaque nuit, et garder l’API pour les corrections.', 'We could drop a file every night, and keep the API for corrections.'],
  [275, SOPHIE, 'Ça me va. On part sur un fichier chaque nuit, et l’API plus tard.', 'Works for me. Let’s go with a nightly file, and the API later.'],
  [410, HUGO, 'Il faudra le chiffrer, la sécurité va le demander.', 'It will have to be encrypted, security will ask for it.'],
  [533, ME, 'Je peux estimer le dépôt du fichier dans la semaine.', 'I can estimate the file drop this week.'],
  [671, SOPHIE, 'Et moi, je rédige la note d’architecture.', 'And I’ll write the architecture note.'],
  [2310, SOPHIE, 'Merci à tous.', 'Thanks, all.'],
];

const HUDDLE_SAID: Said[] = [
  [4, INES, 'Je vous appelle vite fait : le déverrouillage des vélos cargo plante.', 'Quick call: unlocking the cargo bikes fails.'],
  [31, ME, 'Depuis quand ? On a livré la version 2.13 de ms-fleet la veille.', 'Since when? We shipped version 2.13 of ms-fleet the day before.'],
  [66, INES, 'Depuis la livraison, justement. Le fournisseur des cadenas répond CARGO_UNLOCK_UNSUPPORTED.', 'Since that release, exactly. The lock supplier answers CARGO_UNLOCK_UNSUPPORTED.'],
  [118, ME, 'On peut déverrouiller en deux temps en attendant, c’est déjà prévu dans leur API.', 'We can unlock in two steps for now, their API already allows it.'],
  [171, INES, 'D’accord. Je leur ouvre un ticket aujourd’hui de mon côté.', 'All right. I’ll open a ticket with them today.'],
  [214, ME, 'Je m’occupe du contournement dans ms-fleet.', 'I’ll do the workaround in ms-fleet.'],
];

const CLIENT_SAID: Said[] = [
  [10, SOPHIE, 'Chez Brindille, on ferme les comptes le cinq de chaque mois. Il nous faut les trajets avant.', 'At Brindille we close the accounts on the fifth of each month. We need the rides before that.'],
  [84, ME, 'Le premier export peut partir le deux, avec un contrôle des totaux.', 'The first export can leave on the second, with a check of the totals.'],
  [160, SOPHIE, 'Parfait. Notre direction financière voudra voir un exemple.', 'Perfect. Our finance team will want to see a sample.'],
  [225, ME, 'Je vous envoie un fichier d’exemple avec des trajets inventés.', 'I’ll send you a sample file with made-up rides.'],
];

const ONE_TO_ONE_SAID: Said[] = [
  [8, 'Eux', 'Comment ça se passe sur le projet en ce moment ?', 'How are things going on the project?'],
  [35, ME, 'Plutôt bien, la migration avance. Je voudrais parler de la suite.', 'Pretty well, the migration is moving. I’d like to talk about what comes next.'],
  [84, 'Eux', 'On en reparle à ton entretien annuel, je bloque un créneau.', 'Let’s cover that in your yearly review, I’ll book a slot.'],
];

const HEADINGS: Record<'brief' | 'decisions' | 'actions' | 'questions' | 'technical' | 'searches' | 'code', Text> = {
  brief: ['En bref', 'Summary'],
  decisions: ['Décisions', 'Decisions'],
  actions: ['Actions — qui / quoi / échéance', 'Actions — who / what / due'],
  questions: ['Questions ouvertes', 'Open questions'],
  technical: ['Points techniques', 'Technical points'],
  searches: ['Recherches faites pendant la réunion', 'Searches during the meeting'],
  code: ['Liens avec le code et les outils', 'Links to code and tools'],
};

export function demoWorld(lang: Lang, now: Date): MockWorld {
  const en = lang === 'en';
  const of = (t: Text) => (en ? t[1] : t[0]);
  const date = (d: Date) => iso(d).slice(0, 10);

  type Told = { text: Text; said?: number[] };
  type Meet = {
    id: string; title: Text; start: Date; minutes: number; app: string | null; project: number | null; said: Said[];
    names: Record<string, Text>; confidential?: boolean; tags?: Text[];
    brief?: Text[]; questions?: Text[]; technical?: Text[]; searches?: Text[]; code?: Text[];
    decisions?: Told[]; actions?: (Told & { who: string; due?: Date | null; done?: boolean; check?: Omit<ActionCheck, 'evidence' | 'checked_at'> & { evidence: Text; at: Date } })[];
    notes?: { at: number; text: Text; voice?: boolean }[];
    refs?: { kind: string; ref: string; title: Text; url: string | null }[];
    chapters?: [from: number, title: Text][];
    requests?: { id: string; at: number; intent: Request['intent']; query: Text; summary: Text; answer: Text; tools: string[] }[];
  };

  function meeting(m: Meet): MeetingStore {
    const at = (seconds: number) => iso(new Date(m.start.getTime() + seconds * 1000));
    const written = iso(after(m.start, m.minutes + 3));
    const meta: Meeting = {
      id: m.id, title: of(m.title), title_source: 'calendar', started_at: iso(m.start), ended_at: iso(after(m.start, m.minutes)),
      status: m.confidential ? 'ended' : 'done', confidential: !!m.confidential, agent_provider: m.confidential ? null : 'claude-code',
      correlation: m.confidential ? 'off' : 'on_demand', call_app: m.app, project_id: m.project,
    };
    const segments: Segment[] = m.said.map(([t0, who, fr, english, more], i) => {
      const text = of([fr, english]);
      return {
        id: nextIds.seg(), meeting_id: m.id, seq: i + 1, ts: at(t0), t0, t1: t0 + Math.max(2, Math.round(text.length / 14)),
        channel: who === ME ? 'me' : 'them', speaker: who, text, private: !!more?.private, is_echo: false,
        request_id: more?.request ?? null, original_text: null,
      };
    });
    const from = (said?: number[]): { source?: ItemSource } => {
      const picked = (said ?? []).map((i) => segments[i]);
      return picked.length ? { source: { segment_ids: picked.map((s) => s.id), t0: picked[0].t0, t1: picked[picked.length - 1].t1 } } : {};
    };
    const decisions: Decision[] = (m.decisions ?? []).map((d) => ({ id: nextIds.decision(), meeting_id: m.id, text: of(d.text), created_at: written, ...from(d.said) }));
    const actions: Action[] = (m.actions ?? []).map((a) => ({
      id: nextIds.action(), meeting_id: m.id, owner: a.who, text: of(a.text), due: a.due ? date(a.due) : null, status: a.done ? 'done' : 'open', ...from(a.said),
      ...(a.check ? { check: { status: a.check.status, evidence: of(a.check.evidence), url: a.check.url, checked_at: iso(a.check.at) } } : {}),
    }));
    const notes: Note[] = (m.notes ?? []).map((n) => ({
      id: nextIds.note(), meeting_id: m.id, ts: at(n.at), text: of(n.text), source: n.voice ? 'voice' : 'user', at_s: n.at, kind: 'text', private: false,
    }));
    const refs: ReportRef[] = (m.refs ?? []).map((r) => ({ id: nextIds.ref(), kind: r.kind, ref: r.ref, title: of(r.title), url: r.url, verified: true, note: null }));
    const requests: Request[] = (m.requests ?? []).map((r) => ({
      id: r.id, meeting_id: m.id, created_at: at(r.at), origin: 'voice', intent: r.intent, query: of(r.query), context_seconds: 120, tier: r.intent === 'note' ? 'quick' : 'search',
      status: 'done', started_at: at(r.at), finished_at: at(r.at + 43), error: null, summary: of(r.summary), answer_md: of(r.answer), tools_used: r.tools,
    }));

    const who = (label: string) => (label === ME ? of(['Moi', 'Me']) : m.names[label] ? of(m.names[label]) : label);
    const section = (name: keyof typeof HEADINGS, lines: string[]) => (lines.length ? `## ${of(HEADINGS[name])}\n${lines.join('\n')}` : '');
    const list = (texts?: Text[]) => (texts ?? []).map((x) => `- ${of(x)}`);
    const day = (d: Date) => inWords(d, { day: 'numeric', month: 'long', year: 'numeric' }, en ? 'en-GB' : 'fr-FR');
    const base = [
      `# ${of(m.title)} — ${day(m.start)}`,
      section('brief', list(m.brief)),
      section('decisions', list(m.decisions?.map((d) => d.text))),
      section('actions', (m.actions ?? []).map((a) => `- **${who(a.who)}** — ${of(a.text)} — ${a.due ? day(a.due) : '—'}`)),
      section('questions', list(m.questions)),
      section('technical', list(m.technical)),
      section('searches', list(m.searches)),
    ].filter(Boolean).join('\n\n');
    const report = (markdown: string, minutes: number, correlated: boolean, version: number) => ({
      meeting_id: m.id, markdown, generated_at: iso(after(m.start, m.minutes + minutes)), provider: 'claude-code', model: null, correlated, edited: false, version,
    });
    const reports = m.brief ? [report(base, 3, false, 1), ...(m.code ? [report(`${base}\n\n${section('code', list(m.code))}`, 8, true, 2)] : [])] : [];

    return {
      meeting: meta, segments,
      speakers: [{ label: ME, display_name: null }, ...Object.entries(m.names).map(([label, name]) => ({ label, display_name: of(name) }))],
      notes, requests, reports, refs, decisions, actions, drafts: [],
      ...(m.chapters ? { chapters: m.chapters.map(([i, title]) => ({ id: nextIds.chapter(), segment_id: segments[i].id, title: of(title) })) } : {}),
      ...(m.tags ? { tags: m.tags.map(of) } : {}),
    };
  }

  const start = dailyStart(now);
  const checked = after(start, 28);
  const team = { [MARIE]: ['Marie', 'Marie'], [KARIM]: ['Karim', 'Karim'] } satisfies Record<string, Text>;

  const daily = meeting({
    id: DAILY, title: ['Daily CYGNE', 'CYGNE daily'], start, minutes: 16, app: 'teams', project: CYGNE, said: DAILY_SAID, names: team,
    brief: [
      ['Migration de `ms-booking` vers le nouveau client HTTP terminée, en revue (APP-1234).', '`ms-booking` has moved to the new HTTP client, in review (APP-1234).'],
      ['APP-1251 est bloqué : le script de migration des stations plante en recette, à cause de timeouts vers `ms-stations`.', 'APP-1251 is stuck: the script that migrates the stations crashes in staging, because of timeouts towards `ms-stations`.'],
      ['Mise en production de `ms-booking` prévue la semaine prochaine.', '`ms-booking` goes to production next week.'],
    ],
    decisions: [
      { text: ['Le script de migration des stations avance par pages de 500, avec une reprise sur erreur.', 'The script that migrates the stations works in pages of 500, with a retry on errors.'], said: [8, 9, 10] },
    ],
    actions: [
      {
        who: ME, text: ['Ajouter la reprise sur erreur dans ms-booking', 'Add the retry on errors in ms-booking'], due: after(start, 2 * 24 * 60), said: [9, 13],
        check: { status: 'not_started', url: null, at: checked, evidence: ['Aucune modification de ms-booking ne parle encore de reprise.', 'No change in ms-booking mentions a retry yet.'] },
      },
      { who: KARIM, text: ['Mettre à jour APP-1251 avec les timeouts trouvés', 'Update APP-1251 with the timeouts found'], due: start, done: true, said: [14, 15] },
      { who: ME, text: ['Vérifier le quota de l’API des stations avec l’équipe plateforme', 'Check the quota of the station API with the platform team'], said: [16] },
    ],
    questions: [['Un délai d’attente de 2 s vers `ms-stations` suffit-il en production ?', 'Is a 2 s timeout towards `ms-stations` enough in production?']],
    technical: [
      ['Lecture des stations par pages, et reprise sur erreur.', 'Reading the stations by pages, and a retry on errors.'],
      ['Timeouts `ms-booking → ms-stations` hier soir.', '`ms-booking → ms-stations` timeouts last night.'],
    ],
    searches: [['**Erreurs sur ms-booking depuis hier soir** : 37 timeouts entre 22:04 et 22:58, tous vers `ms-stations`.', '**Errors on ms-booking since last night**: 37 timeouts between 22:04 and 22:58, all towards `ms-stations`.']],
    code: [
      ['⚠ La décision « pages de 500 » demande de modifier `StationBatchJob.java:112`, qui charge aujourd’hui **toutes** les stations en mémoire (`findAll()`).', '⚠ The decision on “pages of 500” means changing `StationBatchJob.java:112`, which loads **all** the stations in memory today (`findAll()`).'],
      ['⚠ Le délai d’attente de 2 s (`StationClient.java:48`) est plus court que ce que `ms-stations` a mis à répondre hier soir (2,7 s).', '⚠ The 2 s timeout (`StationClient.java:48`) is shorter than the time `ms-stations` took to answer last night (2.7 s).'],
      ['APP-1234 a ses 2 approbations : rien ne bloque la mise en production.', 'APP-1234 has its 2 approvals: nothing blocks the production release.'],
    ],
    refs: [
      { kind: 'code', ref: 'ms-booking/…/StationClient.java:48', title: ['Délai d’attente vers ms-stations (2 s)', 'Timeout towards ms-stations (2 s)'], url: `${CODE}/StationClient.java#L48` },
      { kind: 'code', ref: 'ms-booking/…/StationBatchJob.java:112', title: ['Chargement de toutes les stations (findAll)', 'Loads every station (findAll)'], url: `${CODE}/StationBatchJob.java#L112` },
      { kind: 'jira', ref: 'APP-1251', title: ['Le script de migration des stations échoue en recette', 'The station migration script fails in staging'], url: `${TICKETS}/APP-1251` },
      { kind: 'jira', ref: 'APP-1234', title: ['Migration de ms-booking vers le nouveau client HTTP', 'Move ms-booking to the new HTTP client'], url: `${TICKETS}/APP-1234` },
    ],
    notes: [
      { at: 798, voice: true, text: ['Vérifier le quota de l’API des stations avec l’équipe plateforme.', 'Check the quota of the station API with the platform team.'] },
      { at: 872, text: ['Prévenir le support avant la mise en production.', 'Tell support before the production release.'] },
    ],
    chapters: [
      [0, ['Tour de table', 'Round table']],
      [2, ['Blocage sur APP-1251', 'APP-1251 is stuck']],
      [8, ['Pages de 500 pour les stations', 'Pages of 500 for the stations']],
      [11, ['Timeouts trouvés et répartition', 'Timeouts found, who does what']],
      [17, ['Mise en production', 'Production release']],
    ],
    requests: [
      {
        id: 'demo-errors', at: 195, intent: 'search', query: ['les erreurs sur ms-booking depuis hier soir', 'the errors on ms-booking since last night'],
        summary: ['37 timeouts sur ms-booking hier soir (22:04–22:58), tous vers ms-stations.', '37 timeouts on ms-booking last night (22:04–22:58), all towards ms-stations.'],
        answer: [
          `**37 timeouts** sur \`ms-booking\` hier entre **22:04 et 22:58**, tous sur l’appel à \`ms-stations\` (\`GET /stations/batch\`).\n\n- Délai d’attente réglé à **2 s** dans \`StationClient.java:48\`, alors que \`ms-stations\` a mis jusqu’à 2,7 s à répondre.\n- Le plantage d’**APP-1251** a eu lieu à 22:33 : très probablement la même cause.\n\n**Sources**\n- [StationClient.java:48](${CODE}/StationClient.java#L48)\n- [APP-1251](${TICKETS}/APP-1251)`,
          `**37 timeouts** on \`ms-booking\` yesterday between **22:04 and 22:58**, all on the call to \`ms-stations\` (\`GET /stations/batch\`).\n\n- The timeout is set to **2 s** in \`StationClient.java:48\`, while \`ms-stations\` took up to 2.7 s to answer.\n- The crash of **APP-1251** happened at 22:33: very likely the same cause.\n\n**Sources**\n- [StationClient.java:48](${CODE}/StationClient.java#L48)\n- [APP-1251](${TICKETS}/APP-1251)`,
        ],
        tools: ['logs.search', 'code.grep'],
      },
      {
        id: 'demo-note', at: 798, intent: 'note', query: ['vérifier le quota de l’API des stations avec l’équipe plateforme', 'check the quota of the station API with the platform team'],
        summary: ['Note ajoutée.', 'Note added.'],
        answer: ['Ajouté à vos notes : **vérifier le quota de l’API des stations avec l’équipe plateforme**.', 'Added to your notes: **check the quota of the station API with the platform team**.'],
        tools: [],
      },
    ],
  });

  const planning = meeting({
    id: PLANNING, title: ['Préparation du sprint CYGNE', 'CYGNE sprint planning'], start: workday(now, 5, 14, 0), minutes: 26, app: 'teams', project: CYGNE, said: PLANNING_SAID, names: team,
    brief: [
      ['La mise en production de `ms-booking` est la priorité du sprint.', 'Getting `ms-booking` to production is the priority of the sprint.'],
      ['Deux chantiers avant : le nouveau client HTTP et la migration des stations.', 'Two things come first: the new HTTP client and the migration of the stations.'],
    ],
    decisions: [
      { text: ['La mise en production de ms-booking passe avant le reste du sprint.', 'The production release of ms-booking comes before the rest of the sprint.'], said: [0] },
      { text: ['Le script de migration des stations avance par pages de 1 000.', 'The script that migrates the stations works in pages of 1,000.'], said: [4, 5] },
    ],
    actions: [
      {
        who: ME, text: ['Migrer ms-booking vers le nouveau client HTTP (APP-1234)', 'Move ms-booking to the new HTTP client (APP-1234)'], due: start, said: [1],
        check: {
          status: 'done', url: `${CODE}/merge_requests/482`, at: checked,
          evidence: ['Fusionné ce matin (MR !482) : HttpStationClient.java remplace l’ancien client, que plus rien n’appelle.', 'Merged this morning (MR !482): HttpStationClient.java replaces the former client, which nothing calls any more.'],
        },
      },
      {
        who: KARIM, text: ['Écrire le script de migration des stations (APP-1251)', 'Write the script that migrates the stations (APP-1251)'], due: after(start, 3 * 24 * 60), said: [2, 4],
        check: {
          status: 'in_progress', url: null, at: checked,
          evidence: ['Branche APP-1251-stations ouverte, 6 commits, pas encore fusionnée.', 'Branch APP-1251-stations is open, 6 commits, not merged yet.'],
        },
      },
      {
        who: MARIE, text: ['Prévenir le support avant la mise en production', 'Tell support before the production release'], due: after(start, 5 * 24 * 60), said: [6],
        check: { status: 'unknown', url: null, at: checked, evidence: ['Rien à ce sujet dans les tickets ni dans le code.', 'Nothing about it in the tickets or in the code.'] },
      },
    ],
    questions: [['Qui regarde le tableau de bord des erreurs pendant la bascule ?', 'Who watches the error dashboard during the switch?']],
  });
  // What the daily says of the sprint planning's first action.
  const moved = daily.segments[1];
  planning.actions[0].said_done = {
    meeting_id: DAILY, meeting_title: daily.meeting.title, meeting_started_at: daily.meeting.started_at, quote: moved.text,
    source: { segment_ids: [moved.id], t0: moved.t0, t1: moved.t1 },
  };
  const [, thousand] = planning.decisions;
  thousand.replaced_in = DAILY;
  thousand.replaced_by = daily.decisions[0].text;

  const review = meeting({
    id: REVIEW, title: ['Export des trajets pour Brindille', 'Ride export for Brindille'], start: workday(now, 1, 14, 0), minutes: 39, app: 'zoom', project: BRINDILLE,
    said: REVIEW_SAID, names: { [SOPHIE]: ['Sophie', 'Sophie'], [HUGO]: ['Hugo', 'Hugo'] },
    brief: [
      ['L’API de Brindille (10 appels par seconde) ne tient pas la reprise de l’historique.', 'Brindille’s API (10 calls a second) can’t cope with the past rides.'],
      ['Choix d’un **fichier chiffré déposé chaque nuit**.', 'The choice is an **encrypted file dropped every night**.'],
    ],
    decisions: [{ text: ['Les trajets partent chez Brindille dans un fichier déposé chaque nuit, et non par leur API.', 'The rides go to Brindille in a file dropped every night, not through their API.'], said: [2, 3] }],
    actions: [
      { who: SOPHIE, text: ['Rédiger la note d’architecture', 'Write the architecture note'], due: after(start, 6 * 24 * 60), said: [6] },
      { who: ME, text: ['Estimer le dépôt du fichier chaque nuit', 'Estimate the nightly file drop'], due: after(start, 4 * 24 * 60), said: [5] },
    ],
    questions: [['Quel chiffrement demande l’équipe sécurité ?', 'Which encryption does the security team ask for?']],
  });

  const huddle = meeting({
    id: HUDDLE, title: ['Vélos cargo bloqués', 'Cargo bikes won’t unlock'], start: workday(now, 1, 11, 15), minutes: 5, app: 'slack', project: null,
    said: HUDDLE_SAID, names: { [INES]: ['Inès', 'Ines'] }, tags: [['incident', 'incident']],
    brief: [
      ['Le déverrouillage des vélos cargo échoue depuis la version 2.13 de `ms-fleet`.', 'Unlocking the cargo bikes has failed since version 2.13 of `ms-fleet`.'],
      ['Contournement trouvé : déverrouiller en deux temps.', 'A workaround was found: unlock in two steps.'],
    ],
    decisions: [{ text: ['Déverrouillage en deux temps, en attendant le correctif du fournisseur des cadenas.', 'Unlock in two steps until the lock supplier ships a fix.'], said: [3, 4] }],
    actions: [
      { who: ME, text: ['Ajouter le déverrouillage en deux temps dans ms-fleet', 'Add the two-step unlock in ms-fleet'], due: after(start, 24 * 60), said: [5] },
      { who: INES, text: ['Ouvrir un ticket chez le fournisseur des cadenas', 'Open a ticket with the lock supplier'], due: workday(now, 1, 18, 0), done: true, said: [4] },
    ],
  });

  const client = meeting({
    id: CLIENT, title: ['Point client Brindille', 'Brindille client call'], start: workday(now, 7, 10, 30), minutes: 22, app: 'zoom', project: BRINDILLE,
    said: CLIENT_SAID, names: { [SOPHIE]: ['Sophie', 'Sophie'] },
    brief: [
      ['Brindille ferme ses comptes le 5 de chaque mois : les trajets doivent arriver avant.', 'Brindille closes its accounts on the 5th of each month: the rides must arrive before.'],
      ['Un fichier d’exemple est attendu par leur direction financière.', 'Their finance team expects a sample file.'],
    ],
    decisions: [{ text: ['Le premier export part le 2 du mois, avec un contrôle des totaux.', 'The first export leaves on the 2nd of the month, with a check of the totals.'], said: [1, 2] }],
    actions: [{ who: ME, text: ['Envoyer un fichier d’exemple avec des trajets inventés', 'Send a sample file with made-up rides'], due: workday(now, 4, 18, 0), done: true, said: [3] }],
  });

  const oneToOne = meeting({
    id: ONE_TO_ONE, title: ['Tête-à-tête avec Thomas', 'One-to-one with Thomas'], start: workday(now, 2, 16, 30), minutes: 28, app: null, project: null,
    said: ONE_TO_ONE_SAID, names: { Eux: ['Thomas', 'Thomas'] }, confidential: true,
  });

  const decision = daily.decisions[0];
  const retry = daily.actions[0];
  const quota = daily.actions[2];
  const sample = client.actions[0];
  const memo = (id: number, m: { title: Text; body: Text; created: Date; updated: Date } & Partial<Pick<Memo, 'project_id' | 'folder_id' | 'confidential' | 'tags' | 'pinned_at'>>): Memo => ({
    id, title: of(m.title), body: of(m.body), source: 'typed', project_id: m.project_id ?? null, folder_id: m.folder_id ?? null, confidential: !!m.confidential,
    tags: m.tags ?? [], created_at: iso(m.created), updated_at: iso(m.updated), revision: 1, ...(m.pinned_at ? { pinned_at: m.pinned_at } : {}),
  });
  const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1, 18, 10);
  const memos: Memo[] = [
    memo(RETRY_NOTE, {
      title: ['Idées pour la reprise sur erreur', 'Ideas for the retry on errors'], project_id: CYGNE, folder_id: 1, created: after(start, 22), updated: after(start, 34),
      body: [
        `Suite du [Daily CYGNE](steno:meeting/${DAILY}).\n\nCe qu’on a décidé : [${decision.text}](steno:decision/${DAILY}/${decision.id})\n\n## Comment reprendre\n\n- Repartir de la dernière page confirmée, jamais du début.\n- Attendre un peu plus à chaque essai : 1 s, 2 s, puis 4 s.\n- S’arrêter après trois essais et garder la page en échec.\n\n\`\`\`java\nfor (int attempt = 1; attempt <= 3; attempt++) {\n    if (copy(page)) return;\n    sleep(Duration.ofSeconds(1L << (attempt - 1)));\n}\nfailedPages.add(page);\n\`\`\`\n\n## À faire\n\n- [ ] [${retry.text}](steno:action/${DAILY}/${retry.id})\n- [ ] [${quota.text}](steno:action/${DAILY}/${quota.id})\n- [ ] Essayer sur les stations de recette\n`,
        `Following the [CYGNE daily](steno:meeting/${DAILY}).\n\nWhat we decided: [${decision.text}](steno:decision/${DAILY}/${decision.id})\n\n## How to start again\n\n- Start from the last confirmed page, never from the beginning.\n- Wait a little longer each time: 1 s, 2 s, then 4 s.\n- Stop after three tries and keep the page that failed.\n\n\`\`\`java\nfor (int attempt = 1; attempt <= 3; attempt++) {\n    if (copy(page)) return;\n    sleep(Duration.ofSeconds(1L << (attempt - 1)));\n}\nfailedPages.add(page);\n\`\`\`\n\n## To do\n\n- [ ] [${retry.text}](steno:action/${DAILY}/${retry.id})\n- [ ] [${quota.text}](steno:action/${DAILY}/${quota.id})\n- [ ] Try it on the staging stations\n`,
      ],
    }),
    memo(2, {
      title: ['Avant la mise en production', 'Before the production release'], project_id: CYGNE, created: workday(now, 4, 9, 40), updated: workday(now, 1, 17, 20), pinned_at: iso(workday(now, 4, 9, 41)),
      body: [
        '- [x] Nouveau client HTTP en revue\n- [x] Sauvegarde de la base essayée en recette\n- [ ] Migration des stations terminée\n- [ ] Support prévenu\n- [ ] Quelqu’un devant le tableau de bord des erreurs\n\n| Étape | Durée | Retour arrière |\n|---|---|---|\n| Migration des stations | 20 min | oui |\n| Bascule du trafic | 5 min | oui |\n| Arrêt de l’ancien client | — | non |\n',
        '- [x] New HTTP client in review\n- [x] Database backup tried in staging\n- [ ] Stations migrated\n- [ ] Support told\n- [ ] Someone watching the error dashboard\n\n| Step | Takes | Can be undone |\n|---|---|---|\n| Migrating the stations | 20 min | yes |\n| Switching the traffic | 5 min | yes |\n| Turning off the former client | — | no |\n',
      ],
    }),
    memo(3, {
      title: ['Ce que Brindille attend', 'What Brindille expects'], project_id: BRINDILLE, created: workday(now, 7, 11, 5), updated: workday(now, 1, 15, 10),
      body: [
        `D’après le [point client](steno:meeting/${CLIENT}) :\n\n- les trajets avant le 5 de chaque mois ;\n- un total par ville, contrôlé avant l’envoi ;\n- [${sample.text}](steno:action/${CLIENT}/${sample.id}).\n\n> « Notre direction financière voudra voir un exemple. »\n`,
        `From the [client call](steno:meeting/${CLIENT}):\n\n- the rides before the 5th of each month;\n- one total per city, checked before sending;\n- [${sample.text}](steno:action/${CLIENT}/${sample.id}).\n\n> “Our finance team will want to see a sample.”\n`,
      ],
    }),
    memo(4, {
      title: ['Préparer mon entretien annuel', 'Getting ready for my yearly review'], confidential: true, created: workday(now, 2, 17, 5), updated: workday(now, 2, 17, 12),
      body: ['Sujets à aborder : charge de travail, formation, prochain trimestre.\n', 'Topics: workload, training, next quarter.\n'],
    }),
    memo(5, {
      title: ['Week-end à vélo', 'A weekend on the bikes'], tags: [of(['perso', 'personal'])], created: workday(now, 6, 20, 30), updated: workday(now, 3, 21, 15),
      body: [
        'Le tour du lac, 42 km, presque plat.\n\n- [x] Réserver la chambre\n- [ ] Vérifier les freins\n- [ ] Demander à Inès pour les sacoches\n',
        'Around the lake, 42 km, almost flat.\n\n- [x] Book the room\n- [ ] Check the brakes\n- [ ] Ask Ines about the panniers\n',
      ],
    }),
    memo(6, {
      title: [title('fr', yesterday), title('en', yesterday)], created: new Date(yesterday.getTime() - 9 * 60 * MINUTE), updated: yesterday,
      body: [
        `- **09:10** Relire la branche de Karim avant le déjeuner\n- **11:24** Vélos cargo : le contournement tient, voir [Vélos cargo bloqués](steno:meeting/${HUDDLE})\n- **18:10** Penser à préparer les questions pour Brindille\n`,
        `- **09:10** Read Karim’s branch before lunch\n- **11:24** Cargo bikes: the workaround holds, see [Cargo bikes won’t unlock](steno:meeting/${HUDDLE})\n- **18:10** Get the questions for Brindille ready\n`,
      ],
    }),
  ];

  const settings = defaultSettings();
  Object.assign(settings.profile, { language: lang, name: 'Camille', role: of(['Développeuse back-end', 'Back-end developer']), launch_at_login: false });
  settings.report.templates = [];

  const work = of(['Travail', 'Work']);
  const guest = (name: string) => ({ name, email: null, status: 'accepted', organizer: false, me: false });
  const next = nextStart(now);
  const days = (n: number, h: number, m: number) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + n, h, m);
  const asked = workday(now, 1, 17, 40);

  return {
    meetings: [daily, review, huddle, oneToOne, planning, client],
    projects: [
      {
        id: CYGNE, name: 'CYGNE', template: null, archived: false, created_at: iso(workday(now, 30, 9, 0)), updated_at: iso(workday(now, 5, 15, 0)),
        context: of([
          'CYGNE : la réservation de vélos (service ms-booking). Mise en production la semaine prochaine ; surveiller la migration des stations.',
          'CYGNE: bike booking (the ms-booking service). Goes to production next week; keep an eye on the migration of the stations.',
        ]),
        files: [], doc_chars: 0, doc_limit: 100_000,
        status: {
          markdown: of([
            '## Où en est le projet\n- `ms-booking` est prêt : le nouveau client HTTP est fusionné (APP-1234).\n- La migration des stations reste le point dur (APP-1251).\n\n## Points d’attention\n- Le délai d’attente vers `ms-stations` est trop court le soir.\n\n## Prochaines étapes\n- Pages de 500 et reprise sur erreur, puis mise en production.\n',
            '## Where the project stands\n- `ms-booking` is ready: the new HTTP client is merged (APP-1234).\n- Migrating the stations is still the hard part (APP-1251).\n\n## Watch out for\n- The timeout towards `ms-stations` is too short in the evening.\n\n## Next steps\n- Pages of 500 and a retry on errors, then production.\n',
          ]),
          updated_at: iso(checked), context_proposal: null, stale: false,
        },
      },
      {
        id: BRINDILLE, name: 'Brindille', template: null, archived: false, created_at: iso(workday(now, 16, 9, 0)), updated_at: null,
        context: of(['Brindille, notre client : les trajets de leurs salariés, chaque mois, pour leur comptabilité.', 'Brindille, our client: the rides of their staff, every month, for their accounts.']),
        files: [], doc_chars: 0, doc_limit: 100_000,
      },
    ],
    folders: [{ id: 1, parent_id: null, project_id: CYGNE, name: of(['Technique', 'Engineering']), position: 0, created_at: iso(workday(now, 20, 9, 0)) }],
    memos,
    dayNotes: [[6, iso(yesterday).slice(0, 10)]],
    history: [
      {
        id: 'demo-history', meeting_id: null, created_at: iso(asked), origin: 'text', intent: 'history', context_seconds: null, tier: 'search', status: 'done',
        started_at: iso(asked), finished_at: iso(after(asked, 0.3)), error: null, tools_used: ['khairan.search_meetings', 'khairan.get_report'],
        query: of(['Qu’a-t-on décidé pour l’export vers Brindille ?', 'What did we decide about the export to Brindille?']),
        summary: of(['Un fichier chiffré, déposé chaque nuit ; leur API plus tard.', 'An encrypted file, dropped every night; their API later.']),
        answer_md: of([
          'Les trajets partent dans un **fichier déposé chaque nuit** : l’API de Brindille est limitée à 10 appels par seconde.\n\n- Sophie rédige la note d’architecture.\n- Le premier export part le 2 du mois, avant la clôture de leurs comptes.',
          'The rides leave in a **file dropped every night**: Brindille’s API is limited to 10 calls a second.\n\n- Sophie writes the architecture note.\n- The first export leaves on the 2nd of the month, before they close their accounts.',
        ]),
      },
    ],
    settings,
    events: [
      { id: 'demo-team', title: of(['Point d’équipe', 'Team catch-up']), start: iso(next), end: iso(after(next, 30)), all_day: false, location: of(['Salle Phare', 'Lighthouse room']), url: null, notes: null, calendar: work, attendees: [guest('Marie'), guest('Karim')] },
      { id: 'demo-review', title: of(['Revue de sprint CYGNE', 'CYGNE sprint review']), start: iso(days(1, 15, 0)), end: iso(days(1, 16, 0)), all_day: false, location: 'Teams', url: null, notes: null, calendar: work, attendees: [guest('Marie'), guest('Karim')] },
      { id: 'demo-client', title: of(['Point client Brindille', 'Brindille client call']), start: iso(days(2, 10, 30)), end: iso(days(2, 11, 0)), all_day: false, location: null, url: null, notes: null, calendar: work, attendees: [guest('Sophie')] },
    ],
    participants: [
      [DAILY, [{ name: 'Marie', email: null, source: 'calendar' }, { name: 'Karim', email: null, source: 'calendar' }]],
      [REVIEW, [{ name: 'Sophie', email: null, source: 'calendar' }, { name: 'Hugo', email: null, source: 'calendar' }]],
    ],
    templates: [
      { id: 'standard', name: 'Standard', description: of(['Décisions, actions, questions ouvertes, points techniques.', 'Decisions, actions, open questions, technical points.']) },
      { id: 'daily', name: of(['Point d’équipe', 'Daily']), description: of(['Court : par personne, ce qui est fait, en cours, bloqué.', 'Short: for each person, what is done, under way, stuck.']) },
      { id: 'client', name: of(['Point client', 'Client call']), description: of(['Présentable au client : demandes, engagements, prochaines étapes.', 'Fit for the client: requests, commitments, next steps.']) },
    ],
  };
}

/** The title the app gives the note of a day. */
function title(lang: Lang, d: Date): string {
  const s = inWords(d, { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' }, lang === 'en' ? 'en-GB' : 'fr-FR').replace(',', '');
  return s.charAt(0).toUpperCase() + s.slice(1);
}
