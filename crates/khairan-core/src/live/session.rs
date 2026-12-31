//! Session lifecycle: sidecar process, meeting creation, start and end.

use super::from_recording::Unwritten;
use super::post_meeting::diarize_file;
use super::*;
use crate::model::JobKind;

impl Session {
    pub(super) async fn run(&mut self, mut cmds: mpsc::UnboundedReceiver<LiveCmd>) {
        // The sidecar first: a meeting left live by a crash is then diarized from its recording.
        self.start_sidecar().await;
        self.close_stale_if_idle().await;
        self.record_capture();
        let mut tick = tokio::time::interval(Duration::from_millis(250));
        // The turns missed while the computer slept (Windows) are not made up for.
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                c = cmds.recv() => match c {
                    Some(LiveCmd::Shutdown) | None => break,
                    Some(c) => self.on_cmd(c).await,
                },
                ev = recv_opt(&mut self.events) => match ev {
                    Some(ev) => self.on_event(ev).await,
                    None => self.on_sidecar_exit(),
                },
                _ = tick.tick() => self.on_tick().await,
            }
            self.record_capture();
        }
        if self.meeting.is_some() {
            let _ = self.end_meeting().await;
        }
        if let Some(sc) = self.sidecar.take() {
            sc.shutdown().await;
        }
    }

    /// Writes the state of this process's capture in `runtime.capture` for `khairan doctor` on
    /// the command line (`docs/contracts.md` §1), only when it changed. Without a helper
    /// (`khairan serve`), only the heartbeat owner writes: the app's record is left to it.
    /// A record that cannot be written is tried again at the next change or a minute later.
    pub(super) fn record_capture(&mut self) {
        let helper = self.inner.sidecar_spec.as_ref().map(|s| s.program.clone());
        if helper.is_none() && !self.inner.owns_heartbeat.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let (state, error) = {
            let live = self.inner.live_state.lock().unwrap_or_else(|e| e.into_inner());
            let state = if helper.is_some() { live.sidecar.clone() } else { "none".into() };
            let error = live.last_error.clone().filter(|_| state == "error");
            (state, error)
        };
        let record = CaptureRecord { pid: std::process::id(), state, error, helper };
        if self.recorded_capture.as_ref() == Some(&record)
            || self.capture_write_failed.as_ref().is_some_and(|(r, at)| *r == record && at.elapsed() < Duration::from_secs(60))
        {
            return;
        }
        match serde_json::to_string(&record).map_err(Into::into).and_then(|v| self.inner.db.set_runtime(CAPTURE_KEY, &v)) {
            Ok(()) => {
                self.recorded_capture = Some(record);
                self.capture_write_failed = None;
            }
            Err(e) => {
                // Logged once, until a write succeeds again.
                if self.capture_write_failed.is_none() {
                    tracing::warn!("capture state not recorded: {e:#}");
                }
                // The database may still hold the former record: it is written again even if the
                // state goes back to it.
                self.recorded_capture = None;
                self.capture_write_failed = Some((record, Instant::now()));
            }
        }
    }

    /// Closes the meeting left live by a crash when one is due and this session records none
    /// (the meeting it records is not stale, and would hide the older one).
    pub(super) async fn close_stale_if_idle(&mut self) {
        if !self.close_stale || self.meeting.is_some() {
            return;
        }
        self.close_stale = false;
        if let Err(e) = self.close_stale_meeting().await {
            tracing::warn!("recovery of the meeting left live by a crash failed: {e:#}");
        }
    }

    /// Closes the meeting left live by a crash, a forced quit or a power loss at its last
    /// sentence, with its recordings finalized, then queues its end-of-meeting processing.
    async fn close_stale_meeting(&mut self) -> Result<()> {
        let Some(m) = self.inner.db.live_meeting()? else { return Ok(()) };
        let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &m.id).filter(|d| d.is_dir());
        // Before the repair, which writes in the file: the recorder inside the app may be far ahead of the text.
        let heard = dir.as_deref().filter(|_| self.records_itself()).and_then(recording::last_written);
        if let Some(dir) = dir.clone()
            && let Err(e) = tokio::task::spawn_blocking(move || recording::repair_interrupted_recordings(&dir)).await
        {
            tracing::warn!("recordings of meeting {} not repaired: {e}", m.id);
        }
        let last_ts = if heard.is_some() { heard } else { self.inner.db.last_segment_ts(&m.id)? };
        // What a computer heard may be in its recording only, which says how long it listened.
        let unwritten = !self.records_itself() && (last_ts.is_none() || dir.as_deref().is_some_and(recording::is_unwritten));
        let end_s = match dir.filter(|_| unwritten) {
            Some(dir) => ["me.wav", "them.wav"].iter().filter_map(|f| recording::seconds(&dir.join(f))).reduce(f64::max).map(f64::floor),
            None => self.inner.db.max_segment_end_s(&m.id)?,
        };
        let ended_at = stale_meeting_end(&m.started_at, last_ts.as_deref(), end_s);
        self.inner.db.end_meeting(&m.id, &ended_at)?;
        tracing::info!("meeting {} left live closed at {ended_at}", m.id);
        self.left = Some(m.id.clone());
        if let Err(e) = self.after_end(&m, Ended { unwritten, ..Default::default() }) {
            tracing::warn!("meeting {} closed at {ended_at}, but its processing was not queued: {e:#}", m.id);
        }
        Ok(())
    }

    pub(super) async fn start_sidecar(&mut self) {
        let (recorder, spec) = (self.inner.recorder.clone(), self.inner.sidecar_spec.clone());
        if recorder.is_none() && spec.is_none() {
            self.inner.set_live_state(|s| s.sidecar = "missing".into());
            return;
        }
        // One that was not there is tried again without a word.
        if !self.no_program {
            self.inner.set_live_state(|s| s.sidecar = "starting".into());
        }
        let spec = spec.unwrap_or(SidecarSpec { program: String::new(), args: vec![] });
        let started = recorder.map_or_else(|| SidecarProcess::spawn(&spec.program, &spec.args), |r| Ok(SidecarProcess::inside(&r)));
        match started {
            Ok((p, rx)) => {
                self.sidecar = Some(p);
                self.events = Some(rx);
                self.no_program = false;
                let failure = self.capture_failure.clone();
                self.inner.set_live_state(|s| {
                    s.sidecar = "running".into();
                    s.last_error = failure;
                });
                self.send_watch(true);
                self.send_hotkeys(true);
                self.input_device = self.inner.settings().audio.input_device;
                // Reprise d'une capture interrompue.
                if self.capturing
                    && let Err(e) = self.send_start().await
                {
                    let message = self.inner.tr("Reprise de l'enregistrement impossible", "Cannot resume recording");
                    self.inner.set_live_state(|s| s.last_error = Some(format!("{message}: {e:#}")));
                }
                if self.mic_muted {
                    self.send(SidecarCommand::Mute { on: true });
                }
                // The new process is out of aside: told again, after `start`.
                if self.capturing && self.aside {
                    self.send(SidecarCommand::Aside { on: true });
                }
                if self.capturing && self.paused {
                    self.send(SidecarCommand::Pause);
                }
            }
            Err(e) => {
                let missing = !std::path::Path::new(&spec.program).exists() && crate::paths::resolve_program(&spec.program).is_err();
                let (title, why) = self.cannot_listen();
                self.inner.set_live_state(|s| {
                    s.sidecar = if missing { "missing".into() } else { "error".into() };
                    s.last_error = Some(format!("{title}. {why} ({})", e.root_cause()));
                });
                if !std::mem::replace(&mut self.no_program, true) {
                    tracing::error!("the program that listens does not start: {}", crate::i18n_messages::for_log(&format!("{e:#}")));
                    self.inner.emit(CoreEvent::Notify { title, body: why, route: Some("/settings?section=audio".into()) });
                }
                self.restart_at = Some(Instant::now() + self.backoff);
                self.backoff = (self.backoff * 2).min(Duration::from_secs(60));
            }
        }
    }

    /// What the user reads when the program that listens is not there, or when the system does not open it: a title, then what to do.
    fn cannot_listen(&self) -> (String, String) {
        let title = self.inner.tr("Khairan ne peut pas écouter", "Khairan cannot listen");
        let why = if cfg!(windows) {
            self.inner.tr(
                "Windows ne trouve pas son programme khairan-audio.exe ou refuse de l'ouvrir, sans doute à cause d'un antivirus. Autorisez ce programme, réinstallez Khairan s'il a été supprimé, puis réessayez.",
                "Windows does not find its program khairan-audio.exe or refuses to open it, probably because of an antivirus. Allow this program, reinstall Khairan if it was deleted, then try again.",
            )
        } else {
            self.inner.tr(
                "Son programme khairan-audio est introuvable ou ne s'ouvre pas. Réinstallez Khairan, puis réessayez.",
                "Its program khairan-audio is missing or does not open. Reinstall Khairan, then try again.",
            )
        };
        (title, why)
    }

    /// Before a meeting or a dictation that nothing would hear, or a recording that nothing would read. A program that is not running
    /// is started first, without waiting for its next try: the user may have just put it back, and after a few stops that try is a
    /// minute away.
    ///
    /// # Errors
    ///
    /// Fails, with what to do, when the program that listens is not there or does not open.
    pub(super) async fn program_to_listen(&mut self) -> Result<()> {
        if self.sidecar.is_none() && (self.inner.recorder.is_some() || self.inner.sidecar_spec.is_some()) {
            self.start_sidecar().await;
        }
        if self.no_program {
            let (title, why) = self.cannot_listen();
            let said = format!("{title}. {why}");
            return Err(anyhow!(said));
        }
        Ok(())
    }

    pub(super) fn send(&self, cmd: SidecarCommand) -> bool {
        match &self.sidecar {
            Some(s) => {
                s.send(cmd);
                true
            }
            None => false,
        }
    }

    async fn send_start(&mut self) -> Result<()> {
        if self.sidecar.is_none() {
            return Ok(());
        }
        self.rest_waits();
        let s = self.inner.settings();
        let Some(m) = &self.meeting else { return Ok(()) };
        let mut vocab = vec![s.voice.wake_word.clone()];
        vocab.extend(s.audio.vocabulary.iter().cloned());
        let dir = crate::paths::cache_dir().join(&m.id);
        let (resume_dir, last_end) = (dir.clone(), self.t_max);
        let (lang, aside) = (self.inner.lang(), self.aside);
        let recorded = tokio::task::spawn_blocking(move || {
            crate::paths::create_private_dir(&resume_dir)?;
            let offset = recording::prepare_resume(&resume_dir, last_end, lang)?;
            // An aside the sidecar noted and that goes on (it restarted) covers the new part from
            // its start, before the new sidecar says so.
            let goes_on = aside && recording::aside_open(&resume_dir);
            let noted = recording::note_opened(&resume_dir, offset)
                .and_then(|()| if goes_on { recording::note_aside(&resume_dir, offset, true) } else { Ok(()) });
            if let Err(e) = noted {
                tracing::warn!("journal of the recording not written: {e}");
            }
            anyhow::Ok(offset)
        })
        .await
        .with_context(|| self.inner.tr("préparation de l'enregistrement", "prepare recording task"))??;
        // The recorder inside the app tells every time in seconds of the recording, and writes the text from the disk:
        // what was not written yet when the capture stopped is.
        let text_from = self.records_itself().then_some(self.t_max.max(recording::recorded_from(&dir)));
        self.t_offset = if text_from.is_some() { 0.0 } else { recorded };
        self.accepting_segments = false;
        // Son capté : celui de l'app de l'appel ; sans appel connu, toutes les apps surveillées ;
        // en présentiel, aucune app (micro seul).
        let room = m.in_person();
        let apps = if room { vec![] } else { m.call_app.clone().into_iter().collect() };
        self.send(SidecarCommand::Start {
            vocabulary: vocab,
            silence_ms: s.audio.silence_ms,
            keep_audio: true,
            audio_dir: dir.display().to_string(),
            apps,
            input_device: s.audio.input_device.clone(),
            room,
            language: crate::report::text_language(&self.inner, m)?,
            text_from,
        });
        Ok(())
    }

    /// Commande vocale détectée : signal discret joué par le sidecar sur la sortie choisie
    /// (jamais dans le son de l'appel) ; sans sidecar, l'app peut le jouer elle-même.
    pub(super) fn signal_command(&self) {
        let played = self.play_cue("detect");
        self.inner.emit(CoreEvent::CommandDetected { played });
    }

    /// Sends the sidecar the call apps to watch. With `always` false (a settings change) the list
    /// goes only when it differs from the last one sent: every change in Settings is saved as it is
    /// made (#1268).
    pub(super) fn send_watch(&mut self, always: bool) {
        let apps = watch_list(&self.inner.settings().audio);
        if !always && self.sent_watch.as_ref() == Some(&apps) {
            return;
        }
        if self.send(SidecarCommand::Watch { apps: apps.clone() }) {
            self.sent_watch = Some(apps);
        }
    }

    /// Sends the double-press shortcuts (the others stay with the app). With `always` false (a
    /// settings change) the list goes only when it differs from the last one sent: each sidecar
    /// ends a held shortcut when it gets a list. Without a sidecar the ids stay as they were: the
    /// next start sends the list again.
    pub(super) fn send_hotkeys(&mut self, always: bool) {
        let keys = crate::settings::sidecar_bindings(&self.inner.settings().audio.shortcuts);
        if !always && self.sent_hotkeys.as_ref() == Some(&keys) {
            return;
        }
        if self.send(SidecarCommand::Hotkeys { keys: keys.clone() }) {
            self.hotkey_ids = keys.iter().map(|k| k.id.clone()).collect();
            self.sent_hotkeys = Some(keys);
            // A binding that left the list reports no key up any more: end it here.
            let gone: Vec<String> = self.held_hotkeys.iter().filter(|id| !self.hotkey_ids.contains(*id)).cloned().collect();
            for id in gone {
                self.held_hotkeys.remove(&id);
                self.inner.emit(CoreEvent::Hotkey { id, pressed: false });
            }
        }
    }

    /// Ends the hold shortcuts still down (the sidecar restarted or exited), so that nothing
    /// stays on (the aside).
    pub(super) fn release_hotkeys(&mut self) {
        for id in std::mem::take(&mut self.held_hotkeys) {
            self.inner.emit(CoreEvent::Hotkey { id, pressed: false });
        }
    }

    pub(super) fn current_call(&self) -> Option<&(String, Option<String>)> {
        self.calls.last()
    }

    pub(super) fn publish_call_state(&self) {
        let s = self.inner.settings();
        let st = match self.current_call() {
            Some((app, title)) => crate::events::CallState {
                active: true,
                app: Some(app.clone()),
                app_name: Some(s.audio.call_app(app).map(|a| a.name.clone()).unwrap_or_else(|| app.clone())),
                title: title.clone(),
            },
            None => crate::events::CallState::default(),
        };
        self.inner.set_live_state(|l| l.call = st);
    }

    pub(super) fn title_excluded(&self, title: Option<&str>) -> bool {
        title.is_some_and(|t| self.inner.settings().privacy.title_excluded(t))
    }

    pub(super) async fn create_meeting(
        &mut self,
        title: Option<String>,
        source: &str,
        call_app: Option<String>,
        project_id: Option<i64>,
    ) -> Result<Meeting> {
        self.program_to_listen().await?;
        let s = self.inner.settings();
        let now = jiff::ZonedDateTime::now();
        let call_title = self.current_call().and_then(|c| c.1.clone()).or_else(|| title.clone());
        // Réunion prévue à cette heure-ci : on la reprend (contexte, documents, participants).
        // Not when the user typed another title: that is another meeting (#234).
        let due = if self.records_itself() {
            None
        } else {
            self.inner.db.due_planned_meeting(&now, crate::planning::DUE_BEFORE, crate::planning::DUE_AFTER)?
        };
        if let Some(p) = due.filter(|p| source != "user" || title.as_deref().is_none_or(|t| same_meeting_title(t, p.title.as_deref()))) {
            return self.take_up(&p, &now, call_app, project_id, call_title).await;
        }
        let id = self.inner.db.new_meeting_id(&now, title.as_deref())?;
        let m = Meeting {
            id,
            title: Some(title.clone().unwrap_or_else(|| inferred_title(&now, s.lang()))),
            title_source: Some(if title.is_some() { source.to_string() } else { "inferred".into() }),
            started_at: khairan_protocol::iso8601(&now),
            ended_at: None,
            status: "live".into(),
            // Réunion exclue (Réglages → Confidentialité) : écoute possible, mais aucune IA.
            confidential: self.next_confidential || self.title_excluded(title.as_deref()),
            agent_provider: None,
            agent_session_id: None,
            correlation: Some(s.correlation.mode),
            call_app,
            project_id,
        };
        let flagged = self.inner.db.insert_meeting(&m)?;
        self.inner.notes_flagged(flagged);
        // Read again: a confidential project makes it confidential.
        let m = self.inner.db.get_meeting(&m.id)?.context("réunion introuvable")?;
        self.begin_created(m, call_title).await
    }

    /// The planned meeting `p` becomes the one listened to.
    async fn take_up(
        &mut self,
        p: &Meeting,
        now: &jiff::ZonedDateTime,
        call_app: Option<String>,
        project_id: Option<i64>,
        call_title: Option<String>,
    ) -> Result<Meeting> {
        let started = khairan_protocol::iso8601(now);
        // A planned meeting of a confidential project (or moved into one) is confidential, and so
        // are the one the user asked to keep so before it started and an excluded meeting
        // (Settings → Privacy).
        let confidential = self.next_confidential || self.title_excluded(p.title.as_deref());
        let withdrawn = self.inner.db.activate_planned(&p.id, &started, call_app.as_deref(), project_id, confidential)?;
        self.inner.settle(&withdrawn);
        let m = self.inner.db.get_meeting(&p.id)?.context("réunion prévue introuvable")?;
        // The id, not the title: khairan.log ends up in bug reports.
        tracing::info!("planned meeting {} resumed", m.id);
        self.begin_created(m, call_title).await
    }

    /// Listens to the planned meeting `id`, whatever its time, which only changes once nothing prevents it.
    pub(super) async fn start_planned(&mut self, id: &str, in_person: bool) -> Result<Meeting> {
        match &self.meeting {
            // Asked for twice.
            Some(m) if m.id == id => return Ok(m.clone()),
            Some(_) => bail!("une écoute est déjà en cours"),
            None => {}
        }
        let p = self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        if p.status != "planned" {
            bail!("cette réunion n'est pas une réunion prévue");
        }
        self.program_to_listen().await?;
        let (app, call_title) = self.current_call().cloned().unzip();
        // A phone hears the room, and nothing of a call.
        let heard = if in_person || self.records_itself() { Some(crate::model::ROOM.to_string()) } else { app };
        self.take_up(&p, &jiff::ZonedDateTime::now(), heard, None, call_title.flatten()).await
    }

    /// Starts a meeting created as the user asked. "Confidential", ticked before listening, is only
    /// used up by a meeting that did start: it still holds for the next try.
    async fn begin_created(&mut self, m: Meeting, call_title: Option<String>) -> Result<Meeting> {
        // Before the recorder is told what to write.
        if let Some(language) = &self.next_language {
            self.inner.db.set_meeting_language(&m.id, Some(language))?;
        }
        let m = self.begin_meeting(m, Begin::New { call_title }).await?;
        self.next_confidential = false;
        self.next_language = None;
        Ok(m)
    }

    /// Resumes the meeting the user just stopped: the same meeting goes on, and what its end had
    /// queued or started is withdrawn, to run again over all of it at the next stop.
    ///
    /// # Errors
    ///
    /// Fails while listening, and when the meeting can no longer be resumed
    /// (`Inner::resumable_until`).
    pub(super) async fn resume_meeting(&mut self, id: &str) -> Result<Meeting> {
        if self.meeting.is_some() {
            bail!("une écoute est déjà en cours");
        }
        let m = self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        if self.inner.resumable_until(&m)?.is_none() {
            bail!("cette réunion ne peut plus être reprise");
        }
        self.listen_again(m).await
    }

    /// Goes on with the meeting left live by the process before this one, that this one has closed.
    ///
    /// # Errors
    ///
    /// Fails while listening, and when nothing was left.
    pub(super) async fn resume_left(&mut self) -> Result<Meeting> {
        if self.meeting.is_some() {
            bail!("une écoute est déjà en cours");
        }
        let id = self.left.clone().context("aucune réunion à reprendre")?;
        let m = self.inner.db.get_meeting(&id)?.context("réunion introuvable")?;
        self.listen_again(m).await
    }

    /// `m` is over and nothing is listened to: it goes on.
    async fn listen_again(&mut self, m: Meeting) -> Result<Meeting> {
        self.program_to_listen().await?;
        let id = m.id.as_str();
        let t_max = self.inner.db.max_segment_end_s(id)?.unwrap_or(0.0).max(0.0);
        let said = self.inner.db.segments(id, true, true)?;
        let speaker_offset = said.iter().filter_map(|s| s.speaker.strip_prefix("Eux-")?.parse::<u32>().ok()).max().unwrap_or(0);
        let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), id).context("identifiant de réunion invalide")?;
        let recorded = ["me.wav", "them.wav"].iter().any(|f| recording::holds_samples(&dir.join(f)));
        // Read before the job that was to write it is withdrawn.
        let unwritten = recorded && self.inner.db.recorded_here(id)?.is_some_and(|here| here.text != crate::context::TextState::Written);
        // The recording is gone (retention): what is appended starts after the silence standing for
        // the sentences already there, which are not transcribed again from it.
        if !recorded && t_max > 0.0 {
            crate::paths::create_private_dir(&dir)?;
            recording::mark_recorded_from(&dir, t_max)?;
        }
        if unwritten {
            recording::mark_unwritten(&dir);
        }
        post_meeting::mark_resumed(&dir, speaker_offset);
        // Live before the recording is touched: nothing deletes the audio of a live meeting.
        self.inner.db.reopen_meeting(id)?;
        // "Confidential", ticked before listening again, applies to what is about to be said.
        if self.next_confidential {
            match self.inner.db.change_confidentiality(id, true) {
                Ok(withdrawn) => self.inner.settle(&withdrawn),
                Err(e) => {
                    self.inner.db.restore_ended_meeting(id, m.ended_at.as_deref(), &m.status)?;
                    return Err(e);
                }
            }
        }
        let fresh = self.inner.db.get_meeting(id)?.context("réunion introuvable")?;
        let how = Begin::Resume { t_max, speaker_offset, unwritten, ended_at: m.ended_at.clone(), status: m.status.clone() };
        let resumed = self.begin_meeting(fresh, how).await?;
        self.next_confidential = false;
        tracing::info!("meeting {id} resumed after its stop");
        Ok(resumed)
    }

    /// Démarre la capture pour une réunion (nouvelle, prévue ou reprise) ; pour une réunion qui
    /// commence, rattache les invités du calendrier en arrière-plan.
    async fn begin_meeting(&mut self, m: Meeting, how: Begin) -> Result<Meeting> {
        let (t_max, speaker_offset) = match &how {
            Begin::New { call_title } => {
                let inner = self.inner.clone();
                let (id, call_title) = (m.id.clone(), call_title.clone());
                self.inner.tasks.spawn(async move {
                    if let Err(e) = crate::planning::link_calendar(&inner, &id, call_title.as_deref()).await {
                        tracing::warn!("calendar event not linked to meeting {id}: {e:#}");
                    }
                });
                (0.0, 0)
            }
            // It keeps the event and the participants it had.
            Begin::Resume { t_max, speaker_offset, .. } => (*t_max, *speaker_offset),
        };
        self.clear_capture_failure();
        self.clear_sidecar_failure();
        self.left = None;
        self.meeting = Some(m.clone());
        self.capturing = true;
        self.assembler = CommandAssembler::new();
        self.echo = EchoFilter::new();
        self.echo_ids.clear();
        self.t_offset = t_max;
        self.t_max = t_max;
        self.speaker_offset = speaker_offset;
        self.end_at = None;
        self.unwritten = Unwritten::new(matches!(how, Begin::Resume { unwritten: true, .. }));
        // A meeting always starts out of aside: the session's flag goes with the published one.
        self.aside = false;
        self.aside_flush_at = None;
        self.aside_buf.clear();
        // A stand-alone dictation still recording holds the microphone on its own: it ends here,
        // before `start`, and its words are transcribed into its note as if the user had stopped
        // it. The meeting neither opens the microphone a second time nor records the dictated
        // words, and nothing said is lost (a dictation started during a meeting is unaffected:
        // there is no meeting here).
        self.handoff_dictation_for_stop();
        if let Err(error) = self.send_start().await {
            // No Start was sent. Release the failed meeting so a later Start can
            // retry after the recording directory becomes writable again.
            self.capturing = false;
            self.accepting_segments = false;
            self.meeting = None;
            match how {
                Begin::New { .. } => {
                    self.inner.db.end_meeting(&m.id, &now_iso())?;
                    self.inner.db.set_meeting_status(&m.id, "error")?;
                }
                Begin::Resume { ended_at, status, .. } => self.inner.db.restore_ended_meeting(&m.id, ended_at.as_deref(), &status)?,
            }
            self.inner.emit(CoreEvent::MeetingsChanged);
            return Err(error);
        }
        // The capture runs from here on: what follows is best effort, so a database error cannot
        // leave a recording meeting reported as not started, with a stale live state.
        // A recording import running would compete with live transcription, which cannot be
        // redone: it is cancelled, without waiting for its sidecar to stop (#954).
        crate::recording_import::cancel_for_listening(&self.inner);
        self.leave_file();
        // The window of the previous stop is no longer wanted, and no other meeting can be resumed
        // (a key left behind is harmless: nothing is resumable while a meeting is live, and the
        // next stop overwrites it).
        self.inner.stop_prompt.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Err(e) = self.inner.db.delete_runtime(crate::core::RESUMABLE) {
            tracing::warn!("resumable meeting not cleared after starting meeting {}: {e:#}", m.id);
        }
        if matches!(how, Begin::Resume { .. })
            && let Err(e) = self.inner.supersede_post_meeting_work(&m.id)
        {
            tracing::warn!("queued processing of resumed meeting {} not withdrawn: {e:#}", m.id);
        }
        // A new meeting keeps its audio when the settings say so, never a confidential one (D-004).
        if matches!(how, Begin::New { .. })
            && self.inner.settings().privacy.keep_meeting_audio
            && !m.confidential
            && let Err(e) = self.inner.db.keep_meeting_audio(&m.id)
        {
            tracing::warn!("meeting {} will not keep its audio: {e:#}", m.id);
        }
        let keep_audio = match self.inner.db.meeting_audio(&m.id) {
            Ok(row) => row.is_some(),
            Err(e) => {
                tracing::warn!("whether meeting {} keeps its audio is unknown: {e:#}", m.id);
                false
            }
        };
        let mc = m.clone();
        self.inner.set_live_state(|st| {
            st.state = "listening".into();
            st.meeting = Some(mc);
            st.aside = false;
            st.keep_audio = keep_audio;
        });
        // The call the meeting started from is active from now on: the call-end watch learns it now.
        self.update_call_end(Instant::now());
        self.inner.emit(CoreEvent::MeetingsChanged);
        if matches!(how, Begin::New { .. })
            && let Some(pid) = m.project_id
            && let Err(e) = crate::action_check::remind_overdue(&self.inner, pid)
        {
            tracing::warn!("overdue actions of project {pid} not reminded: {e:#}");
        }
        Ok(m)
    }

    /// The user stopped listening (window, menu bar, island, shortcut, voice): once the meeting
    /// has ended, the interface is asked to show the window offering context and the summary. A
    /// quit, a shutdown or a recovery ends the meeting with [`Session::end_meeting`] instead.
    pub(super) async fn stop_by_user(&mut self) -> Result<()> {
        // Without room left on a phone, the meeting ends the same way, but not by the user's hand.
        self.user_stop = self.meeting.is_some() && !self.no_space;
        self.end_meeting().await
    }

    pub(super) async fn end_meeting(&mut self) -> Result<()> {
        self.end_meeting_with_timeout(Duration::from_secs(5)).await
    }

    pub(super) async fn end_meeting_with_timeout(&mut self, drain_timeout: Duration) -> Result<()> {
        if self.meeting.is_none() {
            return Ok(());
        }
        self.end_at = None;
        // Finish any active dictation recording BEFORE stopping the meeting capture so its
        // samples are handed off to transcription instead of being lost.
        self.handoff_dictation_for_stop();
        if self.send(SidecarCommand::Stop) {
            // Own the meeting until the sidecar drains. Commands, including the next
            // Start, stay queued while final segments are persisted to this meeting:
            // the UI shows `processing` and does not offer to start another one.
            self.ending = true;
            self.inner.set_live_state(|st| st.state = "processing".into());
            let deadline = tokio::time::Instant::now() + drain_timeout;
            loop {
                match tokio::time::timeout_at(deadline, recv_opt(&mut self.events)).await {
                    Ok(Some(SidecarEvent::State { state })) if state == "stopped" => break,
                    Ok(Some(event)) => self.on_event(event).await,
                    Ok(None) => {
                        self.on_sidecar_exit();
                        break;
                    }
                    Err(_) => {
                        // Without a drain boundary the process cannot be reused: it
                        // could still emit A's segments after B acknowledges Start.
                        self.retire_draining_sidecar().await;
                        break;
                    }
                }
            }
        }
        self.ending = false;
        self.capturing = false;
        self.accepting_segments = false;
        if let Some(a) = self.assembler.flush(&self.detector) {
            self.handle_assembled(a);
        }
        self.flush_aside();
        self.clear_capture_failure();
        let Some(m) = self.meeting.take() else { return Ok(()) };
        self.inner.live_dictated_memos.lock().unwrap_or_else(|e| e.into_inner()).remove(&m.id);
        if self.records_itself() {
            self.leave_unsaved(&m);
        }
        // Neither the recorder nor a sidecar that has died wrote in the header all that the recording holds.
        if self.records_itself() || self.sidecar.is_none() {
            self.complete_recording(&m.id).await;
        }
        let ended = self.inner.db.end_meeting(&m.id, &now_iso());
        self.clear_notices();
        // Published even if the write failed: the session no longer holds the meeting, and a
        // state left `processing` would keep the UI's start button disabled.
        self.inner.set_live_state(|st| {
            st.state = "idle".into();
            st.meeting = None;
            st.aside = false;
            st.call_ended = false;
            st.keep_audio = false;
            st.recorded_s = None;
            st.interrupted = None;
            st.space_left_s = None;
            st.levels = Levels { me: -90.0, them: -90.0 };
        });
        self.call_end_notice = None;
        ended?;
        self.aside = false;
        self.paused = false;
        // Réunion suivante : micro rétabli (comme dans l'app de visio).
        if self.mic_muted {
            self.mic_muted = false;
            self.send(SidecarCommand::Mute { on: false });
            self.inner.set_live_state(|s| s.mic_muted = false);
        }
        let how = Ended {
            by_user: std::mem::take(&mut self.user_stop),
            no_space: std::mem::take(&mut self.no_space),
            unwritten: std::mem::take(&mut self.unwritten).something(),
        };
        self.after_end(&m, how)
    }

    async fn retire_draining_sidecar(&mut self) {
        if let Some(sidecar) = self.sidecar.take() {
            let shutdown = sidecar.shutdown();
            tokio::pin!(shutdown);
            let mut draining = true;
            loop {
                tokio::select! {
                    _ = &mut shutdown => break,
                    event = recv_opt(&mut self.events), if draining => {
                        match event {
                            Some(SidecarEvent::State { state }) if state == "stopped" => draining = false,
                            Some(event) => self.on_event(event).await,
                            None => draining = false,
                        }
                    }
                }
            }
            if draining {
                // Process exit can be observed before the stdout reader forwards its
                // last buffered lines. Keep A's ownership while that reader finishes.
                let deadline = tokio::time::Instant::now() + Duration::from_millis(250);
                while let Ok(Some(event)) = tokio::time::timeout_at(deadline, recv_opt(&mut self.events)).await {
                    if matches!(&event, SidecarEvent::State { state } if state == "stopped") {
                        break;
                    }
                    self.on_event(event).await;
                }
            }
        }
        self.on_sidecar_exit();
    }

    /// After the end: diarization, then the summary when it is written automatically (never for a
    /// confidential meeting without the local AI). What is still to be written of the meeting is
    /// read in its recording first, whatever the settings: it has no other text.
    pub(super) fn after_end(&self, m: &Meeting, how: Ended) -> Result<()> {
        let Ended { by_user, no_space, unwritten } = how;
        if self.records_itself() {
            return self.after_recorded(m, by_user, no_space);
        }
        // The one meeting that may be resumed, until another starts.
        self.inner.db.set_runtime(crate::core::RESUMABLE, &m.id)?;
        let fresh = self.inner.db.get_meeting(&m.id)?.unwrap_or_else(|| m.clone());
        // Its audio is kept now, when keeping is on for it (D-004), a crash recovery included.
        if !fresh.confidential && self.inner.db.meeting_audio(&m.id)?.is_some() {
            crate::meeting_audio::keep_in_background(&self.inner, &m.id);
        }
        let report = self.inner.settings().report.clone();
        // No context window for a confidential meeting (D-001).
        let prompt = by_user && report.ask_context_on_stop && !fresh.confidential;
        let dir = crate::paths::meeting_subdir(&crate::paths::cache_dir(), &m.id);
        let readable = |file: &str| dir.as_deref().is_some_and(|d| recording::has_readable_wav(&d.join(file)));
        let holds_samples = |file: &str| dir.as_deref().is_some_and(|d| recording::holds_samples(&d.join(file)));
        let other = if fresh.in_person() { "them.wav" } else { "me.wav" };
        let from_recording = unwritten && (holds_samples(diarize_file(&fresh)) || (!fresh.in_person() && holds_samples(other)));
        // Confidential: processed only when the local AI writes its summary (D-001).
        if fresh.confidential && !self.inner.confidential_local_summary() && !from_recording {
            self.inner.db.set_meeting_status(&m.id, "done")?;
            // Nothing else to process: with a 0-day retention, its recording goes now.
            self.release_audio(&m.id);
        } else {
            // Writing at once would leave no time to use the window: held until the user is done.
            if prompt && report.auto_summary && report.context_delay_s == 0 {
                let until = crate::db::utc_in(crate::report::STOP_WINDOW_HOLD_S);
                self.inner.summary_holds.lock().unwrap_or_else(|e| e.into_inner()).insert(m.id.clone(), until);
            }
            // The diarize job first retranscribes both channels with the final model.
            let retranscribed = self.inner.settings().final_language().is_some();
            // A diarization still to come queues the summary once it is over.
            let diarizing = self.inner.db.has_job(JobKind::Diarize, &m.id, &["pending", "running"])?;
            // The window offers this summary on request: what it chooses is for the next
            // meetings, even when this one's speakers are still being told apart (#1292).
            let on_request = prompt && !report.auto_summary;
            // Whoever listens on this computer reads its recording again, be it at the next start: a helper that is not there has just
            // died, or Windows ended it before the app as the computer shuts down. `khairan daemon` has none.
            let reads_again = self.inner.sidecar_spec.is_some() && (readable(diarize_file(&fresh)) || (retranscribed && readable(other)));
            if from_recording {
                self.inner.db.enqueue_unwritten_text(&m.id, on_request)?;
            } else if !diarizing && reads_again {
                let payload = match on_request {
                    true => serde_json::json!({ crate::jobs::ON_REQUEST: true }),
                    false => serde_json::json!({}),
                };
                self.inner.db.enqueue_job(JobKind::Diarize, Some(&m.id), &payload)?;
            } else if !diarizing && report.auto_summary {
                let start = crate::report::scheduled_start(&self.inner, &fresh)?;
                self.inner.db.enqueue_report_once(&m.id, start.as_deref())?;
            } else if !diarizing {
                self.inner.db.settle_without_summary(&m.id)?;
                self.release_audio(&m.id);
            }
            self.inner.jobs_notify.notify_one();
            self.inner.emit(CoreEvent::Notify {
                title: self.inner.tr("Réunion terminée", "Meeting ended"),
                body: if from_recording { self.text_to_come() } else { self.ended_body(&fresh, &report) },
                route: Some(format!("/meetings/{}", m.id)),
            });
        }
        self.inner.emit(CoreEvent::MeetingsChanged);
        if prompt {
            *self.inner.stop_prompt.lock().unwrap_or_else(|e| e.into_inner()) = Some(m.id.clone());
            self.inner.emit(CoreEvent::StopPrompt);
        }
        Ok(())
    }

    pub(super) fn release_audio(&self, meeting_id: &str) {
        if let Err(e) = crate::maintenance::release_audio_if_done(&self.inner, meeting_id) {
            tracing::warn!("cannot tell whether the audio of meeting {meeting_id} may be deleted: {e:#}");
        }
    }

    fn text_to_come(&self) -> String {
        self.inner.tr(
            "Son texte sera écrit depuis l'enregistrement, dès que le modèle de transcription sera prêt.",
            "Its text will be written from the recording as soon as the transcription model is ready.",
        )
    }

    /// Body of the "Meeting ended" notification: it promises a summary only when one is written
    /// automatically.
    fn ended_body(&self, m: &Meeting, report: &crate::settings::ReportSettings) -> String {
        let en = self.inner.lang() == "en";
        if !report.auto_summary {
            return match (m.confidential, en) {
                (true, false) => "Cliquez pour rédiger le compte rendu avec l'IA locale.".into(),
                (true, true) => "Click to write the summary with the local AI.".into(),
                (false, false) => "Cliquez pour rédiger le compte rendu ou ajouter du contexte.".into(),
                (false, true) => "Click to write the summary or add context.".into(),
            };
        }
        let delay = report.context_delay_s;
        // The delay counts from the end: a meeting left live by a crash may have ended long ago.
        let waits = delay > 0
            && m.ended_at.as_deref().and_then(khairan_protocol::parse_rfc3339).is_some_and(|end| {
                end.timestamp().checked_add(jiff::SignedDuration::from_secs(i64::from(delay))).is_ok_and(|t| t > jiff::Timestamp::now())
            });
        match (waits, en) {
            // A confidential meeting: no context to add, its summary is the local AI's.
            _ if m.confidential && !en => "Compte rendu par l'IA locale en préparation…".into(),
            _ if m.confidential => "Local AI summary in preparation…".into(),
            (true, false) => {
                format!("Compte rendu dans {} : cliquez pour ajouter du contexte ou des documents.", crate::text::human_delay(delay))
            }
            (true, true) => format!("Summary in {}: click to add context or documents.", crate::text::human_delay(delay)),
            (false, false) => "Compte rendu en préparation…".into(),
            (false, true) => "Preparing the summary…".into(),
        }
    }
}

