// An invented meeting (#1317): three neighbours prepare the open day of their shared garden. Every
// sentence, decision and action is in both languages, side by side; a decision or an action names
// the sentences it comes from by their rank (from 1).
import type { MeetingDetail, Segment } from '../types';
import { unbreakable } from '../unbreakable';
import { EXAMPLE_ID } from './id';

type Lang = 'fr' | 'en';
type Text = [fr: string, en: string];
type Who = 'Moi' | 'Eux-1' | 'Eux-2';
const ME: Who = 'Moi';
const INES: Who = 'Eux-1';
const MARC: Who = 'Eux-2';
const NAMES: Partial<Record<Who, Text>> = { 'Eux-1': ['Inès', 'Ines'], 'Eux-2': ['Marc', 'Mark'] };

const TITLE: Text = ['Jardin partagé : préparer la journée portes ouvertes', 'Shared garden: getting the open day ready'];

const SAID: [Who, ...Text][] = [
  [ME, 'Bon, on est tous les trois, on peut commencer.', 'Right, all three of us are here, we can start.'],
  [ME, 'Le but ce soir, c’est de préparer la journée portes ouvertes du jardin, dans trois semaines.', 'The aim tonight is to get the garden’s open day ready, three weeks from now.'],
  [INES, 'Oui. L’an dernier on s’y était pris la veille, j’aimerais éviter.', 'Yes. Last year we left it to the day before, I’d rather not do that again.'],
  [MARC, 'Surtout que la moitié des voisins ne sait même pas qu’ils peuvent entrer.', 'Especially as half the neighbours don’t even know they’re allowed in.'],
  [ME, 'Première question : à quelle heure on ouvre ?', 'First question: what time do we open?'],
  [MARC, 'Le matin, beaucoup font leurs courses. Moi je dirais l’après-midi.', 'In the morning a lot of people are out shopping. I’d say the afternoon.'],
  [INES, 'De quatorze heures à dix-huit heures, ça laisse le temps aux familles de passer après la sieste.', 'From two to six gives families time to drop by after the little ones’ nap.'],
  [ME, 'Quatre heures, c’est tenable à trois. Ça vous va ?', 'Four hours is manageable for three of us. Does that work for you?'],
  [MARC, 'Ça me va très bien.', 'That works for me.'],
  [INES, 'Pareil. On dit quatorze heures, dix-huit heures.', 'Same here. Let’s say two to six.'],
  [ME, 'Ensuite, qu’est-ce qu’on propose aux gens quand ils arrivent ?', 'Next, what do we offer people when they arrive?'],
  [INES, 'Les enfants adorent semer. On pourrait installer une table avec des pots et des graines.', 'Children love sowing. We could set up a table with pots and seeds.'],
  [MARC, 'Et une visite des parcelles, toutes les heures, pour expliquer ce qui pousse.', 'And a tour of the beds every hour, to explain what’s growing.'],
  [ME, 'J’ajouterais un coin goûter. Une tisane avec la menthe et la verveine du jardin, c’est simple.', 'I’d add a snack corner. Herbal tea with the garden’s mint and verbena, nothing complicated.'],
  [INES, 'Ça fait trois stands. Au-delà, on ne pourra pas suivre.', 'That makes three stands. Any more and we won’t keep up.'],
  [MARC, 'D’accord pour trois : les semis, la visite et la tisane.', 'Three it is: sowing, the tour and the tea.'],
  [ME, 'Parfait, on garde ces trois-là.', 'Great, we’ll keep those three.'],
  [ME, 'Est-ce qu’on fait payer quelque chose ?', 'Do we charge for anything?'],
  [MARC, 'Non, sinon les gens restent devant le portail.', 'No, or people will stay outside the gate.'],
  [INES, 'On peut poser un bocal pour ceux qui veulent donner, pour racheter des outils.', 'We could put out a jar for anyone who wants to give, to replace some tools.'],
  [MARC, 'Il nous faut au moins un arrosoir et deux sécateurs.', 'We need a watering can and two pairs of pruning shears at least.'],
  [ME, 'Alors entrée libre, avec un bocal pour les outils. C’est décidé.', 'So free entry, with a jar for the tools. That’s settled.'],
  [ME, 'Maintenant, comment on le fait savoir ?', 'Now, how do we let people know?'],
  [INES, 'Une affiche dans les halls des immeubles, c’est ce qui marche le mieux ici.', 'A poster in the building entrances is what works best around here.'],
  [ME, 'Je m’en occupe. Je dessine l’affiche et je la colle dans les halls d’ici quatre jours.', 'I’ll take that. I’ll draw the poster and put it up in the entrances within four days.'],
  [MARC, 'Mets bien l’adresse du portail, celui de derrière, sinon ils vont tourner en rond.', 'Be sure to give the back gate as the way in, or they’ll walk round in circles.'],
  [ME, 'Bonne idée, je dessinerai un petit plan en bas.', 'Good idea, I’ll draw a little map at the bottom.'],
  [MARC, 'Et pour s’asseoir ? Le banc du fond est à moitié cassé.', 'And where will people sit? The bench at the back is half broken.'],
  [INES, 'La mairie prête des tables et des bancs. Il faut juste le demander assez tôt.', 'The town hall lends tables and benches. We just have to ask early enough.'],
  [ME, 'Tu peux t’en charger ?', 'Can you look after that?'],
  [INES, 'Oui, je demande deux tables et quatre bancs à la mairie, après-demain au plus tard.', 'Yes, I’ll ask the town hall for two tables and four benches, the day after tomorrow at the latest.'],
  [MARC, 'Moi, ce qui me gêne, c’est que personne ne sait ce qui pousse où.', 'What bothers me is that nobody can tell what’s growing where.'],
  [ME, 'C’est vrai que sans toi je confonds encore le persil et la coriandre.', 'True, without you I still mix up parsley and coriander.'],
  [MARC, 'Je vais préparer des étiquettes pour toutes les parcelles. J’ai des chutes de bois à la cave.', 'I’ll make labels for all the beds. I have some wood offcuts in the cellar.'],
  [INES, 'Avec le nom en gros, pour qu’on lise sans se baisser.', 'With the names in big letters, so people can read them without bending down.'],
  [MARC, 'Promis. Elles seront plantées la semaine avant la journée.', 'Promise. They’ll be in the ground the week before the day.'],
  [ME, 'Pour la table des semis, il faut du matériel.', 'For the sowing table we need supplies.'],
  [INES, 'Je récupère des pots de yaourt et des sachets de graines, dans les dix jours.', 'I’ll collect yoghurt pots and seed packets over the next ten days.'],
  [MARC, 'J’ai un sac de terreau qui ne me sert pas, je l’apporterai.', 'I have a bag of compost I’m not using, I’ll bring it.'],
  [ME, 'Super. Et s’il pleut ?', 'Brilliant. And if it rains?'],
  [INES, 'Je n’y avais pas pensé. On n’a aucun abri.', 'I hadn’t thought of that. We have no shelter at all.'],
  [MARC, 'On pourrait tendre une bâche entre la cabane et le grillage, mais je ne sais pas si ça tient.', 'We could stretch a tarp between the shed and the fence, but I’m not sure it would hold.'],
  [ME, 'On ne tranche pas ce soir. On en reparle quand on verra la météo.', 'We won’t decide that tonight. We’ll come back to it when we see the forecast.'],
  [INES, 'Dernier point : qui a la clé du portail ce jour-là ?', 'Last thing: who has the gate key that day?'],
  [MARC, 'La mienne ferme mal. Il faudrait en refaire une, je ne sais pas qui peut s’en charger.', 'Mine doesn’t lock properly. We’d need a new one cut, and I don’t know who can do it.'],
  [ME, 'Gardons la question ouverte, je regarderai dans mes affaires si j’en ai une.', 'Let’s leave that open, I’ll check whether I have one somewhere.'],
  [INES, 'Je crois qu’on a fait le tour.', 'I think that’s everything.'],
  [ME, 'Merci à vous deux. On se revoit la semaine prochaine pour faire le point.', 'Thank you both. Let’s meet again next week to see where we are.'],
  [MARC, 'À la semaine prochaine.', 'See you next week.'],
];

