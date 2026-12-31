//! Sidecar events: calls, segments, the wake word, asides and the periodic tick.

use super::*;
use crate::i18n::tr;

/// The level that the sidecars give to a channel from which nothing comes, in dBFS.
const NO_SOUND: f64 = -100.0;

/// What the sidecar said of the microphone, until it is over.
#[derive(Default)]
pub(super) struct MicTrouble {
    /// None could be opened: until one is heard.
    unheard: Option<Unheard>,
    /// The chosen one is not plugged in, and the default one takes its place: until it is back. The sidecar says it once, so it
    /// is kept while `unheard` is shown in its place.
    missing: Option<String>,
}

/// Why the microphone, or the others, are not heard.
pub(super) struct Unheard {
    told: String,
    /// What was heard just before may come after the message: true once nothing comes any more.
    silent: bool,
}

impl MicTrouble {
    /// Keeps what is said of the microphone, and nothing else.
    fn tell(&mut self, code: &str, message: &str) {
        match code {
            "device_changed" => self.unheard = Some(Unheard { told: message.into(), silent: false }),
            "device_missing" => self.missing = Some(message.into()),
            _ => {}
        }
    }
}

impl Session {
    pub(super) async fn on_event(&mut self, ev: SidecarEvent) {
        match ev {
            SidecarEvent::Ready { version, asr } => {
                tracing::info!("sidecar prêt (v{version}, {asr})");
                self.backoff = Duration::from_secs(2);
                self.inner.writes_text.store(true, std::sync::atomic::Ordering::SeqCst);
                self.inner.jobs_notify.notify_one();
                self.send_watch(true);
                self.send_hotkeys(true);
                // A new process knows nothing of a key the old one saw go down.
                self.release_hotkeys();
            }
            SidecarEvent::Permissions { microphone, system_audio, accessibility, calendar } => {
                let _ = self.inner.db.set_runtime(
                    "permissions",
                    &serde_json::json!({"microphone": microphone, "system_audio": system_audio, "accessibility": accessibility, "calendar": calendar}).to_string(),
                );
            }
            SidecarEvent::Calendar { events, sources } => {
                self.on_calendar_answer(events, sources);
            }
            SidecarEvent::Call { active, app, title } => self.on_call(&app, active, title).await,
            SidecarEvent::TeamsCall { active, title } => self.on_call("teams", active, title).await,
            SidecarEvent::Segment { ts, t0, t1, channel, text, private, speaker } => {
                let segment = IncomingSegment { ts, t0, t1, channel: &channel, text: &text, private, live_speaker: speaker.as_deref() };
                if let Err(e) = self.on_segment(segment) {
                    tracing::error!("segment non enregistré : {e:#}");
                }
                self.live_model_is_ready();
                // Listening may start before the call: the others are heard now.
                if channel == "them" {
                    self.tell_of_the_others(None);
                }
            }
            SidecarEvent::Devices { inputs, outputs } => {
                self.on_microphones(&inputs);
                *self.inner.audio_devices.lock().unwrap_or_else(|e| e.into_inner()) = crate::sidecar::AudioDevices { inputs, outputs };
            }
            SidecarEvent::Aside { on, t } => self.on_aside(on, t),
            SidecarEvent::Level { me, them } => {
                self.on_microphone_level(me);
                self.on_level_of_the_others(them);
                self.levels = Levels { me, them };
                if self.last_level_emit.elapsed() >= Duration::from_millis(250) {
                    self.last_level_emit = Instant::now();
                    let l = self.levels.clone();
                    self.inner.set_live_state(|s| s.levels = l);
                    self.on_dictation_level(me);
                }
            }
            SidecarEvent::State { state } => {
                if self.capturing && matches!(state.as_str(), "listening" | "recording") {
                    self.accepting_segments = true;
                }
                // Not while a stopped meeting drains: its state stays `processing`.
                if self.meeting.is_some() && !self.ending {
                    let st = if self.paused {
                        "paused".to_string()
                    } else if state == "stopped" {
                        "listening".to_string()
                    } else {
                        state
                    };
                    self.inner.set_live_state(|s| s.state = st);
                }
            }
            SidecarEvent::WakeTest { text } => {
                self.live_model_is_ready();
                if !self.wake_waiters.is_empty() {
                    let w = self.wake_waiters.remove(0);
                    let _ = w.send(Ok(text));
                }
            }
            SidecarEvent::Dictation { id, state } => self.on_dictation_phase(&id, &state),
            SidecarEvent::DictationDone { id, text } => self.on_dictation_done(id, text),
            SidecarEvent::Inserted { id, outcome } => self.on_inserted(&id, &outcome),
            SidecarEvent::Diarization { meeting_id, turns, mut voiceprints } => {
                let key = if self.diarize_waiters.contains_key(&meeting_id) {
                    Some(meeting_id)
                } else {
                    // Whose voices these are is not sure: none of them is kept.
                    voiceprints.clear();
                    self.diarize_waiters.keys().next().cloned()
                };
                if let Some(k) = key
                    && let Some(w) = self.diarize_waiters.remove(&k)
                {
                    let _ = w.send(Ok((turns, voiceprints)));
                }
            }
            SidecarEvent::Retranscription { meeting_id, items } => {
                let key = if self.retranscribe_waiters.contains_key(&meeting_id) {
                    Some(meeting_id)
                } else {
                    self.retranscribe_waiters.keys().next().cloned()
                };
                if let Some(w) = key.and_then(|k| self.retranscribe_waiters.remove(&k)) {
                    let _ = w.send(Ok(items));
                }
            }
            SidecarEvent::Error { code, message, recoverable } => {
                tracing::warn!("sidecar : {code} {message}");
                let msg = format!("{code} : {message}");
                // Older sidecars sent these failures under a generic code with a French
                // message: the text match stays for one release as a fallback for them.
                let legacy = matches!(code.as_str(), "asr_failed" | "model_missing" | "bad_command" | "mic_denied" | "device_changed");
                let lower = message.to_lowercase();
                if code == "rest_failed" {
                    // As it is: the phone shows it to the user.
                    self.no_more_rest(&message);
                    return;
                }
                if code == "retranscribe_failed" || (legacy && lower.contains("retranscription")) {
                    for (_, w) in self.retranscribe_waiters.drain() {
                        let _ = w.send(Err(anyhow!(msg.clone())));
                    }
                    // Sans gravité : le compte rendu suit avec la transcription du direct.
                    return;
                }
                if code == "diarize_failed" || (legacy && lower.contains("diarisation")) {
                    for (_, w) in self.diarize_waiters.drain() {
                        let _ = w.send(Err(anyhow!(msg.clone())));
                    }
                    // Sans gravité : le compte rendu suit avec « Eux ». Rien à afficher.
                    return;
                }
                if code == "wake_test_failed" || (legacy && lower.contains("test")) {
                    for w in self.wake_waiters.drain(..) {
                        let _ = w.send(Err(anyhow!(message.clone())));
                    }
                    // The test shows its own failure; the capture is fine (the next test or
                    // `start` retries the model), so it is never marked as failed (issue #315).
                    if code == "wake_test_failed" {
                        return;
                    }
                }
                if code.starts_with("file_") || (code == "bad_command" && self.file.is_some()) {
                    self.on_file(SidecarEvent::Error { code, message, recoverable });
                    return;
                }
                if code == "dictate_failed" {
                    self.on_dictation_error(&message);
                    // A dictation failure never marks the live meeting capture as failed.
                    return;
                }
                if code == "asr_skipped" && self.unwritten.skipped() {
                    // Its recording gives it back: nothing is lost.
                    return;
                }
                if code == "model_missing" {
                    self.model_is_late();
                    // The live model is being downloaded (first use): a notice, not an error, shown
                    // without its code until the first sentence (issue #327), or until the download fails.
                    // Without a meeting, a dictation waits for it: the notification is enough.
                    self.model_notice = (recoverable && self.meeting.is_some()).then(|| message.clone());
                    if let Some(d) = self.dictation.as_mut() {
                        d.waits_for_model = recoverable;
                    }
                    self.show_notice();
                }
                if code == "model_missing" && recoverable {
                    self.inner.emit(CoreEvent::Notify {
                        title: self.inner.tr("⏳ Préparation de la transcription", "⏳ Preparing transcription"),
                        body: crate::i18n_messages::localize(self.inner.lang(), &message),
                        route: self.meeting.is_some().then(|| "/live".into()),
                    });
                    return;
                }
                // Of the others' sound, only the last thing told still holds: the app that could not be captured is heard with
                // all that the output plays, or the one that was silent is there and cannot be captured.
                match code.as_str() {
                    // A permission that is refused comes from macOS: nobody will be heard until it is given.
                    "output_captured" | "system_audio_denied" => self.tell_of_the_others(None),
                    "no_app_sound" | "tap_failed" => self.tell_of_the_others(Some(message.clone())),
                    _ => {}
                }
                if matches!(code.as_str(), "output_captured" | "no_app_sound") {
                    // Nothing failed.
                    self.others_notice = Some(message);
                    self.show_notice();
                    return;
                }
                self.mic_trouble.tell(&code, &message);
                self.sidecar_failure = Some(message.clone());
                self.inner.set_live_state(|s| {
                    // The code is in the log: it means nothing to the user.
                    s.last_error = Some(message.clone());
                    if !recoverable {
                        s.sidecar = "error".into();
                    }
                });
                if code == "device_missing" {
                    self.inner.emit(CoreEvent::Notify {
                        title: self.inner.tr("🎙 Micro introuvable", "🎙 Microphone not found"),
                        body: crate::i18n_messages::localize(self.inner.lang(), &message),
                        route: Some("/settings/audio".into()),
                    });
                }
                if code == "recording_failed" {
                    // Sent once per capture: without the audio files, the end-of-meeting speaker
                    // identification and retranscription only cover what was recorded.
                    self.inner.emit(CoreEvent::Notify {
                        title: self.inner.tr("🎙 Audio de la réunion non enregistré", "🎙 Meeting audio not recorded"),
                        body: crate::i18n_messages::localize(self.inner.lang(), &message),
                        route: Some("/live".into()),
                    });
                }
                if !recoverable && matches!(code.as_str(), "mic_denied" | "system_audio_denied") {
                    self.inner.emit(CoreEvent::Notify {
                        title: self.inner.tr("⚠️ Permission manquante", "⚠️ Missing permission"),
                        body: crate::i18n_messages::localize(self.inner.lang(), &message),
                        route: Some("/settings/audio".into()),
                    });
                }
            }
            // A double-press shortcut: a `Hotkey` core event for an id the core sent; a hold is
            // remembered so that it can be released if the sidecar goes away (R6).
            SidecarEvent::Hotkey { id, state } => {
                let pressed = state == "pressed";
                if self.hotkey_ids.contains(&id) {
                    if pressed {
                        self.held_hotkeys.insert(id.clone());
                    } else {
                        self.held_hotkeys.remove(&id);
                    }
                    self.inner.emit(CoreEvent::Hotkey { id, pressed });
                }
            }
            SidecarEvent::Recorded { t } => self.on_recorded(t),
            SidecarEvent::Interrupted { reason } => self.on_interrupted(reason),
            SidecarEvent::Space { left } => self.on_space(left),
            SidecarEvent::RestSegment { meeting_id, ts, t0, t1, text, private } => {
                self.on_rest_sentence(recorder::RestSentence { meeting_id, ts, t0, t1, text, private });
            }
            SidecarEvent::RestProgress { meeting_id, done, total } => self.on_rest_progress(meeting_id, done, total),
            SidecarEvent::RestDone { meeting_id } => self.rest_over(&meeting_id, Ok(())),
            // The recording of a meeting: that of an import has a sidecar of its own (`recording_import`).
            ev @ (SidecarEvent::FileProgress { .. } | SidecarEvent::FileSegment { .. } | SidecarEvent::FileDone { .. }) => self.on_file(ev),
            SidecarEvent::Unknown => {}
        }
    }

