<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api, onEvent, onResync } from '../../lib/api';
  import { prefs } from '../../lib/prefs.svelte';
  import type { Chapter, MeetingDetail, MeetingVoice, RecordedHere, RememberedVoice, Segment } from '../../lib/types';
  import { personKey } from '../../lib/voiceNames';
  import { offset, shortDate, time, timeS } from '../../lib/format';
  import { insertChrono } from '../../lib/group';
  import { setQuery } from '../../lib/router.svelte';
  import { copyText, refocusList, scrollBehavior, slug, toast, toastError } from '../../lib/ui.svelte';
  import { printDocument, saveExport, transcriptHtml, type ExportFormat } from '../../lib/exporting';
  import { Translation, transcriptReading } from '../../lib/translation.svelte';
  import { languageName } from '../../lib/languages';
  import TranslateMenu from './TranslateMenu.svelte';
  import TranslationBar from './TranslationBar.svelte';
  import { stenoShareItem } from '../../lib/stenoFiles.svelte';
  import Menu, { type MenuItem } from '../../lib/components/Menu.svelte';
  import { initial, speakerColor, speakerName } from '../../lib/components/speakers';
  import { segmentAt } from '../../lib/segmentAt';
  import Icon from '../../lib/components/Icon.svelte';
  import { isReadOnly } from '../../lib/readOnly';
  import { t, tIn, tn } from '../../lib/i18n.svelte';
  import { SegmentDeletes } from '../../lib/segmentDeletes.svelte';
  import { transcriptLang } from '../../lib/contentLang.svelte';
  import { canPlay, hasNoAudio, playFrom } from '../../lib/audioPlayer.svelte';
  import { MAX_EXTRACT_TITLE, extractLabel } from '../../lib/extracts';
  import { vocabularyCandidate } from '../../lib/segmentEdits';
  import AwaitedText from './AwaitedText.svelte';
  import SpeakingTime from './SpeakingTime.svelte';

  // `focusId`: the sentence to open at (`?segment=<id>`, a Search result).
  // `at`: a note's time (`?at=<RFC 3339>`), used when there is no `focusId`: the first sentence said
  // at or after it, or the top when there is none.
  // `sourceIds`: the sentences a decision or an action comes from (`?sources=3,4`, from the Summary
  // tab), highlighted while the address names them.
  // `awaited`: the text of the meeting is still to be written from its recording. `alone`: the summary, which says so too, is
  // out of reach.
  let { detail, awaited = null, alone = false, focusId, sourceIds, at, reload = async () => {} }: { detail: MeetingDetail; awaited?: RecordedHere | null; alone?: boolean; focusId?: string; sourceIds?: string; at?: string; reload?: () => Promise<void> } = $props();
  const sources = $derived(new Set((sourceIds ?? '').split(',').map((x) => x.trim()).filter(Boolean)));
  const m = $derived(detail.meeting);
  const readOnly = isReadOnly();
  // The id string, not `m.id`: the page replaces `detail` on every reload, and an effect reading
  // `m.id` would refetch the whole transcript each time.
  const meetingId = $derived(detail.meeting.id);

  // A translation of the transcript, when the user picked one (#1028): read only, over the sentences.
  const translation = new Translation(() => detail, transcriptReading);
  const translated = $derived(translation.shown);
  const texts = $derived(translation.text);
  // Opened at a sentence, a decision's sources or a note's time: the original.
  $effect(() => {
    void focusId;
    void sourceIds;
    void at;
    untrack(() => translation.show(null));
  });
  /** A translation says which sentences it covers: the page reads them again once some changed. */
  const changed = () => {
    if (detail.transcript_translations?.list.length) void reload();
  };

  // Raw (no deep proxy): thousands of sentences in a long meeting. Changed by reassigning it.
  let segments = $state.raw<Segment[]>([]);
  let showPrivate = $state(false);
  let loaded = $state(false);
  let editing = $state<{ label: string; key: string } | null>(null);
  let editValue = $state('');

  // Remembered voices (#1029): only with the switch on. The box is never ticked beforehand.
  let remember = $state(false);
  let voiceOn = $state(false);
  let voices = $state.raw<MeetingVoice[]>([]);
  let remembered = $state.raw<RememberedVoice[]>([]);
  let voiceSeq = 0;
  async function loadVoices() {
    const mine = ++voiceSeq;
    const on = prefs.rememberVoices && !readOnly;
    try {
      const [rows, people] = on ? await Promise.all([api.meetingVoices(meetingId), api.listRememberedVoices()]) : [[], []];
      if (mine !== voiceSeq) return;
      voiceOn = on;
      voices = rows ?? [];
      remembered = people ?? [];
    } catch (e) {
      // An extra of the transcript: without it, naming works as before.
      console.warn('voices not read', e);
    }
  }
  $effect(() => {
    void meetingId;
    void detail.meeting.confidential;
    void prefs.rememberVoices;
    untrack(() => void loadVoices());
  });

  /** What the name being typed for `label` allows: the box, the line, or neither. */
  function voiceChoice(label: string): 'box' | 'remembered' | null {
    if (!voiceOn || label === 'Moi') return null;
    const key = personKey(editValue);
    // A summary's proposal (« Léa ? ») confirms nothing.
    if (editValue.trim().endsWith('?') || (key && [personKey(prefs.ownName), 'moi', 'me'].includes(key))) return null;
    if (key && remembered.some((p) => personKey(p.name) === key)) return 'remembered';
    return voices.some((v) => v.label === label && v.can_remember) ? 'box' : null;
  }
  const proposalFor = (label: string) => voices.find((v) => v.label === label)?.proposed_name ?? null;

  // Each request is numbered: a reply that comes back after a newer request (the switch was turned
  // while the first list was still on its way) is dropped, or the older list would replace the new one.
  let loadSeq = 0;
  async function load() {
    const mine = ++loadSeq;
    try {
      const list = await api.getTranscript(meetingId, showPrivate);
      if (mine !== loadSeq) return;
      segments = list;
      loaded = true;
    } catch (e) {
      if (mine === loadSeq) toastError(e);
    }
  }

  // The status too: once the meeting ends, the speakers told apart (`Eux-1`, `Eux-2`…) are only
  // in a fresh copy of the transcript.
  const status = $derived(detail.meeting.status);
  $effect(() => {
    void showPrivate;
    void status;
    load();
  });

  $effect(() => {
    void meetingId;
    untrack(() => void loadOutline());
  });

  // Chapters (issue #1030), written by the summary: a table of contents above the transcript and
  // a heading at each chapter. The extracts and the suggested ones are in the document
  // (`ExtractsSection`), which the panel's « Choisir un passage » feeds through the core's event.
  let chapters = $state.raw<Chapter[]>([]);
  let outlineSeq = 0;
  // Read once before opening at a sentence: the table of contents above it would push it away.
  let outlineLoaded = $state(false);
  async function loadOutline() {
    const mine = ++outlineSeq;
    try {
      const c = await api.listChapters(meetingId);
      if (mine !== outlineSeq) return;
      chapters = c ?? [];
    } catch (e) {
      if (mine === outlineSeq) toastError(e);
    } finally {
      if (mine === outlineSeq) outlineLoaded = true;
    }
  }
  const chapterAt = $derived(new Map(chapters.map((c) => [c.segment_id, c])));
  // Only the chapters whose sentence is shown (a deleted one has none).
  const shownChapters = $derived(chapters.filter((c) => visible.some((s) => s.id === c.segment_id)));

  /** Jumps to a chapter, and plays from there when the meeting's audio is kept. */
  function openChapter(c: Chapter) {
    void reveal(c.segment_id);
    if (c.t0 != null && canPlay(meetingId, c.t0, false, c.segment_id)) playFrom(c.t0);
  }

  // "Choose a passage": each sentence gets a checkbox (never an aside's: it can never be in an
  // extract); Shift+click ticks every sentence since the last one ticked. Escape leaves the mode.
  let selecting = $state(false);
  let picked = $state<number[]>([]);
  let anchor = $state<number | null>(null);
  let extractTitle = $state('');
  let saving = $state(false);
  let selectButton: HTMLButtonElement | undefined = $state();
  const selectable = (s: Segment) => !s.private && !s.is_echo;
  const pickedCount = $derived(picked.filter((id) => visible.some((s) => s.id === id && selectable(s))).length);

  async function startSelecting() {
    selecting = true;
    picked = [];
    anchor = null;
    extractTitle = '';
    await tick();
    list?.querySelector<HTMLInputElement>('input[data-pick]')?.focus();
  }
  async function stopSelecting() {
    selecting = false;
    picked = [];
    anchor = null;
    await tick();
    selectButton?.focus();
  }
  function togglePick(index: number, shift: boolean) {
    const s = visible[index];
    if (!s || !selectable(s)) return;
    const on = !picked.includes(s.id);
    let ids = [s.id];
    if (shift && anchor !== null) {
      const [a, b] = anchor < index ? [anchor, index] : [index, anchor];
      ids = visible.slice(a, b + 1).filter(selectable).map((x) => x.id);
    }
    picked = on ? [...new Set([...picked, ...ids])] : picked.filter((id) => !ids.includes(id));
    anchor = index;
  }
  async function saveExtract() {
    const ids = picked.filter((id) => visible.some((s) => s.id === id && selectable(s)));
    if (!ids.length || saving) return;
    saving = true;
    try {
      const e = await api.createExtract(m.id, { segmentIds: ids }, extractTitle);
      toast(t('Extrait enregistré : {name}', { name: extractLabel(e) }));
      await stopSelecting();
    } catch (err) {
      toastError(err);
    } finally {
      saving = false;
    }
  }
  function selectionKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && selecting) {
      e.preventDefault();
      e.stopPropagation();
      void stopSelecting();
    }
  }

  onMount(() => {
    const uns = [
      // A summary written again (its chapters), or voices told apart.
      onEvent('steno://meetings', () => {
        void loadOutline();
        void loadVoices();
      }),
      onEvent('steno://segment', (s) => {
        if (s.meeting_id !== m.id || (s.private && !showPrivate)) return;
        const i = segments.findIndex((x) => x.id === s.id);
        const next = segments.slice();
        if (i >= 0) next[i] = s;
        else insertChrono(next, s);
        segments = next;
        changed();
      }),
      onEvent('steno://segment_deleted', ({ meeting_id, id }) => {
        if (meeting_id !== m.id) return;
        segments = segments.filter((x) => x.id !== id);
        changed();
      }),
      // Some were corrected, hidden, deleted or added on another of the user's devices.
      onEvent('steno://transcript', ({ meeting_id }) => {
        if (meeting_id !== m.id) return;
        void load();
        void loadVoices();
        changed();
      }),
      // Sentences sent while the event stream was down were missed.
      onResync(() => {
        void load();
        void loadOutline();
      }),
    ];
    return () => {
      uns.forEach((u) => u());
      deletes.flush();
    };
  });

  // A click on a sentence plays the kept audio from it, unless text is being selected or a button inside was used.
  function playSentence(e: MouseEvent, s: Segment) {
    if (!canPlay(meetingId, s.t0, s.private, s.id) || s.t0 == null) return;
    if ((e.target as HTMLElement).closest('button') || window.getSelection()?.toString()) return;
    playFrom(s.t0);
  }

  const baseName = $derived(`${m.started_at.slice(0, 10)}-${slug(m.title ?? m.id)}-transcription`);
  async function save(format: ExportFormat) {
    const language = translated ?? undefined;
    try {
      const where = await saveExport(m.id, format, [baseName, language].filter(Boolean).join('-'), language);
      if (where) toast(t('Enregistré : {file}', { file: where.split(/[\\/]/).pop() ?? '' }));
    } catch (e) {
      toastError(e);
    }
  }
  async function copyTranscript() {
    try {
      if (await copyText(await api.exportMeeting(m.id, 'txt', translated ?? undefined))) toast(t('Transcription copiée.'));
    } catch (e) {
      toastError(e);
    }
  }
  /** Prints the transcript (the system window offers to save it as a PDF), with its chapters. */
  async function printTranscript() {
    try {
      // The labels follow the language of the file: French for French, English for the others.
      const lang = translated ? (translated === 'fr' ? 'fr' : 'en') : null;
      const tr: typeof t = lang ? (fr, vars) => tIn(lang, fr, vars) : t;
      const said = translated ? kept.map((s) => ({ ...s, text: texts.get(s.id) ?? s.text })) : kept;
      const date = tr('{date} à {time}', { date: shortDate(m.started_at, lang ?? undefined), time: time(m.started_at, lang ?? undefined) });
      const html = transcriptHtml(m.title ?? tr('Réunion'), date, said, chapters, (label) => speakerName(label, detail.speakers, tr), {
        chapters: tr('Chapitres'),
        transcript: tr('Transcription'),
      });
      await printDocument(html);
    } catch (e) {
      toastError(e);
    }
  }
  /** Removes a sentence that was never said (transcription error), with a few seconds to undo. */
  const deletes = new SegmentDeletes();
  let privateSwitch: HTMLInputElement | undefined = $state();
  function removeSegment(id: number, index: number) {
    deletes.remove(id);
    // The focused button went with its sentence: focus the next sentence's, else the toolbar switch.
    void refocusList(list, '[data-remove]', index, privateSwitch);
  }

  // Correcting a sentence by hand (issue #1025): never while the meeting is being listened to.
  let fixing = $state<number | null>(null);
  let fixValue = $state('');
  let fixSaving = $state(false);
  const canFix = $derived(!readOnly && m.status !== 'live');

  async function startFix(s: Segment) {
    fixing = s.id;
    fixValue = s.text;
    await tick();
    const field = list?.querySelector<HTMLTextAreaElement>(`[data-fix-input="${s.id}"]`);
    field?.focus();
    field?.select();
  }

  async function endFix(id: number) {
    fixing = null;
    await tick();
    list?.querySelector<HTMLButtonElement>(`[data-fix="${id}"]`)?.focus();
  }

  /** Replaces the sentence in the list at once (the `steno://segment` event does the same). */
  function replaced(next: Segment) {
    segments = segments.map((x) => (x.id === next.id ? next : x));
  }

  async function saveFix() {
    if (fixing === null || fixSaving) return;
    const id = fixing;
    const before = segments.find((x) => x.id === id);
    if (!before) return;
    const text = fixValue.trim();
    if (text === before.text) return void endFix(id);
    if (!text) {
      toastError(t('La phrase est vide : supprimez-la plutôt.'));
      return;
    }
    fixSaving = true;
    try {
      const next = await api.editSegment(id, text);
      replaced(next);
      await endFix(id);
      void offerWord(before.text, next);
    } catch (e) {
      toastError(e);
    } finally {
      fixSaving = false;
    }
  }

  /** After a correction, offers to add the word it brought to the vocabulary (Settings → Audio). */
  async function offerWord(previous: string, next: Segment) {
    if (next.original_text === null) return void toast(t('Texte transcrit rétabli.'));
    let word: string | null = null;
    try {
      word = vocabularyCandidate(previous, next.text, (await api.getSettings()).audio.vocabulary);
    } catch {
      // Settings unreadable: no offer, the correction is saved.
    }
    if (!word) return void toast(t('Phrase corrigée.'));
    const w = word;
    toast(t('Phrase corrigée.'), 'info', { action: { label: t('Ajouter « {word} » au vocabulaire', { word: w }), run: () => void addWord(w) } });
  }

  async function addWord(word: string) {
    try {
      const settings = await api.getSettings();
      if (!settings.audio.vocabulary.some((v) => v.trim().toLowerCase() === word.toLowerCase())) {
        settings.audio.vocabulary = [...settings.audio.vocabulary, word];
        await api.saveSettings(settings);
      }
      toast(t('« {word} » ajouté au vocabulaire (Réglages → Audio).', { word }));
    } catch (e) {
      toastError(e);
    }
  }

  async function restore(s: Segment) {
    try {
      replaced(await api.editSegment(s.id, null));
      toast(t('Texte transcrit rétabli.'));
    } catch (e) {
      toastError(e);
    }
  }

  function fixKey(e: KeyboardEvent) {
    if (fixing === null) return;
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void saveFix();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      void endFix(fixing);
    }
  }

  const kept = $derived(segments.filter((s) => !deletes.hidden.has(s.id)));
  const visible = $derived(kept.filter((s) => !s.is_echo));
  const echoCount = $derived(kept.length - visible.length);
  const privateCount = $derived(kept.filter((s) => s.private).length);
  const labels = $derived([...new Set([...detail.speakers.map((s) => s.label), ...kept.map((s) => s.speaker)])]);

  /** Sentences the files would hold in their original language. */
  const untranslated = $derived(translated ? visible.filter((s) => !s.private && !texts.has(s.id)).length : 0);
  const inLanguage = (hint?: string) => (translated ? [hint, languageName(translated)].filter(Boolean).join(' · ') : hint);
  const exportItems: MenuItem[] = $derived([
    {
      label: t('Copier la transcription'),
      icon: 'copy',
      hint: inLanguage(),
      action: copyTranscript,
      headings: untranslated ? [{ text: tn(untranslated, '{n} phrase non traduite reste dans sa langue', '{n} phrases non traduites restent dans leur langue') }] : undefined,
    },
    { label: t('Imprimer ou enregistrer en PDF…'), icon: 'printer', hint: inLanguage(), action: printTranscript, separatorBefore: true },
    { label: t('Enregistrer en texte…'), icon: 'download', hint: inLanguage('.txt'), action: () => save('txt'), separatorBefore: true },
    { label: t('Sous-titres SRT…'), icon: 'download', hint: inLanguage('.srt'), action: () => save('srt') },
    { label: t('Sous-titres WebVTT…'), icon: 'download', hint: inLanguage('.vtt'), action: () => save('vtt') },
    stenoShareItem(m),
  ]);

  // Opened at a sentence: once it is shown (the transcript loads after the tab), it is scrolled
  // into view, highlighted for a moment and given the focus (keyboard and screen reader users
  // land on it too). Done once per sentence, not again when the transcript reloads.
  let list: HTMLElement | undefined = $state();
  let flashed = $state<number | null>(null);
  let flashTimer: ReturnType<typeof setTimeout> | undefined;
  let revealed: string | undefined;
  let atFor: string | undefined;
  $effect(() => {
    if (!loaded || !outlineLoaded) return;
    let id = focusId;
    if (!id && at && atFor !== at) {
      // A note's time: looked up once, so a sentence arriving later does not move the view.
      atFor = at;
      id = String(segmentAt(visible, at) ?? '');
    }
    if (!id || id === revealed || !visible.some((s) => String(s.id) === id)) return;
    revealed = id;
    untrack(() => void reveal(Number(id)));
  });
  $effect(() => () => clearTimeout(flashTimer));

  async function reveal(id: number) {
    flashed = id;
    await tick();
    const el = list?.querySelector<HTMLElement>(`[data-segment="${id}"]`);
    if (!el) return;
    el.scrollIntoView({ block: 'center', behavior: scrollBehavior() });
    // Focusable by script only (not a Tab stop); it stays so, or the focus would be lost.
    el.tabIndex = -1;
    el.focus({ preventScroll: true });
    clearTimeout(flashTimer);
    flashTimer = setTimeout(() => (flashed = null), 2500);
  }

  async function startEdit(label: string, key: string) {
    editing = { label, key };
    remember = false;
    editValue = detail.speakers.find((s) => s.label === label)?.display_name ?? '';
    await tick();
    document.getElementById('sp-edit')?.focus();
  }

  async function saveEdit() {
    if (!editing) return;
    const { label } = editing;
    const name = editValue.trim();
    const box = remember && !!name && voiceChoice(label) === 'box';
    editing = null;
    await rename(label, name, box);
  }

  async function rename(label: string, name: string, rememberVoice = false) {
    try {
      await api.renameSpeaker(m.id, label, name, rememberVoice);
      const sp = detail.speakers.find((s) => s.label === label);
      if (sp) sp.display_name = name || null;
      else detail.speakers.push({ label, display_name: name || null });
      await loadVoices();
    } catch (e) {
      toastError(e);
    }
  }

  /** « Yes » or « no » to a proposed name; the focus goes back to the speaker, the buttons gone. */
  async function answerVoice(label: string, name: string, yes: boolean) {
    if (yes) await rename(label, name);
    else {
      try {
        await api.refuseVoice(m.id, label);
        await loadVoices();
      } catch (e) {
        toastError(e);
      }
    }
    await refocus(`bar-${label}`);
  }

  /** The name is saved once the focus leaves the field and its box, not when it goes from one to the other. */
  function editLeft(e: FocusEvent) {
    if (!(e.currentTarget as HTMLElement).contains(e.relatedTarget as Node | null)) void saveEdit();
  }

  /** Enter or Escape removes the field: put focus back on the speaker button, not on `<body>`. */
  async function refocus(key: string) {
    await tick();
    document.getElementById(`sp-btn-${key}`)?.focus();
  }

  function editKey(e: KeyboardEvent) {
    if (!editing) return;
    const { key } = editing;
    if (e.key === 'Enter') {
      e.preventDefault();
      saveEdit();
      refocus(key);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      editing = null;
      refocus(key);
    }
  }
