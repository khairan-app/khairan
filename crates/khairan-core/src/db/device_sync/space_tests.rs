use super::*;
use crate::db::device_sync::files_tests::{PNG, attach, stored};
use crate::db::device_sync::group::Described;
use crate::db::device_sync::meeting_testing::{END, correct, hide, line, lines, listen_again, meeting, sentence, summarize, transcript};
use crate::db::device_sync::objects::Mode;
use crate::db::device_sync::testing::*;
use crate::db::device_sync::{NewSync, OwnFiles};
use crate::device_sync::exchange::{Engine, Source};
use crate::device_sync::space::now;
use crate::device_sync::state::{BODY, SECRET, TRANSCRIPT};
use crate::device_sync::wire::{Place, epoch_in_names};

/// All that `d` says of the numbers after `since`, `limit` objects at once.
fn batches(d: &Device, since: u64, limit: usize) -> Vec<Batch> {
    capture(d);
    let mut all = Vec::new();
    let mut at = since;
    loop {
        assert!(all.len() < 50, "there is always more to say");
        let batch = d.space_batch(at, limit, 1 << 20, Duration::MAX).unwrap();
        at = batch.last;
        let is_last = batch.last == batch.upto;
        all.push(batch);
        if is_last {
            return all;
        }
    }
}

/// The objects of `batch`, by their kind and the title or the name of each.
fn named(batch: &Batch) -> Vec<String> {
    let name = |o: &Object| ["title", "name"].iter().find_map(|path| o.f.get(*path)).map_or("?".into(), |f| f.v.to_string());
    batch.objects.iter().map(|(o, _)| format!("{} {}", o.k.as_str(), name(o))).collect()
}

fn mode(d: &Device) -> Mode {
    d.device_sync_state().unwrap().unwrap().mode
}

#[test]
fn a_file_says_all_that_changed_since_a_number() {
    let a = Device::first(1);
    let n = note(&a, "Budget", "Trois écrans");
    note(&a, "Courses", "Du pain");
    let all = batches(&a, 0, 100);
    assert_eq!(all.len(), 1);
    assert_eq!(named(&all[0]), ["device \"Ordinateur 1\"", "note \"Budget\"", "note \"Courses\""]);
    let state = a.space_state().unwrap();
    assert_eq!((all[0].last, all[0].upto, &all[0].epoch), (a.seq(), a.seq(), &state.at.epoch));
    assert_eq!((state.at.next, state.is_joining, state.device), (a.seq(), false, a.id));

    // Whole, as another device would be given it: what the reader knows of it is for the reader to say.
    let (budget, length) = &all[0].objects[1];
    assert!(budget.all && budget.d.is_none());
    assert_eq!(budget.f[BODY].v, "Trois écrans");
    assert_eq!(*length, serde_json::to_vec(budget).unwrap().len());

    // Then what changed alone, and nothing when nothing did.
    let end = all[0].last;
    assert_eq!(batches(&a, end, 100).iter().map(named).collect::<Vec<_>>(), [Vec::<String>::new()]);
    write(&a, n, "Quatre écrans");
    let next = batches(&a, end, 100);
    assert_eq!((named(&next[0]), next[0].last), (vec!["note \"Budget\"".to_string()], end + 1));
}

#[test]
fn what_is_said_in_several_times_goes_by_the_numbers() {
    let a = Device::first(1);
    for i in 0..5 {
        note(&a, &format!("Note {i}"), "Une ligne");
    }
    let all = batches(&a, 0, 2);
    assert_eq!(all.iter().map(|b| (b.objects.len(), b.last, b.upto)).collect::<Vec<_>>(), [(2, 2, 6), (2, 4, 6), (2, 6, 6)]);
    // An object that is alone too large comes alone, and one comes whatever little room, or time, there is.
    for (room, time) in [(1, Duration::MAX), (0, Duration::MAX), (1 << 20, Duration::ZERO)] {
        let one = a.space_batch(0, 100, room, time).unwrap();
        assert_eq!((one.objects.len(), one.last, one.upto), (1, 1, 6), "{room} {time:?}");
    }
}