    /// The sidecar process ended (its event stream closed): pending requests fail and a
    /// restart is scheduled with a growing backoff.
    pub(super) fn on_sidecar_exit(&mut self) {
        tracing::warn!("the audio sidecar stopped");
        self.accepting_segments = false;
        self.inner.writes_text.store(false, std::sync::atomic::Ordering::SeqCst);
        self.release_hotkeys();
        self.sidecar = None;
        self.events = None;
        // What is plugged in or out from now on is not known: the next one lists them again.
        *self.inner.audio_devices.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
        // Not while a stopped meeting drains: nothing is left to capture.
        if self.capturing && !self.ending {
            let title = self.inner.tr("⚠️ Capture audio interrompue", "⚠️ Audio capture interrupted");
            let body = self.inner.tr(
                "La capture audio s'est arrêtée : rien n'est transcrit pour le moment. La réunion continue et Khairan relance la capture.",
                "Audio capture stopped: nothing is being transcribed for now. The meeting goes on and Khairan is restarting the capture.",
            );
            self.report_capture_failure(title, body);
        }
        for w in self.wake_waiters.drain(..) {
            let _ = w.send(Err(anyhow!("le sidecar audio s'est arrêté")));
        }
        for (_, w) in self.diarize_waiters.drain() {
            let _ = w.send(Err(SidecarGone.into()));
        }
        for (_, w) in self.retranscribe_waiters.drain() {
            let _ = w.send(Err(SidecarGone.into()));
        }
        self.no_more_rest("le sidecar audio s'est arrêté");
        self.file = None;
        self.next_file = None;
        self.unwritten.sidecar_gone();
        self.on_dictation_sidecar_exit();
        self.fail_calendar_requests("le sidecar audio s'est arrêté");
        self.inner.set_live_state(|s| s.sidecar = "error".into());
        // The next one listens to the app alone first, and says again what still holds.
        self.clear_notices();
        self.restart_at = Some(Instant::now() + self.backoff);
        self.backoff = (self.backoff * 2).min(Duration::from_secs(60));
    }

