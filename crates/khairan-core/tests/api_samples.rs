//! JSON samples of what the API returns, sends as events and reads as arguments, checked on both
//! sides: this test keeps `fixtures/api/samples.json` equal to what the core serializes, and the
//! interface's `core-contract.test.ts` type-checks every sample against the type of
//! `app/ui/src/lib/types.ts` it is keyed by. A field renamed, added or made nullable in Rust fails
//! one of them, and so does an exported type of `types.ts` that has no sample.
//!
//! A type with an `Option` has two samples: `full` fills every `Option` and list, `bare` leaves
//! every `Option` at `None` and every list empty, so the interface is checked against both shapes.
//! An enum has a sample per variant. A type nested in another one is also sampled on its own: its
//! `bare` shape would otherwise never be written, the list holding it being empty.
//!
//! After a deliberate change: `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-core --test
//! api_samples`, then update `types.ts`.

#![cfg(test)]
// The `json!` of the type samples is past the default depth (128).
#![recursion_limit = "512"]

use khairan_core::agents::skill::{CliLink, McpTarget, SkillStatus, SkillTarget};
use khairan_core::agents::{AgentInfo, Capabilities, ModelInfo, Support};
use khairan_core::context::{ContextFile, JobFailure, MeetingContext, RecordedHere, TextState};
use khairan_core::core::{AgentCapabilities, BulkOutcome, NoteTemplate, NoteTemplateText, SkipReason, Skipped};
use khairan_core::doctor::DoctorItem;
use khairan_core::events::{
    CallState, CoreEvent, DictationStatus, Interruption, IslandState, Levels, LiveState, MemoChangeKind, MemosChanged, Navigate, Notch,
    Writing,
};
use khairan_core::local_model::{CatalogModel, Download, LocalModelEntry, LocalModelStatus, Machine, Quality};
use khairan_core::memo_import::{MemoImportFailure, MemoImportItem, MemoImportOutcome, MemoImportPreview};
use khairan_core::model::*;
use khairan_core::old_app::OldApp;
use khairan_core::permissions::Permissions;
use khairan_core::planning::{CalendarAttendee, CalendarEvent, Participant, PrepAnswer, Upcoming, UpcomingEvent};
use khairan_core::quota::QuotaWait;
use khairan_core::recording_import::{RecordingImport, RecordingPreview};
use khairan_core::report::{Template, TemplateDraft};
use khairan_core::settings::{CallApp, CustomTemplate, Settings, TierChoice, TierChoices};
use khairan_core::share::archive::{
    ArchiveFileOutcome, ArchiveFilePreview, ArchiveImportOutcome, ArchivePreview, EncodedSelectionArchive, SavedSelectionArchive,
    SelectedId, SelectionLeftOut, SelectionLeftOutReason, SelectionShare,
};
use khairan_core::share::{
    EncodedProjectFile, ExistingMeeting, ExistingProject, ImportOutcome, ImportStatus, LeftOutMeeting, LeftOutReason, MergeCandidate,
    MergeOutcome, OpenedFile, ProjectFilePreview, ProjectImportOutcome, SharePreview, SharedMeetingPreview, SharedProjectPreview,
};
use khairan_core::transcript_batch::{TranscriptBatchFailure, TranscriptBatchItem, TranscriptBatchOutcome, TranscriptBatchPreview};
use khairan_core::transcript_import::{TranscriptImported, TranscriptPreview};
use khairan_core::updates::UpdateStatus;
use khairan_core::wake::check::WakeCheck;
use khairan_core::wake::variants::{Rejected, VariantCheck};
use khairan_protocol::{AudioDevice, AudioDevices, Channel, PERMISSION_KINDS, PermissionValue};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::PathBuf;

const AT: &str = "2026-03-02T09:00:00+01:00";

fn some(text: &str) -> Option<String> {
    Some(text.into())
}

fn pair<T: Serialize>(full: T, bare: T) -> Value {
    json!([full, bare])
}

fn memo_rewrite() -> MemoRewrite {
    MemoRewrite { body: "Trois écrans, deux salles.".into(), base_revision: 3, agent: "local".into(), created_at: AT.into() }
}

fn memo_version(reason: MemoVersionReason) -> MemoVersion {
    MemoVersion { id: 4, saved_at: AT.into(), written_at: AT.into(), reason, chars: 13 }
}

fn assist_link_suggestion() -> AssistLinkSuggestion {
    AssistLinkSuggestion { quote: "CYGNE".into(), kind: LinkKind::Project, target: "1".into(), title: "CYGNE".into() }
}

fn assist_action_item(full: bool) -> AssistActionItem {
    AssistActionItem { text: "Envoyer le devis".into(), owner: full.then(|| "Claire".into()), due: full.then(|| "2026-12-22".into()) }
}

fn memo_assist(full: bool) -> MemoAssist {
    MemoAssist {
        action: if full { MemoAssistAction::Clarify } else { MemoAssistAction::Link },
        selection: full.then(|| "Trois écrans.".into()),
        original: "Trois écrans.".into(),
        text: full.then(|| "Trois écrans, deux salles.".into()),
        links: if full { vec![] } else { vec![assist_link_suggestion()] },
        actions: if full { vec![] } else { vec![assist_action_item(true)] },
        base_revision: 3,
        agent: "claude-code".into(),
        created_at: AT.into(),
    }
}

fn memo(full: bool) -> Memo {
    Memo {
        id: 1,
        title: if full { "Idée Hublot".into() } else { String::new() },
        body: if full { "Trois écrans, deux salles.".into() } else { String::new() },
        project_id: full.then_some(1),
        confidential: full,
        source: "typed".into(),
        tags: if full { vec!["recrutement".into()] } else { vec![] },
        created_at: AT.into(),
        updated_at: AT.into(),
        revision: if full { 3 } else { 1 },
        rewrite: full.then(memo_rewrite),
        rewrite_pending: full,
        assist: full.then(|| memo_assist(true)),
        assist_pending: full,
        pinned_at: full.then(|| AT.into()),
        folder_id: full.then_some(2),
    }
}

/// A folder of notes (#1221): in a project, nested, with notes; or at the root of « No project ».
fn memo_folder(full: bool) -> MemoFolder {
    MemoFolder {
        id: if full { 2 } else { 1 },
        parent_id: full.then_some(1),
        project_id: full.then_some(1),
        name: if full { "Romans".into() } else { "Lectures".into() },
        position: i64::from(full),
        created_at: AT.into(),
        notes: if full { 3 } else { 0 },
        total: if full { 5 } else { 0 },
    }
}

fn memo_sync_link(full: bool) -> MemoSyncLink {
    MemoSyncLink {
        id: 1,
        project_id: full.then_some(1),
        folder_id: (!full).then_some(2),
        dir: "/home/demo/Coffre".into(),
        state: if full { MemoSyncState::PausedDeletions } else { MemoSyncState::Syncing },
        last_sync_at: full.then(|| AT.into()),
        last_error: full.then(|| "certains fichiers n'ont pas été synchronisés".into()),
        files: if full { 42 } else { 0 },
        conflicts: i64::from(full),
        withheld: i64::from(full),
        pending_deletions: if full { 23 } else { 0 },
        kept_by: full.then(|| "Ordinateur du bureau".into()),
        waiting: !full,
        file_errors: if full {
            vec![MemoSyncFileError { path: "Cygne/Budget.md".into(), error: "texte de la note trop long".into() }]
        } else {
            vec![]
        },
        git: full,
        pending_wikilinks: full.then(|| PendingWikilinks { notes: 34, renamed: 1, title: "Budget 2027".into() }),
    }
}

fn note_box() -> NoteBox {
    NoteBox { line: 3, text: "Relire le plan".into(), find: "Relire le **plan**".into(), done: false }
}

fn note_boxes() -> NoteBoxes {
    NoteBoxes {
        id: 1,
        title: "Idée Hublot".into(),
        first_line: "Trois écrans, deux salles.".into(),
        created_at: AT.into(),
        updated_at: AT.into(),
        revision: 3,
        boxes: vec![note_box()],
        more: 2,
    }
}

fn day_note_line(full: bool) -> DayNoteLine {
    DayNoteLine { time: full.then(|| "09:10".into()), text: "Relire le plan".into() }
}

fn meeting_note(full: bool) -> MeetingNoteSummary {
    MeetingNoteSummary {
        meeting_id: "m1".into(),
        title: full.then(|| "Point Cygne".into()),
        started_at: "2026-03-12T09:00:00+01:00".into(),
        project_id: full.then_some(1),
        confidential: !full,
        first_line: if full { "Budget du printemps".into() } else { String::new() },
        updated_at: "2026-03-12T10:00:00+01:00".into(),
    }
}

fn device_sync_address(kind: DeviceSyncAddressKind) -> DeviceSyncAddress {
    let value = if kind == DeviceSyncAddressKind::Wifi { "192.168.1.24" } else { "100.101.102.103" };
    DeviceSyncAddress { kind, value: value.into() }
}

fn device_sync_ai(name: &str, company: Option<&str>) -> DeviceSyncAi {
    DeviceSyncAi { name: some(name), company: company.and_then(some) }
}

fn device_sync_ais(state: DeviceSyncDeviceState) -> DeviceSyncAis {
    use DeviceSyncDeviceState::{Never, Syncing, Unreachable, UpToDate};
    match state {
        // A phone, and a computer whose AI is the local one.
        UpToDate | Never => DeviceSyncAis::default(),
        Syncing => DeviceSyncAis {
            report: vec![device_sync_ai("Codex", Some("OpenAI"))],
            question: vec![device_sync_ai("OpenCode", None), DeviceSyncAi::default()],
        },
        // Its version does not say which.
        Unreachable => DeviceSyncAis { report: vec![DeviceSyncAi::default()], question: vec![DeviceSyncAi::default()] },
    }
}

fn device_sync_device(state: DeviceSyncDeviceState) -> DeviceSyncDevice {
    let phone = state == DeviceSyncDeviceState::UpToDate;
    let met = state != DeviceSyncDeviceState::Never;
    DeviceSyncDevice {
        id: "0a1b2c3d".into(),
        name: if phone { "iPhone de Camille".into() } else { "Ordinateur du bureau".into() },
        kind: if phone { DeviceSyncDeviceKind::Phone } else { DeviceSyncDeviceKind::Computer },
        state,
        via: met.then(|| if phone { "wifi".into() } else { "tailscale".into() }),
        last_at: met.then(|| AT.into()),
        error: (state == DeviceSyncDeviceState::Unreachable).then(|| "L'autre appareil a rencontré une erreur.".into()),
        version: match state {
            DeviceSyncDeviceState::UpToDate => DeviceSyncVersion::Older,
            DeviceSyncDeviceState::Syncing => DeviceSyncVersion::Newer,
            DeviceSyncDeviceState::Unreachable | DeviceSyncDeviceState::Never => DeviceSyncVersion::Same,
        },
        answers: !phone,
        ai: device_sync_ais(state),
        silent: state == DeviceSyncDeviceState::Unreachable,
    }
}