const DECISIONS: { text: Text; said: number[] }[] = [
  { text: ['La journée portes ouvertes aura lieu de 14 h à 18 h.', 'The open day will run from 2 pm to 6 pm.'], said: [7, 10] },
  { text: ['Trois stands : les semis, la visite des parcelles et la tisane.', 'Three stands: sowing, a tour of the beds and herbal tea.'], said: [16, 17] },
  { text: ['Entrée libre, avec un bocal de dons pour racheter des outils.', 'Free entry, with a donation jar to replace tools.'], said: [20, 22] },
];

/** `days`: due that many days after the meeting. */
const ACTIONS: { who: Who; text: Text; days: number; said: number[] }[] = [
  { who: ME, text: ['Dessiner l’affiche, avec un plan, et la coller dans les halls', 'Draw the poster, with a map, and put it up in the building entrances'], days: 4, said: [25, 27] },
  { who: INES, text: ['Demander à la mairie deux tables et quatre bancs', 'Ask the town hall for two tables and four benches'], days: 2, said: [31] },
  { who: MARC, text: ['Préparer les étiquettes des parcelles', 'Make the labels for the beds'], days: 14, said: [34, 36] },
  { who: INES, text: ['Récupérer des pots et des sachets de graines', 'Collect pots and seed packets'], days: 10, said: [38] },
];