    /// Tells the user, once, that the meeting is not being transcribed in full. Listening goes on.
    fn report_capture_failure(&mut self, title: String, body: String) {
        if self.capture_failure.is_some() {
            return;
        }
        self.capture_failure = Some(body.clone());
        self.inner.set_live_state(|s| s.last_error = Some(body.clone()));
        self.inner.emit(CoreEvent::Notify { title, body, route: Some("/live".into()) });
    }

    /// The reported failure is over: a sentence was saved, or the meeting ended.
    pub(super) fn clear_capture_failure(&mut self) {
        let failure = self.capture_failure.take();
        self.no_longer_shown(failure);
    }

    /// A capture starts: what the sidecar said of the one before is over, and it says again what still fails.
    pub(super) fn clear_sidecar_failure(&mut self) {
        self.mic_trouble = MicTrouble::default();
        self.others_unheard = None;
        let failure = self.sidecar_failure.take();
        self.no_longer_shown(failure);
    }

    /// The microphone that could not be opened is heard again: a sound that follows a silence.
    fn on_microphone_level(&mut self, me: f64) {
        let Some(unheard) = &mut self.mic_trouble.unheard else { return };
        if me <= NO_SOUND {
            unheard.silent = true;
        } else if unheard.silent {
            let told = self.mic_trouble.unheard.take().map(|u| u.told);
            // It may be the default one: the chosen one is then still missing.
            let missing = self.mic_trouble.missing.clone();
            if self.sidecar_failure == told {
                self.sidecar_failure = missing.clone();
            }
            self.inner.set_live_state(|s| {
                if s.last_error == told {
                    s.last_error = missing;
                }
            });
        }
    }