fn device_sync_devices() -> Vec<DeviceSyncDevice> {
    use DeviceSyncDeviceState::{Never, Syncing, Unreachable, UpToDate};
    [UpToDate, Syncing, Unreachable, Never].map(device_sync_device).into()
}

fn device_sync_space(state: DeviceSyncSpaceState) -> DeviceSyncSpace {
    let active = state == DeviceSyncSpaceState::Active;
    DeviceSyncSpace {
        service: DeviceSyncService::Icloud,
        dir: "/home/demo/iCloudDrive".into(),
        state,
        last_at: active.then(|| AT.into()),
        error: if active { None } else { some("Le dossier n'est pas accessible.") },
    }
}

fn device_sync_code_states() -> [DeviceSyncCodeState; 3] {
    [DeviceSyncCodeState::Shown, DeviceSyncCodeState::Used { device: "0a1b2c3d".into() }, DeviceSyncCodeState::Over]
}

/// What the user's devices call a meeting that is not here yet.
const ELSEWHERE: &str = "7d3f1c52-8a4e-4b0f-9c36-2e5b7a90d418";

fn device_sync_elsewhere() -> Vec<DeviceSyncElsewhere> {
    use DeviceSyncElsewhereState::{Away, Listening, Over, Paused};
    let meeting = |state| DeviceSyncElsewhere {
        meeting: ELSEWHERE.into(),
        device: "0a1b2c3d".into(),
        title: if state == Listening { "Point client Hublot".into() } else { String::new() },
        project_id: (state == Listening).then_some(1),
        call_app: (state == Listening).then(|| "teams".into()),
        started_at: AT.into(),
        state,
        heard_at: (state == Away).then(|| AT.into()),
        asked: if state == Paused { 0 } else { 2 },
        here: (state == Over).then(|| "m1".into()),
    };
    [Listening, Paused, Away, Over].map(meeting).into()
}

fn device_sync_status(full: bool) -> DeviceSyncStatus {
    let name = "MacBook de Camille".into();
    if !full {
        return DeviceSyncStatus { name, ..Default::default() };
    }
    DeviceSyncStatus {
        name,
        direct: DeviceSyncDirect {
            on: true,
            port: Some(47_810),
            addresses: [DeviceSyncAddressKind::Wifi, DeviceSyncAddressKind::Tailscale].map(device_sync_address).into(),
            error: some("Aucun port n'est libre."),
        },
        space: Some(device_sync_space(DeviceSyncSpaceState::Active)),
        devices: device_sync_devices(),
        progress: Some(DeviceSyncProgress { done: 340, total: 1_200 }),
        held: Some(DeviceSyncHeld { notes: 25, meetings: 3, projects: 1, folders: 4 }),
        files: Some(DeviceSyncFiles { left: 12, bytes: 34_000_000, waits: Some(DeviceSyncFilesWait::Network), any_network: false }),
        code: Some(DeviceSyncCodeState::Shown),
        paused: Some(DeviceSyncPause::Copied),
        elsewhere: device_sync_elsewhere(),
    }
}

fn memo_summary(full: bool) -> MemoSummary {
    MemoSummary {
        id: 1,
        title: if full { "Idée Hublot".into() } else { String::new() },
        first_line: if full { "Trois écrans, deux salles.".into() } else { String::new() },
        excerpt: if full { "Relire le budget".into() } else { String::new() },
        project_id: full.then_some(1),
        confidential: full,
        source: "typed".into(),
        tags: if full { vec!["recrutement".into()] } else { vec![] },
        created_at: AT.into(),
        updated_at: AT.into(),
        revision: if full { 3 } else { 1 },
        pinned_at: full.then(|| AT.into()),
        deleted_at: full.then(|| AT.into()),
        folder_id: full.then_some(2),
        day: full.then(|| "2026-03-12".into()),
    }
}

/// A note citing something: public with its line, or confidential (no title: « Note
/// confidentielle », no snippet).
fn backlink(confidential: bool) -> Backlink {
    Backlink {
        memo_id: 4,
        title: if confidential { "Note confidentielle".into() } else { "Suivi Cygne".into() },
        confidential,
        updated_at: AT.into(),
        snippet: if confidential { String::new() } else { "Revoir le Point budget avec Inès".into() },
    }
}

fn memo_cursor(full: bool) -> MemoCursor {
    MemoCursor { updated_at: AT.into(), id: 1, key: full.then(|| "idee hublot".into()) }
}

fn link_target(full: bool) -> LinkTarget {
    LinkTarget {
        kind: LinkKind::Extract,
        target: "4".into(),
        title: "Verrou de créneau".into(),
        date: full.then(|| AT.into()),
        meeting: full.then(|| "Daily CYGNE".into()),
        project_id: full.then_some(1),
        project: full.then(|| "CYGNE".into()),
        confidential: full,
        wikilink: full.then(|| "Points/Budget".into()),
    }
}

/// Shapes `resolve_links` can give: a found extract (no person key), a found person (a merged
/// spelling: no meeting, no sentence), a deleted target (nothing but its flag).
fn resolved_links() -> Value {
    let found_extract = ResolvedLink {
        kind: LinkKind::Extract,
        target: "4".into(),
        status: LinkStatus::Found,
        title: Some("Verrou de créneau".into()),
        date: Some(AT.into()),
        meeting_id: Some("m1".into()),
        segment_id: Some(12),
        person_key: None,
        confidential: true,
        done: None,
    };
    let found_person = ResolvedLink {
        kind: LinkKind::Person,
        target: "ines".into(),
        status: LinkStatus::Found,
        title: Some("Inès Garnier".into()),
        date: Some(AT.into()),
        meeting_id: None,
        segment_id: None,
        person_key: Some("ines garnier".into()),
        confidential: false,
        done: None,
    };
    let deleted = ResolvedLink {
        kind: LinkKind::Meeting,
        target: "m2".into(),
        status: LinkStatus::Deleted,
        title: None,
        date: None,
        meeting_id: None,
        segment_id: None,
        person_key: None,
        confidential: false,
        done: None,
    };
    let done_action = ResolvedLink {
        kind: LinkKind::Action,
        target: "m1/4".into(),
        status: LinkStatus::Found,
        title: Some("Envoyer la maquette".into()),
        date: Some(AT.into()),
        meeting_id: Some("m1".into()),
        segment_id: None,
        person_key: None,
        confidential: false,
        done: Some(true),
    };
    json!([found_extract, found_person, deleted, done_action])
}

fn meeting(full: bool) -> Meeting {
    Meeting {
        id: "m1".into(),
        title: full.then(|| "Point Nova".into()),
        title_source: full.then(|| "calendar".into()),
        started_at: AT.into(),
        ended_at: full.then(|| AT.into()),
        status: "done".into(),
        confidential: false,
        agent_provider: full.then(|| "claude".into()),
        agent_session_id: full.then(|| "session-1".into()),
        correlation: full.then_some(CorrelationMode::OnDemand),
        call_app: full.then(|| "teams".into()),
        project_id: full.then_some(1),
    }
}

fn trashed_meeting(full: bool) -> TrashedMeeting {
    TrashedMeeting { meeting: meeting(full), deleted_at: AT.into() }
}

fn segment(full: bool) -> Segment {
    Segment {
        id: 1,
        meeting_id: "m1".into(),
        seq: 1,
        ts: AT.into(),
        t0: full.then_some(0.5),
        t1: full.then_some(2.5),
        channel: "me".into(),
        speaker: "Moi".into(),
        text: "On livre vendredi.".into(),
        private: false,
        is_echo: false,
        request_id: full.then(|| "r1".into()),
        original_text: full.then(|| "On livre mercredi.".into()),
    }
}

fn request(full: bool) -> Request {
    Request {
        id: "r1".into(),
        meeting_id: full.then(|| "m1".into()),
        created_at: AT.into(),
        origin: "text".into(),
        intent: "search".into(),
        query: "Où en est la livraison ?".into(),
        context_seconds: full.then_some(120),
        tier: "search".into(),
        status: "done".into(),
        started_at: full.then(|| AT.into()),
        finished_at: full.then(|| AT.into()),
        error: full.then(|| "délai dépassé".into()),
        summary: full.then(|| "Livraison vendredi".into()),
        answer_md: full.then(|| "Vendredi.".into()),
        tools_used: if full { vec!["Read".into()] } else { Vec::new() },
        project_id: full.then_some(1),
        asked_about: (!full).then(|| ELSEWHERE.into()),
    }
}

fn decision(full: bool) -> Decision {
    Decision {
        id: 1,
        meeting_id: "m1".into(),
        text: "Livrer vendredi".into(),
        created_at: AT.into(),
        replaced_in: full.then(|| "m2".into()),
        replaced_by: full.then(|| "Livrer lundi".into()),
        meeting_title: full.then(|| "Point Nova".into()),
        source: full.then(|| item_source(true)),
    }
}

fn item_source(full: bool) -> ItemSource {
    if full {
        ItemSource { segment_ids: vec![3, 4], t0: Some(642.0), t1: Some(655.5) }
    } else {
        ItemSource { segment_ids: Vec::new(), t0: None, t1: None }
    }
}

fn action(full: bool) -> Action {
    Action {
        id: 1,
        meeting_id: "m1".into(),
        owner: full.then(|| "Eux-2".into()),
        text: "Publier la note".into(),
        due: full.then(|| "2026-03-06".into()),
        status: "open".into(),
        meeting_title: full.then(|| "Point Nova".into()),
        meeting_started_at: full.then(|| AT.into()),
        owner_display_name: full.then(|| "Sacha".into()),
        check: full.then(|| ActionCheck {
            status: CheckStatus::InProgress,
            evidence: "Brouillon présent".into(),
            url: some("https://example.com/note"),
            checked_at: AT.into(),
            stale: true,
        }),
        source: full.then(|| item_source(true)),
        said_done: full.then(|| said_done(true)),
        ask_again: full,
    }
}

fn said_done(full: bool) -> ActionSaidDone {
    ActionSaidDone {
        meeting_id: "m2".into(),
        meeting_title: full.then(|| "Suivi Nova".into()),
        meeting_started_at: AT.into(),
        quote: "La note est publiée.".into(),
        source: item_source(full),
    }
}

