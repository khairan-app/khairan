//! What becomes of the copies of the attachments in a folder that a computer takes from another one, which wrote them. Made-up
//! data only.

use super::files_tests::attach;
use super::mirrors_taking_tests::with_an_image;
use super::mirrors_tests::*;
use super::testing::*;
use crate::device_sync::state::Kind;
use crate::model::MemoSyncState::{Active, PausedElsewhere};

/// `c` takes the folder of its link from the other computer, which hears of it.
fn takes(c: &Computer, link: i64, (other, theirs): (&Computer, i64)) {
    c.core.resume_memo_sync(link, None, false).unwrap();
    assert_eq!(c.pass(link), Active);
    sync(c, other);
    assert_eq!(other.pass(theirs), PausedElsewhere);
    sync(c, other);
}

/// The user moves the copy of the image to the folder « img », under the name `name`, and says so in the file of « Budget », as
/// Obsidian does.
fn moves_the_copy(vault: &Vault, name: &str) {
    std::fs::create_dir_all(vault.root.join("img")).unwrap();
    std::fs::rename(vault.root.join("attachments/plan.png"), vault.root.join("img").join(name)).unwrap();
    let file = vault.holds()["Budget.md"].0.clone();
    std::thread::sleep(std::time::Duration::from_millis(20));
    vault.puts("Budget.md", &file.replace("(attachments/plan.png)", &format!("(img/{name})")));
}

/// The files that are no note.
fn copies(vault: &Vault) -> Vec<String> {
    vault.files().into_iter().filter(|path| !path.ends_with(".md")).collect()
}

/// Nobody told where it is now: it is known by what it holds.
#[test]
fn a_copy_that_the_user_moved_is_khairan_s_still() {
    for in_the_trash in [false, true] {
        let vault = Vault::new();
        vault.puts(".trash/Ancien.md", "Vieux.\n");
        let (_a, b, _, [_, lb]) = with_an_image(&vault);
        moves_the_copy(&vault, "plan.png");
        if in_the_trash {
            // What the user typed in its file brings the note back, with the image that it has.
            b.core.delete_memo(b.note("Budget")).unwrap();
            vault.puts("Budget.md", &format!("{}\nUn quatrième.\n", vault.holds()["Budget.md"].0));
        }
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!((b.pass(lb), b.pass(lb)), (Active, Active));
        assert_eq!((b.notes(), copies(&vault)), (vec!["Cygne/Budget".to_string()], vec!["img/plan.png".to_string()]));
        assert_eq!(column(&b, "SELECT name FROM memo_files"), ["plan.png"], "in the trash: {in_the_trash}");
        lock(&b, b.note("Budget"), true);
        b.pass(lb);
        assert_eq!(vault.files(), [".trash/Ancien.md"], "in the trash: {in_the_trash}");
    }
}

#[test]
fn an_attachment_whose_copy_is_somewhere_else_by_now_has_that_one() {
    for (is_file_there, name) in [(true, "plan.png"), (false, "plan.png"), (true, "cadre.png"), (false, "cadre.png")] {
        let vault = Vault::new();
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        takes(&b, lb, (&a, la));
        takes(&a, la, (&b, lb));
        moves_the_copy(&vault, name);
        a.pass(la);
        hear(&a, &b);
        let before = vault.holds();
        if !is_file_there {
            // Nor does anything there show the copy any more.
            std::fs::remove_file(vault.root.join("Budget.md")).unwrap();
        }
        takes(&b, lb, (&a, la));
        b.pass(lb);
        let copy = format!("img/{name}");
        assert_eq!(vault.files(), ["Budget.md", &copy], "{is_file_there}");
        let after = vault.holds();
        assert!(after["Budget.md"].0 == before["Budget.md"].0 && after[&copy] == before[&copy], "{is_file_there}, {name}");
        assert!(!is_file_there || after == before);
        assert!(text_of(&b, b.note("Budget")).1.contains("![Le plan](steno:file/"));
        lock(&b, b.note("Budget"), true);
        b.pass(lb);
        assert_eq!(vault.files(), <[String; 0]>::default(), "{is_file_there}, {name}");
    }
}

