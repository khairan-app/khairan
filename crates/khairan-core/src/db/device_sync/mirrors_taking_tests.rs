//! A folder of Markdown files that the user has a computer keep again, after another one kept it for a while: the notes stay
//! as they are, whatever the files say, and the files become what the notes are.

use super::files_tests::attach;
use super::mirrors_tests::*;
use super::testing::*;
use crate::core::MemoInput;
use crate::device_sync::memory::{Dice, sha256};
use crate::device_sync::state::Kind;
use crate::inbound::links::{destination_path, destinations, parse_file_address, rewrite_destinations};
use crate::memo_import::{MemoImportRequest, normalize_confined_path};
use crate::memo_sync::format::{addresses, is_named_after, keep_known_references, parse_file};
use crate::memo_sync::plan::Scope;
use crate::model::MemoSyncState::{Active, PausedElsewhere};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The images that the notes of the games show: two have the same name.
const IMAGES: [(&str, &[u8]); 3] = [("plan.png", b"un plan"), ("photo.png", b"une photo"), ("plan.png", b"un autre plan")];

/// The note that holds all of them and that nobody touches: the two computers keep their attachments in one folder here, and each
/// takes out of it what no note of its own holds any more.
const ALBUM: &str = "Album";

/// A note of the folder that nobody touches either: a folder that has no file any more passes for one that is not there.
const STAYS: &str = "Repère";

/// What each note is on `c`, by its name on every device: where it is, its title, its text, its tags, whether it is in the
/// trash, whether it is confidential and when it was last written.
pub(super) fn described(c: &Computer) -> BTreeMap<String, String> {
    let all = texts(
        &c.d,
        "WITH RECURSIVE path(id, name) AS ( \
           SELECT id, name FROM memo_folders WHERE parent_id IS NULL \
           UNION ALL SELECT f.id, path.name || '/' || f.name FROM memo_folders f JOIN path ON f.parent_id = path.id) \
         SELECT coalesce(m.uid, 'note ' || m.id) || '|' || coalesce(p.name || '/', '') || coalesce(path.name || '/', '') || m.title || '|' || b.body || '|' \
           || coalesce((SELECT group_concat(tag) FROM (SELECT tag FROM memo_tags WHERE memo_id = m.id ORDER BY tag_key)), '') || '|' \
           || CASE WHEN m.deleted_at IS NULL THEN '' ELSE 'trash' END || '|' \
           || CASE WHEN m.confidential = 0 THEN '' ELSE 'secret' END || '|' || m.updated_at \
         FROM memos m JOIN memo_bodies b ON b.memo_id = m.id LEFT JOIN projects p ON p.id = m.project_id \
         LEFT JOIN path ON path.id = m.folder_id",
    );
    all.iter().filter_map(|note| note.split_once('|')).map(|(uid, rest)| (uid.to_string(), rest.to_string())).collect()
}

/// What `c` shows, but of its confidential notes: each device has its own text of these.
fn told(c: &Computer) -> BTreeMap<String, Value> {
    let secret = column(c, "SELECT uid FROM memos WHERE confidential <> 0 AND uid IS NOT NULL");
    let is_secret = |path: &str| path.split(' ').nth(1).is_some_and(|uid| secret.iter().any(|s| s == uid));
    c.shown().into_iter().filter(|(path, _)| !is_secret(path)).collect()
}

/// The file of `vault` that `dest`, written in one of its folder `dir`, names.
fn named_in(dir: &str, dest: &str) -> Option<String> {
    normalize_confined_path(dir, &destination_path(dest)?)
}

/// What the attachment `id` of `c` holds, when it is there.
fn content_of(c: &Computer, id: i64) -> Option<String> {
    column(c, &format!("SELECT sha256 FROM memo_files WHERE id = {id}")).pop()
}

/// `text`, of a note of `c` or of its file, which is in the folder `dir` of `vault`: each image it shows is said by its content,
/// but those that the note shows no more, by their order (`lost`).
fn with_contents(c: &Computer, vault: &Vault, dir: &str, text: &str, lost: &[usize]) -> String {
    let next = std::cell::Cell::new(0);
    rewrite_destinations(text, |dest| {
        let n = next.replace(next.get() + 1);
        if lost.contains(&n) {
            return Some("lost".into());
        }
        if let Some(id) = parse_file_address(dest) {
            return content_of(c, id);
        }
        let path = named_in(dir, dest)?;
        Some(std::fs::read(vault.root.join(&path)).map_or_else(|_| format!("no {path}"), |content| sha256(&content)))
    })
}

/// The folder of a path of the vault, and its name there.
fn split(path: &str) -> (&str, &str) {
    path.rsplit_once('/').unwrap_or(("", path))
}

fn is_note(path: &str) -> bool {
    !path.starts_with('.') && path.ends_with(".md")
}

/// The files of `vault` that are not what the notes of the project `project` of `c` are. `made`: a note that a pass may have made of
/// its file, or written from it. What such a file points at in Khairan, on the computer that wrote it, is not always known here: the
/// note has the words alone.
fn wrong_files(c: &Computer, vault: &Vault, project: &str, made: impl Fn(&str) -> bool) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut files: BTreeMap<String, (String, String)> = BTreeMap::new();
    for (path, (text, _)) in vault.holds().into_iter().filter(|(path, _)| is_note(path)) {
        let note = parse_file(text.as_bytes());
        match note.uid {
            Some(uid) if files.contains_key(&uid) => wrong.push(format!("{path}: a second file of the note")),
            Some(uid) => ignore(files.insert(uid, (path, note.body))),
            None => wrong.push(format!("{path}: of no note")),
        }
    }
    for (uid, note) in described(c) {
        let [place, body, _, trash, secret, _] = note.splitn(6, '|').collect::<Vec<_>>()[..] else { unreachable!("{note}") };
        let is_there = trash.is_empty() && secret.is_empty();
        let Some(place) = place.strip_prefix(&format!("{project}/")).filter(|_| is_there) else { continue };
        let (dir, title) = split(place);
        let Some((path, text)) = files.remove(&uid) else {
            wrong.push(format!("{place}: no file"));
            continue;
        };
        let (at, name) = split(&path);
        if at != dir || !is_named_after(name.trim_end_matches(".md"), title) {
            wrong.push(format!("{place}: its file is {path}"));
        }
        // The file of a note whose attachment is deleted goes on naming what was its copy.
        let is_lost = |dest: &String| parse_file_address(dest).is_some_and(|id| content_of(c, id).is_none());
        let lost: Vec<usize> = destinations(body).iter().enumerate().filter(|(_, dest)| is_lost(dest)).map(|(n, _)| n).collect();
        let (body, text) = (with_contents(c, vault, at, body, &lost), with_contents(c, vault, at, &text, &lost));
        let its_words = made(&uid).then(|| keep_known_references(&text, &addresses(&body).into_iter().collect()));
        if text != body && its_words.as_ref() != Some(&body) {
            wrong.push(format!("{place}: its file says {text:?}, not {body:?}"));
        }
    }
    wrong.extend(files.into_values().map(|(path, _)| format!("{path}: of a note that is not there")));
    wrong
}

