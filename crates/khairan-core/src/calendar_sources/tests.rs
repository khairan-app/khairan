use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::core::CoreOptions;

/// An address that is recognized wherever it ends up.
const SECRET: &str = "private-7f3a9c1e5b";
const ADDRESS: &str = "https://calendar.example.org/private-7f3a9c1e5b/basic.ics";
/// The lists of each system, whichever runs the test.
const SYSTEMS: [&str; 3] = ["linux", "windows", "macos"];

fn core_on(device: DeviceKind) -> Core {
    crate::paths::ensure_dirs().unwrap();
    let db = crate::Db::open(&crate::paths::home().join("khairan.db")).unwrap();
    let core = Core::new(db, CoreOptions { device, ..Default::default() }).unwrap();
    let mut s = core.settings();
    s.profile.language = "fr".into();
    core.save_settings(s).unwrap();
    core
}

async fn call(core: &Core, command: &str, args: Value) -> String {
    match crate::api::dispatch(core, command, args).await {
        Ok(v) => v.to_string(),
        Err(e) => e.to_string(),
    }
}

/// The files under `dir` that hold the secret.
fn holding_the_secret(dir: &Path) -> Vec<String> {
    let mut found = vec![];
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(holding_the_secret(&path));
        } else if std::fs::read(&path).is_ok_and(|bytes| bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes())) {
            found.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    found
}

#[tokio::test]
async fn a_saved_address_is_in_its_list_and_nowhere_else() {
    let core = core_on(DeviceKind::Computer);
    let mut answers = vec![call(&core, "add_calendar_source", json!({"source": ADDRESS})).await];
    for (command, args) in [
        ("list_calendar_sources", json!({})),
        ("add_calendar_source", json!({"source": ADDRESS})),
        ("get_settings", json!({})),
        ("export_settings", json!({})),
        ("get_permissions", json!({})),
        ("upcoming", json!({})),
        ("list_meetings", json!({})),
        ("search", json!({"query": SECRET})),
    ] {
        answers.push(call(&core, command, args).await);
    }
    for answer in &answers {
        assert!(!answer.contains(SECRET), "{answer}");
    }
    assert!(answers[0].contains("calendar.example.org"), "{}", answers[0]);
    // The database, its backups and the logs: only the list holds it, so no export, synchronization, search, `khairan mcp`
    // or agent request can.
    crate::maintenance::daily_backup(&core.inner).unwrap();
    core.db().vacuum().unwrap();
    let list = if cfg!(target_os = "linux") { "calendars-added.txt" } else { "calendars.txt" };
    assert_eq!(holding_the_secret(&crate::paths::home()), [list]);
}

/// Readable by the user only as soon as it is there, and again after each writing, whatever its rights were; the list that a user
/// of Linux writes by hand keeps its own.
#[cfg(unix)]
#[tokio::test]
async fn the_list_of_settings_is_the_user_s_alone_to_read_whatever_rights_it_had() {
    use std::os::unix::fs::PermissionsExt;
    let core = core_on(DeviceKind::Computer);
    let rights = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    let open_to_all = |path: &Path| std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o644)).unwrap();
    for os in SYSTEMS {
        let lists = Lists::of(os);
        let list = lists.written();
        // A copy left by an interrupted write, open to all, is the one written in.
        let left = list.with_extension("txt.new");
        std::fs::write(&left, "").unwrap();
        open_to_all(&left);
        let id = core.add_calendar_source_in(lists, ADDRESS).unwrap()[0].id.clone();
        assert_eq!(rights(&list), 0o600, "{os}: as it is made");
        open_to_all(&list);
        core.add_calendar_source_in(lists, "https://calendar.example.org/team.ics").unwrap();
        assert_eq!(rights(&list), 0o600, "{os}: after an addition");
        open_to_all(&list);
        core.remove_calendar_source_in(lists, &id).unwrap();
        assert_eq!(rights(&list), 0o600, "{os}: after a removal");
        erase_lists(lists).unwrap();
    }
    std::fs::write(list_file(), format!("{ADDRESS}\n")).unwrap();
    open_to_all(&list_file());
    core.add_calendar_source_in(Lists::Apart, "https://calendar.example.org/team.ics").unwrap();
    assert_eq!((rights(&list_file()), rights(&Lists::Apart.written())), (0o644, 0o600));
}