fn extract_sentence(full: bool) -> ExtractSentence {
    ExtractSentence {
        segment_id: 1,
        ts: AT.into(),
        t0: full.then_some(642.0),
        t1: full.then_some(646.5),
        speaker: "Eux-2".into(),
        display_name: full.then(|| "Inès".into()),
        text: "On livre vendredi.".into(),
    }
}

fn extract(full: bool) -> Extract {
    Extract {
        id: 3,
        meeting_id: "m1".into(),
        meeting_title: full.then(|| "Point Nova".into()),
        meeting_started_at: AT.into(),
        project_id: full.then_some(1),
        t0: full.then_some(642.0),
        t1: full.then_some(646.5),
        title: full.then(|| "Date de livraison".into()),
        created_at: AT.into(),
        updated_at: AT.into(),
        sentences: if full { vec![extract_sentence(true)] } else { vec![] },
    }
}

fn chapter(full: bool) -> Chapter {
    Chapter { id: 2, meeting_id: "m1".into(), segment_id: 1, ts: AT.into(), t0: full.then_some(642.0), title: "Date de livraison".into() }
}

fn extract_suggestion(full: bool) -> ExtractSuggestion {
    ExtractSuggestion {
        id: 4,
        meeting_id: "m1".into(),
        title: "Livrer vendredi".into(),
        t0: full.then_some(642.0),
        t1: full.then_some(646.5),
        sentences: if full { vec![extract_sentence(true)] } else { vec![] },
    }
}

fn note(full: bool) -> Note {
    Note {
        id: 1,
        meeting_id: "m1".into(),
        ts: AT.into(),
        text: "## Budget".into(),
        source: "user".into(),
        at_s: full.then_some(754.5),
        kind: if full { NOTE_MARK.into() } else { NOTE_TEXT.into() },
        private: full,
    }
}

fn translations(full: bool) -> ReportTranslations {
    ReportTranslations {
        source_language: full.then(|| "fr".into()),
        list: vec![
            ReportTranslation { language: "en".into(), agent: "claude-code".into(), created_at: AT.into(), outdated: true };
            usize::from(full)
        ],
        job: full.then(|| translation_job(true)),
        unavailable: full.then(|| "installez un modèle local".into()),
    }
}

fn translation_job(full: bool) -> TranslationJob {
    TranslationJob {
        language: "de".into(),
        error: full.then(|| "jeton expiré".into()),
        quota_agent: full.then(|| "Claude Code".into()),
        quota_until: full.then(|| AT.into()),
        waiting_local: full,
    }
}

fn transcript_translations(full: bool) -> TranscriptTranslations {
    TranscriptTranslations {
        total: 640,
        list: vec![
            TranscriptTranslation { language: "en".into(), done: 320, agent: "claude-code".into(), created_at: AT.into() };
            usize::from(full)
        ],
        job: full.then(|| translation_job(true)),
        unavailable: full.then(|| "installez un modèle local".into()),
    }
}

fn detail(full: bool) -> MeetingDetail {
    let list = |n: usize| if full { n } else { 0 };
    MeetingDetail {
        meeting: meeting(full),
        speakers: vec![Speaker { label: "Eux-2".into(), display_name: full.then(|| "Sacha".into()) }; list(1)],
        notes: vec![note(true); list(1)],
        requests: vec![request(full); list(1)],
        report: full.then(|| Report {
            meeting_id: "m1".into(),
            markdown: "# Point Nova".into(),
            generated_at: AT.into(),
            provider: some("claude"),
            model: some("model-1"),
            correlated: true,
            version: 2,
            edited: false,
            correlation_stale: true,
        }),
        corrected_report: full.then(|| "# Revue".into()),
        translations: full.then(|| translations(true)),
        transcript_translations: full.then(|| transcript_translations(true)),
        report_versions: vec![ReportVersion { version: 1, generated_at: AT.into(), correlated: false, edited: false }; list(1)],
        refs: vec![
            ReportRef {
                id: 1,
                kind: "ticket".into(),
                reference: "NOVA-12".into(),
                title: some("Note de version"),
                url: some("https://example.com/NOVA-12"),
                verified: true,
                note: some("fermé"),
            };
            list(1)
        ],
        decisions: vec![decision(full); list(1)],
        actions: vec![action(full); list(1)],
        drafts: vec![
            Draft {
                id: 1,
                kind: "message".into(),
                target: full.then(|| "équipe".into()),
                body: "Bonjour".into(),
                created_at: AT.into()
            };
            list(1)
        ],
        import: full.then(|| MeetingImport { from: some("Sacha"), imported_at: AT.into(), exported_at: AT.into() }),
        origin: full.then(|| MeetingOrigin { kind: "file".into(), name: "atelier-hublot.vtt".into(), imported_at: AT.into() }),
        tags: vec!["à relire".into(); list(1)],
        people: vec![PersonRef { key: "lea martin".into(), name: "Léa Martin".into() }; list(1)],
        point_states: vec![note_point(true); list(1)],
        actions_said_done: vec![action(full); list(1)],
    }
}

fn note_point(full: bool) -> NotePoint {
    NotePoint {
        note_id: 1,
        state: full.then(|| "covered".into()),
        by: full.then(|| "summary".into()),
        at_s: full.then_some(754.0),
        segment_id: full.then_some(3),
        carried: full.then(|| carried_to(true)),
    }
}

fn carried_to(full: bool) -> CarriedTo {
    CarriedTo { meeting_id: "m2".into(), title: full.then(|| "Point Nova".into()), started_at: full.then(|| AT.into()) }
}

fn project(full: bool) -> Project {
    Project {
        id: 1,
        name: "Nova".into(),
        context: "Refonte du site".into(),
        template: full.then(|| "standard".into()),
        archived: false,
        created_at: AT.into(),
        updated_at: full.then(|| AT.into()),
        language: full.then(|| "fr".into()),
        repo_ids: full.then(|| vec![1]),
        connectors: full.then(|| vec!["tracker".into()]),
        correlation: full.then_some(CorrelationMode::Auto),
        confidential: false,
        retention_days: full.then_some(30),
        agent: full.then(TierChoices::default),
    }
}

fn project_detail(full: bool) -> ProjectDetail {
    let job = || ProjectJob { state: "error".into(), error: some("quota"), finished_at: some(AT) };
    ProjectDetail {
        project: project(full),
        files: if full {
            vec![ProjectFile {
                id: 1,
                project_id: 1,
                name: "plan.pdf".into(),
                kind: "pdf".into(),
                size: 10,
                chars: 5,
                truncated: false,
                added_at: AT.into(),
            }]
        } else {
            Vec::new()
        },
        doc_chars: 5,
        doc_limit: 1000,
        status: full.then(|| ProjectStatus {
            markdown: "En cours".into(),
            updated_at: AT.into(),
            context_proposal: some("Refonte et migration"),
            stale: false,
        }),
        series: if full { vec![ProjectSeries { series: "s1".into(), title: "Point Nova".into() }] } else { Vec::new() },
        status_job: full.then(job),
        check_job: full.then(job),
    }
}

fn context(full: bool) -> MeetingContext {
    MeetingContext {
        resumable_until: full.then(|| "2026-11-16T10:30:00Z".to_string()),
        meeting_id: "m1".into(),
        text: "Préparer la démo".into(),
        template: full.then(|| "standard".into()),
        files: if full {
            vec![ContextFile {
                id: 1,
                meeting_id: "m1".into(),
                name: "ordre-du-jour.md".into(),
                kind: "texte".into(),
                size: 10,
                chars: 5,
                truncated: false,
                added_at: AT.into(),
            }]
        } else {
            Vec::new()
        },
        report_at: full.then(|| AT.into()),
        inherited_template: full.then(|| "standard".into()),
        inherited_source: full.then(|| "project".into()),
        series: full.then(|| "s1".into()),
        series_title: full.then(|| "Point Nova".into()),
        series_project_id: full.then_some(1),
        quota: full.then(|| QuotaWait { kind: JobKind::Report, agent: "Claude Code".into(), until: AT.into() }),
        in_progress: if full { vec![JobKind::Correlate] } else { Vec::new() },
        failure: full.then(|| JobFailure { kind: JobKind::Report, error: "délai dépassé".into() }),
        language: full.then(|| "en".into()),
        recorded_here: full.then(|| recorded_here(true)),
    }
}

fn recorded_here(full: bool) -> RecordedHere {
    RecordedHere {
        text: if full { TextState::Failed } else { TextState::Written },
        error: full.then(|| "transcription interrompue".into()),
        cut_at_s: full.then_some(1_458.0),
        no_space: full,
        no_voices: full,
    }
}

fn settings(full: bool) -> Settings {
    let mut s = Settings::default();
    // The default list differs between macOS and Linux.
    s.audio.call_apps = vec![CallApp {
        id: "teams".into(),
        name: "Teams".into(),
        bundles: vec!["com.example.teams".into()],
        enabled: true,
        browser: false,
    }];
    if full {
        s.voice.feedback_device = some("device-1");
        s.audio.input_device = some("device-2");
        s.audio.input_device_name = some("Micro USB");
        s.privacy.transcript_retention_days = Some(90);
        s.privacy.auto_export_dir = some("/srv/nova/exports");
        s.profile.launch_at_login = Some(true);
    }
    s
}

/// Every variant of an enum. The `match` stops compiling when one is added and not listed.
macro_rules! variants {
    ($type:ident: $($variant:ident),+) => {{
        let _listed = |v: $type| match v {
            $($type::$variant)|+ => (),
        };
        [$($type::$variant),+]
    }};
}

fn list<T: Clone>(full: bool, item: T) -> Vec<T> {
    if full { vec![item] } else { Vec::new() }
}

fn left_out_meeting(full: bool, reason: LeftOutReason) -> LeftOutMeeting {
    LeftOutMeeting { meeting_id: "m1".into(), title: full.then(|| "Point Nova".into()), started_at: AT.into(), reason }
}

fn existing_meeting(full: bool) -> ExistingMeeting {
    ExistingMeeting { meeting_id: "m1".into(), newer: full, from: full.then(|| "Sacha".into()), merged: full }
}

fn merge_candidate(full: bool) -> MergeCandidate {
    MergeCandidate {
        meeting_id: "m1".into(),
        title: full.then(|| "Point Nova".into()),
        started_at: AT.into(),
        ended_at: full.then(|| AT.into()),
        overlap_seconds: 600,
        confidential: false,
    }
}

fn shared_meeting(full: bool) -> SharedMeetingPreview {
    SharedMeetingPreview {
        share_id: "share-m1".into(),
        title: "Point Nova".into(),
        started_at: AT.into(),
        ended_at: full.then(|| AT.into()),
        segments: 12,
        decisions: 1,
        actions: 2,
        refs: 0,
        existing: full.then(|| existing_meeting(true)),
    }
}