#[test]
fn an_object_written_while_it_is_read_is_said_as_it_is_and_again_with_its_new_number() {
    let a = Device::first(1);
    let n = note(&a, "Budget", "Un");
    note(&a, "Courses", "Du pain");
    capture(&a);
    let end = a.seq();
    write(&a, n, "Deux");
    let batch = a.space_batch(0, 100, 1 << 20, Duration::MAX).unwrap();
    assert_eq!(batch.objects[1].0.f[BODY].v, "Deux");
    // Its number is a new one: it is not all said yet.
    assert_eq!((batch.last, batch.upto), (end, end + 1));
    assert_eq!(named(&a.space_batch(batch.last, 100, 1 << 20, Duration::MAX).unwrap()), ["note \"Budget\""]);
}

#[test]
fn a_meeting_listened_to_again_is_said_as_far_as_it_holds_and_whole_when_it_ends() {
    let a = Device::first(1);
    let id = meeting(&a, "Point", &["Bonjour.", "Hublot est prêt."]);
    // Which of these values each says of the meeting.
    let said = |batches: &[Batch]| -> Vec<Vec<&str>> {
        let objects = batches.iter().flat_map(|b| &b.objects).filter(|(o, _)| o.k == Kind::Meeting);
        objects.map(|(o, _)| ["title", "when", TRANSCRIPT].into_iter().filter(|path| o.f.contains_key(*path)).collect()).collect()
    };
    let whole = vec!["title", "when", TRANSCRIPT];
    assert_eq!(said(&batches(&a, 0, 100)), std::slice::from_ref(&whole));
    let was = a.shown();
    listen_again(&a, &id);
    a.rename_meeting(&id, "Point du port").unwrap();
    // All is written again meanwhile, without what is not as it is known any more.
    let end = a.seq();
    assert_eq!(said(&batches(&a, 0, 100)), [vec![TRANSCRIPT]]);
    // Once: a file every minute would say the same.
    assert_eq!((said(&batches(&a, end, 100)), a.seq()), (vec![], end));
    // The files that said the rest are gone: it is said even if nothing changed in the end.
    a.rename_meeting(&id, "Point").unwrap();
    a.end_meeting(&id, END).unwrap();
    a.set_meeting_status(&id, "done").unwrap();
    assert_eq!(a.shown(), was);
    let last = batches(&a, end, 100);
    assert_eq!(said(&last), [whole]);
    assert_eq!(said(&batches(&a, last.last().unwrap().last, 100)), Vec::<Vec<&str>>::new());
}

#[test]
fn of_what_is_confidential_a_file_says_that_it_is_and_nothing_of_a_folder() {
    let a = Device::first(1);
    let p = project(&a, "Cygne", "Le contexte");
    ignore(a.create_memo_folder("Ateliers", None, Some(p)).unwrap());
    note(&a, "Budget", "Trois écrans");
    capture(&a);
    lock_project(&a, p, true);
    let all = batches(&a, 0, 100);
    let locked: Vec<&Object> = all[0].objects.iter().map(|(o, _)| o).filter(|o| o.f.contains_key(SECRET)).collect();
    assert_eq!(locked.len(), 1);
    assert_eq!(locked[0].f.keys().collect::<Vec<_>>(), [SECRET]);
    let said = serde_json::to_string(&all[0].objects.iter().map(|(o, _)| o).collect::<Vec<_>>()).unwrap();
    assert!(said.contains("Trois écrans") && !said.contains("Cygne") && !said.contains("contexte") && !said.contains("Ateliers"), "{said}");
    // Not even that there is one.
    assert!(all[0].objects.iter().all(|(o, _)| o.k != Kind::Folder), "{said}");
}