/// On Linux, Settings shows what the user wrote by hand and never changes it.
#[tokio::test]
async fn the_list_that_a_linux_user_wrote_is_shown_and_never_written() {
    const LINUX: Lists = Lists::Apart;
    let core = core_on(DeviceKind::Computer);
    let by_hand = format!(
        "\u{feff}# mine\r\n~/agendas/team.ics\n{ADDRESS}\nhttps://camille:{SECRET}@calendar.example.org/b.ics\n\
         http://calendar.example.org/{SECRET}\ncalendar.example.org/{SECRET}\n"
    );
    std::fs::write(list_file(), &by_hand).unwrap();
    let list = core.calendar_sources_in(LINUX).await.unwrap();
    assert!(!serde_json::to_string(&list).unwrap().contains(SECRET), "{list:?}");
    let seen: Vec<(&str, Option<&str>)> = list.iter().map(|s| (s.kind.as_str(), s.label.as_deref())).collect();
    let host = Some("calendar.example.org");
    assert_eq!(seen, [("file", Some("team.ics")), ("address", host), ("address", host), ("refused", host), ("file", None)]);
    assert!(list.iter().all(|s| s.by_hand));

    let refused = core.add_calendar_source_in(LINUX, &ADDRESS.replace("https", "webcal")).unwrap_err().to_string();
    assert!(refused.contains("déjà dans la liste"), "{refused}");
    for source in &list {
        assert_eq!(core.remove_calendar_source_in(LINUX, &source.id).unwrap().len(), 5);
    }
    let added = core.add_calendar_source_in(LINUX, "/srv/agendas/choir.ics").unwrap();
    assert_eq!((added.len(), added[5].by_hand, added[5].label.as_deref()), (6, false, Some("choir.ics")));
    assert_eq!(core.remove_calendar_source_in(LINUX, &added[5].id).unwrap().len(), 5);
    core.add_calendar_source_in(LINUX, "/srv/agendas/choir.ics").unwrap();
    erase_lists(LINUX).unwrap();
    assert_eq!(core.calendar_sources_in(LINUX).await.unwrap().len(), 5);
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), by_hand);

    // One that cannot be read is said so, and keeps nothing of Settings from working.
    std::fs::write(list_file(), b"\xff\xfe").unwrap();
    let list = core.add_calendar_source_in(LINUX, ADDRESS).unwrap();
    assert_eq!(list.iter().map(|s| (s.kind.as_str(), s.by_hand)).collect::<Vec<_>>(), [("list", true), ("address", false)]);
    let list = core.calendar_sources_in(LINUX).await.unwrap();
    assert_eq!((list[0].state.as_deref(), list[1].state.as_deref()), (Some("unreadable"), None));
    core.remove_calendar_source_in(LINUX, &list[0].id).unwrap();
    assert_eq!(std::fs::read(list_file()).unwrap(), b"\xff\xfe");
}

/// Added in Settings, then written by hand too: removing it takes it out of the list of Settings, and what the user wrote is theirs.
#[tokio::test]
async fn a_calendar_in_both_lists_of_linux_is_the_user_s_own_once_removed() {
    const LINUX: Lists = Lists::Apart;
    let core = core_on(DeviceKind::Computer);
    let id = core.add_calendar_source_in(LINUX, ADDRESS).unwrap()[0].id.clone();
    let by_hand = format!("# mine\n{}\n", ADDRESS.replace("https", "webcal"));
    std::fs::write(list_file(), &by_hand).unwrap();
    let seen = |list: &[CalendarSource]| list.iter().map(|s| (s.id.clone(), s.by_hand)).collect::<Vec<_>>();
    assert_eq!(seen(&core.calendar_sources_in(LINUX).await.unwrap()), [(id.clone(), false)]);
    assert_eq!(seen(&core.remove_calendar_source_in(LINUX, &id).unwrap()), [(id.clone(), true)]);
    assert_eq!(seen(&core.calendar_sources_in(LINUX).await.unwrap()), [(id, true)]);
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), by_hand);
    assert_eq!(std::fs::read_to_string(LINUX.written()).unwrap(), "");
}

#[test]
fn an_answer_names_a_removed_calendar_when_neither_list_of_linux_has_it() {
    crate::paths::ensure_dirs().unwrap();
    let said = |entry: &str| [CalendarSourceStatus { id: calendar_list::entry_id(entry), name: None, state: "ok".into() }];
    std::fs::write(list_file(), "/srv/agendas/team.ics\n").unwrap();
    std::fs::write(Lists::Apart.written(), format!("{ADDRESS}\n")).unwrap();
    assert!(!names_a_calendar_removed_from(Lists::Apart, &said("/srv/agendas/team.ics")));
    assert!(!names_a_calendar_removed_from(Lists::Apart, &said(ADDRESS)));
    assert!(names_a_calendar_removed_from(Lists::Apart, &said("/srv/agendas/gone.ics")));
    std::fs::write(list_file(), b"\xff").unwrap();
    assert!(!names_a_calendar_removed_from(Lists::Apart, &said("/srv/agendas/gone.ics")), "unread, it tells nothing");
}