fn shared_project(full: bool) -> SharedProjectPreview {
    SharedProjectPreview {
        share_id: "share-p1".into(),
        name: "Nova".into(),
        existing: full.then(|| ExistingProject { project_id: 1, name: "Nova".into(), archived: false }),
    }
}

fn share_preview(full: bool) -> SharePreview {
    SharePreview {
        kind: if full { "project".into() } else { "meeting".into() },
        sender: full.then(|| "Sacha".into()),
        exported_at: AT.into(),
        transcript: full,
        meetings: list(full, shared_meeting(true)),
        existing: full.then(|| existing_meeting(true)),
        project: full.then(|| shared_project(true)),
        merge_candidates: list(full, merge_candidate(true)),
    }
}

fn import_outcomes() -> Vec<ImportOutcome> {
    variants!(ImportStatus: Created, Existing, Updated)
        .into_iter()
        .map(|status| ImportOutcome { meeting_id: "m1".into(), status })
        .collect()
}

fn project_import(full: bool) -> ProjectImportOutcome {
    ProjectImportOutcome { project_id: 1, project_created: full, meetings: if full { import_outcomes() } else { Vec::new() } }
}

fn selection_share(full: bool) -> SelectionShare {
    SelectionShare {
        files: 1,
        left_out: list(full, selection_left_out(true, SelectedId::Meeting("m2".into()), SelectionLeftOutReason::Confidential)),
        meetings_left_out: list(full, left_out_meeting(true, LeftOutReason::Live)),
    }
}

fn selection_left_out(full: bool, id: SelectedId, reason: SelectionLeftOutReason) -> SelectionLeftOut {
    SelectionLeftOut { id, title: full.then(|| "Point Nova".into()), reason }
}

fn archive_preview_file(full: bool) -> ArchiveFilePreview {
    ArchiveFilePreview {
        name: "point-nova.steno".into(),
        preview: full.then(|| share_preview(true)),
        error: full.then(|| "fichier illisible".into()),
    }
}

fn archive_outcome_file(full: bool) -> ArchiveFileOutcome {
    ArchiveFileOutcome {
        name: "point-nova.steno".into(),
        meeting: full.then(|| import_outcomes().remove(0)),
        project: full.then(|| project_import(true)),
        error: full.then(|| "fichier illisible".into()),
    }
}

fn bulk<Id: Clone>(full: bool, id: Id) -> BulkOutcome<Id> {
    BulkOutcome {
        deleted: list(full, id.clone()),
        skipped: list(full, Skipped { id, title: full.then(|| "Point Nova".into()), reason: SkipReason::Live }),
        meetings: full.then_some(2),
    }
}

fn agent_tier(full: bool) -> TierChoice {
    let text = |t: &str| if full { t.into() } else { String::new() };
    TierChoice { agent: text("claude"), model: text("model-1"), effort: text("low") }
}

fn agent_info(full: bool, support: Support) -> AgentInfo {
    AgentInfo {
        id: "claude".into(),
        name: "Claude Code".into(),
        support,
        installed: full,
        version: full.then(|| "1.0.0".into()),
        error: full.then(|| "introuvable".into()),
        capabilities: Capabilities::default(),
        efforts: list(full, "low".into()),
        lists_models: full,
    }
}

fn audio_device(transport: &str) -> AudioDevice {
    AudioDevice { id: "device-1".into(), name: "Micro USB".into(), default: true, transport: transport.into() }
}

fn permissions(full: bool) -> Permissions {
    Permissions {
        microphone: "granted".into(),
        system_audio: "denied".into(),
        accessibility: "unknown".into(),
        calendar: "unknown".into(),
        available: full,
        // The default depends on the system the test runs on.
        platform: "linux".into(),
        sound_server: full.then(|| "PulseAudio".into()),
        session: full.then(|| "wayland".into()),
        global_shortcuts: full.then_some(false),
        app_command: full.then(|| "khairan-app".into()),
    }
}

fn skill_status(full: bool) -> SkillStatus {
    SkillStatus {
        targets: list(full, SkillTarget { agents: "Claude Code".into(), path: "/srv/nova/skill".into(), state: "outdated".into() }),
        mcp: list(full, McpTarget { agent: "claude".into(), registered: false, error: some("refusé"), stale: some("/srv/old/steno mcp") })
            .into_iter()
            .chain([McpTarget { agent: "codex".into(), registered: true, error: None, stale: None }])
            .collect(),
        manual: list(full, "opencode".into()),
        cli: full.then(|| "/srv/nova/bin/steno".into()),
        offer_cli_link: full,
    }
}