/// Why a capture starts.
enum Begin {
    /// A new or a planned meeting.
    New { call_title: Option<String> },
    /// A stopped meeting listened to again: where its timeline and speaker labels stand, whether
    /// something said before is not written yet, and what to put back if the capture cannot start.
    Resume { t_max: f64, speaker_offset: u32, unwritten: bool, ended_at: Option<String>, status: String },
}

/// How a meeting ended.
#[derive(Default, Clone, Copy)]
pub(super) struct Ended {
    /// See [`Session::stop_by_user`].
    pub(super) by_user: bool,
    /// The phone has no room left.
    pub(super) no_space: bool,
    /// Something said in it is in its recording only.
    pub(super) unwritten: bool,
}

/// End time of a meeting left live by a crash, a logout or a quit that could not wait: its last
/// sentence, never the next start (which may be the next morning). That is the later of the time
/// the sidecar stamped on the last sentence and the latest sentence end on the recording's
/// timeline counted from the start, written in the start's offset; a time before the start or
/// after now does not count. The start when nothing was transcribed; a start that is not a time is
/// kept as it is (now if empty).
pub(super) fn stale_meeting_end(started_at: &str, last_segment_ts: Option<&str>, max_segment_end_s: Option<f64>) -> String {
    let Some(start) = khairan_protocol::parse_rfc3339(started_at) else {
        return if started_at.is_empty() { now_iso() } else { started_at.to_string() };
    };
    let stamped = last_segment_ts.and_then(khairan_protocol::parse_rfc3339).map(|t| t.timestamp());
    let on_timeline = max_segment_end_s
        .filter(|s| *s > 0.0)
        .and_then(|s| jiff::SignedDuration::try_from_secs_f64(s.ceil()).ok())
        .and_then(|d| start.timestamp().checked_add(d).ok());
    let range = start.timestamp()..=jiff::Timestamp::now();
    [stamped, on_timeline]
        .into_iter()
        .flatten()
        .filter(|t| range.contains(t))
        .max()
        .map_or_else(|| started_at.to_string(), |end| khairan_protocol::iso8601(&end.to_zoned_datetime(start.time_zone().clone())))
}

/// Title of a meeting started without one and without a call window title, in the interface
/// language: « Réunion du 30/11 à 14:05 », "Meeting on Nov 30 at 14:05".
pub(crate) fn inferred_title(now: &jiff::ZonedDateTime, lang: &str) -> String {
    crate::i18n::tr(
        lang,
        &format!("Réunion du {}", now.strftime("%d/%m à %H:%M")),
        &format!("Meeting on {}", now.strftime("%b %-d at %H:%M")),
    )
}

/// A title the user typed names this planned meeting: the same title once dates, numbers and the
/// call app's suffix are left out (`text::title_key`).
fn same_meeting_title(typed: &str, planned: Option<&str>) -> bool {
    let key = crate::text::title_key(typed);
    !key.is_empty() && planned.is_some_and(|p| crate::text::title_key(p) == key)
}