/// The images of `vault` that `c` never would take out, though the computers wrote them all.
fn left_images(c: &Computer, vault: &Vault) -> Vec<String> {
    let kept = column(c, "SELECT path FROM memo_sync_attachments WHERE written = 1");
    let is_left = |path: &String| !path.starts_with('.') && !path.ends_with(".md") && !kept.contains(path);
    vault.files().into_iter().filter(is_left).map(|path| format!("{path}: nobody's image")).collect()
}

/// The images that the files of `vault` show: the file, and what it writes for the image.
fn images_shown(vault: &Vault) -> BTreeSet<(String, String)> {
    let mut shown = BTreeSet::new();
    for (path, (text, _)) in vault.holds().into_iter().filter(|(path, _)| is_note(path)) {
        let is_there = |dest: &String| named_in(split(&path).0, dest).is_some_and(|image| vault.root.join(image).is_file());
        let images: Vec<String> = destinations(&parse_file(text.as_bytes()).body).into_iter().filter(is_there).collect();
        shown.extend(images.into_iter().map(|dest| (path.clone(), dest)));
    }
    shown
}

/// `notes`, now that the other computer is back, but for those it made confidential: its own text of one may have cited a note that
/// was locked meanwhile, before it had the new text. None becomes public. `before`: what they were.
fn but_locked(before: &BTreeMap<String, String>, notes: BTreeMap<String, String>) -> BTreeMap<String, String> {
    let split = |note: &str| {
        let mut fields: Vec<&str> = note.splitn(6, '|').collect();
        let secret = std::mem::take(&mut fields[4]);
        (fields.join("|"), !secret.is_empty())
    };
    let was_public = |was: &&String, note: &str| {
        let ((was, was_secret), (is, is_secret)) = (split(was), split(note));
        was == is && is_secret && !was_secret
    };
    let as_before = |uid: &String, note: String| before.get(uid).filter(|was| was_public(was, &note)).cloned().unwrap_or(note);
    notes.into_iter().map(|(uid, note)| (uid.clone(), as_before(&uid, note))).collect()
}

/// What is in one of the two and not in the other.
fn differences(before: &BTreeMap<String, String>, after: &BTreeMap<String, String>) -> String {
    let uids: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let of = |notes: &BTreeMap<String, String>, uid: &String| notes.get(uid).cloned().unwrap_or_else(|| "nothing".into());
    let changed = uids.into_iter().filter(|uid| before.get(*uid) != after.get(*uid));
    changed.map(|uid| format!("«{}» is now «{}»", of(before, uid), of(after, uid))).collect::<Vec<_>>().join("; ")
}

/// What a user does at `c`, whose group has the computer `other` too, for the `n`th time.
fn act(dice: &mut Dice, c: &Computer, other: &Computer, n: u64) -> String {
    let ids = |sql: &str| column(c, sql).iter().map(|id| id.parse().unwrap()).collect::<Vec<i64>>();
    let named = |name: &str| ids(&format!("SELECT id FROM projects WHERE name='{name}'")).first().copied();
    let live = ids(&format!("SELECT id FROM memos WHERE deleted_at IS NULL AND title NOT IN ('{ALBUM}', '{STAYS}') ORDER BY uid"));
    let trashed = ids("SELECT id FROM memos WHERE deleted_at IS NOT NULL ORDER BY uid");
    let folders = ids("SELECT id FROM memo_folders ORDER BY id");
    let (cygne, hublot) = (named("Cygne"), named("Hublot"));
    let core = &c.core;
    let done = |what: &str, id: i64, ok: bool| format!("{n}: {what} {id}{}", if ok { "" } else { " (refused)" });
    match (dice.below(27), dice.pick(&live)) {
        (0..=5, Some(id)) => {
            let text = if dice.one_in(3) { String::new() } else { text_of(c, id).1 + " " };
            write(c, id, &format!("{text}mot{n}."));
            done("writes", id, true)
        }
        (6 | 7, Some(id)) => {
            let title = format!("Titre {}", dice.below(4));
            ignore(c.update_memo(id, &crate::db::memos::MemoChange { title: Some(&title), ..Default::default() }).unwrap());
            done(&format!("names {title}"), id, true)
        }
        (8..=10, Some(id)) => {
            let (folder, project) = match dice.below(6) {
                0 => (None, hublot),
                1 => (None, cygne),
                _ => (dice.pick(&folders), cygne),
            };
            done(&format!("moves to {project:?} {folder:?}"), id, core.move_memo(id, folder, project).is_ok())
        }
        (11, Some(id)) => done("throws away", id, core.delete_memo(id).is_ok()),
        (12, _) => match dice.pick(&trashed) {
            Some(id) => done("restores", id, core.restore_memo(id).is_ok()),
            None => String::new(),
        },
        (13, _) => match dice.pick(&trashed) {
            Some(id) => done("deletes for good", id, core.permanently_delete_memo(id).is_ok()),
            None => String::new(),
        },
        (14 | 15, _) => {
            let folder = if dice.one_in(2) { dice.pick(&folders) } else { None };
            let id = note_in(c, &format!("Titre {}", dice.below(4)), &format!("mot{n}."), cygne, folder);
            done(&format!("makes in {folder:?}"), id, true)
        }
        (16, _) => match dice.pick(&folders) {
            Some(id) => done("renames the folder", id, core.rename_memo_folder(id, &format!("Dossier {}", dice.below(5))).is_ok()),
            None => String::new(),
        },
        (17, _) => {
            let parent = if dice.one_in(3) { dice.pick(&folders) } else { None };
            done(
                "makes a folder in",
                parent.unwrap_or(0),
                core.create_memo_folder(&format!("Dossier {}", dice.below(5)), parent, cygne).is_ok(),
            )
        }
        (18, _) => match (dice.pick(&folders), dice.pick(&folders)) {
            (Some(id), _) if dice.one_in(3) => done("deletes the folder", id, core.delete_memo_folder(id).is_ok()),
            (Some(id), parent) => done("moves the folder", id, core.move_memo_folder(id, parent, cygne, None).is_ok()),
            _ => String::new(),
        },
        (19, Some(id)) => {
            let tags: Vec<String> = ["alpha", "beta", "gamma"].into_iter().filter(|_| dice.one_in(2)).map(String::from).collect();
            done(&format!("tags {tags:?}"), id, core.set_memo_tags(id, &tags).is_ok())
        }
        (20..=22, Some(id)) => {
            let (name, content) = dice.pick(&IMAGES).unwrap();
            let (image, _) = attach(c, id, name, content);
            write(c, id, &format!("{} ![{name}](steno:file/{image})", text_of(c, id).1));
            done(&format!("shows {:?} in", String::from_utf8_lossy(content)), id, true)
        }
        (23, _) => match dice
            .pick(&ids(&format!("SELECT f.id FROM memo_files f JOIN memos m ON m.id = f.memo_id WHERE m.title <> '{ALBUM}' ORDER BY f.id")))
        {
            Some(id) => done("deletes the image", id, core.delete_memo_file(id).is_ok()),
            None => String::new(),
        },
        (24 | 25, Some(id)) => {
            let to = dice.pick(&live).unwrap();
            write(c, id, &format!("{} [la note {n}](steno:note/{to})", text_of(c, id).1));
            done(&format!("links to {to} from"), id, true)
        }
        // One that the other computer never heard of is not told: it would be on one of them alone.
        (26, Some(id)) if other.find(Kind::Note, &c.uid(Kind::Note, id)).is_some() => {
            lock(c, id, true);
            done("locks", id, true)
        }
        _ => String::new(),
    }
}

