import { afterEach, describe, expect, it } from 'vitest';
import { setLang } from '../../lib/i18n.svelte';
import { beginning, readAnswer, sourceWords } from '../answer';

/** Its moments, in short. */
const moments = (md: string) => readAnswer(md).sources.map((s) => `${s.at} ${s.name}`.trim());

describe('where an answer comes from', () => {
  it('takes the last line off the text, and its moments out of it', () => {
    const answer = 'TL;DR: Le verrou attend la revue de jeudi.\n\nInès le prend si rien n’a bougé.\n\nSources : [22:41] Sophie ; [1:02:58] Moi';
    expect(readAnswer(answer)).toEqual({
      text: 'Le verrou attend la revue de jeudi.\n\nInès le prend si rien n’a bougé.',
      sources: [{ at: 22 * 60 + 41, name: 'Sophie' }, { at: 3600 + 2 * 60 + 58, name: 'Moi' }],
    });
  });

  it.each([
    ['the instruction, in English', 'Sources: [22:41] Sophie; [22:58] Me'],
    ['only one', 'Source : [22:41] Sophie ; [22:58] Me'],
    ['in bold, the colon inside', '**Sources :** [22:41] Sophie ; [22:58] Me'],
    ['in bold, the colon outside', '**Sources** : [22:41] Sophie ; [22:58] Me'],
    ['in italics, all of it', '*Sources : [22:41] Sophie ; [22:58] Me*'],
    ['without brackets', 'Sources : 22:41 Sophie ; 22:58 Me'],
    ['commas between', 'Sources : [22:41] Sophie, [22:58] Me'],
    ['the name first', 'Sources : Sophie [22:41] ; Me (22:58)'],
    ['a dash or a colon before the name', 'Sources : [22:41] – Sophie ; [22:58] : Me'],
    ['as code', 'Sources : `[22:41] Sophie` ; `[22:58] Me`'],
    ['a list under it', '**Sources**\n- [22:41] Sophie\n- [22:58] Me'],
    ['a list under a heading', '## Sources\n\n* **[22:41]** Sophie\n* **[22:58]** Me'],
    ['two lines', 'Sources :\n[22:41] Sophie\n[22:58] Me'],
    ['a full stop at the end', 'Sources : [22:41] Sophie ; [22:58] Me.'],
  ])('reads them however they are written: %s', (_, line) => {
    expect(readAnswer(`Jeudi.\n\n${line}\n`).text).toBe('Jeudi.');
    expect(moments(`Jeudi.\n\n${line}\n`)).toEqual(['1361 Sophie', '1378 Me']);
  });

  it('reads the line even without a blank one before it', () => {
    expect(readAnswer('TL;DR: Jeudi.\nSources : [02:05] Karim')).toEqual({ text: 'Jeudi.', sources: [{ at: 125, name: 'Karim' }] });
  });

  it('gives no name to whoever could not be told apart', () => {
    // A phone writes everyone in the room under one name, until the voices are told apart.
    expect(moments('Oui.\n\nSources : [00:12] Salle ; [00:40] Room ; [01:00]')).toEqual(['12', '40', '60']);
  });

  it('keeps a name of several words, and one with a comma in it', () => {
    expect(moments('Oui.\n\nSources : [00:12] Intervenant 1 ; [00:40] Karim, atelier vélo ; [01:00] Zoé')).toEqual(['12 Intervenant 1', '40 Karim, atelier vélo', '60 Zoé']);
  });

  it('says a moment once, and few of them', () => {
    expect(moments('Oui.\n\nSources : [00:12] Zoé ; [00:12] Zoé ; [00:13] Zoé')).toEqual(['12 Zoé', '13 Zoé']);
    const many = Array.from({ length: 30 }, (_, i) => `[01:${String(i).padStart(2, '0')}] Zoé`).join(' ; ');
    expect(moments(`Oui.\n\nSources : ${many}`)).toHaveLength(6);
  });

  it('leaves in the text what is no moment of the meeting', () => {
    const answer = readAnswer('Le ticket est en revue.\n\nSources : [22:41] Sophie ; [NOVA-12](https://jira.example.com/browse/NOVA-12) ; `SlotLock.kt:42`');
    expect(answer.sources).toEqual([{ at: 1361, name: 'Sophie' }]);
    expect(answer.text).toBe('Le ticket est en revue.\n\nSources : [NOVA-12](https://jira.example.com/browse/NOVA-12) ; `SlotLock.kt:42`');
  });

  it.each([
    ['no such line', 'Jeudi à 14:05, selon Sophie.'],
    ['nothing but other sources', 'En revue.\n\nSources : NOVA-12 ; la page « Verrous »'],
    ['a sentence that begins with the word', 'Jeudi.\n\nSources de données : [22:41] le journal'],
    ['a title over a text', '## Sources\n\nLe ticket, puis [22:41] ce que dit Sophie.'],
    ['a line of code', 'Voici :\n\n```\nSources : [22:41] Sophie\n```'],
    ['a moment that cannot be', 'Jeudi.\n\nSources : [22:71] Sophie'],
  ])('leaves an answer as it is: %s', (_, answer) => {
    expect(readAnswer(answer)).toEqual({ text: answer, sources: [] });
  });

  it('reads what the AI adds after it', () => {
    expect(readAnswer('Jeudi.\n\nSources : [22:41] Sophie\n\nJe peux approfondir après la réunion.')).toEqual({
      text: 'Jeudi.\n\n\nJe peux approfondir après la réunion.',
      sources: [{ at: 1361, name: 'Sophie' }],
    });
    // A list that follows is not one of sources.
    expect(readAnswer('Jeudi.\n\nSources : [22:41] Sophie\n\n- Inès relit').text).toBe('Jeudi.\n\n\n- Inès relit');
  });

  it('reads one under each part of the answer', () => {
    expect(readAnswer('## Code\nPrêt.\nSources : [00:12] Zoé\n\n## Revue\nJeudi.\nSources : [00:40] Karim')).toEqual({
      text: '## Code\nPrêt.\n\n## Revue\nJeudi.',
      sources: [{ at: 12, name: 'Zoé' }, { at: 40, name: 'Karim' }],
    });
  });

  it('takes away the line drawn above it', () => {
    expect(readAnswer('Jeudi.\n\n---\n\nSources : [22:41] Sophie').text).toBe('Jeudi.');
  });

  it('keeps the other sources of a list as they are', () => {
    expect(readAnswer('En revue.\n\n**Sources**\n- [22:41] Sophie\n- `SlotLock.kt:42`')).toEqual({
      text: 'En revue.\n\n**Sources**\n- `SlotLock.kt:42`',
      sources: [{ at: 1361, name: 'Sophie' }],
    });
  });

  it('never leaves nothing to read', () => {
    expect(readAnswer('Sources : [22:41] Sophie')).toEqual({ text: 'Sources : [22:41] Sophie', sources: [] });
    expect(readAnswer('')).toEqual({ text: '', sources: [] });
    expect(readAnswer('TL;DR:')).toEqual({ text: '', sources: [] });
  });
});

