//! Commands from the app and the CLI (`LiveCmd`).

use super::*;

impl Session {
    pub(super) async fn on_cmd(&mut self, c: LiveCmd) {
        match c {
            LiveCmd::Start { title, in_person, project_id, reply } => {
                let r = match &self.meeting {
                    Some(m) => Ok(m.clone()),
                    // A phone hears the room, and nothing of a call.
                    None if in_person || self.records_itself() => {
                        let given = title.filter(|t| !t.trim().is_empty());
                        let src = if given.is_some() { "user" } else { "inferred" };
                        self.create_meeting(given, src, Some(crate::model::ROOM.to_string()), project_id).await
                    }
                    None => {
                        let given = title.filter(|t| !t.trim().is_empty());
                        let call = self.current_call().cloned();
                        let (t, src) = match (given, &call) {
                            (Some(t), _) => (Some(t), "user"),
                            (None, Some((_, title))) => (title.clone(), "call_window"),
                            (None, None) => (None, "inferred"),
                        };
                        self.create_meeting(t, src, call.map(|(app, _)| app), project_id).await
                    }
                };
                let _ = reply.send(r);
            }
            LiveCmd::StartPlanned { id, in_person, reply } => {
                let _ = reply.send(self.start_planned(&id, in_person).await);
            }
            LiveCmd::Resume { meeting_id, reply } => {
                let _ = reply.send(self.resume_meeting(&meeting_id).await);
            }
            LiveCmd::ResumeLeft { reply } => {
                let _ = reply.send(self.resume_left().await);
            }
            LiveCmd::Stop { reply } => {
                let _ = reply.send(self.stop_by_user().await);
            }
            LiveCmd::StopCallEnd { notice, reply } => {
                let _ = reply.send(self.stop_call_end(notice).await);
            }
            LiveCmd::DismissCallEnd { reply } => {
                self.dismiss_call_end();
                let _ = reply.send(Ok(()));
            }
            LiveCmd::Aside(on) => self.set_aside(on),
            LiveCmd::ToggleAside => self.set_aside(!self.aside),
            LiveCmd::NextConfidential(on) => self.next_confidential = on,
            LiveCmd::NextLanguage(language) => self.next_language = language,
            LiveCmd::Pause(on) => {
                if self.meeting.is_none() || on == self.paused {
                    return;
                }
                self.paused = on;
                self.send(if on { SidecarCommand::Pause } else { SidecarCommand::Resume });
                self.inner.set_live_state(|s| {
                    s.state = if on { "paused".into() } else { "listening".into() };
                    s.interrupted = None;
                });
                self.update_call_end(Instant::now());
                self.publish_call_end();
            }
            LiveCmd::Mute(on) => {
                self.mic_muted = on;
                self.send(SidecarCommand::Mute { on });
                self.inner.set_live_state(|s| s.mic_muted = on);
            }
            LiveCmd::StopRequested => {
                if self.meeting.is_some() {
                    // Laisse le temps à la phrase en cours d'être enregistrée.
                    self.end_at = Some(Instant::now() + Duration::from_millis(300));
                }
            }
            LiveCmd::CloseStale => {
                self.close_stale = true;
                self.close_stale_if_idle().await;
            }
            LiveCmd::SettingsChanged => {
                self.detector = Detector::new(&self.inner.settings().voice);
                self.send_watch(false);
                self.send_hotkeys(false);
                // Changement de micro : appliqué tout de suite, même pendant l'écoute.
                let wanted = self.inner.settings().audio.input_device;
                if wanted != self.input_device {
                    self.input_device = wanted.clone();
                    self.no_longer_missing();
                    self.send(SidecarCommand::SetInput { device: wanted });
                }
                // Une app désactivée ne compte plus comme appel en cours.
                let s = self.inner.settings();
                self.calls.retain(|(app, _)| s.audio.call_app(app).map(|a| a.enabled).unwrap_or(false));
                self.publish_call_state();
                self.update_call_end(Instant::now());
                self.call_end_setting_changed();
            }
            LiveCmd::RefreshPermissions => {
                self.send(SidecarCommand::Permissions);
            }
            LiveCmd::RequestPermission(kind) => {
                self.send(SidecarCommand::RequestPermission { kind });
            }
            LiveCmd::Calendar { from, to, reply } => self.request_calendar(from, to, reply),
            LiveCmd::WakeTest { seconds, reply } => {
                if let Err(e) = self.program_to_listen().await {
                    let _ = reply.send(Err(e));
                    return;
                }
                // Outside a meeting, the language live transcription would use by default; during
                // one, the sidecar keeps the language of its `start`.
                let language = self.inner.settings().live_language();
                if self.send(SidecarCommand::WakeTest { seconds, language }) {
                    self.wake_waiters.push(reply);
                } else {
                    let _ = reply.send(Err(anyhow!("la capture audio n'est pas disponible (sidecar absent)")));
                }
            }
            LiveCmd::DictateStart { memo_id, hold, reply } => {
                let r = self.program_to_listen().await.and_then(|()| self.start_dictation(memo_id, hold));
                let _ = reply.send(r);
            }
            LiveCmd::DictateHere { hold, reply } => {
                let r = self.program_to_listen().await.and_then(|()| self.start_dictation_here(hold));
                let _ = reply.send(r);
            }
            LiveCmd::DictateStop { reply } => {
                let _ = reply.send(self.stop_dictation(false));
            }
            LiveCmd::DictateCancel { reply } => {
                let _ = reply.send(self.cancel_dictation());
            }
            LiveCmd::DictateHandOver { id, reply } => {
                let _ = reply.send(self.hand_over_dictation(&id));
            }
            LiveCmd::Diarize { meeting_id, reply } => {
                // The recorder inside the app does one thing at a time. A computer's sidecar does both.
                if self.records_itself() && self.meeting.is_some() {
                    let _ = reply.send(Err(crate::local_summary::ListeningStarted.into()));
                    return;
                }
                if let Err(e) = self.program_to_listen().await {
                    let _ = reply.send(Err(e));
                    return;
                }
                let dir = crate::paths::cache_dir().join(&meeting_id);
                let file = match self.inner.db.get_meeting(&meeting_id) {
                    Ok(m) => m.filter(Meeting::in_person).map(|_| "me.wav".to_string()),
                    Err(e) => {
                        let _ = reply.send(Err(e));
                        return;
                    }
                };
                let voiceprints = self.inner.wants_voiceprints(&meeting_id);
                if self.send(SidecarCommand::Diarize {
                    meeting_id: meeting_id.clone(),
                    audio_dir: dir.display().to_string(),
                    file,
                    voiceprints,
                }) {
                    self.diarize_waiters.insert(meeting_id, reply);
                } else {
                    let _ = reply.send(Err(anyhow!("sidecar absent")));
                }
            }
            LiveCmd::Retranscribe { meeting_id, language, items, reply } => {
                if let Err(e) = self.program_to_listen().await {
                    let _ = reply.send(Err(e));
                    return;
                }
                let dir = crate::paths::cache_dir().join(&meeting_id);
                let vocabulary = self.inner.settings().audio.vocabulary.clone();
                if self.send(SidecarCommand::Retranscribe {
                    meeting_id: meeting_id.clone(),
                    audio_dir: dir.display().to_string(),
                    language,
                    vocabulary,
                    items,
                }) {
                    self.retranscribe_waiters.insert(meeting_id, reply);
                } else {
                    let _ = reply.send(Err(anyhow!("sidecar absent")));
                }
            }
            LiveCmd::TranscribeRest { meeting_id, reply } => self.transcribe_rest(meeting_id, reply),
            LiveCmd::DropRest { meeting_id } => self.drop_rest(meeting_id),
            LiveCmd::TranscribeFile(asked) => self.transcribe_file(asked),
            LiveCmd::CancelFile { id } => self.cancel_file(&id),
            LiveCmd::Shutdown => {}
        }
    }

    /// Aside on or off, during a meeting only: outside one there is nothing to keep private, and
    /// a flag set then would make the next meeting's sentences private (issue #413).
    fn set_aside(&mut self, on: bool) {
        if self.meeting.is_none() || on == self.aside {
            return;
        }
        self.aside = on;
        self.send(SidecarCommand::Aside { on });
        if !on {
            self.aside_flush_at = Some(Instant::now() + ASIDE_GRACE);
        }
        self.inner.set_live_state(|s| s.aside = on);
    }
}