const BRIEF: Text = [
  'Inès, Marc et vous avez préparé la journée portes ouvertes du jardin, dans trois semaines : ouverture l’après-midi, trois stands, entrée libre. Chacun repart avec une tâche ; l’abri en cas de pluie et la clé du portail restent à régler.',
  'Ines, Mark and you prepared the garden’s open day, three weeks from now: open in the afternoon, three stands, free entry. Everyone leaves with a task; shelter in case of rain and the gate key are still to be sorted out.',
];
const OPEN_QUESTIONS: Text[] = [
  ['Où s’abriter s’il pleut : une bâche entre la cabane et le grillage tiendrait-elle ?', 'Where to shelter if it rains: would a tarp between the shed and the fence hold?'],
  ['Qui aura une clé du portail qui ferme bien ?', 'Who will have a gate key that locks properly?'],
];
const HEADINGS: Record<'brief' | 'decisions' | 'actions' | 'questions', Text> = {
  brief: ['En bref', 'In brief'],
  decisions: ['Décisions', 'Decisions'],
  actions: ['Actions', 'Actions'],
  questions: ['Questions ouvertes', 'Open questions'],
};

/** The user's notes, each dated at the start of the sentence of that rank: its time opens there. */
const NOTES: { at: number; text: Text }[] = [
  { at: 10, text: ['Ouverture 14 h – 18 h', 'Open 2 – 6 pm'] },
  { at: 17, text: ['3 stands : semis, visite, tisane', '3 stands: sowing, tour, tea'] },
  { at: 27, text: ['Moi : affiche + plan du portail de derrière', 'Me: poster + map to the back gate'] },
  { at: 46, text: ['À revoir : la pluie, la clé', 'Still open: rain, key'] },
];

const SECONDS_PER_SENTENCE = 13;

export function exampleMeeting(lang: Lang, now: Date): { detail: MeetingDetail; segments: Segment[] } {
  const of = (text: Text) => (lang === 'en' ? text[1] : unbreakable(text[0]));
  // Yesterday evening: never in the future, never old.
  const start = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1, 18, 30);
  const at = (seconds: number) => new Date(start.getTime() + seconds * 1000).toISOString();
  const day = (after: number) => {
    const d = new Date(start.getFullYear(), start.getMonth(), start.getDate() + after);
    return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  };
  const t0 = (rank: number) => (rank - 1) * SECONDS_PER_SENTENCE;
  const end = at(SAID.length * SECONDS_PER_SENTENCE);

  const segments: Segment[] = SAID.map(([speaker, ...text], i) => ({
    id: -(i + 1),
    meeting_id: EXAMPLE_ID,
    seq: i + 1,
    ts: at(t0(i + 1)),
    t0: t0(i + 1),
    t1: t0(i + 2) - 1,
    channel: speaker === ME ? 'me' : 'them',
    speaker,
    text: of(text),
    private: false,
    is_echo: false,
    request_id: null,
    original_text: null,
  }));
  const source = (said: number[]) => ({
    segment_ids: said.map((rank) => -rank),
    t0: t0(said[0]),
    t1: t0(said[said.length - 1] + 1) - 1,
  });

  const list = (items: string[]) => items.map((item) => `- ${item}`).join('\n');
  const section = (heading: Text, body: string) => `## ${of(heading)}\n\n${body}`;
  const markdown = [
    section(HEADINGS.brief, of(BRIEF)),
    section(HEADINGS.decisions, list(DECISIONS.map((d) => of(d.text)))),
    section(HEADINGS.actions, list(ACTIONS.map((a) => of(a.text)))),
    section(HEADINGS.questions, list(OPEN_QUESTIONS.map(of))),
  ].join('\n\n');

  const detail: MeetingDetail = {
    meeting: {
      id: EXAMPLE_ID,
      title: of(TITLE),
      title_source: 'user',
      started_at: at(0),
      ended_at: end,
      status: 'done',
      confidential: false,
      agent_provider: null,
      correlation: null,
      call_app: null,
    },
    speakers: [ME, INES, MARC].map((label) => ({ label, display_name: NAMES[label] ? of(NAMES[label]) : null })),
    notes: NOTES.map((n, i) => ({
      id: -(i + 1),
      meeting_id: EXAMPLE_ID,
      ts: at(t0(n.at)),
      text: of(n.text),
      source: 'user',
      at_s: t0(n.at),
      kind: 'text',
      private: false,
    })),
    requests: [],
    report: { meeting_id: EXAMPLE_ID, markdown, generated_at: end, provider: null, model: null, correlated: false, version: 1, edited: false },
    report_versions: [{ version: 1, generated_at: end, correlated: false, edited: false }],
    refs: [],
    decisions: DECISIONS.map((d, i) => ({ id: -(i + 1), meeting_id: EXAMPLE_ID, text: of(d.text), created_at: end, source: source(d.said) })),
    actions: ACTIONS.map((a, i) => ({ id: -(i + 1), meeting_id: EXAMPLE_ID, owner: a.who, text: of(a.text), due: day(a.days), status: 'open', source: source(a.said) })),
    drafts: [],
  };
  return { detail, segments };
}