    /// The microphones now plugged in: the chosen one may be back.
    fn on_microphones(&mut self, plugged_in: &[crate::sidecar::AudioDevice]) {
        if plugged_in.iter().any(|d| Some(&d.id) == self.input_device.as_ref()) {
            self.no_longer_missing();
        }
    }

    /// The chosen microphone is back, or another one is chosen: the sidecar says so if that one is missing too.
    pub(super) fn no_longer_missing(&mut self) {
        let told = self.mic_trouble.missing.take();
        self.no_longer_shown(told);
    }

    /// Why the others are not heard, in place of what was told before; `None` once they are.
    fn tell_of_the_others(&mut self, told: Option<String>) {
        let before = std::mem::replace(&mut self.others_unheard, told.map(|told| Unheard { told, silent: false }));
        self.no_longer_shown(before.map(|u| u.told));
    }

    /// A sound comes from the others' side, which was silent: their first sentence may wait a while to be written.
    fn on_level_of_the_others(&mut self, them: f64) {
        match &mut self.others_unheard {
            Some(unheard) if them <= NO_SOUND => unheard.silent = true,
            Some(unheard) if unheard.silent => self.tell_of_the_others(None),
            _ => {}
        }
    }

    /// Takes `told` out of what the user reads, unless something else was told since.
    fn no_longer_shown(&mut self, told: Option<String>) {
        if told.is_none() {
            return;
        }
        if self.others_notice == told {
            self.others_notice = None;
            self.show_notice();
        }
        self.inner.set_live_state(|s| {
            if s.last_error == told {
                s.last_error = None;
            }
        });
    }

