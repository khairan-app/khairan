//! What another app shared with a phone (#1459), as the phone left it on its disk: `share.json` and each file in a
//! folder of its own. Everything in it is data from outside (`docs/contracts.md` §9, « Shares from other apps »).

use super::bytes::read_bounded_file;
use super::file_name;
use super::text::{fitted_line, is_single_line};
use super::url::checked_url;
use crate::core::{Share, SharedFailure};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Component, Path, PathBuf};

/// Things one share holds at most.
const ITEMS: usize = 20;
/// Bytes of text kept: a note's 1 MiB, less the room for its link and the references to its files.
const TEXT: usize = 1024 * 1024 - 32 * 1024;
/// Bytes of `share.json`: the text, each character written as six at most.
const JSON: u64 = 8 * 1024 * 1024;
const TITLE_CHARS: usize = 500;
const ADDRESS: usize = 8 * 1024;
const FILE_BYTES: u64 = crate::memo_files::MAX_BYTES as u64;

#[derive(Deserialize)]
struct Written {
    /// Android: the note is shown once made.
    #[serde(default)]
    show: bool,
    #[serde(default)]
    title: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    items: Vec<Item>,
    /// Things the phone left out, over [`ITEMS`].
    #[serde(default)]
    more: u64,
}

#[derive(Deserialize)]
struct Item {
    #[serde(default)]
    name: String,
    /// `<number>/<name>`, in the folder of the share.
    #[serde(default)]
    file: Option<String>,
    /// Why the phone could not copy it: `too_big`, `no_room`, else unreadable.
    #[serde(default)]
    error: Option<String>,
}

pub(crate) fn read(folder: &Path) -> Result<Share> {
    let json = read_bounded_file(&folder.join("share.json"), JSON)?;
    let written: Written = serde_json::from_slice(&json).context("partage illisible")?;
    let mut share = Share { show: written.show, ..Share::default() };
    let mut over = written.more > 0;
    for (number, item) in written.items.into_iter().enumerate() {
        if number >= ITEMS {
            over = true;
            break;
        }
        let name = file_name::checked(&item.name).unwrap_or_else(|_nameless| "fichier".into());
        let found = match (&item.error, &item.file) {
            (Some(error), _) => Err(error.as_str()),
            (None, Some(file)) => inside(folder, file).ok_or("unreadable"),
            (None, None) => Err("unreadable"),
        };
        match found {
            Ok((path, size)) if size <= FILE_BYTES || imported(&path) => share.files.push(path),
            Ok(_) => share.refused.push(refused(&name, "too_big")),
            Err(why) => share.refused.push(refused(&name, why)),
        }
    }
    if over {
        share
            .refused
            .push(SharedFailure { name: String::new(), why: "20 éléments au plus à la fois : le reste n'a pas été gardé".into() });
    }

    let mut text = written.text.replace("\r\n", "\n").trim().to_string();
    if text.len() > TEXT {
        let mut end = TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        share.refused.push(SharedFailure { name: String::new(), why: "le texte est trop long : la fin n'a pas été gardée".into() });
    }
    let mut title = fitted_line(&written.title, TITLE_CHARS).unwrap_or_default();
    let web = |s: &str| checked_url(s, ADDRESS, &["http", "https"]);
    let address = written.url.trim();
    share.url = web(address);
    // Not a web address: kept as it was said.
    if share.url.is_none() && !address.is_empty() && is_single_line(address) && address.len() <= ADDRESS && !text.contains(address) {
        text = if text.is_empty() { address.to_string() } else { format!("{address}\n\n{text}") };
    }
    // A browser of Android puts the address of its page at the end of the text, after what was selected.
    if share.url.is_none()
        && let Some(last) = text.split_whitespace().next_back()
        && (!title.is_empty() || last == text)
        && let Some(found) = web(last)
    {
        text = unquoted(text[..text.len() - last.len()].trim()).to_string();
        share.url = Some(found);
    }
    if share.url.as_deref() == Some(text.as_str()) {
        text.clear();
    }
    if share.url.as_deref() == Some(title.as_str()) || text.lines().next() == Some(title.as_str()) {
        title.clear();
    }
    (share.title, share.text) = (title, text);
    Ok(share)
}

fn unquoted(s: &str) -> &str {
    s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(s)
}

/// A file that « Importer des notes » reads: it has the importer's limits, not a note's.
pub(crate) fn imported(path: &Path) -> bool {
    matches!(file_name::extension(&path.to_string_lossy()).as_str(), "md" | "markdown" | "txt" | "zip")
}

/// The file `<number>/<name>` of `folder` and its size: a plain file, reached without a link.
fn inside(folder: &Path, file: &str) -> Option<(PathBuf, u64)> {
    let parts: Vec<Component<'_>> = Path::new(file).components().collect();
    let [Component::Normal(number), Component::Normal(name)] = parts.as_slice() else { return None };
    let sub = folder.join(number);
    let path = sub.join(name);
    let plain = std::fs::symlink_metadata(&sub).ok()?.is_dir();
    let found = std::fs::symlink_metadata(&path).ok()?;
    (plain && found.is_file() && file_name::checked(&name.to_string_lossy()).is_ok()).then_some((path, found.len()))
}

fn refused(name: &str, why: &str) -> SharedFailure {
    let said = match why {
        "too_big" => format!("« {name} » dépasse {} Mo", FILE_BYTES / 1024 / 1024),
        "no_room" => format!("il n'y a plus de place pour « {name} »"),
        _ => format!("« {name} » ne peut pas être lu"),
    };
    SharedFailure { name: name.to_string(), why: said }
}