#[test]
fn what_was_said_then_deleted_or_locked_is_said_too_much() {
    let a = Device::first(1);
    let (n, m) = (note(&a, "Budget", "Un"), note(&a, "Courses", "Du pain"));
    capture(&a);
    let end = a.seq();
    assert!(!a.space_says_too_much(0).unwrap());
    write(&a, n, "Deux");
    capture(&a);
    assert!(!a.space_says_too_much(end).unwrap());
    lock(&a, n, true);
    capture(&a);
    assert!(a.space_says_too_much(end).unwrap());
    let end = a.seq();
    assert!(!a.space_says_too_much(end).unwrap());
    erase(&a, m);
    capture(&a);
    assert!(a.space_says_too_much(end).unwrap());
}

#[test]
fn what_was_said_then_taken_out_of_an_object_is_said_too_much() {
    let a = Device::first(1);
    let n = note(&a, "Budget", "Trois écrans");
    let (file, _) = attach(&a, n, "plan.png", PNG);
    let p = project(&a, "Cygne", "Le contexte");
    let doc = a.add_project_file(p, "devis.md", "md", 5, "Devis", false).unwrap();
    let id = meeting(&a, "Point", &["On livre mardi.", "Qui prévient le client ?", "Moi."]);
    let code = line(&a, &id, "Le code de la salle est 4512");
    summarize(&a, &id, "On livre mardi.", &["Livrer mardi"], &["Camille: Prévenir le client"]);

    // Something more, or said otherwise.
    assert!(!takes_back(&a, &|| write(&a, n, "Quatre écrans")));
    assert!(!takes_back(&a, &|| correct(&a, &id, 1, "On livre lundi.")));
    assert!(!takes_back(&a, &|| ignore(line(&a, &id, "Rappeler Camille"))));
    assert!(!takes_back(&a, &|| summarize(&a, &id, "On livre lundi.", &["Livrer lundi"], &[])));
    // Taken away, or no more to be seen.
    assert!(takes_back(&a, &|| ignore(a.delete_segment(sentence(&a, &id, 2)).unwrap())));
    assert!(takes_back(&a, &|| hide(&a, &id, 3)));
    assert!(takes_back(&a, &|| a.delete_note(code).unwrap()));
    assert!(takes_back(&a, &|| ignore(a.delete_memo_file(file).unwrap())));
    assert!(takes_back(&a, &|| ignore(a.delete_project_file(doc).unwrap())));
    // The retention of this computer deletes nothing on the others, which hear nothing of it.
    assert!(takes_back(&a, &|| ignore(a.purge_transcripts_before("2027-01-01T00:00:00+01:00").unwrap())));
}

/// The sentence itself was gone already here, and not there, where it was corrected before it was deleted too.
#[test]
fn a_correction_is_said_too_much_once_its_sentence_is_deleted_everywhere() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["On livre mardi.", "Qui prévient le client ?"]);
    sync(&a, &b);
    ignore(b.delete_segment(sentence(&b, &b.meeting_of(&a, &id), 2)).unwrap());
    capture(&b);
    correct(&a, &id, 2, "Qui prévient Camille ?");
    b.read(&a);
    assert_eq!(transcript(&b, &b.meeting_of(&a, &id)), ["1 On livre mardi."]);
    let is_told =
        batches(&b, 0, 100).iter().flat_map(|batch| &batch.objects).any(|(o, _)| format!("{:?}", o.f).contains("prévient Camille"));
    assert!(is_told);
    ignore(a.delete_segment(sentence(&a, &id, 2)).unwrap());
    assert!(takes_back(&b, &|| b.read(&a)));
}

