use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::core::CoreOptions;

/// An address that is recognized wherever it ends up.
const SECRET: &str = "private-7f3a9c1e5b";
const ADDRESS: &str = "https://calendar.example.org/private-7f3a9c1e5b/basic.ics";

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
    assert_eq!(holding_the_secret(&crate::paths::home()), ["calendars.txt"]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(list_file()).unwrap().permissions().mode() & 0o777, 0o600);
    }
}

#[tokio::test]
async fn removing_and_deleting_everything_forget_the_address() {
    let core = core_on(DeviceKind::Computer);
    // A path of this computer's kind: the other kind is listed as refused.
    let own = if cfg!(windows) { r"C:\agendas\team.ics" } else { "/srv/agendas/team.ics" };
    std::fs::write(list_file(), format!("\u{feff}# mes agendas\n{own}\n")).unwrap();
    let list = core.add_calendar_source(ADDRESS).unwrap();
    assert_eq!(list.iter().map(|s| s.kind.as_str()).collect::<Vec<_>>(), ["file", "address"]);
    assert_eq!(list[0].label.as_deref(), Some("team.ics"));
    assert_eq!(list[1].label.as_deref(), Some("calendar.example.org"));
    let left = core.remove_calendar_source(&list[1].id).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), format!("# mes agendas\n{own}\n"));
    core.add_calendar_source(ADDRESS).unwrap();
    core.delete_all_data().unwrap();
    assert_eq!(list_file().exists(), cfg!(target_os = "linux"));
}

/// "Delete everything" as each system does it, whichever runs the test.
#[test]
fn delete_everything_removes_the_calendars_of_settings_and_keeps_the_list_a_linux_user_wrote() {
    crate::paths::ensure_dirs().unwrap();
    let left = list_file().with_extension("txt.new");
    for (os, kept) in [("linux", true), ("windows", false), ("macos", false)] {
        for file in [list_file(), left.clone()] {
            std::fs::write(file, format!("# mine\n{ADDRESS}\n")).unwrap();
        }
        erase(os).unwrap();
        assert_eq!((list_file().exists(), left.exists()), (kept, false), "{os}");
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
    core.add_calendar_source(ADDRESS).unwrap();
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
        for style in [PathStyle::Windows, PathStyle::Unix] {
            let error = core.add_calendar_source_as(source, style).unwrap_err().to_string();
            assert!(!error.contains(SECRET) && !error.contains("server"), "{error}");
        }
    }
    // Refused entries written by hand are listed, to be removed, without what they hold.
    std::fs::write(list_file(), refused.join("\n")).unwrap();
    let shown = serde_json::to_string(&listed(&read_list().unwrap(), PathStyle::Windows, &[])).unwrap();
    assert!(!shown.contains(SECRET), "{shown}");
}

#[test]
fn a_path_copied_from_the_file_explorer_is_accepted() {
    let text = added("", " \"C:\\Users\\camille\\team.ics\" ", PathStyle::Windows).unwrap();
    assert_eq!(text, "C:\\Users\\camille\\team.ics\n");
    let full: String = (0..MAX_LIST_ENTRIES).map(|i| format!("https://calendar.example.org/{i}.ics\n")).collect();
    assert!(added(&full, ADDRESS, PathStyle::Windows).is_err());
}

#[tokio::test]
async fn a_list_that_cannot_be_read_is_not_written_over() {
    let core = core_on(DeviceKind::Computer);
    let huge = "#".repeat(usize::try_from(MAX_LIST_BYTES).unwrap() + 1);
    std::fs::write(list_file(), &huge).unwrap();
    assert!(core.add_calendar_source(ADDRESS).is_err());
    assert!(core.remove_calendar_source("0000000000000000").is_err());
    assert_eq!(std::fs::read_to_string(list_file()).unwrap(), huge);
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
    assert!(!list_file().exists());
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
    let list = listed(text, PathStyle::Unix, &[]);
    assert_eq!(list.iter().map(|s| s.label.as_deref().unwrap()).collect::<Vec<_>>(), ["calendar.example.org", r"team\private.ics"]);
}
