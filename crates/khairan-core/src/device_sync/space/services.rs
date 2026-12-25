//! The online drives of this computer, found by the names of their folders alone: nothing in them is read
//! before the user picks one (on macOS, that would ask for a permission).

use super::disk;
use crate::model::{DeviceSyncService as Service, DeviceSyncSpaceChoice as Choice};
use std::path::{Component, Path, PathBuf};

/// How the folders of the drives are called, each at the start of a name: a client adds the account to it.
const NAMES: [(&str, Service); 7] = [
    ("com~apple~CloudDocs", Service::Icloud),
    ("iCloudDrive", Service::Icloud),
    ("GoogleDrive", Service::GoogleDrive),
    ("Google Drive", Service::GoogleDrive),
    ("OneDrive", Service::Onedrive),
    ("Dropbox", Service::Dropbox),
    ("Nextcloud", Service::Nextcloud),
];

/// How Google Drive calls the user's own files, next to those shared with them, in the languages it speaks
/// where Khairan is used.
const MY_DRIVE: [&str; 9] =
    ["My Drive", "Mon Drive", "Mon disque", "Meine Ablage", "Mi unidad", "Il mio Drive", "Meu Drive", "O meu disco", "Mijn Drive"];

/// Whether the folder called `name` is `drive`'s, with the account after it or not: « Dropbox », « Dropbox (Personal) »,
/// « OneDrive - Atelier », « GoogleDrive-me@example.com ».
fn is_of(name: &str, drive: &str) -> bool {
    name.strip_prefix(drive).is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric()))
}

/// The service whose folder is called `name`.
fn called(name: &str) -> Option<Service> {
    // Google Drive may keep the user's own files on the disk, in a folder called « My Drive » in their language: the
    // names of it that say nothing of a drive may be a folder of theirs.
    let kept = |name: &str| MY_DRIVE.iter().filter(|mine| mine.ends_with("Drive")).any(|mine| is_of(name, mine));
    let known = NAMES.iter().find(|(start, _)| is_of(name, start)).map(|(_, service)| *service);
    known.or_else(|| kept(name).then_some(Service::GoogleDrive))
}

/// The drives of this computer.
pub(crate) fn choices() -> Vec<Choice> {
    let mut named: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        named.extend(["OneDriveCommercial", "OneDriveConsumer", "OneDrive"].iter().filter_map(std::env::var_os).map(PathBuf::from));
        // The letter it takes by itself. The others are not looked at: a network drive that is away takes long to say so.
        named.extend(drives([Path::new("G:\\")]));
    }
    choices_in(&crate::paths::home(), named)
}

/// Those of `all` that Google Drive shows as a drive of its own.
fn drives<'a>(all: impl IntoIterator<Item = &'a Path>) -> Vec<PathBuf> {
    all.into_iter().filter(|dir| my_drive(dir).is_some()).map(Path::to_path_buf).collect()
}

/// The drives of the user whose folder is `home`, with the folders the system names (`named`).
fn choices_in(home: &Path, named: Vec<PathBuf>) -> Vec<Choice> {
    let library = home.join("Library");
    let mut dirs = named;
    dirs.push(library.join("Mobile Documents").join("com~apple~CloudDocs"));
    // Each drive has its folder there, whose name is all that is looked at.
    for parent in [library.join("CloudStorage"), home.to_path_buf()] {
        let names = disk::list(&parent).unwrap_or_default().into_iter().map(|entry| entry.name);
        dirs.extend(names.filter(|name| called(name).is_some()).map(|name| parent.join(name)));
    }
    let mut all: Vec<PathBuf> = Vec::new();
    for dir in dirs.into_iter().filter(|dir| dir.is_dir()) {
        // Where a drive moved, a link stays in its former place: the same folder.
        if !all.iter().any(|known| *known == dir || is_link_to(&dir, known) || is_link_to(known, &dir)) {
            all.push(dir);
        }
    }
    all.into_iter().map(|dir| Choice { service: service_of(&dir), dir: dir.to_string_lossy().into_owned() }).collect()
}

/// Whether `link` is a link to `dir`.
fn is_link_to(link: &Path, dir: &Path) -> bool {
    std::fs::read_link(link).is_ok_and(|to| to == dir || link.parent().is_some_and(|parent| parent.join(&to) == dir))
}

/// Whose folder `dir` is in.
pub(crate) fn service_of(dir: &Path) -> Service {
    let names = dir.components().rev().filter_map(|part| if let Component::Normal(name) = part { name.to_str() } else { None });
    names.filter_map(called).next().unwrap_or(if is_google_root(dir) { Service::GoogleDrive } else { Service::Folder })
}

/// Whether `dir` is a drive of Windows (`G:\`) that Google Drive shows.
fn is_google_root(dir: &Path) -> bool {
    dir.file_name().is_none() && dir.parent().is_none() && my_drive(dir).is_some()
}

fn my_drive(dir: &Path) -> Option<PathBuf> {
    MY_DRIVE.iter().map(|name| dir.join(name)).find(|dir| dir.is_dir())
}