/// It was said before what it cites became confidential.
#[test]
fn a_line_held_back_then_deleted_here_or_elsewhere_is_said_too_much() {
    for here in [true, false] {
        let (a, b) = pair();
        let id = meeting(&a, "Point", &["Bonjour."]);
        let pay = note(&a, "Paie", "Un montant");
        let row = line(&a, &id, &format!("Voir [Paie](steno:note/{pay})"));
        sync(&a, &b);
        lock(&a, pay, true);
        // The meeting is read again, for whatever reason.
        ignore(a.set_meeting_tags(&id, &["Relu".into()]).unwrap());
        let delete = || {
            if here {
                a.delete_note(row).unwrap();
            } else {
                b.delete_note(b.notes(&b.meeting_of(&a, &id)).unwrap()[0].id).unwrap();
                a.read(&b);
            }
        };
        assert!(takes_back(&a, &delete), "deleted here: {here}");
        assert_eq!(lines(&a, &id), Vec::<String>::new());
    }
}

#[test]
fn what_another_device_takes_out_of_an_object_is_said_too_much_here_too() {
    let (a, b) = pair();
    let id = meeting(&a, "Point", &["On livre mardi.", "Qui prévient le client ?"]);
    let code = line(&a, &id, "Le code de la salle est 4512");
    sync(&a, &b);
    let reads = |act: &dyn Fn()| {
        act();
        takes_back(&b, &|| b.read(&a))
    };
    assert!(!reads(&|| ignore(line(&a, &id, "Rappeler Camille"))));
    assert!(!reads(&|| correct(&a, &id, 1, "On livre lundi.")));
    for decided in ["Livrer le module mardi", "Livrer le module mardi soir"] {
        assert!(!reads(&|| summarize(&a, &id, "# Point", &[decided], &[])));
    }
    assert!(reads(&|| ignore(a.delete_segment(sentence(&a, &id, 2)).unwrap())));
    assert!(reads(&|| a.delete_note(code).unwrap()));
    // Here and gone between two exchanges: nothing of it was ever written.
    assert!(!reads(&|| {
        let line = line(&a, &id, "Le code de la salle est 7788");
        capture(&a);
        a.delete_note(line).unwrap();
    }));
}

#[test]
fn what_a_file_says_counts_as_told() {
    // Locked before anyone was told, a text is given to nobody until the user unlocks it here.
    let untold = |said: bool| {
        let a = Device::first(1);
        let n = note(&a, "Budget", "Un");
        if said {
            batches(&a, 0, 100);
        }
        capture(&a);
        std::thread::sleep(Duration::from_millis(5));
        lock(&a, n, true);
        capture(&a);
        column(&a, "SELECT state ->> '$.f.body.p' IS NOT NULL FROM sync_objects WHERE kind='note'")
    };
    assert_eq!((untold(false), untold(true)), (vec!["1".to_string()], vec!["0".to_string()]));
}

#[test]
fn a_file_takes_a_number_greater_than_all_those_before() {
    let a = Device::first(1);
    let next = |now| a.space_next_file(7, now).unwrap();
    assert_eq!(next(1_798_000_000), 1_798_000_000);
    // In the same second, or with a clock that went back.
    assert_eq!(next(1_798_000_000), 1_798_000_001);
    assert_eq!(next(5), 1_798_000_002);
    assert_eq!(next(1_798_000_100), 1_798_000_100);
}