/// The image was the user's when this computer kept the folder. They deleted it since, and the other computer wrote it again
/// there: it goes with its note.
#[test]
fn a_copy_written_where_the_user_s_image_was_is_khairan_s() {
    let vault = Vault::new();
    vault.puts("attachments/plan.png", "un plan");
    let (a, b, _, [la, lb]) = with_an_image(&vault);
    takes(&b, lb, (&a, la));
    takes(&a, la, (&b, lb));
    let (budget, cygne) = (a.note("Budget"), column(&a, "SELECT id FROM projects").remove(0).parse().unwrap());
    a.core.move_memo(budget, None, None).unwrap();
    a.pass(la);
    assert_eq!(vault.files(), ["attachments/plan.png"], "it is not Khairan's");
    std::fs::remove_file(vault.root.join("attachments/plan.png")).unwrap();
    a.core.move_memo(budget, None, Some(cygne)).unwrap();
    a.pass(la);
    hear(&a, &b);
    takes(&b, lb, (&a, la));
    b.pass(lb);
    assert_eq!(vault.files(), ["Budget.md", "attachments/plan.png"]);
    lock(&b, b.note("Budget"), true);
    b.pass(lb);
    assert_eq!(vault.files(), <[String; 0]>::default());
}

/// Two images of a note hold the same, and the user deletes one: a copy of it goes with it, and what is left is Khairan's still.
#[test]
fn one_copy_goes_with_the_attachment_that_held_the_same_as_another() {
    for kept_before in [false, true] {
        let vault = Vault::new();
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        let budget = a.note("Budget");
        let (second, _) = attach(&a, budget, "cadre.png", b"un plan");
        let one = text_of(&a, budget).1;
        write(&a, budget, &format!("{one}\n![Le cadre](steno:file/{second})\n"));
        a.pass(la);
        // Which image each copy is of is told by the names of the images, that the other computer has first.
        sync(&a, &b);
        hear(&a, &b);
        if kept_before {
            takes(&b, lb, (&a, la));
            takes(&a, la, (&b, lb));
        }
        assert_eq!(copies(&vault), ["attachments/cadre.png", "attachments/plan.png"]);
        let here = b.note("Budget");
        let text = text_of(&b, here).1;
        write(&b, here, text.split("\n![Le cadre]").next().unwrap());
        b.core.delete_memo_file(column(&b, "SELECT id FROM memo_files WHERE name='cadre.png'").remove(0).parse().unwrap()).unwrap();
        capture(&b);
        b.core.resume_memo_sync(lb, None, false).unwrap();
        assert_eq!((b.pass(lb), b.pass(lb)), (Active, Active));
        assert_eq!(copies(&vault).len(), 1, "kept before: {kept_before}, {:?}", vault.files());
        assert!(vault.holds()["Budget.md"].0.contains(&format!("![Le plan]({})", copies(&vault)[0])), "kept before: {kept_before}");
        lock(&b, here, true);
        b.pass(lb);
        assert_eq!(vault.files(), <[String; 0]>::default(), "kept before: {kept_before}");
    }
}

#[test]
fn two_attachments_that_hold_the_same_keep_a_copy_each() {
    // Whether the other computer kept the folder while there was one, then while there were two.
    for (kept_one, kept_both) in [(false, false), (true, false), (true, true)] {
        let vault = Vault::new();
        let (a, b, _, [la, lb]) = with_an_image(&vault);
        if kept_one {
            takes(&b, lb, (&a, la));
            takes(&a, la, (&b, lb));
        }
        let budget = a.note("Budget");
        let (second, _) = attach(&a, budget, "cadre.png", b"un plan");
        write(&a, budget, &format!("{}\n![Le cadre](steno:file/{second})\n", text_of(&a, budget).1));
        a.pass(la);
        // Which image each copy is of is told by the names of the images, that the other computer has first.
        sync(&a, &b);
        hear(&a, &b);
        if kept_both {
            takes(&b, lb, (&a, la));
            takes(&a, la, (&b, lb));
        }
        let before = vault.holds();
        assert_eq!(copies(&vault), ["attachments/cadre.png", "attachments/plan.png"]);
        takes(&b, lb, (&a, la));
        b.pass(lb);
        assert!(vault.holds() == before, "kept: {kept_one}, {kept_both}, {:?}", vault.files());
        let named = "SELECT f.name || ' ' || c.path FROM memo_sync_attachments c JOIN memo_files f ON f.id = c.file_id ORDER BY 1";
        let copies = ["cadre.png attachments/cadre.png", "plan.png attachments/plan.png"];
        assert_eq!(column(&b, named), copies, "kept: {kept_one}, {kept_both}");
    }
}