    /// Something said was written: the notice of the live model's download is over, and the texts put off for lack of it are due.
    pub(super) fn live_model_is_ready(&mut self) {
        if self.model_notice.take().is_some() {
            self.show_notice();
        }
        if self.file_lacks_model {
            self.file_lacks_model = !crate::jobs::texts_are_due(&self.inner);
        }
    }

    /// What the user reads of a capture that did not fail: first that the live model is not there yet, since nobody is
    /// transcribed until then.
    fn show_notice(&self) {
        let notice = self.model_notice.clone().or_else(|| self.others_notice.clone());
        self.inner.set_live_state(|s| s.capture_notice = notice);
    }

    /// The capture that these notices were about is over.
    pub(super) fn clear_notices(&mut self) {
        self.model_notice = None;
        self.others_notice = None;
        self.show_notice();
    }

    /// Appel détecté ou terminé dans une app de visio. **Jamais** de démarrage ni d'arrêt
    /// automatique de l'écoute : au plus une notification qui propose de démarrer.
    async fn on_call(&mut self, app: &str, active: bool, title: Option<String>) {
        let s = self.inner.settings();
        let Some(conf) = s.audio.call_app(app).filter(|a| a.enabled).cloned() else {
            tracing::debug!("appel ignoré : app « {app} » non surveillée");
            return;
        };
        let title = title.filter(|t| !t.trim().is_empty());
        let was_active = self.calls.iter().any(|(a, _)| a == app);
        if active {
            match self.calls.iter_mut().find(|(a, _)| a == app) {
                Some(c) => {
                    if title.is_some() {
                        c.1 = title.clone();
                    }
                }
                None => self.calls.push((app.to_string(), title.clone())),
            }
        } else {
            self.calls.retain(|(a, _)| a != app);
        }
        self.publish_call_state();
        self.update_call_end(Instant::now());
        match &self.meeting {
            Some(m) if active && m.call_app.as_deref() == Some(app) => {
                // Le titre de la fenêtre d'appel remplace un titre déduit (jamais celui saisi).
                if let Some(t) = &title
                    && m.title_source.as_deref() != Some("user")
                {
                    let id = m.id.clone();
                    match self.inner.db.set_meeting_title_auto(&id, t, "call_window") {
                        Ok(true) => {
                            let source = "call_window".to_string();
                            self.inner.set_live_state_of(&id, |m| (m.title, m.title_source) = (Some(t.clone()), Some(source)));
                        }
                        // One was typed since the start, which `m` does not say.
                        Ok(false) => {}
                        Err(e) => tracing::warn!("meeting {id}: not given the title of its call: {e:#}"),
                    }
                    self.inner.emit(CoreEvent::MeetingsChanged);
                    // An excluded meeting (Settings → Privacy) is confidential, whenever its title comes.
                    if let Err(e) = self.inner.confidential_if_excluded(&id, t) {
                        tracing::warn!("meeting {id}: excluded title, but not made confidential: {e:#}");
                    }
                }
            }
            None if active && !was_active && s.audio.auto_detect_calls && !self.title_excluded(title.as_deref()) => {
                // The shortcut is only named where the app registered it (never under Wayland).
                let registered = crate::permissions::app_shortcuts(&self.inner.db).is_some_and(|a| a.global);
                let who = crate::settings::short_app_name(&conf);
                let lang = s.lang();
                let call_title = title.as_deref().map(|t| tr(lang, &format!("« {t} ». "), &format!("“{t}”. "))).unwrap_or_default();
                let start = start_listening_hint(lang, cfg!(target_os = "macos"), registered.then_some(s.audio.shortcuts.toggle.as_str()));
                self.inner.emit(CoreEvent::Notify {
                    title: if conf.browser {
                        tr(lang, "Appel détecté dans le navigateur", "Call detected in the browser")
                    } else {
                        tr(lang, &format!("Appel {who} détecté"), &format!("{who} call detected"))
                    },
                    body: format!("{call_title}{start}"),
                    route: Some("/live".into()),
                });
            }
            _ => {}
        }
    }

