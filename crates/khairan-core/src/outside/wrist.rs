//! What the watch of the user is given: less than the widgets, and never what the user keeps off it.

use super::answer::{Short, short};
use super::{Coming, ToDo, meeting_key, meeting_title, single_line};
use crate::core::Core;
use crate::model::{DeviceSyncAi, DeviceSyncDevice, DeviceSyncDeviceState, Request};
use crate::text::normalize;
use anyhow::Result;
use jiff::Timestamp;
use serde::Serialize;

/// Longest « En bref » given, in characters.
const BRIEF: usize = 400;
/// Longest reason given, in characters.
const WHY: usize = 240;
/// How long the last report stays on the wrist, in days.
const REPORT_STAYS: i64 = 7;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ForWrist {
    /// `None`: the user keeps them off the wrist.
    pub meetings: Option<Vec<Coming>>,
    pub calendar: String,
    /// `None`: the user keeps them off the wrist.
    pub actions: Option<Vec<ToDo>>,
    pub open: i64,
    pub report: Option<LastReport>,
}

/// The last meeting whose report is there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LastReport {
    pub title: String,
    pub minutes: i64,
    pub project: Option<String>,
    /// « En bref », a line for each of its points.
    pub brief: String,
    /// Those still open.
    pub actions: Vec<ToDo>,
}

/// The computer that answers what is asked of its AI from this phone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Answerer {
    /// Its name.
    pub by: String,
    /// It is within reach, as far as this phone knows: a question goes at once.
    pub near: bool,
    /// The AIs that may read a question: its own, and those of the other computers that answer, one of which takes the question
    /// over when this one is not reached. The user agrees to them on the phone: a watch is not told which.
    #[serde(skip)]
    pub reads: Vec<DeviceSyncAi>,
}

/// As the page of the phone has it (`isNear`, `syncWords.ts`).
fn is_in_touch(d: &DeviceSyncDevice) -> bool {
    matches!(d.state, DeviceSyncDeviceState::Syncing | DeviceSyncDeviceState::UpToDate) && !d.silent
}

impl Answerer {
    /// The one that is `near`, or the last one that was in touch.
    fn among(devices: Vec<DeviceSyncDevice>, near: impl Fn(&DeviceSyncDevice) -> bool) -> Option<Answerer> {
        use DeviceSyncDeviceState::{Never, Syncing, Unreachable, UpToDate};
        let order = |d: &DeviceSyncDevice| (!near(d), [Syncing, UpToDate, Unreachable, Never].iter().position(|s| *s == d.state));
        let mut all: Vec<_> = devices.into_iter().filter(|d| d.answers).collect();
        all.sort_by(|a, b| order(a).cmp(&order(b)).then_with(|| b.last_at.cmp(&a.last_at)));
        let mut reads: Vec<DeviceSyncAi> = Vec::new();
        for ai in all.iter().flat_map(|d| &d.ai.question) {
            if !reads.contains(ai) {
                reads.push(ai.clone());
            }
        }
        all.first().map(|d| Answerer { near: near(d), by: single_line(&d.name, super::CHARS), reads })
    }
}

/// A question put from the wrist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Asked {
    /// Given by the watch.
    pub id: String,
    /// The meeting it is about, named as in [`Coming::key`].
    pub key: String,
    /// `None` until it is written.
    pub text: Option<String>,
    pub state: Stands,
    /// The answer, or why there is none.
    pub answer: Option<String>,
    /// The phone has more of it.
    pub more: bool,
    /// The second of the meeting it rests on.
    pub at: Option<u32>,
    /// Who spoke then.
    pub who: Option<String>,
}

impl Asked {
    pub(crate) fn new(id: &str, key: String, state: Stands) -> Asked {
        Asked { id: id.into(), key, text: None, state, answer: None, more: false, at: None, who: None }
    }

    /// The question `id` about `meeting` went to no computer: `why`, or nothing was heard.
    pub(crate) fn lost(id: &str, meeting: &str, why: &str) -> Asked {
        let state = if why.is_empty() { Stands::Nothing } else { Stands::None };
        let answer = (!why.is_empty()).then(|| reason(why));
        Asked { answer, ..Asked::new(id, meeting_key(meeting), state) }
    }

    /// What became of `asked`, about `meeting`. `None`: its user gave it up.
    pub(crate) fn of(meeting: &str, asked: &Request) -> Option<Asked> {
        let state = match asked.status.as_str() {
            "queued" => Stands::Waits,
            "running" => Stands::Runs,
            "done" => Stands::Done,
            "error" | "refused" => Stands::None,
            _ => return None,
        };
        let text = Some(single_line(&asked.query, super::CHARS));
        let one = Asked { text, ..Asked::new(&asked.id, meeting_key(meeting), state) };
        Some(match state {
            Stands::Done => {
                let Short { text, more, at, who } = short(asked.answer_md.as_deref().unwrap_or_default());
                Asked { answer: Some(text), more, at, who, ..one }
            }
            Stands::None => Asked { answer: asked.error.as_deref().map(reason), ..one },
            _ => one,
        })
    }
}