/// The image that the sync made of a file changed on disk is replaced by the next one, whoever kept the folder in between.
#[test]
fn an_image_changed_twice_on_disk_leaves_one_attachment_more() {
    let vault = Vault::new();
    let (a, b, _, [la, lb]) = with_an_image(&vault);
    takes(&b, lb, (&a, la));
    let draws = |image: &str| {
        let path = vault.root.join("attachments/plan.png");
        std::fs::write(&path, image).unwrap();
        let settled = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(settled).unwrap();
        b.pass(lb);
        column(&b, "SELECT count(*) FROM memo_files").remove(0)
    };
    assert_eq!(draws("un autre plan"), "2");
    sync(&a, &b);
    takes(&a, la, (&b, lb));
    takes(&b, lb, (&a, la));
    assert_eq!(draws("un dernier plan"), "2");
}

/// Its note has it no more, and is confidential by now.
#[test]
fn a_copy_of_no_attachment_goes_for_good_when_its_note_is_confidential() {
    let vault = Vault::new();
    vault.puts(".trash/Ancien.md", "Vieux.\n");
    let (_a, b, _, [_, lb]) = with_an_image(&vault);
    let budget = b.note("Budget");
    write(&b, budget, "Trois postes.\n");
    b.core.delete_memo_file(column(&b, "SELECT id FROM memo_files").remove(0).parse().unwrap()).unwrap();
    lock(&b, budget, true);
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(b.pass(lb), Active);
    assert_eq!(vault.files(), [".trash/Ancien.md"]);
}

/// What the other computer says it wrote is what it says: a note is not a copy, and nothing is known of what is of a note that
/// nobody has.
#[test]
fn only_the_copies_of_notes_that_are_known_are_taken_over() {
    let vault = Vault::new();
    let (_a, b, _, [_, lb]) = with_an_image(&vault);
    vault.puts("photo.png", "une photo");
    b.core.resume_memo_sync(lb, None, false).unwrap();
    let sha = |path: &str| {
        use sha2::Digest;
        let digest = sha2::Sha256::digest(std::fs::read(vault.root.join(path)).unwrap());
        digest.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let budget = b.uid(Kind::Note, b.note("Budget"));
    let says = serde_json::json!([
        { "of": budget, "at": "Budget.md", "is": sha("Budget.md") },
        { "of": "7b0e1f52-6c3d-4a8e-9f10-2d3c4b5a6978", "at": "photo.png", "is": sha("photo.png") },
    ]);
    run(&b, "UPDATE memo_sync_links SET copies_there=?1 WHERE id=?2", &[&says.to_string(), &lb]);
    assert_eq!((b.pass(lb), b.pass(lb)), (Active, Active));
    assert_eq!(vault.files(), ["Budget.md", "attachments/plan.png", "photo.png"]);
}

/// Of what this computer remembers of its copies when it takes the folder back, what is no more is forgotten: another file is
/// there, and its note does not show it.
#[test]
fn a_copy_that_was_replaced_while_another_computer_had_the_folder_is_forgotten() {
    let vault = Vault::new();
    let (a, b, _, [la, lb]) = with_an_image(&vault);
    let budget = a.note("Budget");
    let more = ["cadre", "lots"].map(|name| (name, attach(&a, budget, &format!("{name}.png"), name.as_bytes()).0));
    let shown = |names: &[(&str, i64)]| names.iter().map(|(name, id)| format!("![{name}](steno:file/{id})\n")).collect::<String>();
    write(&a, budget, &format!("{}\n{}", text_of(&a, budget).1, shown(&more)));
    a.pass(la);
    sync(&a, &b);
    sync(&a, &b);
    takes(&b, lb, (&a, la));
    let had = || column(&b, "SELECT path FROM memo_sync_attachments ORDER BY 1");
    assert_eq!(had(), ["attachments/cadre.png", "attachments/lots.png", "attachments/plan.png"]);
    takes(&a, la, (&b, lb));
    // The note shows « cadre » alone by now. The user puts another image in the place of the two others.
    let there = b.note("Budget");
    let text = text_of(&b, there).1;
    let cadre = text.lines().find(|line| line.starts_with("![cadre]")).unwrap().to_string();
    write(&b, there, &cadre);
    for name in ["cadre", "lots"] {
        std::fs::write(vault.root.join(format!("attachments/{name}.png")), "une autre image").unwrap();
    }
    b.core.resume_memo_sync(lb, None, false).unwrap();
    assert_eq!(had(), ["attachments/cadre.png", "attachments/plan.png"], "the note shows the first, and nobody touched the second");
}