    /// Writes a sentence of the meeting, with its speaker.
    pub(super) fn save_segment(&self, m: &Meeting, mut segment: NewSegment, live_speaker: Option<&str>) -> Result<Segment> {
        // Canal « them » : intervenant reconnu en direct (« S3 » → « Eux-3 »), sinon « Eux ».
        let me = segment.channel == "me";
        let live = live_speaker.filter(|_| !me).and_then(crate::sidecar::live_speaker_label);
        segment.speaker = match live.map(|l| shifted(l, self.speaker_offset)) {
            Some(label) => {
                self.inner.db.upsert_speaker(&m.id, &label, None)?;
                label
            }
            None => speaker_of(m, me).to_string(),
        };
        self.inner.db.insert_segment(&segment)
    }

    fn on_segment(&mut self, segment: IncomingSegment<'_>) -> Result<()> {
        if !self.accepting_segments {
            return Ok(());
        }
        let IncomingSegment { ts, t0, t1, channel, text, private, live_speaker } = segment;
        let Some(m) = self.meeting.clone() else { return Ok(()) };
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        if self.records_itself() {
            return self.save_recorded(&m, &IncomingSegment { ts, t0, t1, channel, text, private, live_speaker });
        }
        let t0 = t0.map(|t| t + self.t_offset);
        let t1 = t1.map(|t| t + self.t_offset);
        let (a, b) = (t0.unwrap_or(self.t_max), t1.or(t0).unwrap_or(self.t_max));
        self.t_max = self.t_max.max(b);
        let me = channel == "me";
        let private = me && (private || self.aside);
        let saved = self.save_segment(
            &m,
            NewSegment {
                meeting_id: m.id.clone(),
                ts,
                t0,
                t1,
                channel: if me { "me".into() } else { "them".into() },
                speaker: String::new(),
                text: text.to_string(),
                private,
                is_echo: false,
            },
            live_speaker,
        );
        let seg = match saved {
            Ok(seg) => seg,
            Err(e) => {
                let title = self.inner.tr("⚠️ Phrase non enregistrée", "⚠️ Sentence not saved");
                let body = self.inner.tr(
                    "Une phrase de la réunion n'a pas pu être enregistrée (disque plein ?). La réunion continue.",
                    "A sentence of the meeting could not be saved (disk full?). The meeting goes on.",
                );
                self.report_capture_failure(title, body);
                return Err(e);
            }
        };
        self.clear_capture_failure();
        self.unwritten.written();
        let mut seg = seg;
        if me {
            // Private sentences too: the loudspeaker echo of the call heard while the aside key is
            // held is not part of the request (issue #228). The mark keeps the sentence private.
            if self.echo.check_me(seg.id, a, b, text) {
                self.inner.db.mark_echo(seg.id)?;
                seg.is_echo = true;
                self.echo_ids.insert(seg.id);
            }
        } else {
            for id in self.echo.add_them(a, b, text) {
                self.inner.db.mark_echo(id)?;
                self.echo_ids.insert(id);
                if let Some(updated) = self.inner.db.get_segment(id)? {
                    self.inner.emit(CoreEvent::Segment(updated));
                }
            }
            if let Some(cmd) = self.assembler.observe_them(&self.detector, a) {
                self.handle_assembled(cmd);
            }
        }
        self.inner.emit(CoreEvent::Segment(seg.clone()));
        if me && !seg.is_echo {
            if private {
                // Seuls les apartés déclenchés par le raccourci forment une demande.
                if self.aside || self.aside_flush_at.is_some() {
                    self.aside_buf.push((seg.id, seg.text.clone()));
                    // Key released: give the call channel's copy of an echo time to arrive.
                    if let Some(at) = self.aside_flush_at {
                        self.aside_flush_at = Some(at.max(Instant::now() + ASIDE_ECHO_GUARD));
                    }
                }
            } else {
                let u = Utterance { id: seg.id, t0: a, t1: b, text: seg.text.clone() };
                for cmd in self.assembler.push_me(&self.detector, &u, Instant::now()) {
                    self.handle_assembled(cmd);
                }
            }
        }
        Ok(())
    }