/// Where a question put from the wrist is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Stands {
    /// Its sound is on the phone, which writes its text.
    Writes,
    /// Nothing was heard.
    Nothing,
    /// For the computer to be within reach.
    Waits,
    /// The computer has it.
    Runs,
    Done,
    /// It stays without an answer.
    None,
}

/// What the core says of a failure, as a sentence of its own (`sentence`, `format.ts`).
fn reason(why: &str) -> String {
    let mut chars = why.trim().chars();
    let mut all: String = chars.next().into_iter().flat_map(char::to_uppercase).chain(chars).collect();
    if !all.ends_with(['.', '!', '?', '…']) {
        all.push('.');
    }
    single_line(&all, WHY)
}

/// What « En bref » says, without its marks. As `report.ts` finds it in the pages of the app.
fn brief(markdown: &str) -> String {
    const NAMES: [&str; 6] = ["en bref", "resume", "tl dr", "tldr", "summary", "in brief"];
    let heading = |l: &str| l.starts_with('#').then(|| normalize(l.trim_start_matches('#')));
    let named = |l: &&str| heading(l).is_some_and(|h| NAMES.iter().any(|n| h == *n || h.starts_with(&format!("{n} "))));
    let mut lines = markdown.lines().map(str::trim).skip_while(|l| !named(l)).skip(1);
    let mut said = String::new();
    for line in lines.by_ref().take_while(|l| heading(l).is_none()) {
        let line = line.trim_start_matches(['-', '*', '•', '>', ' ']).replace("**", "").replace(['`', '|'], "");
        let line = single_line(&line, BRIEF);
        let long = said.chars().count() + line.chars().count();
        if line.is_empty() || (long > BRIEF && !said.is_empty()) {
            continue;
        }
        if !said.is_empty() {
            said.push('\n');
        }
        said.push_str(&line);
    }
    said
}