/// The user does something at `c`, once more, `n` minutes later: what they wrote has a date that the files do not have. (A game lasts
/// less than a second, and a note's date tells no less.)
fn act_later(dice: &mut Dice, c: &Computer, other: &Computer, n: u64) -> String {
    let notes = || serde_json::to_string(&column(c, "SELECT id || ' ' || revision FROM memos")).unwrap();
    let before = notes();
    let what = act(dice, c, other, n);
    if dice.one_in(2) {
        return what;
    }
    let later = jiff::ZonedDateTime::now().checked_add(jiff::SignedDuration::from_mins(n.try_into().unwrap())).unwrap();
    let written = "id || ' ' || revision NOT IN (SELECT value FROM json_each(?2))";
    run(c, &format!("UPDATE memos SET updated_at = ?1 WHERE {written}"), &[&khairan_protocol::iso8601(&later), &before]);
    format!("{what}, later")
}

/// What the user does in the folder itself, for the `n`th time, while no computer looks at it. The word typed, if any.
fn act_on_files(dice: &mut Dice, vault: &Vault, n: u64) -> (String, Option<String>) {
    let files: Vec<String> = vault.files().into_iter().filter(|path| is_note(path)).collect();
    let word = format!("disque{n}.");
    let text_at = |path: &str| std::fs::read_to_string(vault.root.join(path)).unwrap();
    let folder_of = |path: &str| path.rsplit_once('/').map_or(String::new(), |(dir, _)| format!("{dir}/"));
    let paths: Vec<&str> = files.iter().map(String::as_str).collect();
    let Some(path) = dice.pick(&paths) else { return (String::new(), None) };
    match dice.below(10) {
        0..=3 => {
            vault.puts(path, &format!("{} {word}", text_at(path).trim_end()));
            (format!("writes {word} in {path}"), Some(word))
        }
        4 => {
            let to = format!("{}Renommé {n}.md", folder_of(path));
            std::fs::rename(vault.root.join(path), vault.root.join(&to)).unwrap();
            (format!("renames {path} to {to}"), None)
        }
        5 => {
            let to = format!("{}Titre {n}.md", dice.pick(&["", "Rangé/", "Dossier 1/"]).unwrap());
            vault.puts(&to, &text_at(path));
            std::fs::remove_file(vault.root.join(path)).unwrap();
            (format!("moves {path} to {to}"), None)
        }
        6 | 7 => {
            let to = format!("{}Neuf {n}.md", folder_of(path));
            vault.puts(&to, &word);
            (format!("makes {to}"), Some(word))
        }
        8 => {
            let to = format!("{}Copie {n}.md", folder_of(path));
            let more = dice.one_in(2);
            vault.puts(&to, &format!("{} {}", text_at(path).trim_end(), if more { word.as_str() } else { "" }));
            (format!("copies {path} to {to}{}", if more { " and writes in it" } else { "" }), more.then_some(word))
        }
        _ => {
            std::fs::remove_file(vault.root.join(path)).unwrap();
            (format!("removes {path}"), None)
        }
    }
}

/// Whether a file of `vault` is as `is` says.
fn is_in(vault: &Vault, is: impl Fn(&str) -> bool) -> bool {
    vault.holds().iter().any(|(path, (text, _))| is_note(path) && is(text))
}

/// The user puts the images in a note of `c` that nothing else is done to.
fn makes_the_album(c: &Computer) {
    let album = note_in(c, ALBUM, "", None, None);
    for (name, content) in IMAGES {
        ignore(attach(c, album, name, content));
    }
}