    /// Notes next to the recording when the aside started or ended in it: what was said meanwhile
    /// is left out of the kept audio, written or not (#1449).
    fn on_aside(&mut self, on: bool, t: f64) {
        let Some(m) = &self.meeting else { return };
        let Some(dir) = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &m.id) else { return };
        if self.accepting_segments
            && let Err(e) = recording::note_aside(&dir, t + self.t_offset, on)
        {
            tracing::warn!("aside of meeting {} not noted next to its recording: {e}", m.id);
        }
    }

    pub(super) fn handle_assembled(&mut self, a: Assembled) {
        if a.segment_ids.iter().any(|id| self.echo_ids.contains(id)) {
            return;
        }
        let Some(d) = a.detection else { return };
        let Some(m) = &self.meeting else { return };
        self.signal_command();
        if let Err(e) = create_request(&self.inner, Some(&m.id), "voice", d.intent, &d.query, d.verb.as_deref(), &a.segment_ids) {
            tracing::warn!("commande vocale non créée : {e:#}");
        }
    }

    pub(super) fn flush_aside(&mut self) {
        self.aside_flush_at = None;
        // Sentences found to be an echo of the call after they were buffered are left out.
        let echo_ids = &self.echo_ids;
        self.aside_buf.retain(|(id, _)| !echo_ids.contains(id));
        if self.aside_buf.is_empty() {
            return;
        }
        let ids: Vec<i64> = self.aside_buf.iter().map(|(i, _)| *i).collect();
        let text = self.aside_buf.iter().map(|(_, t)| t.as_str()).collect::<Vec<_>>().join(" ");
        self.aside_buf.clear();
        let Some(m) = &self.meeting else { return };
        if let Some(d) = self.detector.detect_aside(&text) {
            self.signal_command();
            if let Err(e) = create_request(&self.inner, Some(&m.id), "hotkey", d.intent, &d.query, d.verb.as_deref(), &ids) {
                tracing::warn!("demande en aparté non créée : {e:#}");
            }
        }
    }

    pub(super) async fn on_tick(&mut self) {
        self.close_stale_if_idle().await;
        let now = Instant::now();
        if let Some(a) = self.assembler.tick(&self.detector, now) {
            self.handle_assembled(a);
        }
        if self.aside_flush_at.map(|t| now >= t).unwrap_or(false) && !self.aside {
            self.flush_aside();
        }
        if self.end_at.map(|t| now >= t).unwrap_or(false)
            && let Err(e) = self.stop_by_user().await
        {
            tracing::error!("fin de réunion : {e:#}");
        }
        self.save_again(now);
        self.update_call_end(now);
        self.expire_calendar_request(now);
        self.check_dictation_cap(now);
        if self.restart_at.map(|t| now >= t).unwrap_or(false) && self.sidecar.is_none() {
            self.restart_at = None;
            self.start_sidecar().await;
        }
    }
}

/// `Eux-2` shifted by 3 is `Eux-5`.
fn shifted(label: String, offset: u32) -> String {
    match label.strip_prefix("Eux-").and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if offset > 0 => format!("Eux-{}", n.saturating_add(offset)),
        _ => label,
    }
}

/// End of the "call detected" notification: where to start listening. The icon is in the menu
/// bar on macOS, in the system tray on Linux; the toggle shortcut is named only when given (it
/// works) and set.
pub(super) fn start_listening_hint(lang: &str, macos: bool, shortcut: Option<&str>) -> String {
    let shortcut = shortcut.map(str::trim).filter(|s| !s.is_empty());
    match (macos, shortcut) {
        (true, Some(k)) => tr(
            lang,
            &format!("Démarrer l'écoute : icône Khairan dans la barre de menus ou {k}."),
            &format!("Start listening: Khairan icon in the menu bar or {k}."),
        ),
        (true, None) => {
            tr(lang, "Démarrer l'écoute : icône Khairan dans la barre de menus.", "Start listening: Khairan icon in the menu bar.")
        }
        (false, Some(k)) => tr(
            lang,
            &format!("Démarrer l'écoute : icône Khairan dans la zone de notification ou {k}."),
            &format!("Start listening: Khairan icon in the system tray or {k}."),
        ),
        (false, None) => {
            tr(lang, "Démarrer l'écoute : icône Khairan dans la zone de notification.", "Start listening: Khairan icon in the system tray.")
        }
    }
}