impl Core {
    /// What the wrist shows from `now` on: the meetings with their reports, and the actions, if the user wants them there.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn for_wrist(&self, now: Timestamp, meetings: bool, actions: bool) -> Result<ForWrist> {
        let glance = self.glance(now)?;
        let report = if meetings { self.last_report(now)? } else { None };
        Ok(ForWrist {
            meetings: meetings.then_some(glance.meetings),
            calendar: glance.calendar,
            open: if actions { glance.open } else { 0 },
            actions: actions.then_some(glance.actions),
            report: report.map(|r| if actions { r } else { LastReport { actions: vec![], ..r } }),
        })
    }

    /// Who answers a question put now: the page of the phone names the same one (`answererOf`, `syncWords.ts`). `None`: nobody
    /// is linked, or no version of theirs answers.
    ///
    /// # Errors
    ///
    /// Fails when the database cannot be read.
    pub fn answerer(&self) -> Result<Option<Answerer>> {
        let (status, service) = (self.device_sync_status()?, &self.inner.device_sync);
        let on = status.paused.is_none() && (status.direct.on || status.space.is_some());
        // Off the screen, the app goes to no computer by itself: each is held to be there, until a question was tried in vain.
        let in_vain = service.is_asleep() && self.inner.db.sync_question_waits()?;
        let near = |d: &DeviceSyncDevice| !in_vain && (is_in_touch(d) || service.is_held_to_be_there(&d.id));
        Ok(on.then(|| Answerer::among(status.devices, near)).flatten())
    }

    fn last_report(&self, now: Timestamp) -> Result<Option<LastReport>> {
        let (db, settings) = (&self.inner.db, self.inner.settings());
        let since = now.as_second() - REPORT_STAYS * 24 * 3600;
        let Some((id, project)) = db.last_public_report(since)? else { return Ok(None) };
        let (Some(m), Some(report)) = (db.get_meeting(&id)?, db.public_report(&id)?) else { return Ok(None) };
        let second = |iso: Option<&str>| iso.and_then(super::seconds);
        let lasted = second(m.ended_at.as_deref()).zip(second(Some(&m.started_at))).map_or(0, |(end, start)| (end - start).max(0));
        Ok(Some(LastReport {
            title: meeting_title(&m, settings.lang()),
            minutes: (lasted + 30) / 60,
            project: project.map(|p| single_line(&p, super::CHARS)),
            brief: brief(&report.markdown),
            actions: db.public_actions_of(&id)?,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{CoreOptions, DeviceKind};
    use crate::db::Db;
    use crate::model::{DeviceSyncAis, DeviceSyncDeviceKind, DeviceSyncVersion, Meeting, NewAction, ProjectSettings};
    use crate::planning::CalendarEvent;

    const REPORT: &str =
        "# Atelier Brindille\n\n## En bref\n- L’export part en **CSV**.\n- Un fichier par jour.\n\n## Décisions\n- Garder `CSV`.\n";

    fn now() -> Timestamp {
        "2026-11-26T14:05:00+01:00".parse().unwrap()
    }

    fn phone() -> Core {
        Core::new(Db::open_in_memory().unwrap(), CoreOptions { device: DeviceKind::Phone, ..Default::default() }).unwrap()
    }

    fn held(core: &Core, title: &str, day: &str, action: &str) -> String {
        let planned = core.plan_meeting(title, &format!("2026-11-{day}T10:00:00+01:00"), None).unwrap();
        let ended_at = Some(format!("2026-11-{day}T10:42:10+01:00"));
        let m = Meeting { id: format!("{}-held", planned.id), status: "done".into(), ended_at, ..planned };
        core.db().insert_meeting(&m).unwrap();
        let _ = core.db().delete_meeting(&planned.id);
        core.db().save_report(&m.id, REPORT, None, None, false).unwrap();
        core.db().replace_decisions_actions(&m.id, &[], &[NewAction { text: action.into(), ..NewAction::default() }]).unwrap();
        m.id
    }

    #[test]
    fn the_wrist_has_the_last_report_in_short() {
        let core = phone();
        assert_eq!(core.for_wrist(now(), true, true).unwrap().report, None);
        held(&core, "Trop ancienne", "10", "Rien");
        assert_eq!(core.for_wrist(now(), true, true).unwrap().report, None, "more than a week ago");
        held(&core, "Daily CYGNE", "24", "Relire la page");
        let id = held(&core, "Atelier", "25", "Envoyer un fichier d’exemple");
        let project = core.create_project("Brindille").unwrap().project.id;
        core.set_meetings_project(&[id], Some(project)).unwrap();
        let report = core.for_wrist(now(), true, true).unwrap().report.unwrap();
        assert_eq!((report.title.as_str(), report.minutes, report.project.as_deref()), ("Atelier", 42, Some("Brindille")));
        assert_eq!(report.brief, "L’export part en CSV.\nUn fichier par jour.");
        assert_eq!(report.actions.iter().map(|a| a.text.as_str()).collect::<Vec<_>>(), ["Envoyer un fichier d’exemple"]);
    }

    #[test]
    fn a_report_without_a_summary_says_nothing_and_a_long_one_is_cut_between_two_points() {
        assert_eq!(brief("# Titre\n\nDu texte.\n"), "");
        assert_eq!(brief("## TL;DR\nOne.\n### More\nTwo."), "One.");
        let point = "mot ".repeat(60);
        assert_eq!(brief(&format!("## Résumé\n- {point}\n- {point}\n- Fin.")), format!("{}\nFin.", point.trim()));
    }

    #[test]
    fn nothing_confidential_is_on_a_wrist() {
        let core = phone();
        let mut settings = core.settings();
        settings.privacy.excluded_titles = vec!["salaires".into()];
        core.save_settings(settings).unwrap();
        let event = CalendarEvent {
            id: "s".into(),
            title: "Révision des salaires".into(),
            start: "2026-11-26T15:00:00+01:00".into(),
            end: "2026-11-26T16:00:00+01:00".into(),
            location: Some("Bureau de Noé".into()),
            ..CalendarEvent::default()
        };
        core.set_phone_calendar("granted", vec![event]).unwrap();
        let locked = held(&core, "Entretien de Noé", "25", "Parler à Noé");
        let filed = held(&core, "Offre Brindille", "24", "Chiffrer Brindille");
        let gone = held(&core, "Point Hublot", "23", "Appeler Hublot");
        let to_come = core.plan_meeting("Bilan de Noé", "2026-11-26T17:00:00+01:00", None).unwrap();
        let project = core.create_project("Brindille").unwrap().project.id;
        core.set_meetings_project(&[filed], Some(project)).unwrap();
        let said = |core: &Core| serde_json::to_string(&core.for_wrist(now(), true, true).unwrap()).unwrap().to_lowercase();
        let before = said(&core);
        for word in ["noé", "brindille", "hublot"] {
            assert!(before.contains(word), "{word}: {before}");
        }
        core.set_confidential(&locked, true).unwrap();
        core.set_confidential(&to_come.id, true).unwrap();
        let _ = core.db().set_project_settings(project, &ProjectSettings { confidential: true, ..ProjectSettings::default() }).unwrap();
        core.trash_meeting(&gone).unwrap();
        let after = said(&core);
        for word in ["noé", "noe", "brindille", "hublot", "salaires", "csv"] {
            assert!(!after.contains(word), "{word}: {after}");
        }
        assert_eq!(after.matches("réunion confidentielle").count(), 2, "their hours stay");
    }

    /// The same as the page of the phone (`sync.test.ts`).
    #[test]
    fn the_computer_in_touch_answers_or_else_the_last_one_that_was() {
        use DeviceSyncDeviceState::{Never, Syncing, Unreachable, UpToDate};
        let device = |name: &str, state, last_at: &str| DeviceSyncDevice {
            id: name.into(),
            name: name.into(),
            kind: DeviceSyncDeviceKind::Computer,
            state,
            via: None,
            last_at: Some(format!("2026-11-26T{last_at}:00Z")),
            error: None,
            version: DeviceSyncVersion::Same,
            answers: true,
            ai: DeviceSyncAis::default(),
            silent: false,
        };
        let among = |devices: &[DeviceSyncDevice]| Answerer::among(devices.to_vec(), is_in_touch);
        let is = |by: &str, near| Some(Answerer { by: by.into(), near, reads: vec![] });
        let (bureau, portable) = (device("Bureau", UpToDate, "13:05"), device("Portable", Unreachable, "13:00"));
        assert_eq!(among(&[portable.clone(), bureau.clone()]), is("Bureau", true));
        let silent = DeviceSyncDevice { silent: true, ..bureau.clone() };
        assert_eq!(among(&[silent.clone(), device("Atelier", Syncing, "12:00")]), is("Atelier", true));
        assert_eq!(among(&[portable.clone(), silent]), is("Bureau", false), "in step a moment ago");
        let long_ago = device("Atelier", Unreachable, "09:00");
        assert_eq!(among(&[device("Neuf", Never, "13:06"), long_ago, portable]), is("Portable", false));
        assert_eq!(among(&[DeviceSyncDevice { answers: false, ..bureau }]), None);
    }

    /// The question of a watch goes to whichever of them is reached.
    #[test]
    fn the_ais_of_every_computer_that_answers_may_read_a_question() {
        let ai = |name: &str| DeviceSyncAi { name: Some(name.into()), company: None };
        let device = |name: &str, answers, question: &[&str]| DeviceSyncDevice {
            id: name.into(),
            name: name.into(),
            kind: DeviceSyncDeviceKind::Computer,
            state: DeviceSyncDeviceState::UpToDate,
            via: None,
            last_at: Some("2026-11-26T13:05:00Z".into()),
            error: None,
            version: DeviceSyncVersion::Same,
            answers,
            ai: DeviceSyncAis { report: vec![ai("Gemini CLI")], question: question.iter().map(|name| ai(name)).collect() },
            silent: false,
        };
        let all = [device("Bureau", true, &["Codex", "OpenCode"]), device("Atelier", true, &["Grok Build", "Codex"])];
        let reads = |all: &[DeviceSyncDevice]| Answerer::among(all.to_vec(), is_in_touch).map(|a| a.reads);
        assert_eq!(reads(&all), Some(vec![ai("Codex"), ai("OpenCode"), ai("Grok Build")]));
        assert_eq!(reads(&[all[1].clone(), device("Ancien", false, &["Claude Code"])]), Some(vec![ai("Grok Build"), ai("Codex")]));
        let told = serde_json::to_string(&Answerer::among(all.into(), is_in_touch)).unwrap();
        assert!(!told.contains("Codex"), "{told}");
    }

    #[test]
    fn a_failure_is_said_in_a_sentence() {
        assert_eq!(reason("la synchronisation est arrêtée"), "La synchronisation est arrêtée.");
        assert_eq!(reason(" Trop de questions attendent déjà une réponse. "), "Trop de questions attendent déjà une réponse.");
        assert_eq!(reason("l’agent dit :\n« pas maintenant… »\nFin"), "L’agent dit : « pas maintenant… » Fin.");
    }

    #[test]
    fn what_the_user_keeps_off_the_wrist_is_not_given_even_in_a_count() {
        let core = phone();
        held(&core, "Atelier Brindille", "25", "Envoyer les photos");
        core.plan_meeting("Point Hublot", "2026-11-26T17:00:00+01:00", None).unwrap();
        let without = core.for_wrist(now(), false, true).unwrap();
        assert_eq!((without.meetings, without.report, without.open), (None, None, 1));
        let without = core.for_wrist(now(), true, false).unwrap();
        assert_eq!((&without.actions, without.open), (&None, 0));
        assert_eq!(without.report.unwrap().actions, []);
    }
}