#[test]
fn files_this_database_did_not_write_say_that_it_is_an_older_copy() {
    let a = Device::first(1);
    note(&a, "Budget", "Un");
    capture(&a);
    let numbering = || a.space_state().unwrap().at.epoch;
    // Of the seconds that follow.
    let start = now();
    let of = |there: &[(u64, u32)]| there.iter().map(|(written, epoch)| (start + written, *epoch)).collect::<Vec<_>>();
    let met = |now: u64, there: &[(u64, u32)]| a.space_met_own_files(&of(there), start + now, None).unwrap();
    let lost = || a.space_lost_files().unwrap().into_iter().map(|written| written - start).collect::<Vec<_>>();
    let (first, one) = (numbering(), epoch_in_names(&numbering()).unwrap());
    for now in [100, 200] {
        a.space_next_file(one, start + now).unwrap();
    }
    // It wrote them, and removed one.
    assert_eq!(met(300, &[(200, one)]), OwnFiles::Known);
    assert_eq!((numbering(), mode(&a), lost()), (first.clone(), Mode::Steady, vec![]));

    // One of its numbering that it did not write, whatever it wrote since.
    assert_eq!(met(300, &[(200, one), (150, one)]), OwnFiles::Later);
    let (second, two) = (numbering(), epoch_in_names(&numbering()).unwrap());
    assert_ne!(second, first);
    assert_eq!((mode(&a), lost()), (Mode::Restored, vec![150]));
    // Once is enough, whenever the others of the former numbering come.
    assert_eq!(met(400, &[(200, one), (150, one), (170, one)]), OwnFiles::Known);
    a.space_next_file(two, start + 1_000).unwrap();
    assert_eq!(met(1_100, &[(1_000, two), (180, one)]), OwnFiles::Known);
    assert_eq!((numbering(), lost()), (second.clone(), vec![150, 170, 180]));
    a.space_found_files(&[150, 180].map(|written| start + written)).unwrap();
    assert_eq!((met(1_100, &[(150, one), (170, one)]), lost()), (OwnFiles::Known, vec![170]));

    // Of a numbering that came after the present one.
    assert_eq!(met(1_600, &[(1_000, two), (1_500, 77)]), OwnFiles::Later);
    assert_ne!(numbering(), second);

    // Written since the app started, and not by it: nothing is taken for known.
    let third = numbering();
    let met_since = |written| a.space_met_own_files(&of(&[(written, two)]), start + 2_000, Some(start + 1_900)).unwrap();
    assert_eq!((met_since(1_900), met_since(1_900)), (OwnFiles::Twice, OwnFiles::Twice));
    assert_eq!((numbering(), lost()), (third.clone(), vec![170, 1_500]));
    assert_eq!((met_since(1_599), numbering(), lost()), (OwnFiles::Known, third.clone(), vec![170, 1_500, 1_599]));
    // One of a former numbering, written since the present one started.
    assert_eq!((met_since(1_899), lost()), (OwnFiles::Later, vec![170, 1_500, 1_599, 1_899]));
    assert_ne!(numbering(), third);
}

/// The copy was made before this device had written anything there.
#[test]
fn files_of_its_numbering_say_so_too_when_it_knows_of_none() {
    let a = Device::first(1);
    let numbering = || a.space_state().unwrap().at.epoch;
    let first = numbering();
    assert_eq!(a.space_met_own_files(&[(150, epoch_in_names(&first).unwrap())], 2_000, None).unwrap(), OwnFiles::Later);
    assert_eq!(mode(&a), Mode::Restored);
    assert_ne!(numbering(), first);
}

/// Nothing was written under its numbering yet. What came before that one started, or as it did, is what it was until it was put
/// back.
#[test]
fn files_written_since_its_numbering_started_say_so_too() {
    let a = Device::first(1);
    let numbering = || a.space_state().unwrap().at.epoch;
    let met = |written| a.space_met_own_files(&[(written, 77)], now(), None).unwrap();
    // The first one, and the one that followed.
    for hours in [1, 2] {
        let present = numbering();
        let start: u64 = present.split_once('-').unwrap().1.parse().unwrap();
        for written in [start - hours * 3_600, start] {
            assert_eq!((met(written), numbering()), (OwnFiles::Known, present.clone()));
        }
        assert_eq!(met(now() + hours * 3_600), OwnFiles::Later);
        assert_ne!(numbering(), present);
    }
}

/// Its numbering was named before names said when it starts, or the clock went back since: the first file it wrote under it says so.
#[test]
fn files_written_since_the_first_of_its_numbering_say_so_too() {
    let name = "0a1b2c3d4e5f60718293a4b5c6d7e8f9";
    for name in [name.to_string(), format!("{name}-{}", now() + 3_600)] {
        let a = Device::first(1);
        run(&a, "UPDATE sync_state SET epoch=?1", &[&name]);
        let met = |written| a.space_met_own_files(&[(written, 77)], 2_000, None).unwrap();
        assert_eq!(met(900), OwnFiles::Known, "nothing tells");
        assert_eq!(a.space_next_file(epoch_in_names(&name).unwrap(), 1_000).unwrap(), 1_000);
        assert_eq!(met(999), OwnFiles::Known);
        assert_eq!((met(1_001), mode(&a)), (OwnFiles::Later, Mode::Restored));
    }
}