/// A pipe in the place of a list would hold whoever opens it.
#[cfg(unix)]
#[tokio::test]
async fn a_pipe_in_the_place_of_a_list_holds_nothing() {
    let core = core_on(DeviceKind::Computer);
    assert!(std::process::Command::new("mkfifo").arg(list_file()).status().unwrap().success());
    assert_eq!(core.calendar_sources_in(Lists::Apart).await.unwrap()[0].kind, "list");
    assert!(core.add_calendar_source_in(Lists::One(PathStyle::Unix), ADDRESS).is_err());
}

#[tokio::test]
async fn removing_and_deleting_everything_forget_the_address() {
    let core = core_on(DeviceKind::Computer);
    // A path of this computer's kind: the other kind is listed as refused.
    let own = if cfg!(windows) { r"C:\agendas\team.ics" } else { "/srv/agendas/team.ics" };
    let written = Lists::host().written();
    std::fs::write(&written, format!("\u{feff}# mes agendas\n{own}\n")).unwrap();
    let list = core.add_calendar_source(ADDRESS).unwrap();
    assert_eq!(list.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["file", "address"]);
    assert_eq!(list[0].label.as_deref(), Some("team.ics"));
    assert_eq!(list[1].label.as_deref(), Some("calendar.example.org"));
    let left = core.remove_calendar_source(&list[1].id).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(std::fs::read_to_string(&written).unwrap(), format!("# mes agendas\n{own}\n"));
    core.add_calendar_source(ADDRESS).unwrap();
    core.inner.calendar_cache.lock().unwrap().push(crate::planning::CalendarEvent::default());
    core.delete_all_data().unwrap();
    assert!(!written.exists() && core.inner.calendar_cache.lock().unwrap().is_empty());
    assert!(holding_the_secret(&crate::paths::home()).is_empty());
}

/// "Delete everything" as each system does it, whichever runs the test.
#[test]
fn delete_everything_removes_the_calendars_of_settings_and_keeps_the_list_a_linux_user_wrote() {
    crate::paths::ensure_dirs().unwrap();
    for (os, kept) in [("linux", true), ("windows", false), ("macos", false)] {
        let lists = Lists::of(os);
        let files = [list_file(), lists.written()];
        for file in files.iter().flat_map(|f| [f.clone(), f.with_extension("txt.new")]) {
            std::fs::write(file, format!("# mine\n{ADDRESS}\n")).unwrap();
        }
        erase_lists(lists).unwrap();
        let left = holding_the_secret(&crate::paths::home());
        assert_eq!(left, if kept { vec!["calendars.txt"] } else { vec![] }, "{os}");
    }
}

/// A list that another program keeps does not keep the copy that an interrupted write left, and the user is told where it is.
#[cfg(windows)]
#[test]
fn deleting_everything_names_the_list_that_stays_and_removes_its_copy() {
    crate::paths::ensure_dirs().unwrap();
    let copy = list_file().with_extension("txt.new");
    for file in [list_file(), copy.clone()] {
        std::fs::write(file, format!("{ADDRESS}\n")).unwrap();
    }
    let kept = crate::paths::Kept::new(&list_file());
    let error = format!("{:#}", core_on(DeviceKind::Computer).delete_all_data().unwrap_err());
    let told =
        format!("vos données sont supprimées, sauf ceci: impossible d'effacer la liste des calendriers ({}): ", list_file().display());
    assert!(error.starts_with(&told), "{error}");
    assert!(list_file().exists() && !copy.exists());
    drop(kept);
}

#[test]
fn a_write_that_fails_half_way_leaves_no_copy_of_the_addresses() {
    crate::paths::ensure_dirs().unwrap();
    std::fs::write(list_file(), "before\n").unwrap();
    let new = list_file().with_extension("txt.new");
    let failed = replace(&list_file(), &new, |new| {
        std::fs::write(new, ADDRESS)?;
        Err(std::io::ErrorKind::StorageFull.into())
    });
    assert!(failed.is_err() && !new.exists());
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), "before\n");
}