/// The user writes in the files too, before the other computer has the folder: nothing typed is lost.
fn play_with_files(seed: u64) -> Result<(), String> {
    let mut dice = Dice(seed);
    let (a, b, [there, here]) = two();
    project(&a, "Hublot", "");
    makes_the_album(&a);
    let vault = Vault::new();
    vault.puts(".obsidian/app.json", "{}");
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    if dice.one_in(2) {
        // While they were out of touch.
        b.pass(lb);
    }
    hear(&a, &b);
    b.pass(lb);
    let mut story = Vec::new();
    for n in 0..dice.below(10) {
        let (who, other, name) = if dice.one_in(2) { (&a, &b, "a") } else { (&b, &a, "b") };
        story.push(format!("{name} {}", act(&mut dice, who, other, n)));
        if dice.one_in(2) {
            sync(&a, &b);
            a.pass(la);
        }
    }
    sync(&a, &b);
    a.pass(la);
    a.pass(la);
    hear(&a, &b);
    story.push("the first one goes off".into());
    let (mut words, mut may_be_new) = (Vec::new(), 0);
    for n in 100..101 + dice.below(8) {
        if dice.one_in(2) {
            let notes = described(&b);
            story.push(format!("b {}", act_later(&mut dice, &b, &a, n)));
            capture(&b);
            let left = described(&b);
            let gone: Vec<&String> = notes.keys().filter(|uid| !left.contains_key(*uid)).collect();
            // Nor is what was typed in the file of a note that the user deletes for good after that.
            words.retain(|word: &String| {
                is_in(&vault, |text| text.contains(word.as_str()) && !gone.iter().any(|uid| text.contains(uid.as_str())))
            });
        } else {
            // Whether a file was written after a note was deleted is told by its date.
            std::thread::sleep(std::time::Duration::from_millis(3));
            let (what, word) = act_on_files(&mut dice, &vault, n);
            // What was typed in a file that is removed next is not looked for.
            words.retain(|word: &String| is_in(&vault, |text| text.contains(word.as_str())));
            // A text that its note did not have may be one of its own, and so may a copy that the user made of a file.
            may_be_new += usize::from(word.is_some() || what.starts_with("copies"));
            words.extend(word);
            story.push(format!("the user {what}"));
        }
    }
    let (before, images) = (described(&b), images_shown(&vault));
    b.core.resume_memo_sync(lb, None, false).unwrap();
    if b.pass(lb) != Active {
        return Err(format!("not kept: {story:#?}"));
    }
    // A confidential note has a name for the group once it is noticed.
    capture(&b);
    let after = described(&b);
    // An image that a file shows, and that is still the same file, is not taken from it.
    let still = |(path, dest): &&(String, String)| vault.holds().get(path).is_some_and(|(text, _)| text.contains(&format!("]({dest})")));
    let shown = images_shown(&vault);
    if let Some((path, dest)) = images.iter().filter(still).find(|image| !shown.contains(*image)) {
        return Err(format!("{path} has lost its image {dest}: {story:#?}"));
    }
    let live = |word: &str| after.values().filter(|note| !note.contains("|trash|") && note.contains(word)).count();
    for word in &words {
        if live(word) == 0 {
            return Err(format!("{word} is lost: {} {story:#?}", differences(&before, &after)));
        }
    }
    let count = |notes: &BTreeMap<String, String>| notes.values().filter(|note| !note.contains("|trash|")).count();
    if count(&after) > count(&before) + may_be_new {
        return Err(format!("{} notes, there were {}: {} {story:#?}", count(&after), count(&before), differences(&before, &after)));
    }
    let wrong = wrong_files(&b, &vault, "Cygne", |uid| !before.contains_key(uid));
    if !wrong.is_empty() {
        return Err(format!("{wrong:#?} {story:#?}"));
    }
    let files = vault.holds();
    b.pass(lb);
    if vault.holds() != files || described(&b) != after {
        return Err(format!("not settled at once: {} {story:#?}", differences(&after, &described(&b))));
    }
    // The first one comes back.
    for _ in 0..2 {
        a.pass(la);
        sync(&a, &b);
        b.pass(lb);
    }
    if told(&a) != told(&b) {
        return Err(format!("the two differ: {story:#?}"));
    }
    let last = but_locked(&after, described(&b));
    if last != after {
        return Err(format!("the notes changed when the first one came back: {} {story:#?}", differences(&after, &last)));
    }
    Ok(())
}

/// A folder kept by one computer, that goes off; the user goes on at the other one, then has it keep the folder.
fn play(seed: u64) -> Result<(), String> {
    let mut dice = Dice(seed);
    let (a, b, [there, here]) = two();
    project(&a, "Hublot", "");
    makes_the_album(&a);
    let vault = Vault::new();
    vault.puts(".obsidian/app.json", "{}");
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    if dice.one_in(2) {
        // While they were out of touch.
        b.pass(lb);
    }
    hear(&a, &b);
    b.pass(lb);
    let mut story = Vec::new();
    for n in 0..dice.below(14) {
        let (who, other, name) = if dice.one_in(2) { (&a, &b, "a") } else { (&b, &a, "b") };
        story.push(format!("{name} {}", act(&mut dice, who, other, n)));
        if dice.one_in(3) {
            a.pass(la);
        } else if !dice.one_in(3) {
            sync(&a, &b);
            a.pass(la);
        }
        if b.pass(lb) != PausedElsewhere {
            return Err(format!("the folder is not left to the other one: {story:#?}"));
        }
    }
    sync(&a, &b);
    a.pass(la);
    a.pass(la);
    let mut wrong = wrong_files(&a, &vault, "Cygne", |_| false);
    wrong.extend(left_images(&a, &vault));
    if !wrong.is_empty() {
        return Err(format!("the first one already: {wrong:#?} {story:#?}"));
    }
    hear(&a, &b);
    story.push("the first one goes off".into());
    for n in 100..100 + dice.below(12) {
        story.push(format!("b {}", act_later(&mut dice, &b, &a, n)));
        capture(&b);
    }
    let before = described(&b);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    let state = b.pass(lb);
    if state != Active {
        return Err(format!("not kept but {state:?}: {story:#?}"));
    }
    let after = described(&b);
    if before != after {
        return Err(format!("the notes changed: {} {story:#?}", differences(&before, &after)));
    }
    let mut wrong = wrong_files(&b, &vault, "Cygne", |_| false);
    wrong.extend(left_images(&b, &vault));
    if !wrong.is_empty() {
        return Err(format!("{wrong:#?} {story:#?}"));
    }
    let files = vault.holds();
    b.pass(lb);
    if vault.holds() != files {
        return Err(format!("written once more: {story:#?}"));
    }
    // The first one comes back.
    if dice.one_in(2) {
        story.push("the first one looks at the folder before it hears".into());
        a.pass(la);
    }
    for _ in 0..2 {
        sync(&a, &b);
        if (a.pass(la), b.pass(lb)) != (PausedElsewhere, Active) {
            return Err(format!("not left: {story:#?}"));
        }
    }
    let undated = |notes: &BTreeMap<String, String>| -> BTreeMap<String, String> {
        notes.iter().map(|(uid, note)| (uid.clone(), note.rsplit_once('|').unwrap().0.to_string())).collect()
    };
    let before = undated(&before);
    let after = but_locked(&before, undated(&described(&b)));
    if before != after {
        return Err(format!("the notes changed when the first one came back: {} {story:#?}", differences(&before, &after)));
    }
    if told(&a) != told(&b) {
        return Err(format!("the two differ: {story:#?}"));
    }
    Ok(())
}