fn cli_link(full: bool) -> CliLink {
    CliLink {
        state: if full { "created" } else { "conflict" }.into(),
        link: "/srv/nova/.local/bin/khairan".into(),
        target: "/srv/nova/Khairan.app/Contents/MacOS/khairan".into(),
        path_line: some(r#"export PATH="$HOME/.local/bin:$PATH""#).filter(|_| full),
        profile: some("~/.zprofile").filter(|_| full),
    }
}

fn attendee(full: bool) -> CalendarAttendee {
    CalendarAttendee {
        name: full.then(|| "Sacha".into()),
        email: full.then(|| "sacha@example.com".into()),
        status: "accepted".into(),
        organizer: false,
        me: false,
    }
}

fn upcoming_event(full: bool) -> UpcomingEvent {
    UpcomingEvent {
        event: CalendarEvent {
            id: "e1".into(),
            title: "Point Nova".into(),
            start: AT.into(),
            end: AT.into(),
            all_day: false,
            location: full.then(|| "Salle 2".into()),
            url: full.then(|| "https://example.com/call".into()),
            notes: full.then(|| "Ordre du jour".into()),
            calendar: full.then(|| "Travail".into()),
            attendees: list(full, attendee(true)),
            series: full.then(|| "s1".into()),
        },
        meeting_id: full.then(|| "m1".into()),
    }
}

fn quality(full: bool) -> Quality {
    Quality { score: 0.5, passed: true, minutes: full.then_some(3.5), measured_on: "2026-03-02".into() }
}

fn local_entry(full: bool) -> LocalModelEntry {
    LocalModelEntry {
        model: CatalogModel {
            id: "small".into(),
            name: "Small".into(),
            family: "Example".into(),
            size_class: "fast".into(),
            file: "small.gguf".into(),
            url: "https://example.com/small.gguf".into(),
            sha256: "0".repeat(64),
            size: 1024,
            license: "Apache-2.0".into(),
            author: "Example".into(),
            languages: vec!["fr".into()],
            params_b: 1.5,
            min_ram_gb: 8,
            n_ctx: 8192,
            quality: full.then(|| quality(true)),
        },
        installed: full,
        verdict: "ok".into(),
        minutes_per_meeting: full.then_some(4),
    }
}

fn download(full: bool) -> Download {
    Download { model: "small".into(), received: 10, total: 100, state: "failed".into(), error: full.then(|| "réseau".into()) }
}

fn recording_import(full: bool) -> RecordingImport {
    RecordingImport {
        id: "import-1".into(),
        file_name: "Atelier_Hublot.m4a".into(),
        title: "Atelier Hublot".into(),
        state: if full { "done" } else { "running" }.into(),
        stage: if full { "saving" } else { "transcribe" }.into(),
        done: 300.5,
        total: 612.5,
        sentences: 42,
        confidential: full,
        meeting_id: full.then(|| "m1".into()),
        error: full.then(|| "Ce fichier est endommagé ou incomplet.".into()),
        cancelled_by: full.then(|| "listening".into()),
    }
}

fn local_status(full: bool) -> LocalModelStatus {
    LocalModelStatus {
        active: "small".into(),
        recommended: full.then(|| "small".into()),
        models: list(full, local_entry(true)),
        helper: full,
        machine: Machine { ram_gb: full.then_some(16), cores: 8, apple_silicon: false, cpu_supported: true },
        download: full.then(|| download(true)),
        catalog_overridden: false,
    }
}

/// `.steno` sharing and bulk deletion.
fn sharing_samples() -> Value {
    let existing_project = ExistingProject { project_id: 1, name: "Nova".into(), archived: true };
    let merge = MergeOutcome {
        meeting_id: "m1".into(),
        sentences_added: 3,
        sentences_skipped_as_duplicates: 1,
        actions_added: 1,
        decisions_added: 0,
        refs_added: 0,
        summary_queued: true,
    };
    let left_out = |full: bool| list(full, left_out_meeting(true, LeftOutReason::Confidential));
    let preview = |full: bool| ProjectFilePreview { meetings: 2, left_out: left_out(full) };
    let exported = |full: bool| EncodedProjectFile { data: "UEsDBA==".into(), left_out: left_out(full) };
    let opened = |full: bool| OpenedFile { data: "UEsDBA==".into(), preview: share_preview(full) };
    let archive =
        |full: bool| EncodedSelectionArchive { data: "UEsDBA==".into(), name: "steno-reunions.zip".into(), share: selection_share(full) };
    let saved = |full: bool| SavedSelectionArchive { path: "/srv/nova/steno-reunions.zip".into(), share: selection_share(full) };
    let reasons = variants!(SelectionLeftOutReason: Confidential, Planned, Live, NotFound);
    let selection_left_outs: Vec<_> = reasons
        .into_iter()
        .map(|reason| selection_left_out(true, SelectedId::Meeting("m1".into()), reason))
        .chain([selection_left_out(false, SelectedId::Project(1), SelectionLeftOutReason::NotFound)])
        .collect();
    let left_out_meetings: Vec<_> = variants!(LeftOutReason: Confidential, Live)
        .into_iter()
        .map(|reason| left_out_meeting(true, reason))
        .chain([left_out_meeting(false, LeftOutReason::Live)])
        .collect();
    let skip_reasons = variants!(SkipReason: Live, Planned, NotFound, Failed);
    json!({
        "SharePreview": pair(share_preview(true), share_preview(false)),
        "SharedMeetingPreview": pair(shared_meeting(true), shared_meeting(false)),
        "SharedProjectPreview": pair(shared_project(true), shared_project(false)),
        "ExistingMeeting": pair(existing_meeting(true), existing_meeting(false)),
        "SharedProjectPreview['existing']": json!([existing_project]),
        "MergeCandidate": pair(merge_candidate(true), merge_candidate(false)),
        "MergeOutcome": json!([merge]),
        "ImportOutcome": import_outcomes(),
        "LeftOutMeeting": left_out_meetings,
        "ProjectFilePreview": pair(preview(true), preview(false)),
        "ProjectFileExport": pair(exported(true), exported(false)),
        "ProjectImportOutcome": pair(project_import(true), project_import(false)),
        "OpenedMeetingFile": pair(opened(true), opened(false)),
        // Arguments, read by hand in the API (`api::tests` has the core accept them).
        "ShareSelection": json!([{ "meetingIds": ["m1"] }, { "projectIds": [1] }]),
        "SelectionLeftOut": selection_left_outs,
        "SelectionShare": pair(selection_share(true), selection_share(false)),
        "SelectionArchive": pair(archive(true), archive(false)),
        "SavedSelectionArchive": pair(saved(true), saved(false)),
        "ArchiveFilePreview": pair(archive_preview_file(true), archive_preview_file(false)),
        "ArchivePreview": pair(
            ArchivePreview { files: vec![archive_preview_file(true)] },
            ArchivePreview { files: Vec::new() },
        ),
        "ArchiveFileOutcome": pair(archive_outcome_file(true), archive_outcome_file(false)),
        "ArchiveImportOutcome": pair(
            ArchiveImportOutcome { files: vec![archive_outcome_file(true)] },
            ArchiveImportOutcome { files: Vec::new() },
        ),
        "BulkSkipReason": skip_reasons,
        "BulkSkipped<string>": skip_reasons.map(|reason| Skipped { id: "m1".to_string(), title: None, reason }),
        "BulkOutcome<string>": pair(bulk(true, "m1".to_string()), bulk(false, "m1".to_string())),
        "BulkOutcome<number>": pair(bulk(true, 1_i64), bulk(false, 1_i64)),
    })
}

/// Agents, audio, wake word, permissions, doctor, local model, calendar, templates and skill.
fn system_samples() -> Value {
    let agents: Vec<_> = variants!(Support: Supported, Experimental, Generic)
        .into_iter()
        .map(|support| agent_info(true, support))
        .chain([agent_info(false, Support::Generic)])
        .collect();
    let model = |full: bool| ModelInfo { id: "model-1".into(), name: "Model 1".into(), note: full.then(|| "rapide".into()) };
    let devices: Vec<_> = ["builtin", "usb", "bluetooth", "virtual", "aggregate", "other"].map(audio_device).into();
    let wake_check =
        WakeCheck { warnings: vec!["mot court".into()], errors: Vec::new(), syllables: 2, history_count: 0, meetings_scanned: 3 };
    let variant_check = VariantCheck {
        accepted: vec!["stenno".into()],
        rejected: vec![Rejected { variant: "été".into(), reason: "mot courant".into() }],
    };
    let wake = |full: bool| WakeDetect::new(full.then(|| (Intent::Search, "la livraison".into())));
    let doctor = |full: bool, status: &str| DoctorItem {
        name: "Micro".into(),
        status: status.into(),
        message: "prêt".into(),
        fix: full.then(|| "brancher un micro".into()),
    };
    let custom = CustomTemplate { id: "demo".into(), name: "Démo".into(), instructions: "Trois points".into() };
    let template = Template {
        id: "demo".into(),
        name: "Démo".into(),
        description: "Compte rendu court".into(),
        instructions: "Trois points".into(),
        builtin: false,
    };
    let draft = TemplateDraft { name: "Démo".into(), instructions: "Trois points".into() };
    let participant =
        |full: bool| Participant { name: "Sacha".into(), email: full.then(|| "sacha@example.com".into()), source: "manual".into() };
    let upcoming = |full: bool| Upcoming {
        planned: list(full, meeting(true)),
        with_notes: list(full, "m1".to_string()),
        events: list(full, upcoming_event(true)),
        calendar: "granted".into(),
    };
    let capabilities =
        AgentCapabilities { local_only: false, agent_features: true, local_summary: false, confidential_summary: true, local_ready: true };
    json!({
        "AgentInfo": agents,
        "ModelInfo": pair(model(true), model(false)),
        "TestAgentResult": json!([TestAgentResult { ok: true, message: "OK".into(), duration_ms: 1200 }]),
        "AgentCapabilities": json!([capabilities]),
        "AgentTier": pair(agent_tier(true), agent_tier(false)),
        "AgentTiers": json!([TierChoices { search: agent_tier(true), summary: agent_tier(false), quick: agent_tier(false) }]),
        "AudioDevice": devices,
        "AudioDevices": pair(
            AudioDevices { inputs: vec![audio_device("usb")], outputs: vec![audio_device("builtin")] },
            AudioDevices::default(),
        ),
        "WakeCheck": json!([wake_check]),
        "VariantCheck": pair(variant_check, VariantCheck::default()),
        "WakeDetect": pair(wake(true), wake(false)),
        "WakeText": json!([WakeText { text: "Sténo".into() }]),
        "PermissionKind": PERMISSION_KINDS,
        "PermissionValue": variants!(PermissionValue: Granted, Denied, Unknown),
        "Permissions": pair(permissions(true), permissions(false)),
        "DoctorItem": json!([doctor(true, "error"), doctor(true, "warn"), doctor(false, "ok")]),
        "VoiceVerbs": json!([Settings::default().voice.verbs]),
        "CallApp": json!(settings(false).audio.call_apps),
        "CustomTemplate": json!([custom]),
        "ReportSettings": json!([Settings::default().report]),
        "ReportTemplate": json!([template]),
        "TemplateDraft": json!([draft]),
        "SkillStatus": pair(skill_status(true), skill_status(false)),
        "CliLink": pair(cli_link(true), cli_link(false)),
        "OldApp": json!([
            OldApp { path: "/Applications/Steno.app".into(), running: false },
            OldApp { path: "/Users/sacha/Applications/Steno.app".into(), running: true },
        ]),
        "Participant": pair(participant(true), participant(false)),
        "PrepAnswer": json!([PrepAnswer { question: "Qui présente ?".into(), answer: "Sacha".into() }]),
        "CalendarAttendee": pair(attendee(true), attendee(false)),
        "UpcomingEvent": pair(upcoming_event(true), upcoming_event(false)),
        "Upcoming": pair(upcoming(true), upcoming(false)),
        "CalendarSource": pair(calendar_source(true), calendar_source(false)),
        "LocalModelQuality": pair(quality(true), quality(false)),
        "LocalModelEntry": pair(local_entry(true), local_entry(false)),
        "LocalDownload": pair(download(true), download(false)),
        "LocalModelStatus": pair(local_status(true), local_status(false)),
        "RecordingPreview": pair(
            RecordingPreview {
                path: "/home/demo/Atelier_Hublot.m4a".into(),
                file_name: "Atelier_Hublot.m4a".into(),
                size: 18_400_000,
                title: "Atelier Hublot".into(),
                started_at: some(AT),
            },
            RecordingPreview { path: "/home/demo/memo.ogg".into(), file_name: "memo.ogg".into(), size: 1_200, title: "memo".into(), started_at: None },
        ),
        "RecordingImport": pair(recording_import(true), recording_import(false)),
        "TranscriptPreview": pair(
            TranscriptPreview {
                path: "/home/demo/atelier-hublot.md".into(),
                file_name: "atelier-hublot.md".into(),
                size: 1_240,
                format: "md".into(),
                title: "Atelier Hublot".into(),
                started_at: some(AT),
                sentences: 3,
                speakers: vec!["Inès Moreau".into(), "Sacha Lefèvre".into()],
                notes: true,
                timed: true,
                duration: 24.0,
                existing: some("2026-10-05-1400-atelier-hublot"),
            },
            TranscriptPreview {
                path: "/home/demo/point.txt".into(),
                file_name: "point.txt".into(),
                size: 80,
                format: "txt".into(),
                title: "point".into(),
                started_at: None,
                sentences: 0,
                speakers: vec![],
                notes: false,
                timed: false,
                duration: 60.0,
                existing: None,
            },
        ),
        "TranscriptImported": pair(
            TranscriptImported { meeting_id: "2026-10-05-1400-atelier-hublot".into(), created: true },
            TranscriptImported { meeting_id: "2026-10-05-1400-atelier-hublot".into(), created: false },
        ),
        "TranscriptBatchPreview": pair(
            TranscriptBatchPreview {
                path: "/home/demo/granola-export.csv".into(),
                name: "granola-export.csv".into(),
                source: "granola_csv".into(),
                items: vec![
                    TranscriptBatchItem {
                        key: "row-2".into(),
                        title: "Point Cygne".into(),
                        started_at: Some("2026-10-05T14:00:00+02:00".into()),
                        sentences: 3,
                        notes: true,
                        participants: 2,
                        granola: true,
                        existing: None,
                        error: None,
                    },
                    TranscriptBatchItem {
                        key: "row-3".into(),
                        title: "Note Granola 2".into(),
                        started_at: None,
                        sentences: 0,
                        notes: false,
                        participants: 0,
                        granola: false,
                        existing: None,
                        error: Some("ni transcription ni notes dans cette note".into()),
                    },
                ],
                truncated: false,
            },
            TranscriptBatchPreview {
                path: "/home/demo/Granola".into(),
                name: "Granola".into(),
                source: "folder".into(),
                items: vec![TranscriptBatchItem {
                    key: "2026-10/point-equipe.md".into(),
                    title: "Point d'équipe".into(),
                    started_at: Some("2026-10-08T09:00:00+02:00".into()),
                    sentences: 3,
                    notes: true,
                    participants: 2,
                    granola: true,
                    existing: Some("2026-10-08-0900-point-d-equipe".into()),
                    error: None,
                }],
                truncated: true,
            },
        ),
        "TranscriptBatchItem": pair(
            TranscriptBatchItem {
                key: "2026-10/atelier-recette.md".into(),
                title: "Atelier recette".into(),
                started_at: Some("2026-10-09T15:00:00+02:00".into()),
                sentences: 2,
                notes: false,
                participants: 0,
                granola: false,
                existing: None,
                error: None,
            },
            TranscriptBatchItem {
                key: "vide.txt".into(),
                title: "vide".into(),
                started_at: None,
                sentences: 0,
                notes: false,
                participants: 0,
                granola: false,
                existing: None,
                error: Some("ce fichier est vide".into()),
            },
        ),
        "TranscriptBatchOutcome": pair(
            TranscriptBatchOutcome { created: vec!["2026-10-05-1400-point-cygne".into()], existing: 1, failed: vec![] },
            TranscriptBatchOutcome {
                created: vec![],
                existing: 0,
                failed: vec![TranscriptBatchFailure {
                    key: "row-3".into(),
                    title: "Note Granola 2".into(),
                    error: "ni transcription ni notes dans cette note".into(),
                }],
            },
        ),
        "MemoImportPreview": pair(
            MemoImportPreview {
                path: "/home/demo/Coffre".into(),
                name: "Coffre".into(),
                source: "folder".into(),
                items: vec![
                    MemoImportItem {
                        key: "Plan.md".into(),
                        title: "Plan Q3".into(),
                        created_at: Some(AT.into()),
                        updated_at: Some(AT.into()),
                        tags: vec!["roadmap".into()],
                        links: 2,
                        unresolved_links: 1,
                        attachments: 1,
                        existing: None,
                        error: None,
                    },
                    MemoImportItem {
                        key: "Trop-long.md".into(),
                        title: "Trop-long".into(),
                        created_at: None,
                        updated_at: None,
                        tags: vec![],
                        links: 0,
                        unresolved_links: 0,
                        attachments: 0,
                        existing: None,
                        error: Some("le fichier dépasse 1 Mo".into()),
                    },
                ],
                truncated: false,
                new_count: 1,
                existing_count: 0,
                error_count: 1,
                links_converted: 2,
                unresolved_links: 1,
                attachments: 1,
            },
            MemoImportPreview {
                path: "/home/demo/notes.zip".into(),
                name: "notes.zip".into(),
                source: "zip".into(),
                items: vec![],
                truncated: true,
                new_count: 0,
                existing_count: 0,
                error_count: 0,
                links_converted: 0,
                unresolved_links: 0,
                attachments: 0,
            },
        ),
        "MemoImportItem": pair(
            MemoImportItem {
                key: "sub/Architecture.md".into(),
                title: "Architecture".into(),
                created_at: Some(AT.into()),
                updated_at: Some(AT.into()),
                tags: vec!["tech".into()],
                links: 1,
                unresolved_links: 0,
                attachments: 1,
                existing: Some(42),
                error: None,
            },
            MemoImportItem {
                key: "vide.txt".into(),
                title: "vide".into(),
                created_at: None,
                updated_at: None,
                tags: vec![],
                links: 0,
                unresolved_links: 0,
                attachments: 0,
                existing: None,
                error: Some("la note est vide".into()),
            },
        ),
        "MemoImportOutcome": pair(
            MemoImportOutcome { created: vec![42, 43], existing: 1, attachments: 2, links_converted: 3, failed: vec![] },
            MemoImportOutcome {
                created: vec![],
                existing: 0,
                attachments: 0,
                links_converted: 0,
                failed: vec![MemoImportFailure {
                    key: "vide.txt".into(),
                    title: "vide".into(),
                    error: "la note est vide".into(),
                }],
            },
        ),
        "MemoImportFailure": json!([MemoImportFailure {
            key: "vide.txt".into(),
            title: "vide".into(),
            error: "la note est vide".into(),
        }]),
    })
}

/// Types nested in the meeting and project samples, enums, and the arguments the core reads.
fn nested_samples() -> Value {
    let detail = detail(true);
    let bare_speaker = Speaker { label: "Eux-2".into(), display_name: None };
    let bare_report = Report { provider: None, model: None, correlation_stale: false, ..detail.report.clone().unwrap() };
    let bare_ref = ReportRef { title: None, url: None, note: None, ..detail.refs[0].clone() };
    let bare_draft = Draft { target: None, ..detail.drafts[0].clone() };
    let bare_import = MeetingImport { from: None, ..detail.import.clone().unwrap() };
    let check = |status| ActionCheck { status, evidence: "Brouillon présent".into(), url: None, checked_at: AT.into(), stale: false };
    let mut checks: Vec<_> = variants!(CheckStatus: Done, InProgress, NotStarted, Unknown).into_iter().map(check).collect();
    checks.extend(action(true).check);
    let context = context(true);
    let project_detail = project_detail(true);
    let bare_status = ProjectStatus { context_proposal: None, ..project_detail.status.clone().unwrap() };
    let bare_job = ProjectJob { state: "pending".into(), error: None, finished_at: None };
    let settings = |full: bool| ProjectSettings {
        repo_ids: full.then(|| vec![1]),
        connectors: full.then(|| vec!["tracker".into()]),
        correlation: full.then_some(CorrelationMode::Off),
        confidential: full,
        retention_days: full.then_some(30),
        agent: full.then(TierChoices::default),
    };
    // Filters are arguments, left out of the request rather than `null`: only the full shape.
    let meeting_filter = MeetingFilter {
        query: some("vendredi"),
        from: some(AT),
        to: some(AT),
        correlated: Some(true),
        open_actions: Some(true),
        planned: Some(false),
        project_id: Some(1),
        no_project: Some(false),
        tag: some("recrutement"),
        // Never on the wire (`steno mcp` sets it in Rust).
        public_only: true,
        limit: Some(20),
        offset: Some(0),
    };
    let memo_filter = MemoFilter {
        query: some("budget"),
        project_id: Some(1),
        no_project: true,
        tag: some("recrutement"),
        // Never on the wire (`steno mcp` sets it in Rust).
        public_only: true,
        limit: Some(50),
        offset: Some(0),
        after: Some(memo_cursor(true)),
        created_from: some(AT),
        ranked: true,
        folder_id: Some(2),
        sort: Some(MemoSort::Title),
        pins_first: true,
        group_day_notes: true,
    };
    let action_filter = ActionFilter { status: some("open"), owner: some("Eux-2"), from: some(AT), to: some(AT), project_id: Some(1) };
    json!({
        "Channel": variants!(Channel: Me, Them).map(Channel::as_str),
        "Intent": variants!(Intent: Search, Check, Note, Recap, Cancel, Stop, History),
        "Tier": variants!(Tier: Quick, Search, Summary),
        "Speaker": pair(detail.speakers[0].clone(), bare_speaker),
        "MeetingVoice": pair(
            MeetingVoice { label: "Eux-2".into(), can_remember: true, remembered: false, proposed_name: Some("Sacha".into()) },
            MeetingVoice { label: "Eux-2".into(), can_remember: false, remembered: true, proposed_name: None },
        ),
        "RememberedVoice": [RememberedVoice { id: "v1".into(), name: "Sacha".into(), last_meeting: AT.into(), meetings: 2 }],
        "Note": pair(note(true), note(false)),
        "NotePoint": pair(note_point(true), note_point(false)),
        "CarriedTo": pair(carried_to(true), carried_to(false)),
        "CarriedPoint": [CarriedPoint { note_id: 1, copy_id: 2, detail_ids: vec![3] }],
        "Extract": pair(extract(true), extract(false)),
        "ExtractSentence": pair(extract_sentence(true), extract_sentence(false)),
        "Chapter": pair(chapter(true), chapter(false)),
        "ExtractSuggestion": pair(extract_suggestion(true), extract_suggestion(false)),
        "Report": pair(detail.report.clone().unwrap(), bare_report),
        "ReportVersion": detail.report_versions,
        "ReportRef": pair(detail.refs[0].clone(), bare_ref),
        "Draft": pair(detail.drafts[0].clone(), bare_draft),
        "MeetingImport": pair(detail.import.clone().unwrap(), bare_import),
        "MeetingOrigin": detail.origin.clone().map(|o| vec![o]).unwrap_or_default(),
        "ActionCheck": checks,
        "ReportTranslations": pair(translations(true), translations(false)),
        "ReportTranslation": translations(true).list,
        "TranscriptTranslations": pair(transcript_translations(true), transcript_translations(false)),
        "TranscriptTranslation": transcript_translations(true).list,
        "TranslatedSentence": [TranslatedSentence { segment_id: 12, text: "The quote arrives on Monday.".into() }],
        "TranscriptTranslationPlan": [TranscriptTranslationPlan { sentences: 640, requests: 4, agent: "claude-code".into() }],
        "TranslationJob": pair(translation_job(true), translation_job(false)),
        "LiveCall": pair(
            CallState { active: true, app: some("teams"), app_name: some("Teams"), title: some("Point Nova") },
            CallState::default(),
        ),
        "ProjectBrief['last_meeting']": json!([BriefMeeting { id: "m1".into(), title: None, started_at: AT.into() }]),
        "ContextFile": context.files,
        "QuotaWait": json!([context.quota]),
        "JobFailure": json!([context.failure]),
        "RecordedHere": pair(recorded_here(true), recorded_here(false)),
        "Project": pair(project(true), project(false)),
        "ProjectFile": project_detail.files,
        "ProjectStatus": pair(project_detail.status.clone().unwrap(), bare_status),
        "ProjectJob": pair(project_detail.status_job.clone().unwrap(), bare_job),
        "ProjectSettings": pair(settings(true), settings(false)),
        "MeetingFilter": json!([meeting_filter]),
        "ActionFilter": json!([action_filter]),
        "Memo": pair(memo(true), memo(false)),
        "MemoRewrite": json!([memo_rewrite()]),
        "MemoVersionReason": variants!(MemoVersionReason: Edit, Ai, Restore, Conflict, Sync, Device),
        "MemoVersion": json!([memo_version(MemoVersionReason::Ai)]),
        "MemoVersionText": json!([MemoVersionText { version: memo_version(MemoVersionReason::Edit), body: "Trois écrans.".into() }]),
        "MemoAssistAction": variants!(MemoAssistAction: Fix, Clarify, Shorten, Expand, Translate, Structure, Link, ExtractActions),
        "AssistLinkSuggestion": json!([assist_link_suggestion()]),
        "AssistActionItem": pair(assist_action_item(true), assist_action_item(false)),
        "MemoAssist": pair(memo_assist(true), memo_assist(false)),
        "MemoFilter": json!([memo_filter]),
        "MemoSort": variants!(MemoSort: Updated, Created, Title),
        "MemoSummary": pair(memo_summary(true), memo_summary(false)),
        "MemoCursor": pair(memo_cursor(true), memo_cursor(false)),
        "MemoChangeKind": variants!(MemoChangeKind: Body, Meta, Deleted),
        "MemosChanged": pair(MemosChanged::one(memo_summary(true), MemoChangeKind::Body), MemosChanged::many()),
        "MemoPage": pair(
            MemoPage { memos: vec![memo_summary(true)], pinned: vec![memo_summary(true)], next: Some(memo_cursor(true)), total: 2 },
            MemoPage { memos: vec![], pinned: vec![], next: None, total: 0 },
        ),
        "NoteBoxFilter": json!([NoteBoxFilter {
            status: Some(NoteBoxStatus::Open),
            project_id: Some(1),
            after: Some(memo_cursor(false)),
            limit: Some(20),
        }]),
        "NoteBox": json!([note_box()]),
        "NoteBoxes": json!([note_boxes()]),
        "NoteBoxesPage": pair(
            NoteBoxesPage { notes: vec![note_boxes()], next: Some(memo_cursor(false)), confidential_left_out: true },
            NoteBoxesPage { notes: vec![], next: None, confidential_left_out: false },
        ),
        "DayNotePage": pair(
            DayNotePage { memos: vec![memo_summary(true)], next: Some("2026-03-12".into()), total: 4 },
            DayNotePage { memos: vec![], next: None, total: 0 },
        ),
        "MeetingNoteSummary": pair(meeting_note(true), meeting_note(false)),
        "MeetingNoteCursor": json!([MeetingNoteCursor { key: "2026-03-12T10:00:00+01:00".into(), id: "m1".into() }]),
        "MeetingNotesPage": pair(
            MeetingNotesPage { meetings: vec![meeting_note(true)], next: Some(MeetingNoteCursor { key: "point".into(), id: "m1".into() }), total: 2 },
            MeetingNotesPage { meetings: vec![], next: None, total: 0 },
        ),
        "DayNoteAround": pair(
            DayNoteAround { memo: memo_summary(true), previous: Some(2), next: Some(3) },
            DayNoteAround { memo: memo_summary(false), previous: None, next: None },
        ),
        "DayNoteLine": pair(day_note_line(true), day_note_line(false)),
        "DayNote": json!([DayNote {
            id: 3,
            day: "2026-03-12".into(),
            confidential: false,
            lines: vec![day_note_line(true)],
            line_count: 4,
        }]),
        "MemoDeletion": pair(MemoDeletion { trashed: true }, MemoDeletion { trashed: false }),
        "MemosDeletion": pair(
            MemosDeletion { trashed: vec![1, 2], removed: vec![3], not_found: vec![4] },
            MemosDeletion { trashed: vec![], removed: vec![], not_found: vec![] },
        ),
        "MeetingDeletion": pair(MeetingDeletion { trashed: true }, MeetingDeletion { trashed: false }),
        "MeetingsRestoration": pair(
            MeetingsRestoration { restored: vec!["m1".into()], not_found: vec!["m2".into()] },
            MeetingsRestoration { restored: vec![], not_found: vec![] },
        ),
        "TrashedMeeting": pair(trashed_meeting(true), trashed_meeting(false)),
        "MeetingTrashPage": pair(
            MeetingTrashPage { meetings: vec![trashed_meeting(true)], total: 1 },
            MeetingTrashPage { meetings: vec![], total: 0 },
        ),
        "MemosMove": pair(MemosMove { moved: vec![1, 2], not_found: vec![3] }, MemosMove { moved: vec![], not_found: vec![] }),
        "MemoFolder": pair(memo_folder(true), memo_folder(false)),
        "MemoFolderRoot": pair(
            MemoFolderRoot { project_id: Some(1), notes: 2, total: 7 },
            MemoFolderRoot { project_id: None, notes: 0, total: 0 },
        ),
        "MemoFolderTree": pair(
            MemoFolderTree {
                folders: vec![memo_folder(false), memo_folder(true)],
                roots: vec![MemoFolderRoot { project_id: None, notes: 0, total: 0 }, MemoFolderRoot { project_id: Some(1), notes: 2, total: 7 }],
            },
            MemoFolderTree { folders: vec![], roots: vec![] },
        ),
        "MemoSyncState": variants!(MemoSyncState: Syncing, Active, PausedConfidential, PausedDeletions, PausedElsewhere, Missing),
        "MemoSyncFileError": json!([MemoSyncFileError { path: "Hublot/Recette.md".into(), error: "impossible de supprimer Recette.md".into() }]),
        "MemoSyncLink": pair(memo_sync_link(true), memo_sync_link(false)),
        "PendingWikilinks": json!([PendingWikilinks { notes: 12, renamed: 2, title: "Recette du lot 2".into() }]),
        "MemoSyncPreview": pair(
            MemoSyncPreview { dir: "/home/demo/Coffre".into(), name: "Coffre".into(), git: true, notes: 120, truncated: true },
            MemoSyncPreview { dir: "/home/demo/Vide".into(), name: "Vide".into(), git: false, notes: 0, truncated: false },
        ),
        "MemoSyncDeletions": variants!(MemoSyncDeletions: Trash, Restore),
        "DeviceSyncAddress": pair(device_sync_address(DeviceSyncAddressKind::Wifi), device_sync_address(DeviceSyncAddressKind::Tailscale)),
        "DeviceSyncAi": pair(device_sync_ai("Codex", Some("OpenAI")), DeviceSyncAi::default()),
        "DeviceSyncDevice": device_sync_devices(),
        "DeviceSyncService": variants!(DeviceSyncService: Icloud, GoogleDrive, Onedrive, Dropbox, Nextcloud, Folder),
        "DeviceSyncSpaceChoice": [DeviceSyncSpaceChoice { service: DeviceSyncService::Dropbox, dir: "/home/demo/Dropbox".into() }],
        "DeviceSyncHeldItem": pair(
            DeviceSyncHeldItem { kind: DeviceSyncItemKind::Note, id: "1".into(), title: "Idée Hublot".into(), at: Some(AT.into()), confidential: true },
            DeviceSyncHeldItem { kind: DeviceSyncItemKind::Project, id: "2".into(), title: "Cygne".into(), at: None, confidential: false },
        ),
        "DeviceSyncWaiting": pair(
            DeviceSyncWaiting { notes: vec![1], meetings: vec!["2026-12-01_0930_cygne".into()], actions: vec![3] },
            DeviceSyncWaiting::default(),
        ),
        "DeviceSyncCodeState": device_sync_code_states(),
        "DeviceSyncElsewhere": device_sync_elsewhere(),
        "DeviceSyncStatus": [
            device_sync_status(true),
            device_sync_status(false),
            DeviceSyncStatus { paused: Some(DeviceSyncPause::Removed), ..device_sync_status(false) },
            DeviceSyncStatus {
                files: Some(DeviceSyncFiles { left: 1, bytes: 1_200, waits: Some(DeviceSyncFilesWait::Room), any_network: true }),
                ..device_sync_status(false)
            },
            DeviceSyncStatus {
                files: Some(DeviceSyncFiles { left: 0, bytes: 0, waits: None, any_network: false }),
                ..device_sync_status(false)
            },
            DeviceSyncStatus { space: Some(device_sync_space(DeviceSyncSpaceState::Missing)), ..device_sync_status(false) },
            DeviceSyncStatus { space: Some(device_sync_space(DeviceSyncSpaceState::Error)), ..device_sync_status(false) },
        ],
        "DeviceSyncCode": [DeviceSyncCode {
            code: "khairan://link#AbCdEf".into(),
            qr: DeviceSyncQr { size: 29, path: "M0 0h7v1h-7z".into() },
            expires_at: AT.into(),
        }],
        "MemoTrashPage": pair(
            MemoTrashPage { memos: vec![memo_summary(true)], total: 1 },
            MemoTrashPage { memos: vec![], total: 0 },
        ),
        "LinkKind": variants!(LinkKind: Note, Meeting, Extract, Person, Project, Action, Decision),
        "LinkRef": json!([LinkRef { kind: LinkKind::Action, target: "m1/7".into() }]),
        "LinkTarget": pair(link_target(true), link_target(false)),
        "LinkStatus": variants!(LinkStatus: Found, Deleted, NotInReport),
        "ResolvedLink": resolved_links(),
        "Backlink": pair(backlink(false), backlink(true)),
        "BacklinkPage": pair(
            BacklinkPage { backlinks: vec![backlink(false), backlink(true)], next: Some(memo_cursor(false)), total: 3 },
            BacklinkPage { backlinks: vec![], next: None, total: 0 },
        ),
        "DictationStatus": pair(
            DictationStatus {
                id: some("d-1"),
                state: "done".into(),
                memo_id: Some(1),
                text: some("Relire le devis Hublot demain matin."),
                confidential: false,
                error: some("Accès au micro refusé : dictée impossible."),
                level: Some(-24.5),
            },
            DictationStatus::default(),
        ),
    })
}

/// Each event as it is sent: those of the core through `to_wire`, those of the desktop app from
/// the payload types it emits.
fn event_samples() -> serde_json::Map<String, Value> {
    let core = [
        CoreEvent::Live(LiveState::default()),
        CoreEvent::Dictation(DictationStatus::default()),
        CoreEvent::Segment(segment(true)),
        CoreEvent::SegmentDeleted { meeting_id: "m1".into(), id: 1 },
        CoreEvent::Request(request(true)),
        CoreEvent::Report { meeting_id: "m1".into(), version: 2 },
        CoreEvent::MeetingsChanged,
        CoreEvent::StopPrompt,
        CoreEvent::Update(UpdateStatus { state: "checking".into(), ..update(false) }),
        CoreEvent::SettingsChanged(Box::new(settings(true))),
        CoreEvent::LocalModel(download(true)),
        CoreEvent::RecordingImport(recording_import(true)),
        CoreEvent::Notes { meeting_id: "m1".into() },
        CoreEvent::Transcript { meeting_id: "m1".into() },
        CoreEvent::MemoSync(memo_sync_link(true)),
        CoreEvent::DeviceSync(Box::new(device_sync_status(true))),
    ];
    let mut events: Vec<(&str, Value)> = core.iter().map(|e| e.to_wire().unwrap()).map(|(name, p)| (name, json!([p]))).collect();
    // One note changed, one was deleted, several changed.
    let memos = [
        MemosChanged::one(memo_summary(true), MemoChangeKind::Meta),
        MemosChanged { write_id: Some(7), links_changed: true, ..MemosChanged::one(memo_summary(true), MemoChangeKind::Body) },
        MemosChanged::deleted(1),
        MemosChanged::many(),
    ];
    let memos: Vec<Value> = memos.into_iter().map(|c| CoreEvent::Memos(c).to_wire().unwrap().1).collect();
    let island = |notch| IslandState { expanded: true, notch };
    events.extend([
        ("steno://memos", Value::Array(memos)),
        ("steno://navigate", json!([Navigate { route: "/meetings".into() }])),
        ("steno://island", pair(island(Some(Notch { width: 180.0, height: 32.0 })), island(None))),
        // The app emits `()`.
        ("steno://opened-files", json!([null])),
        ("steno://data-deleted", json!([null])),
        ("steno://quitting", json!([null])),
    ]);
    events.into_iter().map(|(name, payloads)| (format!("EventMap['{name}']"), payloads)).collect()
}

fn update(full: bool) -> UpdateStatus {
    UpdateStatus {
        current: "1.0.0".into(),
        latest: full.then(|| "1.1.0".into()),
        available: full,
        url: full.then(|| "https://example.com/release".into()),
        notes: full.then(|| "Correctifs".into()),
        published_at: full.then(|| AT.into()),
        checked_at: full.then(|| AT.into()),
        state: "idle".into(),
        message: full.then(|| "installation impossible".into()),
        source_dir: full.then(|| "/srv/steno".into()),
        can_install: full,
        prebuilt_fallback: false,
        log_path: full.then(|| "/srv/steno/update.log".into()),
    }
}

/// The files attached to notes (#1095).
fn attachment_samples() -> Value {
    json!({
        "NoteTemplate": json!([NoteTemplate { id: 3, name: "Revue de la semaine".into(), confidential: true, builtin: false }]),
        "NoteTemplateText": pair(
            NoteTemplateText { body: "## {date}\n".into(), tags: vec!["revue".into()], project_id: Some(1), confidential: true },
            NoteTemplateText { body: String::new(), tags: vec![], project_id: None, confidential: false },
        ),
        "MemoFile": json!([
            MemoFile { id: 7, memo_id: 1, name: "plan.png".into(), mime: "image/png".into(), size: 48_213, added_at: AT.into(), inline: true, embeds: vec!["Images/plan.png".into()] },
            MemoFile { id: 8, memo_id: 1, name: "devis.pdf".into(), mime: "application/pdf".into(), size: 0, added_at: AT.into(), inline: false, embeds: vec![] },
        ]),
        "AwaitedFile": json!([
            AwaitedFile { uid: "0191e0a0-7c1e-7cc3-98c4-dc0c0c07398f".into(), name: "plan.png".into(), mime: "image/png".into(), size: 48_213, inline: true, embeds: vec!["Images/plan.png".into()] },
            AwaitedFile { uid: "0191e0a0-7c1e-7cc3-98c4-dc0c0c073990".into(), name: "devis.pdf".into(), mime: "application/pdf".into(), size: 0, inline: false, embeds: vec![] },
        ]),
        "MemoFilesUsage": json!([MemoFilesUsage { files: 2, bytes: 48_213 }, MemoFilesUsage::default()]),
    })
}

/// Every sample, keyed by its type in `types.ts`.
fn calendar_source(full: bool) -> khairan_core::calendar_sources::CalendarSource {
    khairan_core::calendar_sources::CalendarSource {
        id: "0f3a9c1e5b7d2a46".into(),
        kind: if full { "address" } else { "refused" }.into(),
        label: full.then(|| "calendar.example.org".into()),
        name: full.then(|| "Équipe CYGNE".into()),
        state: full.then(|| "ok".into()),
        by_hand: !full,
    }
}

fn samples() -> Value {
    let summary = |full: bool| MeetingSummary {
        meeting: meeting(full),
        correlated: false,
        open_actions: 1,
        segment_count: 2,
        snippet: full.then(|| "vendredi".into()),
        summary_missing: full,
        tags: if full { vec!["à relire".into(), "recrutement".into()] } else { Vec::new() },
    };
    // One hit per kind, each with the fields its kind gives (`model::SearchHit`), and a bare one.
    let hit = |kind: &str| SearchHit {
        meeting_id: if matches!(kind, "memo" | "memo_file") { String::new() } else { "m1".into() },
        title: (kind != "bare").then(|| "Point Nova".into()),
        started_at: AT.into(),
        kind: if kind == "bare" { "report".into() } else { kind.into() },
        snippet: "vendredi".into(),
        ts: (kind == "segment").then(|| AT.into()),
        segment_id: matches!(kind, "segment" | "extract").then_some(1),
        extract_id: (kind == "extract").then_some(3),
        memo_id: matches!(kind, "memo" | "memo_file").then_some(5),
        file_id: (kind == "memo_file").then_some(7),
        file_name: (kind == "memo_file").then(|| "devis.pdf".into()),
    };
    let connector = Connector {
        id: 1,
        provider: "claude".into(),
        name: "tracker".into(),
        status: "connected".into(),
        detected_at: AT.into(),
        use_live: false,
        use_correlation: true,
        write_blockable: true,
    };
    let repo = Repo {
        id: 1,
        label: "web".into(),
        path: "/srv/nova/web".into(),
        use_live: true,
        use_correlation: true,
        exclude_globs: String::new(),
    };
    let project_summary = |full: bool| ProjectSummary {
        project: project(full),
        meeting_count: 1,
        open_actions: 1,
        last_meeting_at: full.then(|| AT.into()),
        next_meeting_at: full.then(|| AT.into()),
    };
    let brief = |full: bool| ProjectBrief {
        same_invitees: full,
        last_meeting: full.then(|| BriefMeeting { id: "m1".into(), title: some("Point Nova"), started_at: AT.into() }),
        decisions: if full { vec![decision(true)] } else { Vec::new() },
        questions: String::new(),
        actions: if full { vec![action(true)] } else { Vec::new() },
    };
    let project_report = |full: bool| ProjectReport {
        meeting_id: "m1".into(),
        title: full.then(|| "Point Nova".into()),
        started_at: AT.into(),
        version: 1,
        generated_at: AT.into(),
        markdown: "# Point Nova".into(),
    };
    let suggestion = |full: bool| ProjectSuggestion {
        key: "point nova".into(),
        name: "Point Nova".into(),
        project_id: full.then_some(1),
        meetings: vec![SuggestedMeeting { id: "m1".into(), title: full.then(|| "Point Nova".into()), started_at: AT.into() }],
    };
    let live = |full: bool| LiveState {
        meeting: full.then(|| meeting(true)),
        levels: Levels { me: -20.0, them: -30.0 },
        last_error: full.then(|| "micro débranché".into()),
        capture_notice: full.then(|| "tout ce que joue la même sortie audio est transcrit".into()),
        call: CallState {
            active: full,
            app: full.then(|| "teams".into()),
            app_name: full.then(|| "Teams".into()),
            title: full.then(|| "Point Nova".into()),
        },
        call_ended: full,
        keep_audio: full,
        recorded_s: full.then_some(1_458.0),
        interrupted: full.then(|| Interruption { reason: "call".into(), at_s: 1_458.0 }),
        space_left_s: full.then_some(1_200.0),
        writing: full.then(|| Writing { meeting_id: "m0".into(), speakers: false, done_s: 600.0, total_s: 2_520.0 }),
        ..LiveState::default()
    };
    let audio = MeetingAudio {
        meeting_id: "m1".into(),
        state: "kept".into(),
        bytes: 11_520_000,
        duration_s: 3_587.4,
        mime: Some("audio/mp4".into()),
        cuts: vec![[612.5, 640.2]],
        error: None,
        no_audio: vec![42],
    };
    let audio_failed = MeetingAudio {
        state: "failed".into(),
        error: Some("aucun encodeur audio trouvé (installez gstreamer1.0-tools, ffmpeg ou opus-tools)".into()),
        ..MeetingAudio::off("m1")
    };
    let meetings = json!({
        "MeetingAudio": pair(audio, audio_failed),
        "Meeting": pair(meeting(true), meeting(false)),
        "MeetingSummary": pair(summary(true), summary(false)),
        "TagCount": json!([TagCount { tag: "recrutement".into(), meetings: 3, memos: 0 }]),
        "PersonRef": json!([PersonRef { key: "lea martin".into(), name: "Léa Martin".into() }]),
        "PersonSummary": json!([PersonSummary { key: "lea martin".into(), name: "Léa Martin".into(), meetings: 3, last_met: AT.into() }]),
        "PersonSpelling": json!([PersonSpelling { name: "L. Martin".into(), key: "l martin".into(), merged: true }]),
        "PersonMeeting": pair(
            PersonMeeting { meeting: meeting(true), roles: vec!["guest".into(), "owner".into()] },
            PersonMeeting { meeting: meeting(false), roles: vec!["speaker".into()] },
        ),
        "Person": pair(
            Person {
                key: "lea martin".into(),
                name: "Léa Martin".into(),
                spellings: vec![
                    PersonSpelling { name: "Léa Martin".into(), key: "lea martin".into(), merged: false },
                    PersonSpelling { name: "L. Martin".into(), key: "l martin".into(), merged: true },
                ],
                meetings: vec![PersonMeeting { meeting: meeting(true), roles: vec!["guest".into()] }],
                open_actions: vec![action(true)],
                decisions: vec![decision(true)],
            },
            Person {
                key: "lea martin".into(),
                name: "Léa Martin".into(),
                spellings: vec![PersonSpelling { name: "Léa Martin".into(), key: "lea martin".into(), merged: false }],
                meetings: vec![PersonMeeting { meeting: meeting(false), roles: vec!["speaker".into()] }],
                open_actions: vec![],
                decisions: vec![],
            },
        ),
        "Segment": pair(segment(true), segment(false)),
        "Request": pair(request(true), request(false)),
        "MeetingDetail": pair(detail(true), detail(false)),
        "MeetingContext": pair(context(true), context(false)),
        "SearchHit": json!([hit("title"), hit("segment"), hit("extract"), hit("memo"), hit("memo_file"), hit("bare")]),
        "Action": pair(action(true), action(false)),
        "ItemSource": pair(item_source(true), item_source(false)),
        "ActionSaidDone": pair(said_done(true), said_done(false)),
        "Decision": pair(decision(true), decision(false)),
        "Connector": json!([connector]),
        "Repo": json!([repo]),
        "ProjectSummary": pair(project_summary(true), project_summary(false)),
        "ProjectDetail": pair(project_detail(true), project_detail(false)),
        "ProjectBrief": pair(brief(true), brief(false)),
        "ProjectReport": pair(project_report(true), project_report(false)),
        "ProjectSuggestion": pair(suggestion(true), suggestion(false)),
        "LiveState": pair(live(true), live(false)),
        "UpdateStatus": pair(update(true), update(false)),
        "Settings": pair(settings(true), settings(false)),
    });
    let mut all = event_samples();
    for group in [meetings, nested_samples(), sharing_samples(), system_samples(), attachment_samples()] {
        for (name, values) in group.as_object().unwrap() {
            assert!(all.insert(name.clone(), values.clone()).is_none(), "{name} is sampled twice");
        }
    }
    Value::Object(all)
}

#[test]
fn the_api_samples_are_what_the_core_serializes() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/api/samples.json");
    let current = format!("{}\n", serde_json::to_string_pretty(&samples()).unwrap());
    if std::env::var_os("KHAIRAN_UPDATE_FIXTURES").is_some() {
        std::fs::write(&path, &current).unwrap();
    }
    // Git may check the file out with CRLF.
    let committed = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(
        committed == current,
        "{} is stale: run `KHAIRAN_UPDATE_FIXTURES=1 cargo test -p khairan-core --test api_samples`, then update app/ui/src/lib/types.ts",
        path.display()
    );
}