describe('a moment, as it is written', () => {
  afterEach(() => setLang('fr'));
  it('is its time and who spoke, in the language of the interface', () => {
    const words = () => readAnswer('Oui.\n\nSources : [22:41] Sophie ; [1:02:05] Intervenant 2 ; [00:07] Moi ; [00:09] Salle').sources.map(sourceWords);
    expect(words()).toEqual(['22:41 Sophie', '1:02:05 Intervenant 2', '00:07 Moi', '00:09']);
    setLang('en');
    expect(words()).toEqual(['22:41 Sophie', '1:02:05 Speaker 2', '00:07 Me', '00:09']);
  });
});

describe('the beginning of a long answer', () => {
  const long = 'Une phrase qui compte. '.repeat(20).trim();
  it('is all of a short one', () => {
    expect(beginning('Jeudi.\n\n- Inès\n- Karim')).toEqual({ start: 'Jeudi.\n\n- Inès\n- Karim', more: false });
  });
  it('is the first paragraph of a long one', () => {
    expect(beginning(`Jeudi, après la revue.\n\n${long}`)).toEqual({ start: 'Jeudi, après la revue.', more: true });
  });
  it('is all of one that has a single paragraph', () => {
    expect(beginning(long)).toEqual({ start: long, more: false });
  });
  it('never stops at a title, nor in the middle of a list or of code', () => {
    expect(beginning(`## Code\n\nLe verrou est dans \`SlotLock.kt\`.\n\n${long}`).start).toBe('## Code\n\nLe verrou est dans `SlotLock.kt`.');
    expect(beginning(`- un\n\n- deux\n\n${long}`).start).toBe('- un\n\n- deux');
    expect(beginning(`\`\`\`\nun\n\ndeux\n\`\`\`\n\n${long}`).start).toBe('```\nun\n\ndeux\n```');
  });
});