#[test]
fn files_that_are_not_there_any_more_say_that_it_may_be_an_older_copy() {
    let a = Device::first(1);
    let numbering = || a.space_state().unwrap().at.epoch;
    let first = numbering();
    let one = epoch_in_names(&first).unwrap();
    // None was there yet: nobody read anything.
    assert!(!a.space_lost_own_files().unwrap());
    a.space_next_file(one, 100).unwrap();
    assert!(!a.space_lost_own_files().unwrap());
    assert_eq!((numbering(), mode(&a)), (first.clone(), Mode::Steady));
    a.space_seen_files(&[100], 100, 0).unwrap();
    assert!(a.space_lost_own_files().unwrap());
    assert_eq!(mode(&a), Mode::Restored);
    assert_ne!(numbering(), first);
    // Once.
    assert!(!a.space_lost_own_files().unwrap());
}

#[test]
fn a_file_that_has_not_been_there_for_long_is_forgotten() {
    let a = Device::first(1);
    for now in [100, 200] {
        a.space_next_file(7, now).unwrap();
    }
    let known = || column(&a, "SELECT written FROM sync_space_own ORDER BY written");
    a.space_seen_files(&[100], 300, 150).unwrap();
    assert_eq!(known(), ["100", "200"], "one that never came is as old as its number");
    a.space_seen_files(&[100], 500, 350).unwrap();
    assert_eq!(known(), ["100"]);
    a.stop_device_sync().unwrap();
    assert!(known().is_empty());
}

#[test]
fn each_way_of_reading_a_device_has_its_own_place() {
    let (a, b) = pair();
    let at = |epoch: &str, next| Place { epoch: epoch.into(), next };
    let (direct, space) = (Source::Direct(b.id), Source::Space(b.id));
    let told = a.engine.read_so_far(direct).unwrap().unwrap();
    // What the device told is not looked for in its files.
    assert_eq!(a.engine.read_so_far(space).unwrap(), Some(told.clone()));
    a.engine.set_read(space, &at(&told.epoch, told.next + 5)).unwrap();
    assert_eq!(a.engine.read_so_far(space).unwrap(), Some(at(&told.epoch, told.next + 5)));
    // It would take that for more than it told.
    assert_eq!(a.engine.read_so_far(direct).unwrap(), Some(told.clone()));
    a.engine.set_read(direct, &at(&told.epoch, told.next + 7)).unwrap();
    assert_eq!(a.engine.read_so_far(space).unwrap(), Some(at(&told.epoch, told.next + 7)));
    // Of another numbering, the files are read by their own.
    a.engine.set_read(space, &at("former", 40)).unwrap();
    assert_eq!(a.engine.read_so_far(space).unwrap(), Some(at("former", 40)));

    // A device that is taken out, or comes back, is read anew.
    a.sync_remove_device(b.id).unwrap();
    assert_eq!((a.engine.read_so_far(space).unwrap(), a.engine.read_so_far(direct).unwrap()), (None, None));
    a.engine.set_read(space, &at("former", 40)).unwrap();
    a.stop_device_sync().unwrap();
    turn_on(&a, 1);
    assert_eq!(count(&a, "sync_space_read"), 0);
}