/// Where files go in `dir`, the folder the user picked: Google Drive shows as one folder the user's files and
/// those of the shared drives, and takes none next to them.
pub(super) fn files_of(dir: &Path) -> PathBuf {
    let is_google = |name: &str| NAMES.iter().any(|(start, service)| *service == Service::GoogleDrive && is_of(name, start));
    let whole = dir.file_name().is_none_or(|name| name.to_str().is_some_and(is_google));
    my_drive(dir).filter(|_| whole).unwrap_or_else(|| dir.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A home folder that holds `dirs`.
    fn home(dirs: &[&str]) -> tempfile::TempDir {
        let home = tempfile::tempdir().unwrap();
        for dir in dirs {
            fs::create_dir_all(disk::within(home.path(), dir)).unwrap();
        }
        home
    }

    #[test]
    fn the_drives_of_the_computer_are_found_by_their_names() {
        let home = home(&[
            "Library/Mobile Documents/com~apple~CloudDocs",
            "Library/CloudStorage/GoogleDrive-lea@example.com/My Drive",
            "Library/CloudStorage/OneDrive-Personal",
            "Library/CloudStorage/ProtonDrive",
            "Dropbox (Personal)",
            "Nextcloud",
            "Dropboxes",
            "Documents/Dropbox",
        ]);
        fs::write(home.path().join("OneDrive"), b"a file").unwrap();
        let found: Vec<(Service, String)> = choices_in(home.path(), Vec::new())
            .into_iter()
            .map(|c| (c.service, c.dir[home.path().to_str().unwrap().len() + 1..].replace('\\', "/")))
            .collect();
        let expected = [
            (Service::Icloud, "Library/Mobile Documents/com~apple~CloudDocs"),
            (Service::GoogleDrive, "Library/CloudStorage/GoogleDrive-lea@example.com"),
            (Service::Onedrive, "Library/CloudStorage/OneDrive-Personal"),
            (Service::Dropbox, "Dropbox (Personal)"),
            (Service::Nextcloud, "Nextcloud"),
        ];
        assert_eq!(found, expected.map(|(service, dir)| (service, dir.to_string())));
        assert!(choices_in(&home.path().join("nobody"), Vec::new()).is_empty());
    }

    #[test]
    fn a_drive_named_twice_is_offered_once() {
        let home = home(&["OneDrive - Atelier", "Library/CloudStorage/Dropbox"]);
        let named = home.path().join("OneDrive - Atelier");
        #[cfg(unix)]
        std::os::unix::fs::symlink(home.path().join("Library/CloudStorage/Dropbox"), home.path().join("Dropbox")).unwrap();
        let found = choices_in(home.path(), vec![named.clone(), named.clone()]);
        assert_eq!(found.iter().map(|c| c.service).collect::<Vec<_>>(), [Service::Onedrive, Service::Dropbox], "{found:?}");
        assert_eq!(Path::new(&found[0].dir), named);
    }

    /// Google Drive may keep the user's files in a folder of theirs, called as it calls them.
    #[test]
    fn a_google_drive_kept_on_the_disk_is_found_by_its_name() {
        let home = home(&["Mon Drive (lea@example.com)/Mon Drive", "My Drives", "Mon disque", "Documents/My Drive"]);
        let found = choices_in(home.path(), Vec::new());
        let dir = home.path().join("Mon Drive (lea@example.com)");
        assert_eq!(found, [Choice { service: Service::GoogleDrive, dir: dir.to_str().unwrap().into() }]);
        assert_eq!(service_of(&dir.join("Notes")), Service::GoogleDrive);
        // The files go in it, whatever the user has there.
        assert_eq!(files_of(&dir), dir);
    }

    /// Of a drive of Windows, only the one Google Drive takes for itself is looked at.
    #[test]
    fn a_google_drive_shown_as_a_drive_of_windows_is_offered_whole() {
        let drive = home(&["Mon Drive/Notes", "Drive partagés"]);
        let other = home(&["Notes"]);
        let named = drives([drive.path(), other.path(), &other.path().join("nothing")]);
        assert_eq!(named, [drive.path()]);
    }

    #[test]
    fn a_folder_is_the_service_s_whose_drive_it_is_in() {
        let of = |path: &str| service_of(&disk::within(Path::new("/home/lea"), path));
        assert_eq!(of("Dropbox/Notes"), Service::Dropbox);
        assert_eq!(of("Library/CloudStorage/OneDrive-Atelier/Partage/Dossier"), Service::Onedrive);
        assert_eq!(of("Library/Mobile Documents/com~apple~CloudDocs/Notes"), Service::Icloud);
        assert_eq!(of("Documents/Notes"), Service::Folder);
        assert_eq!(service_of(Path::new("/")), Service::Folder);
        assert_eq!(serde_json::to_string(&Service::GoogleDrive).unwrap(), "\"google_drive\"");
        assert_eq!(serde_json::to_string(&Service::Onedrive).unwrap(), "\"onedrive\"");
        assert_eq!(serde_json::to_string(&Service::Icloud).unwrap(), "\"icloud\"");
    }

    #[test]
    fn google_drive_takes_files_in_the_users_own_part_only() {
        let home = home(&["GoogleDrive-lea@example.com/Mon Drive/Notes", "GoogleDrive-lea@example.com/Drive partagés", "Docs/My Drive"]);
        let google = home.path().join("GoogleDrive-lea@example.com");
        assert_eq!(files_of(&google), google.join("Mon Drive"));
        assert_eq!(files_of(&google.join("Mon Drive")), google.join("Mon Drive"));
        assert_eq!(files_of(&home.path().join("Docs")), home.path().join("Docs"));
    }
}