#[tokio::test]
async fn a_refused_entry_is_explained_without_being_repeated() {
    let core = core_on(DeviceKind::Computer);
    for os in ["linux", "windows"] {
        core.add_calendar_source_in(Lists::of(os), ADDRESS).unwrap();
    }
    let refused = [
        format!("http://calendar.example.org/{SECRET}"),
        format!("ftp://calendar.example.org/{SECRET}"),
        format!("https://camille:{SECRET}@calendar.example.org/a.ics"),
        format!(r"\\server\{SECRET}\a.ics"),
        format!("//server/{SECRET}/a.ics"),
        format!(r"\\?\UNC\server\{SECRET}\a.ics"),
        format!(r"\\.\{SECRET}"),
        format!("calendar.example.org/{SECRET}/basic.ics"),
        format!("webcal://calendar.example.org/{SECRET}/basic.ics"),
        String::new(),
    ];
    for source in &refused {
        for os in SYSTEMS {
            let error = core.add_calendar_source_in(Lists::of(os), source).unwrap_err().to_string();
            assert!(!error.contains(SECRET) && !error.contains("server"), "{error}");
        }
    }
    // Refused entries written by hand are listed, to be removed, without what they hold.
    let text = refused.join("\n");
    for shown in [listed(Lists::of("windows"), Some(""), &text, &[]), listed(Lists::Apart, Some(&text), "", &[])] {
        assert!(!shown.is_empty() && !serde_json::to_string(&shown).unwrap().contains(SECRET), "{shown:?}");
    }
}

#[test]
fn a_path_copied_from_the_file_explorer_is_accepted() {
    let text = added("", "", " \"C:\\Users\\camille\\team.ics\" ", PathStyle::Windows).unwrap();
    assert_eq!(text, "C:\\Users\\camille\\team.ics\n");
    let full: String = (0..MAX_LIST_ENTRIES).map(|i| format!("https://calendar.example.org/{i}.ics\n")).collect();
    assert!(added(&full, "", ADDRESS, PathStyle::Windows).is_err());
    assert!(added(&full, "", ADDRESS, PathStyle::Unix).is_err());
    assert!(added("", &full, ADDRESS, PathStyle::Unix).is_ok(), "what a hand wrote takes no place of those of Settings");
}

/// The lines past those that are read count for nothing.
#[test]
fn a_line_that_is_not_read_keeps_no_calendar_from_being_added_and_holds_none() {
    let at = |i: usize| format!("https://calendar.example.org/{i}.ics");
    let by_hand: String = (1..=MAX_LIST_ENTRIES + 1).map(|i| format!("{}\n", at(i))).collect();
    let last_read = added("", &by_hand, &at(MAX_LIST_ENTRIES), PathStyle::Unix).unwrap_err().to_string();
    assert!(last_read.contains("déjà dans la liste"), "{last_read}");
    let first_unread = at(MAX_LIST_ENTRIES + 1);
    assert_eq!(added("", &by_hand, &first_unread, PathStyle::Unix).unwrap(), format!("{first_unread}\n"));

    // Taken out of Settings, it is no longer read: an answer that names it came before.
    crate::paths::ensure_dirs().unwrap();
    std::fs::write(list_file(), &by_hand).unwrap();
    let named = |source: &str| {
        let said = CalendarSourceStatus { id: calendar_list::entry_id(source), name: None, state: "ok".into() };
        names_a_calendar_removed_from(Lists::Apart, &[said])
    };
    std::fs::write(Lists::Apart.written(), format!("{first_unread}\n")).unwrap();
    assert!(!named(&first_unread) && !named(&at(MAX_LIST_ENTRIES)));
    std::fs::write(Lists::Apart.written(), "").unwrap();
    assert!(named(&first_unread) && !named(&at(MAX_LIST_ENTRIES)));
}

/// As many lines as a list may hold, written by hand after a calendar was added in Settings.
#[tokio::test]
async fn a_calendar_added_in_settings_is_shown_and_removed_whatever_a_hand_wrote_since() {
    let core = core_on(DeviceKind::Computer);
    let id = core.add_calendar_source_in(Lists::Apart, ADDRESS).unwrap()[0].id.clone();
    let by_hand: String = (0..MAX_LIST_ENTRIES + 20).map(|i| format!("/srv/agendas/{i}.ics\n")).collect();
    std::fs::write(list_file(), &by_hand).unwrap();
    let shown = core.calendar_sources_in(Lists::Apart).await.unwrap();
    let added: Vec<_> = shown.iter().filter(|s| !s.by_hand).map(|s| &s.id).collect();
    assert_eq!((shown.len(), added), (MAX_LIST_ENTRIES + 1, vec![&id]));
    // What the sidecar says of the last one is kept too.
    let said = |id: String| CalendarSourceStatus { id, name: None, state: "ok".into() };
    let all: Vec<_> = (0..2 * MAX_LIST_ENTRIES + 5).map(|i| said(format!("{i:016x}"))).collect();
    assert_eq!(crate::planning::checked_sources(all).len(), 2 * MAX_LIST_ENTRIES);
    let left = core.remove_calendar_source_in(Lists::Apart, &id).unwrap();
    assert!(left.iter().all(|s| s.by_hand) && !std::fs::read_to_string(Lists::Apart.written()).unwrap_or_default().contains(ADDRESS));
}