/// The words typed that `c` has: in its notes, in its trash or in what a note was.
fn words_of(c: &Computer) -> BTreeSet<String> {
    let versions = |c: &rusqlite::Connection| {
        let mut versions = c.prepare("SELECT body FROM memo_versions")?;
        versions.query_map([], |r| r.get::<_, Vec<u8>>(0))?.collect::<rusqlite::Result<Vec<_>>>()
    };
    let mut texts = column(c, "SELECT body FROM memo_bodies");
    texts.extend(c.with(versions).unwrap().iter().map(|packed| crate::db::memo_versions::unpack(packed).unwrap()));
    let is_word = |word: &&str| word.starts_with("mot") && word.ends_with('.');
    texts.iter().flat_map(|text| text.split_whitespace().filter(is_word)).map(String::from).collect()
}

/// The first computer is back before it can hear from the other one, and nothing in the folder says that this one has it: for a while
/// both write the same files. Nothing typed is lost, and once they have met only one of them goes on.
fn play_unheard(seed: u64) -> Result<(), String> {
    let mut dice = Dice(seed);
    let (a, b, [there, here]) = two();
    project(&a, "Hublot", "");
    makes_the_album(&a);
    let vault = Vault::new();
    vault.puts(".obsidian/app.json", "{}");
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    ignore(note_in(&a, STAYS, "", Some(there), None));
    a.pass(la);
    hear(&a, &b);
    b.pass(lb);
    let mut story = Vec::new();
    for n in 0..dice.below(10) {
        let (who, other, name) = if dice.one_in(2) { (&a, &b, "a") } else { (&b, &a, "b") };
        story.push(format!("{name} {}", act(&mut dice, who, other, n)));
        if dice.one_in(2) {
            sync(&a, &b);
            a.pass(la);
        }
    }
    sync(&a, &b);
    a.pass(la);
    a.pass(la);
    hear(&a, &b);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    b.pass(lb);
    story.push("the second one keeps the folder, the first one does not know".into());
    let mut typed: BTreeSet<String> = words_of(&a).union(&words_of(&b)).cloned().collect();
    let mut given = BTreeSet::new();
    for n in 100..103 + dice.below(12) {
        let (who, other, link, name) = if dice.one_in(2) { (&a, &b, la, "a") } else { (&b, &a, lb, "b") };
        let before = words_of(who);
        story.push(format!("{name} {}", act(&mut dice, who, other, n)));
        let after = words_of(who);
        // What the user took out of a text or deleted for good is not looked for.
        for word in before.difference(&after) {
            typed.remove(word);
        }
        typed.extend(after.difference(&before).cloned());
        given.extend(column(&a, "SELECT title FROM memos"));
        if dice.one_in(2) {
            ignore(std::fs::remove_dir_all(vault.root.join(".khairan")).is_ok());
            story.push(format!("{name} passes: {:?}", who.pass(link)));
        }
    }
    // A pass reads a few images only, and what it read is told after it.
    for round in 0..9 {
        sync(&a, &b);
        if round > 2 && told(&a) == told(&b) {
            break;
        }
        a.pass(la);
        b.pass(lb);
    }
    if (a.pass(la), b.pass(lb)) != (PausedElsewhere, Active) {
        return Err(format!("not left: {:?} {:?} {story:#?}", a.pass(la), b.pass(lb)));
    }
    let has: BTreeSet<String> = words_of(&a).union(&words_of(&b)).cloned().collect();
    let lost: Vec<&String> = typed.difference(&has).collect();
    if !lost.is_empty() {
        return Err(format!("{lost:?} lost: {story:#?}"));
    }
    if told(&a) != told(&b) {
        return Err(format!("the two differ: {story:#?}"));
    }
    let mut wrong = wrong_files(&b, &vault, "Cygne", |_| true);
    // A name that the first one gave a file meanwhile may be the user's, for all that the second one knows.
    let is_given = |path: &str| given.iter().any(|title| is_named_after(split(path).1.trim_end_matches(".md"), title));
    wrong.retain(|what| !what.split_once(": its file is ").is_some_and(|(_, path)| is_given(path)));
    if !wrong.is_empty() {
        return Err(format!("{wrong:#?} {story:#?}"));
    }
    Ok(())
}

/// Plays the games of the seeds `GAMES` (`from:to`), or a few of them.
fn all_of(play: fn(u64) -> Result<(), String>) {
    let seeds = std::env::var("GAMES").ok().and_then(|g| g.split_once(':').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())));
    let (from, to) = seeds.unwrap_or((0, 60));
    let mut wrong = Vec::new();
    for seed in from..to {
        match std::panic::catch_unwind(|| play(seed)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => wrong.push((seed, e)),
            Err(e) => wrong.push((seed, e.downcast_ref::<String>().cloned().unwrap_or_else(|| "panicked".into()))),
        }
    }
    let line = |(seed, e): &(u64, String)| {
        format!("{seed}: {}", e.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(260).collect::<String>())
    };
    let lines: Vec<String> = wrong.iter().map(line).collect();
    assert!(wrong.is_empty(), "{} of {} games:\n{}\n\n{}", wrong.len(), to - from, lines.join("\n"), wrong[0].1);
}

#[test]
fn a_folder_taken_back_changes_no_note() {
    all_of(play);
}

#[test]
fn what_was_typed_in_the_files_meanwhile_is_kept() {
    all_of(play_with_files);
}

#[test]
fn nothing_typed_is_lost_when_both_wrote_the_same_files() {
    all_of(play_unheard);
}