</script>

{#snippet speakerTag(label: string, key: string)}
  {#if readOnly}
    <span class="sp fixed" style="--c: {speakerColor(label)}">
      {#if key.startsWith('bar-')}<span class="avatar mini" aria-hidden="true">{initial(speakerName(label, detail.speakers))}</span>{/if}
      {speakerName(label, detail.speakers)}
    </span>
  {:else if editing?.key === key}
    {@const choice = voiceChoice(label)}
    <span class="sp-edit" onfocusout={editLeft}>
      <input
        id="sp-edit"
        class="sp-input"
        bind:value={editValue}
        onkeydown={editKey}
        placeholder={speakerName(label, [])}
        aria-label={t('Nom affiché pour {label}', { label: speakerName(label, []) })}
        style="--c: {speakerColor(label)}"
      />
      {#if choice === 'box'}
        <!-- A click must not take the focus away from the field: it would save and close it. -->
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <label class="sp-remember check small" onmousedown={(e) => e.preventDefault()}>
          <input type="checkbox" tabindex="0" bind:checked={remember} onkeydown={editKey} />
          {t('Se souvenir de sa voix sur cet ordinateur')}
        </label>
      {:else if choice === 'remembered'}
        <span class="sp-remember small faint" role="status">{t('Sa voix est déjà mémorisée.')}</span>
      {/if}
    </span>
  {:else}
    <button
      class="sp"
      style="--c: {speakerColor(label)}"
      id="sp-btn-{key}"
      onclick={() => startEdit(label, key)}
      aria-label={t('Renommer {name}', { name: speakerName(label, detail.speakers) })}
      title={label === 'Moi' ? t('Moi') : t('{label} — cliquer pour renommer', { label: speakerName(label, []) })}
    >
      {#if key.startsWith('bar-')}<span class="avatar mini" aria-hidden="true">{initial(speakerName(label, detail.speakers))}</span>{/if}
      {speakerName(label, detail.speakers)}
    </button>
  {/if}
{/snippet}

<div class="wrap">
  <div class="toolbar row wrap">
    <span class="label">{t('Intervenants')}</span>
    {#each labels as l (l)}
      {@const proposed = readOnly || editing?.key === `bar-${l}` ? null : proposalFor(l)}
      <!-- A proposed name stays beside its speaker when the line wraps. -->
      <span class="spk" class:asked={!!proposed}>
      {@render speakerTag(l, `bar-${l}`)}
      {#if proposed}
        {@const shown = speakerName(l, detail.speakers)}
        <span class="voice-ask small" role="group" aria-label={t('Voix reconnue pour {label}', { label: shown })}>
          <span>{t('{name} ?', { name: proposed })}</span>
          <button class="btn sm ghost icon" type="button" aria-label={t('Oui, nommer {label} « {name} »', { label: shown, name: proposed })} title={t('Oui, nommer {label} « {name} »', { label: shown, name: proposed })} onclick={() => answerVoice(l, proposed, true)}><Icon name="check" size={13} /></button>
          <button class="btn sm ghost icon" type="button" aria-label={t('Non, {label} n’est pas {name}', { label: shown, name: proposed })} title={t('Non, {label} n’est pas {name}', { label: shown, name: proposed })} onclick={() => answerVoice(l, proposed, false)}><Icon name="x" size={13} /></button>
        </span>
      {/if}
      </span>
    {/each}
    <span class="grow"></span>
    {#if !readOnly}
    <label class="check small priv-toggle" title={t('Les phrases dites en aparté ne sont jamais envoyées à l’IA')}>
      <input class="switch" type="checkbox" role="switch" bind:this={privateSwitch} bind:checked={showPrivate} /> {t('Afficher les phrases privées')}{#if showPrivate && privateCount} ({privateCount}){/if}
    </label>
    <button
      class="btn ghost sm"
      bind:this={selectButton}
      onclick={() => {
        if (selecting) return void stopSelecting();
        // A passage is chosen on the original.
        translation.show(null);
        void startSelecting();
      }}
      aria-pressed={selecting}
      disabled={m.confidential || !visible.some(selectable)}
      title={m.confidential ? t('Réunion confidentielle : pas d’extrait.') : t('Cocher des phrases pour les garder comme extrait (jamais les apartés)')}
    ><Icon name="flag" size={13} />{t('Choisir un passage')}</button>
    <TranslateMenu meetingId={m.id} transcript={detail.transcript_translations} {reload} onshow={(code) => translation.show(code)} />
    <Menu icon="share" items={exportItems} title={t('Exporter la transcription (apartés exclus)')} />
    {/if}
  </div>

  <TranslationBar meetingId={m.id} {translation} transcript={detail.transcript_translations} {readOnly} {reload} />

  <SpeakingTime segments={kept} speakers={detail.speakers} pending={status === 'live' || status === 'ended' || status === 'processing'} />

  {#if shownChapters.length}
    <nav class="toc" aria-labelledby="toc-title">
      <h3 id="toc-title" class="label">{t('Chapitres')} <span class="faint tnum">{shownChapters.length}</span></h3>
      <ol>
        {#each shownChapters as c (c.id)}
          <li>
            <button class="toc-item" data-chapter={c.id} onclick={() => openChapter(c)} title={canPlay(meetingId, c.t0, false, c.segment_id) ? t('Aller à ce chapitre et l’écouter') : t('Aller à ce chapitre')}>
              <span class="faint tnum">{offset(c.t0)}</span>
              <span>{c.title}</span>
            </button>
          </li>
        {/each}
      </ol>
    </nav>
  {/if}

  {#if !loaded}
    <div class="skel" aria-hidden="true">
      {#each [72, 54, 80, 40] as w, k (k)}<span class="skeleton" style="width: {w}%"></span>{/each}
    </div>
  {:else if !visible.length}
    <div class="empty">
      <Icon name="wave" size={22} stroke={1.5} />
      {#if awaited}<AwaitedText {meetingId} text={awaited} told={alone} />{:else}<p>{t('Aucune phrase transcrite.')}</p>{/if}
    </div>
  {:else if awaited}
    <AwaitedText {meetingId} text={awaited} partial told={alone} />
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape leaves the selection from any checkbox of the list) -->
  <ol class="segs" class:selecting bind:this={list} onkeydown={selectionKey}>
    {#each visible as s, i (s.id)}
      {@const chapter = chapterAt.get(s.id)}
      {@const sameAsPrev = i > 0 && !chapter && visible[i - 1].speaker === s.speaker && !visible[i - 1].private && !s.private}
      {#if chapter}
        <li class="chapter" data-chapter-heading={chapter.id}><h3>{chapter.title}</h3></li>
      {/if}
      <li class="seg" class:cont={sameAsPrev} class:private={s.private} class:cmdseg={!!s.request_id} class:flash={flashed === s.id} class:source={sources.has(String(s.id))} data-segment={s.id} style="--c: {speakerColor(s.speaker)}">
        {#if canPlay(meetingId, s.t0, s.private, s.id)}
          <button class="ts play" onclick={() => s.t0 != null && playFrom(s.t0)} title={t('Écouter à partir d’ici ({offset} depuis le début)', { offset: offset(s.t0) })} aria-label={t('Écouter à partir de {time}', { time: timeS(s.ts) })}><time datetime={s.ts}>{timeS(s.ts)}</time><Icon name="play" size={10} /></button>
        {:else}
          <time class="ts" datetime={s.ts} title={t('{offset} depuis le début', { offset: offset(s.t0) })}>{timeS(s.ts)}</time>
        {/if}
        <span class="av">{#if !sameAsPrev}<span class="avatar" aria-hidden="true">{initial(speakerName(s.speaker, detail.speakers))}</span>{/if}</span>
        <div class="bc">
          {#if !sameAsPrev}<div class="who">{@render speakerTag(s.speaker, `seg-${s.id}`)}</div>{/if}
          {#if fixing === s.id && !translated}
            <form class="fix" onsubmit={(e) => { e.preventDefault(); void saveFix(); }}>
              <textarea
                class="input fix-input"
                data-fix-input={s.id}
                rows="2"
                bind:value={fixValue}
                onkeydown={fixKey}
                lang={transcriptLang(m.project_id)}
                aria-label={t('Texte de la phrase de {time}', { time: timeS(s.ts) })}
              ></textarea>
              <div class="row fix-actions">
                <span class="faint small">{t('Entrée pour enregistrer, Échap pour annuler')}</span>
                <span class="grow"></span>
                <button type="button" class="btn sm" onclick={() => endFix(s.id)}>{t('Annuler')}</button>
                <button type="submit" class="btn sm primary" disabled={fixSaving}>{t('Enregistrer')}</button>
              </div>
            </form>
          {:else}
          {@const other = translated ? texts.get(s.id) : undefined}
          <!-- A click on the sentence plays it when its audio is kept; the time button does the same from the keyboard. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
          <p class="text" class:playable={canPlay(meetingId, s.t0, s.private, s.id)} lang={other === undefined ? transcriptLang(m.project_id) : translated} onclick={(e) => playSentence(e, s)}>
            {#if s.private}<span class="priv" title={t('Aparté : exclu du compte rendu')}><Icon name="lock" size={11} /> {t('Privé')}</span>{/if}
            {#if hasNoAudio(meetingId, s.id)}<span class="noaudio" title={t('Phrase reçue dans un fichier Khairan fusionné : elle n’a pas été enregistrée sur cet ordinateur.')}>{t('Pas d’audio pour ce passage')}</span>{/if}
            {other ?? s.text}
            {#if translated && other === undefined && !s.private}<span class="noaudio">{t('Pas encore traduite')}</span>{/if}
            {#if s.request_id}
              <button class="cmd" onclick={() => setQuery({ tab: 'requests', request: s.request_id })} title={t('Voir la demande')}>
                <Icon name="ask" size={11} /> {t('Demande')}
              </button>
            {/if}
            {#if s.original_text !== null && !translated}
              <span class="edited" title={t('Texte transcrit : « {text} »', { text: s.original_text })}>{t('Corrigée')}</span>
              {#if canFix}<button class="restore" onclick={() => restore(s)} title={t('Texte transcrit : « {text} »', { text: s.original_text })}>{t('Rétablir le texte transcrit')}</button>{/if}
            {/if}
          </p>
          {/if}
        </div>
        {#if selecting}
          {#if selectable(s)}
            <input
              type="checkbox"
              class="pick"
              data-pick
              checked={picked.includes(s.id)}
              onclick={(e) => { e.preventDefault(); togglePick(i, e.shiftKey); }}
              aria-label={t('Garder la phrase de {time} dans l’extrait', { time: timeS(s.ts) })}
            />
          {:else}
            <span class="nopick" title={t('Aparté : jamais dans un extrait')}><Icon name="lock" size={12} /></span>
          {/if}
        {:else if !readOnly && !translated}
          <span class="acts">
            {#if canFix && fixing !== s.id}
              <button class="del fixbtn" data-fix={s.id} onclick={() => startFix(s)} title={t('Corriger le texte de cette phrase')} aria-label={t('Corriger cette phrase')}><Icon name="pencil" size={13} /></button>
            {/if}
            <button class="del" data-remove onclick={() => removeSegment(s.id, i)} title={t('Supprimer cette phrase (jamais dite)')} aria-label={t('Supprimer cette phrase')}><Icon name="trash" size={13} /></button>
          </span>
        {/if}
      </li>
    {/each}
  </ol>

  {#if selecting}
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions (Escape leaves the selection from the bar too) -->
    <form class="pickbar row" role="group" aria-label={t('Nouvel extrait')} onkeydown={selectionKey} onsubmit={(e) => { e.preventDefault(); void saveExtract(); }}>
      <span class="small tnum" role="status">{tn(pickedCount, '{n} phrase choisie', '{n} phrases choisies')}</span>
      <input class="input grow" bind:value={extractTitle} maxlength={MAX_EXTRACT_TITLE} placeholder={t('Titre ou commentaire (facultatif)')} aria-label={t('Titre ou commentaire de l’extrait (facultatif)')} />
      <button type="button" class="btn sm" onclick={stopSelecting}>{t('Annuler')}</button>
      <button type="submit" class="btn sm primary" disabled={!pickedCount || saving}>{t('Enregistrer comme extrait')}</button>
    </form>
  {/if}

  {#if echoCount || (!showPrivate && loaded && !readOnly)}
    <p class="foot faint small"><Icon name="info" size={13} />
      {#if echoCount}{tn(echoCount, '{n} écho masqué (votre micro a capté le son de l’appel).', '{n} échos masqués (votre micro a capté le son de l’appel).')}{/if}
      {#if !showPrivate}{' '}{t('Les phrases privées sont masquées.')}{/if}
    </p>
  {/if}
</div>

<style>
  .wrap { padding: 0 32px 48px; max-width: 920px; }
  .toolbar {
    gap: 6px;
    padding: 14px 0 12px;
    margin-bottom: 6px;
    border-bottom: 1px solid var(--line);
    position: sticky;
    top: 0;
    background: var(--surface);
    z-index: 2;
  }
  .toolbar .label { margin-right: 6px; }
  .priv-toggle { gap: 8px; color: var(--text-2); }
  .sp {
    border: 0;
    background: transparent;
    color: color-mix(in srgb, var(--c) 80%, var(--text));
    font: inherit;
    font-weight: 600;
    font-size: var(--fs-meta);
    height: 24px;
    padding: 0 8px;
    border-radius: var(--r-pill);
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    white-space: nowrap;
    transition: background var(--t-fast) var(--ease);
  }
  .toolbar .sp { background: color-mix(in srgb, var(--c) 10%, transparent); padding-left: 3px; }
  .sp.fixed:hover { background: color-mix(in srgb, var(--c) 10%, transparent); }
  .who .sp.fixed:hover { background: transparent; }
  .sp:hover { background: color-mix(in srgb, var(--c) 16%, transparent); }
  .who .sp { margin-left: -8px; height: 20px; }
  .avatar.mini { width: 18px; height: 18px; font-size: var(--fs-micro); --c: inherit; }
  .sp-input {
    height: 24px;
    width: 130px;
    padding: 0 8px;
    border: 1px solid var(--c);
    border-radius: 7px;
    font: inherit;
    font-size: var(--fs-meta);
    background: var(--surface);
    color: var(--text);
    outline: none;
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--c) 18%, transparent);
  }
  .segs { list-style: none; margin: 0; padding: 0; }
  .toc ol { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 4px; }
  .toc { margin: 6px 0 14px; display: flex; flex-direction: column; gap: 6px; }
  .toc-item { all: unset; display: flex; gap: 10px; align-items: baseline; padding: 3px 8px; border-radius: 6px; cursor: pointer; }
  .toc-item:hover, .toc-item:focus-visible { background: var(--accent-soft); }
  .toc-item:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .toc-item .tnum { min-width: 44px; text-align: right; font-size: var(--fs-micro); }
  .chapter { list-style: none; padding: 22px 0 2px 100px; }
  .chapter h3 { margin: 0; font-size: var(--fs-body); font-weight: 650; }
  .pick { width: 16px; height: 16px; margin: 4px; cursor: pointer; accent-color: var(--accent); }
  .nopick { display: grid; place-items: center; width: 24px; height: 24px; color: var(--text-3); }
  .pickbar {
    position: sticky;
    bottom: 12px;
    gap: 8px;
    margin-top: 16px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
    box-shadow: var(--shadow);
    z-index: 2;
  }
  .del { all: unset; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 6px; color: var(--text-3); opacity: 0; cursor: pointer; transition: opacity var(--t-fast) var(--ease); }
  .seg:hover .del, .del:focus-visible { opacity: 1; }
  .del:hover { color: var(--err); background: var(--err-soft); }
  .fixbtn:hover { color: var(--accent-text); background: var(--accent-soft); }
  .acts { display: flex; gap: 2px; }
  .fix { display: flex; flex-direction: column; gap: 6px; padding: 2px 0 6px; }
  .fix-input { width: 100%; resize: vertical; font: inherit; font-size: var(--fs-body); line-height: 1.55; }
  .fix-actions { gap: 6px; }
  .edited { display: inline-flex; align-items: center; font-style: normal; font-size: var(--fs-micro); color: var(--text-2); margin-left: 6px; padding: 0 6px; border-radius: var(--r-pill); background: var(--surface-2); cursor: help; }
  .restore { all: unset; font-size: var(--fs-micro); color: var(--accent-text); margin-left: 4px; cursor: pointer; border-radius: 4px; }
  .restore:hover, .restore:focus-visible { text-decoration: underline; }
  .restore:focus-visible { outline: 2px solid var(--accent); outline-offset: 1px; }
  .seg { display: grid; grid-template-columns: 58px 32px 1fr auto; column-gap: 10px; padding-top: 14px; align-items: start; }
  .seg.cont { padding-top: 0; }
  .ts { font-size: var(--fs-micro); color: var(--text-3); padding-top: 0; line-height: 24px; text-align: right; transition: opacity var(--t-fast) var(--ease); }
  .seg.cont .ts { opacity: 0; }
  .ts.play { all: unset; display: inline-flex; align-items: center; justify-content: flex-end; gap: 3px; font-size: var(--fs-micro); color: var(--accent-text); line-height: 24px; cursor: pointer; border-radius: 5px; }
  .ts.play:hover, .ts.play:focus-visible { background: var(--accent-soft); }
  .text.playable { cursor: pointer; }
  .noaudio { display: inline-flex; align-items: center; font-size: var(--fs-micro); color: var(--text-2); margin-right: 4px; padding: 0 6px; border-radius: var(--r-pill); background: var(--surface-2); }
  .text.playable:hover { background: var(--hover); border-radius: 6px; }
  .seg:hover .ts { opacity: 1; }
  .av { padding-top: 0; }
  .bc { min-width: 0; }
  .who { min-width: 0; line-height: 24px; display: flex; align-items: center; }
  .text { line-height: 1.55; font-size: var(--fs-body); padding: 1px 0; }
  .seg.private .text { color: var(--text-2); font-style: italic; }
  .seg.cmdseg .text { margin: 3px 0; padding: 6px 12px; border-radius: 0 9px 9px 0; background: var(--accent-soft); box-shadow: inset 2px 0 0 var(--accent); }
  /* The sentence opened from Search: highlighted for a moment, then while it keeps a visible focus. */
  .seg:focus { outline: none; }
  .seg .text { transition: background 600ms var(--ease), box-shadow 600ms var(--ease); }
  .seg.flash .text, .seg:focus-visible .text { border-radius: 6px; background: var(--accent-soft-2); box-shadow: 0 0 0 3px var(--accent-soft-2); }
  /* The sources of a decision or an action (`?sources=`): highlighted for as long as the address names them. */
  .seg.source .text { border-radius: 6px; background: var(--accent-soft-2); box-shadow: 0 0 0 3px var(--accent-soft-2); }
  .priv { display: inline-flex; align-items: center; gap: 3px; font-style: normal; font-size: var(--fs-micro); color: var(--text-2); margin-right: 4px; padding: 0 6px; border-radius: var(--r-pill); background: var(--surface-2); }
  .cmd {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    margin-left: 8px;
    height: 20px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--r-pill);
    background: var(--accent-soft-2);
    color: color-mix(in srgb, var(--accent-text) 80%, var(--text));
    font: inherit;
    font-size: var(--fs-micro);
    font-weight: 600;
    vertical-align: 1px;
    transition: background var(--t-fast) var(--ease);
  }
  .cmd:hover { background: var(--accent); color: var(--accent-ink); }
  .foot { margin-top: 24px; display: flex; align-items: center; gap: 6px; }
  .skel { padding: 24px 0 0 100px; }

  /* Narrow page pane (`container: meeting` in MeetingDetail, where the panel covers it): the time and
     the speaker go on one line above the sentence, which takes the whole width, and the toolbar
     scrolls away with the text instead of staying over it. CSS only: no per-row measuring. */
  @container meeting (max-width: 440px) {
    .toolbar { position: relative; }
    .seg { grid-template-columns: auto minmax(0, 1fr) auto; column-gap: 8px; }
    .bc { display: contents; }
    .av { display: none; }
    .ts, .ts.play { grid-area: 1 / 1; justify-content: flex-start; text-align: left; }
    /* The line is there anyway: a sentence that follows another of the same speaker shows its time. */
    .seg.cont .ts { opacity: 1; }
    .who { grid-area: 1 / 2; flex-wrap: wrap; }
    .who .sp { margin-left: 0; min-width: 0; height: auto; min-height: 20px; white-space: normal; text-align: left; }
    .acts, .pick, .nopick { grid-area: 1 / 3; }
    .text, .fix { grid-area: 2 / 1 / auto / -1; }
    .fix-actions { flex-wrap: wrap; }
    .chapter, .skel { padding-left: 0; }
    .pickbar { flex-wrap: wrap; }
    .pickbar .input { flex-basis: 100%; }
    .pickbar .primary { margin-left: auto; }
  }
  .sp-edit { position: relative; display: inline-flex; }
  .sp-remember {
    position: absolute;
    top: calc(100% + 4px);
    left: 0;
    z-index: 5;
    width: max-content;
    max-width: 240px;
    min-height: 32px;
    padding: 6px 10px;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: 8px;
    box-shadow: var(--shadow);
    white-space: normal;
    text-align: left;
    font-weight: 400;
  }
  label.sp-remember { display: flex; gap: 6px; align-items: center; }
  .sp-remember input { width: 24px; height: 24px; flex: none; }
  .spk { display: contents; }
  .spk.asked { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 4px; }
  .voice-ask { display: inline-flex; align-items: center; gap: 2px; padding-left: 6px; border: 1px dashed var(--line); border-radius: 8px; }
  .voice-ask button { min-width: 24px; min-height: 24px; padding: 0; }
</style>