#[tokio::test]
async fn a_list_that_cannot_be_read_is_not_written_over() {
    let core = core_on(DeviceKind::Computer);
    let huge = "#".repeat(usize::try_from(MAX_LIST_BYTES).unwrap() + 1);
    for os in ["linux", "windows"] {
        let lists = Lists::of(os);
        std::fs::write(lists.written(), &huge).unwrap();
        let error = core.add_calendar_source_in(lists, ADDRESS).unwrap_err().to_string();
        assert!(error.contains(if os == "linux" { "calendars-added.txt" } else { "calendars.txt" }), "{error}");
        assert!(core.remove_calendar_source_in(lists, "0000000000000000").is_err());
        assert_eq!(std::fs::read_to_string(lists.written()).unwrap(), huge);
    }
}

#[tokio::test]
async fn only_a_computer_manages_its_calendars() {
    let core = core_on(DeviceKind::Phone);
    for (command, args) in [
        ("list_calendar_sources", json!({})),
        ("add_calendar_source", json!({"source": ADDRESS})),
        ("remove_calendar_source", json!({"id": "0000000000000000"})),
    ] {
        let answer = call(&core, command, args).await;
        assert!(answer.contains("sur l’ordinateur") || answer.contains("sur l'ordinateur"), "{command}: {answer}");
    }
    assert!(!list_file().exists() && !Lists::host().written().exists());
}

#[tokio::test]
async fn a_state_said_before_is_not_given_when_the_calendars_cannot_be_asked() {
    // No sidecar: the request fails.
    let core = core_on(DeviceKind::Computer);
    let id = core.add_calendar_source(ADDRESS).unwrap()[0].id.clone();
    let said = CalendarSourceStatus { id, name: Some("Équipe".into()), state: "ok".into() };
    core.inner.calendar_statuses.lock().unwrap().push(said);
    let list = core.calendar_sources().await.unwrap();
    assert_eq!((list[0].state.as_deref(), list[0].name.as_deref()), (None, Some("Équipe")));
}

#[test]
fn the_list_is_read_as_the_sidecar_reads_it_whatever_marks_begin_it() {
    crate::paths::ensure_dirs().unwrap();
    std::fs::write(list_file(), format!("\u{feff}\u{feff}{ADDRESS}\n")).unwrap();
    // The id the Windows sidecar gives it, which drops every mark.
    let said = CalendarSourceStatus { id: calendar_list::entry_id(ADDRESS), name: None, state: "ok".into() };
    assert!(!names_a_removed_calendar(&[said]));
}

#[tokio::test]
async fn removing_an_unknown_calendar_changes_nothing() {
    let core = core_on(DeviceKind::Computer);
    // With a mark that any rewriting would drop.
    let written = format!("\u{feff}{ADDRESS}\n");
    std::fs::write(list_file(), &written).unwrap();
    core.inner.calendar_cache.lock().unwrap().push(crate::planning::CalendarEvent::default());
    assert_eq!(core.remove_calendar_source("0000000000000000").unwrap().len(), 1);
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), written);
    assert_eq!(core.inner.calendar_cache.lock().unwrap().len(), 1);
    assert_eq!(core.inner.calendar_list_changes.load(Ordering::SeqCst), 0);
}

#[test]
fn a_calendar_written_twice_is_listed_once_and_a_unix_name_keeps_its_backslash() {
    let text = "https://calendar.example.org/team.ics\nwebcal://calendar.example.org/team.ics\n/srv/agendas/team\\private.ics\n\
                https://calendar.example.org/team.ics\n";
    let list = listed(Lists::One(PathStyle::Unix), Some(""), text, &[]);
    assert_eq!(list.iter().map(|s| s.label.as_deref().unwrap()).collect::<Vec<_>>(), ["calendar.example.org", r"team\private.ics"]);
}