/// The computer that did it went off before the file was gone.
#[test]
fn a_file_written_in_after_its_note_was_deleted_for_good_is_a_note_again() {
    let soon = || std::thread::sleep(std::time::Duration::from_millis(3));
    for (typed, notes) in [(None, vec![]), (Some("before"), vec![]), (Some("after"), vec!["Cygne/Budget"])] {
        let (a, b, [there, here]) = two();
        let vault = Vault::new();
        let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
        a.pass(la);
        b.pass(lb);
        hear(&a, &b);
        assert_eq!(b.pass(lb), PausedElsewhere);
        let types = |when: &str| {
            soon();
            if typed == Some(when) {
                let text = vault.holds()["Budget.md"].0.clone();
                vault.puts("Budget.md", &format!("{text}Un quatrième."));
            }
            soon();
        };
        types("before");
        let note = a.note("Budget");
        a.core.delete_memo(note).unwrap();
        a.core.permanently_delete_memo(note).unwrap();
        capture(&a);
        types("after");
        sync(&a, &b);
        assert_eq!(b.notes(), Vec::<String>::new());
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!((b.pass(lb), b.notes()), (Active, notes.iter().map(|n| (*n).to_string()).collect()), "typed {typed:?}");
        assert_eq!(vault.files().len(), notes.len(), "typed {typed:?}: {:?}", vault.files());
        sync(&a, &b);
        assert_eq!(a.notes(), b.notes(), "typed {typed:?}");
    }
}

/// The note comes back with it, unless the user had changed it before they threw it away: it stays in the trash as they last had it,
/// and what the file says is a note of its own.
#[test]
fn what_is_typed_in_the_file_of_a_note_thrown_away_is_one_note_not_two() {
    for is_changed in [false, true] {
        let (a, b, [there, here]) = two();
        let vault = Vault::new();
        let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
        a.pass(la);
        hear(&a, &b);
        assert_eq!(b.pass(lb), PausedElsewhere);
        let budget = b.note("Budget");
        if is_changed {
            write(&b, budget, "Quatre postes.");
            run(&b, "UPDATE memos SET updated_at='2026-12-01T10:00:00+01:00'", &[]);
        }
        b.core.delete_memo(budget).unwrap();
        vault.puts("Budget.md", &format!("{} Et un quatrième.", vault.holds()["Budget.md"].0));
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!((b.pass(lb), b.notes(), vault.files()), (Active, vec!["Cygne/Budget".to_string()], vec!["Budget.md".to_string()]));
        assert_eq!(text_of(&b, b.note("Budget")).1, "Trois postes à revoir. Et un quatrième.");
        assert_eq!(b.note("Budget") == budget, !is_changed);
        assert_eq!(text_of(&b, budget).1, if is_changed { "Quatre postes." } else { "Trois postes à revoir. Et un quatrième." });
        drop(a);
    }
}

/// Another computer that had not heard of the title gave the file its former name, with a text that the note had or a new one. A
/// name that the note never had is the user's, and stays.
#[test]
fn a_file_that_got_the_former_name_of_its_note_gets_the_present_one() {
    for (former, typed, copies) in [("Budget", "", 0), ("Budget (2)", "", 0), ("Budget", "Un quatrième.", 1), ("Autre", "", 0)] {
        let (_a, b, [_, here]) = two();
        let vault = Vault::new();
        let link = b.links(&vault, here, 2);
        b.pass(link);
        capture(&b);
        let (note, text) = (b.note("Budget"), vault.holds()["Budget.md"].0.clone());
        b.core.update_memo(note, MemoInput { title: Some("Comptes".into()), body: Some("Trois.".into()), ..Default::default() }).unwrap();
        b.pass(link);
        assert!(vault.holds()["Comptes.md"].0.ends_with("Trois."));
        capture(&b);
        write(&b, note, "Quatre postes.");
        std::fs::remove_file(vault.root.join("Comptes.md")).unwrap();
        let file = format!("{former}.md");
        vault.puts(&file, &format!("{text}{typed}"));
        assert_eq!((b.pass(link), b.pass(link)), (Active, Active));
        let named = if former == "Autre" { file.as_str() } else { "Comptes.md" };
        let text = vault.holds().get(named).map(|(text, _)| text.clone());
        assert!(text.is_some_and(|text| text.ends_with("Quatre postes.")), "{former}{typed}: {:?} {:?}", vault.files(), b.notes());
        assert_eq!((vault.files().len(), text_of(&b, note).0.as_str()), (1 + copies, "Comptes"), "{former}{typed}: {:?}", vault.files());
    }
}

/// The other computer wrote the file before the note was renamed, and this one never heard of that title.
#[test]
fn a_file_that_came_under_a_title_nobody_told_gets_the_present_one() {
    for (typed, copies) in [("Trois postes.", 0), ("Un quatrième.", 1)] {
        let (a, b, [there, here]) = two();
        let vault = Vault::new();
        let link = b.links(&vault, here, 2);
        b.pass(link);
        let uid = a.uid(Kind::Note, note_in(&a, "Comptes", "Trois postes.", Some(there), None));
        sync(&a, &b);
        vault.puts("Dépenses.md", &format!("---\nkhairan_id: {uid}\n---\n{typed}"));
        let first = b.core.reconcile_link(link, &Scope::All).unwrap();
        assert!(first.needs_full, "the next pass is not to wait");
        assert_eq!(b.pass(link), Active);
        let files = vault.files();
        assert!(vault.holds().get("Comptes.md").is_some_and(|(text, _)| text.ends_with("Trois postes.")), "{files:?}");
        assert!(!files.contains(&"Dépenses.md".to_string()), "{files:?}");
        assert_eq!(files.iter().filter(|f| f.starts_with("Comptes (")).count(), copies, "{files:?}");
        assert_eq!(text_of(&b, b.note("Comptes")).0, "Comptes");
    }
}