#[test]
fn a_device_that_joins_by_the_space_waits_for_the_files_of_its_host() {
    let db = Db::open_in_memory().unwrap();
    let host = device(1);
    db.start_device_sync(NewSync {
        group: GROUP,
        device: device(2),
        key: &format!("{:064x}", 2),
        name: "Portable",
        joining: true,
        host: Some(Described { id: host, key: &format!("{:064x}", 1), name: "Fixe", kind: "computer", addresses: "[]", port: None }),
        host_file: Some(1_798_000_000),
    })
    .unwrap();
    assert_eq!(db.space_host().unwrap(), Some((host, 1_798_000_000)));
    assert!(db.space_state().unwrap().is_joining);
    assert_eq!(db.sync_read_so_far(Source::Space(host)).unwrap(), None);
    db.sync_set_read(Source::Space(host), &Place { epoch: "e".into(), next: 3 }).unwrap();
    assert_eq!(db.space_host().unwrap(), Some((host, 1_798_000_000)));
}

#[test]
fn a_device_was_heard_of_when_it_wrote_not_when_it_was_read() {
    let (a, b) = pair();
    let last = |d: &Device| d.sync_devices().unwrap().into_iter().find(|row| row.id == b.id).map(|row| (row.via, row.last_at)).unwrap();
    let seconds = |text: Option<String>| khairan_protocol::parse_rfc3339(&text.unwrap()).unwrap().timestamp().as_second();
    a.space_heard(b.id, 1_798_000_000).unwrap();
    let (via, at) = last(&a);
    assert_eq!(via.as_deref(), Some("space"));
    let now = jiff::Timestamp::now().as_second();
    assert_eq!(seconds(at), now.min(1_798_000_000));
    // An older file says nothing of the last time, and a clock ahead of this one's is now.
    run(&a, "UPDATE sync_peers SET last_at='2026-05-04T09:12:00+02:00', via='wifi', error='x'", &[]);
    a.space_heard(b.id, 1_000).unwrap();
    assert_eq!(last(&a).0.as_deref(), Some("wifi"));
    // Nor is it by the files of a device that answers directly: it wrote them since the last time.
    let direct = u64::try_from(seconds(last(&a).1)).unwrap();
    for (later, via) in [(149, "wifi"), (151, "space")] {
        a.space_heard(b.id, direct + later).unwrap();
        assert_eq!(last(&a).0.as_deref(), Some(via), "{later} s later");
    }
    a.space_heard(b.id, 9_000_000_000).unwrap();
    assert!(seconds(last(&a).1) <= jiff::Timestamp::now().as_second());
    a.sync_remove_device(b.id).unwrap();
    a.space_heard(b.id, 9_000_000_000).unwrap();
    assert_eq!(last(&a), (None, None));
}

/// What the space has for them is of use, whether they are here or not yet.
#[test]
fn the_contents_that_notes_name_are_known_before_they_come() {
    let (a, b) = pair();
    let n = note(&a, "Plans", "Une ligne");
    let (_, sha256) = attach(&a, n, "plan.png", PNG);
    // Lost there: another device may have it.
    std::fs::remove_file(stored(&sha256)).unwrap();
    b.read(&a);
    assert_eq!(b.space_named().unwrap(), [Named { sha256: sha256.clone(), is_public: true, added_at: None }]);
    let on_a = || a.space_named().unwrap().remove(0);
    assert!(on_a().is_public && on_a().added_at.is_some());
    lock(&a, n, true);
    assert_eq!((on_a().sha256, on_a().is_public), (sha256, false));
}

#[test]
fn a_content_nothing_names_is_remembered_since_when() {
    let a = Device::first(1);
    let places = |all: &[&str]| all.iter().map(|p| p.to_string()).collect::<BTreeSet<String>>();
    let since = |all: &[&str], now: u64| a.space_unnamed(&places(all), now).unwrap();
    let (x, y) = ("files/ab/x.kdat".to_string(), "files/cd/y.kdat".to_string());
    assert_eq!(since(&[&x, &y], 100), [(x.clone(), 100), (y.clone(), 100)]);
    // One is named again: it starts anew if it is left.
    assert_eq!(since(&[&x], 200), [(x.clone(), 100)]);
    assert_eq!(since(&[&x, &y], 300), [(x.clone(), 100), (y, 300)]);
}