/// The file says its title, has the one of its note with a number, or the note has none.
#[test]
fn a_file_that_came_under_a_name_that_is_no_title_keeps_it() {
    for (title, name, head) in [("Comptes", "Dépenses.md", "title: Comptes\n"), ("Comptes", "Comptes (2).md", ""), ("", "Dépenses.md", "")]
    {
        let (a, b, [there, here]) = two();
        let vault = Vault::new();
        let link = b.links(&vault, here, 2);
        b.pass(link);
        let note = note_in(&a, "Comptes", "Trois postes.", Some(there), None);
        run(&a, "UPDATE memos SET title=?2 WHERE id=?1", &[&note, &title]);
        let uid = a.uid(Kind::Note, note);
        sync(&a, &b);
        vault.puts(name, &format!("---\nkhairan_id: {uid}\n{head}---\nTrois postes."));
        for _ in 0..2 {
            let report = b.core.reconcile_link(link, &Scope::All).unwrap();
            assert_eq!((report.needs_full, vault.files()), (false, vec!["Budget.md".to_string(), name.into()]), "{title}: {name}");
            assert_eq!(b.notes(), if title.is_empty() { ["Cygne/", "Cygne/Budget"] } else { ["Cygne/Budget", "Cygne/Comptes"] });
        }
    }
}

/// The notes were imported from the folder before it was linked: what the user calls their files is not to change for that,
/// whether they wrote in them since or not.
#[test]
fn a_file_that_a_note_was_imported_from_keeps_its_name() {
    let text = "# Plan du lancement\nTrois étapes.\n";
    for since in [text, "# Plan du lancement\nQuatre étapes.\n"] {
        let (a, _b, [there, _]) = two();
        let vault = Vault::new();
        vault.puts("Plan.md", text);
        let from = MemoImportRequest { path: vault.root.to_string_lossy().into(), project_id: Some(there), ..Default::default() };
        assert_eq!(a.core.import_memos(&from).unwrap().created.len(), 1);
        vault.puts("Plan.md", since);
        let link = a.links(&vault, there, 1);
        for _ in 0..3 {
            assert_eq!(a.pass(link), Active);
            assert_eq!(a.notes(), ["Cygne/Budget", "Cygne/Plan du lancement"]);
            assert_eq!(vault.files(), ["Budget.md", "Plan.md"]);
        }
        assert_eq!(text_of(&a, a.note("Plan du lancement")).1, since);
    }
}

#[test]
fn taken_back_the_folder_is_kept_here_and_left_there() {
    let (a, b, [there, here]) = two();
    let vault = Vault::new();
    let (la, lb) = (a.links(&vault, there, 1), b.links(&vault, here, 2));
    a.pass(la);
    b.pass(lb);
    hear(&a, &b);
    assert_eq!(b.pass(lb), PausedElsewhere);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert!(b.says().contains(&b.uid(Kind::Project, here)));
    let before = vault.holds();
    assert_eq!(b.pass(lb), Active);
    assert!(vault.holds() == before, "nothing changed");
    sync(&a, &b);
    assert_eq!((a.pass(la), a.shows(la)), (PausedElsewhere, (PausedElsewhere, Some("Ordinateur 2".into()))));
    // And back.
    sync(&a, &b);
    a.core.resume_memo_sync(la, None, false).unwrap();
    assert_eq!(a.pass(la), Active);
    sync(&a, &b);
    assert_eq!((b.pass(lb), b.shows(lb)), (PausedElsewhere, (PausedElsewhere, Some("Ordinateur 1".into()))));
}

/// A folder that the first computer keeps, whose note « Budget » shows an image: the project on the second one, and its link.
pub(super) fn with_an_image(vault: &Vault) -> (Computer, Computer, i64, [i64; 2]) {
    let (a, b, [there, here]) = two();
    let budget = a.note("Budget");
    let (plan, _) = attach(&a, budget, "plan.png", b"un plan");
    write(&a, budget, &format!("Trois postes.\n\n![Le plan](steno:file/{plan})\n"));
    let links = [a.links(vault, there, 1), b.links(vault, here, 2)];
    a.pass(links[0]);
    hear(&a, &b);
    assert_eq!(b.pass(links[1]), PausedElsewhere);
    // The image has a name for both now: which files are Khairan's is told by these names.
    hear(&a, &b);
    assert!(vault.holds()["Budget.md"].0.contains("![Le plan](attachments/plan.png)"));
    (a, b, here, links)
}

/// Neither its text nor the image it shows, that the first computer wrote there, nor either of them in the vault's trash.
#[test]
fn nothing_is_left_there_of_a_note_that_became_confidential() {
    for how in ["locked", "locked and thrown away", "moved to a confidential project"] {
        let vault = Vault::new();
        vault.puts(".trash/Ancien.md", "Vieux.\n");
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        let budget = b.note("Budget");
        if how.starts_with("locked") {
            lock(&b, budget, true);
        } else {
            let hublot = project(&b, "Hublot", "");
            lock_project(&b, hublot, true);
            b.core.move_memo(budget, None, Some(hublot)).unwrap();
        }
        if how.ends_with("away") {
            b.core.delete_memo(budget).unwrap();
        }
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!(b.pass(lb), Active, "{how}");
        assert_eq!(vault.files(), [".trash/Ancien.md"], "{how}");
        sync(&a, &b);
        assert_eq!((a.pass(la), vault.files()), (PausedElsewhere, vec![".trash/Ancien.md".to_string()]), "{how}");
    }
}

/// Whichever computer has the folder then: the one that takes it, or the one that kept it, and hears of both at once.
#[test]
fn nothing_is_left_there_of_a_confidential_note_that_was_deleted_for_good() {
    for is_taken in [true, false] {
        let vault = Vault::new();
        vault.puts(".trash/Ancien.md", "Vieux.\n");
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        let budget = b.note("Budget");
        lock(&b, budget, true);
        capture(&b);
        b.core.delete_memo(budget).unwrap();
        b.core.permanently_delete_memo(budget).unwrap();
        capture(&b);
        if is_taken {
            b.core.resume_memo_sync(lb, None, false).unwrap();
            assert_eq!(b.pass(lb), Active);
        } else {
            sync(&a, &b);
            assert_eq!((a.pass(la), a.notes()), (Active, vec![]));
        }
        assert_eq!(vault.files(), [".trash/Ancien.md"], "taken: {is_taken}");
    }
}

/// What the user writes in its file after that is confidential too: the note is here again, and its file does not stay.
#[test]
fn a_file_written_in_after_its_confidential_note_was_deleted_for_good_is_confidential() {
    for is_taken in [true, false] {
        let vault = Vault::new();
        vault.puts(".trash/Ancien.md", "Vieux.\n");
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        let budget = b.note("Budget");
        lock(&b, budget, true);
        capture(&b);
        b.core.delete_memo(budget).unwrap();
        b.core.permanently_delete_memo(budget).unwrap();
        capture(&b);
        std::thread::sleep(std::time::Duration::from_millis(3));
        vault.puts("Budget.md", &format!("{}Un quatrième.\n", vault.holds()["Budget.md"].0));
        let (c, link) = if is_taken {
            b.core.resume_memo_sync(lb, None, false).unwrap();
            (&b, lb)
        } else {
            sync(&a, &b);
            (&a, la)
        };
        assert_eq!(c.pass(link), Active);
        assert_eq!(c.notes(), ["Cygne/Budget"], "taken: {is_taken}");
        assert!(is_secret(c, c.note("Budget")), "taken: {is_taken}");
        assert!(text_of(c, c.note("Budget")).1.contains("Un quatrième."));
        assert_eq!(vault.files(), [".trash/Ancien.md"], "taken: {is_taken}");
        // The other one never has that text, and what it has of the note is as confidential.
        sync(&a, &b);
        let other = if is_taken { &a } else { &b };
        assert_eq!(c.notes().len(), 1, "taken: {is_taken}");
        for _ in other.notes() {
            assert!(is_secret(other, other.note("Budget")), "taken: {is_taken}");
            assert!(!text_of(other, other.note("Budget")).1.contains("Un quatrième."), "taken: {is_taken}");
        }
    }
}

/// What was made of an image since: its copy is Khairan's still, and the one of a note that has it no more goes.
#[test]
fn a_copy_is_told_from_the_user_s_files_whatever_became_of_its_image() {
    for what in ["not shown any more", "deleted", "deleted with its note", "deleted, and in another note"] {
        let vault = Vault::new();
        vault.puts(".trash/Ancien.md", "Vieux.\n");
        let (a, b, here, [_, lb]) = with_an_image(&vault);
        let budget = b.note("Budget");
        let plan = column(&b, "SELECT id FROM memo_files").remove(0).parse::<i64>().unwrap();
        if what.ends_with("with its note") {
            b.core.delete_memo(budget).unwrap();
            b.core.permanently_delete_memo(budget).unwrap();
        } else {
            write(&b, budget, "Trois postes.\n");
            if what.starts_with("deleted") {
                b.core.delete_memo_file(plan).unwrap();
            }
        }
        if what.ends_with("in another note") {
            let lots = note_in(&b, "Lots", "", Some(here), None);
            let (cadre, _) = attach(&b, lots, "plan.png", b"un plan");
            write(&b, lots, &format!("![](steno:file/{cadre})\n"));
        }
        capture(&b);
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!(b.pass(lb), Active);
        let mut left = vault.files();
        left.retain(|path| !path.ends_with(".md"));
        let (copy, away) = ("attachments/plan.png".to_string(), ".trash/plan.png".to_string());
        assert_eq!(left, [if what.starts_with("not shown") || what.ends_with("in another note") { copy } else { away }], "{what}");
        // Khairan's still.
        for note in ["Budget", "Lots"].into_iter().filter(|title| b.notes().contains(&format!("Cygne/{title}"))) {
            lock(&b, b.note(note), true);
        }
        b.pass(lb);
        left = vault.files();
        left.retain(|path| !path.starts_with(".trash"));
        assert_eq!(left, Vec::<String>::new(), "{what}");
        drop(a);
    }
}

/// The text typed in its file is one more reason to keep it, with the image it has.
#[test]
fn a_note_that_its_file_brings_back_has_the_same_image() {
    let vault = Vault::new();
    let (a, b, _, [_, lb]) = with_an_image(&vault);
    let budget = b.note("Budget");
    let (_, text) = text_of(&b, budget);
    b.core.delete_memo(budget).unwrap();
    let file = vault.holds()["Budget.md"].0.clone();
    vault.puts("Budget.md", &format!("{}\n\nUn quatrième.\n", file.trim_end()));
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    assert_eq!(text_of(&b, b.note("Budget")).1, format!("{}\n\nUn quatrième.\n", text.trim_end()));
    assert_eq!(column(&b, "SELECT name FROM memo_files"), ["plan.png"]);
    assert_eq!(vault.files(), ["Budget.md", "attachments/plan.png"]);
    drop(a);
}

/// The copies are still Khairan's, whichever of the computers wrote them.
#[test]
fn a_copy_that_another_computer_wrote_goes_with_its_attachment() {
    let vault = Vault::new();
    vault.puts(".obsidian/app.json", "{}");
    let (a, b, _, [la, lb]) = with_an_image(&vault);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    let before = vault.holds();
    assert_eq!(b.pass(lb), Active);
    assert!(vault.holds() == before);
    // One it writes itself, and the first computer has the folder again.
    let lots = note_in(&b, "Lots", "", b.with(|c| c.query_row("SELECT id FROM projects", [], |r| r.get(0))).unwrap(), None);
    let (cadre, _) = attach(&b, lots, "cadre.png", b"un cadre");
    write(&b, lots, &format!("![Le cadre](steno:file/{cadre})"));
    b.pass(lb);
    hear(&a, &b);
    assert_eq!(a.pass(la), PausedElsewhere);
    hear(&a, &b);
    a.core.resume_memo_sync(la, None, false).unwrap();
    assert_eq!(a.pass(la), Active);
    let all = [".obsidian/app.json", "Budget.md", "Lots.md", "attachments/cadre.png", "attachments/plan.png"];
    assert_eq!(vault.files(), all);
    let notes = ["Budget", "Lots"].map(|title| a.note(title));
    for note in notes {
        a.core.delete_memo(note).unwrap();
    }
    a.pass(la);
    assert_eq!(vault.files(), [all[0], all[3], all[4]], "they may come back");
    for note in notes {
        a.core.permanently_delete_memo(note).unwrap();
    }
    a.pass(la);
    assert_eq!(vault.files(), all[..1]);
}

#[test]
fn a_file_of_the_user_s_own_stays_whoever_keeps_the_folder() {
    let vault = Vault::new();
    vault.puts("attachments/plan.png", "un plan");
    let (a, b, _, [_, lb]) = with_an_image(&vault);
    let own = vault.holds()["attachments/plan.png"].clone();
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    lock(&b, b.note("Budget"), true);
    b.pass(lb);
    assert_eq!((vault.files(), &vault.holds()["attachments/plan.png"]), (vec!["attachments/plan.png".to_string()], &own));
    drop(a);
}
