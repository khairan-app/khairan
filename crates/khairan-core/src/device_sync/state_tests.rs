use super::super::memory::Dice;
use super::super::stamp::STEP;
use super::super::wire::FieldValue;
use super::*;
use serde_json::json;
use std::collections::HashMap;

fn device(n: u64) -> DeviceId {
    if n == 0 { DeviceId::BEFORE } else { DeviceId::parse(&format!("{n:08x}")).unwrap() }
}

/// The stamp of the change number `n` of all.
fn at(n: u64, dev: u64) -> Stamp {
    Stamp { clock: n * STEP, device: device(dev) }
}

fn value(s: Stamp, v: Value) -> FieldValue {
    FieldValue::new(s, v)
}

/// A text given at `s`, written from those of `known`.
fn text(s: Stamp, v: &str, known: &[Stamp]) -> FieldValue {
    FieldValue { b: Some(Seen::of(known.iter().copied())), ..value(s, json!(v)) }
}

/// A value given here at `s`.
fn give(state: &mut ObjectState, path: &str, v: Value, s: Stamp) {
    state.set_here(Kind::Note, [(path.to_string(), Digest::of(&v))], s, false);
}

/// The text lost at [`BODY`], given at `s`.
fn lost_body(side: Side, why: Why, s: Stamp) -> Vec<Lost> {
    vec![Lost { path: BODY.into(), side, why, s: Some(s) }]
}

fn object(d: Option<Tombstone>, f: impl IntoIterator<Item = (&'static str, FieldValue)>) -> Object {
    Object { k: Kind::Note, u: "u".into(), all: true, d, f: f.into_iter().map(|(p, v)| (p.to_string(), v)).collect() }
}

/// An object as three devices could have written it: one value per stamp, but for what was there
/// before.
fn any_object(dice: &mut Dice, buried: bool) -> Object {
    let mut f = Vec::new();
    for path in ["title", "place", "tags/x", TRASHED, BODY] {
        if dice.one_in(3) {
            continue;
        }
        let s = at(1 + dice.below(8), dice.below(4));
        let v = match (dice.below(4), s.device == DeviceId::BEFORE) {
            (0, false) => Value::Null,
            (n, true) => json!(format!("{path} {n}")),
            (_, false) => json!(format!("{path} {s}")),
        };
        let v = if path == BODY { json!(format!("text {s}")) } else { v };
        let b = (path == BODY).then(|| Seen::of((0..dice.below(3)).map(|_| at(1 + dice.below(8), dice.below(4)))));
        f.push((path, FieldValue { b, ..value(s, v) }));
    }
    let d =
        (buried && dice.one_in(2)).then(|| Tombstone { by: Seen::of([at(1 + dice.below(8), 1 + dice.below(3))]), seen: any_seen(dice) });
    object(d, f)
}

/// What someone could have seen of it.
fn any_seen(dice: &mut Dice) -> SeenValues {
    let mut seen = SeenValues::default();
    for path in ["title", "place", "tags/x", TRASHED, BODY] {
        if dice.one_in(6) {
            continue;
        }
        let mut stamp = || at(dice.below(9), dice.below(4));
        let value = if path == BODY { SeenValue::Text(Seen::of([stamp(), stamp(), stamp()])) } else { SeenValue::Value(stamp()) };
        seen.add(path, &value);
    }
    seen
}

/// What the state is made of, whatever is only this device's business.
fn shared(s: &ObjectState) -> ObjectState {
    ObjectState {
        d: s.d.clone(),
        f: s.f.iter().map(|(p, f)| (p.clone(), Field { b: f.b.clone(), ..Field::new(f.s, f.h.clone()) })).collect(),
        ..Default::default()
    }
}

fn absorbing(objects: &[&Object]) -> ObjectState {
    let mut s = ObjectState::default();
    for o in objects {
        s.absorb(o);
    }
    s
}

#[test]
fn merging_does_not_depend_on_the_order_nor_on_repeats() {
    let mut dice = Dice(7);
    for case in 0..3_000 {
        let [a, b, c] = std::array::from_fn(|_| any_object(&mut dice, false));
        let expected = shared(&absorbing(&[&a, &b, &c]));
        for order in [[&a, &c, &b], [&b, &a, &c], [&b, &c, &a], [&c, &a, &b], [&c, &b, &a]] {
            assert_eq!(shared(&absorbing(&order)), expected, "case {case}");
        }
        let mut again = absorbing(&[&a, &b, &c]);
        for o in [&c, &a, &b, &a] {
            let done = again.absorb(o);
            assert!(!done.changed && done.taken.is_empty(), "case {case}: {done:?}");
        }
        assert_eq!(shared(&again), expected, "case {case}");
    }
}

/// Devices that ask each other only for what they lack, deletions included, end the same.
#[test]
fn asking_for_what_is_announced_is_enough_to_end_the_same() {
    let mut dice = Dice(11);
    for case in 0..3_000 {
        let mut values: HashMap<Digest, Value> = HashMap::new();
        let mut states: Vec<ObjectState> = Vec::new();
        for _ in 0..3 {
            let mut s = ObjectState::default();
            for o in [any_object(&mut dice, true), any_object(&mut dice, true)] {
                values.extend(o.f.values().map(|f| (Digest::of(&f.v), f.v.clone())));
                s.absorb(&o);
            }
            states.push(s);
        }
        let settle = |s: &mut ObjectState| {
            if s.is_dead() {
                s.f.clear();
            }
        };
        states.iter_mut().for_each(settle);
        let mut quiet = 0;
        let mut rounds = 0;
        while quiet < 9 {
            let (from, to) = (rounds % 3, (rounds / 3) % 3);
            rounds += 1;
            assert!(rounds < 200, "case {case}: never quiet");
            let header = states[from].header(Kind::Note, "u", |_| true);
            let Some(want) = states[to].wants(&header) else {
                quiet += 1;
                continue;
            };
            quiet = 0;
            let f = want.p.iter().map(|p| {
                let f = &states[from].f[p];
                (p.clone(), FieldValue { b: f.b.clone(), ..value(f.s, values[&f.h].clone()) })
            });
            let answer = Object { k: Kind::Note, u: "u".into(), all: want.all, d: header.d.clone(), f: f.collect() };
            let done = states[to].absorb(&answer);
            assert!(done.changed, "case {case}: asked for nothing new");
            settle(&mut states[to]);
        }
        for s in &states[1..] {
            let marks = |s: &ObjectState| s.header(Kind::Note, "u", |_| true);
            assert_eq!(marks(s), marks(&states[0]), "case {case}");
        }
    }
}

#[test]
fn the_later_value_stays_and_equal_stamps_are_told_apart_by_the_value() {
    let mut s = absorbing(&[&object(None, [("title", value(at(5, 1), json!("Cygne")))])]);
    assert_eq!(s.absorb(&object(None, [("title", value(at(4, 2), json!("Hublot")))])), Absorbed::default());
    let done = s.absorb(&object(None, [("title", value(at(5, 2), json!("Hublot")))]));
    assert_eq!(done, Absorbed { taken: vec!["title".into()], changed: true, ..Default::default() });
    // The same value given again by another device: announced, but nothing to write.
    let done = s.absorb(&object(None, [("title", value(at(6, 1), json!("Hublot")))]));
    assert_eq!(done, Absorbed { changed: true, ..Default::default() });

    let place = |v: &str| object(None, [("place", value(at(3, 0), json!(v)))]);
    let (mut a, mut b) = (absorbing(&[&place("a")]), absorbing(&[&place("b")]));
    let (ha, hb) = (a.header(Kind::Note, "u", |_| true), b.header(Kind::Note, "u", |_| true));
    assert!(a.wants(&hb).is_some() ^ b.wants(&ha).is_some(), "one of them asks the other");
    a.absorb(&place("b"));
    b.absorb(&place("a"));
    assert_eq!(a, b);
}

#[test]
fn two_texts_neither_of_which_knew_the_other_are_a_conflict_once() {
    let mut mine = ObjectState::default();
    give(&mut mine, BODY, json!("written on 1"), at(10, 1));
    let theirs = object(None, [(BODY, text(at(12, 2), "written on 2", &[at(12, 2)]))]);
    let done = mine.absorb(&theirs);
    assert_eq!(done.lost, lost_body(Side::Mine, Why::Conflict, at(10, 1)));
    assert_eq!(done.taken, [BODY]);
    // Settled: neither the same text nor the one that did not stay makes it again.
    assert_eq!(mine.absorb(&theirs).lost, []);
    let earlier = object(None, [(BODY, value(at(10, 1), json!("written on 1")))]);
    assert_eq!(mine.absorb(&earlier).lost, []);
    // What is typed next here knows both.
    give(&mut mine, BODY, json!("both"), at(13, 1));
    let known = mine.f[BODY].b.clone().unwrap();
    assert!(known.covers(at(10, 1)) && known.covers(at(12, 2)) && known.covers(at(13, 1)));

    // Theirs loses: it is a conflict all the same, for a device whose file is all that is left.
    let late = object(None, [(BODY, value(at(11, 3), json!("written on 3")))]);
    assert_eq!(mine.absorb(&late).lost, lost_body(Side::Theirs, Why::Conflict, at(11, 3)));
}

#[test]
fn a_text_written_from_the_other_replaces_it() {
    let mut mine = ObjectState::default();
    give(&mut mine, BODY, json!("first"), at(10, 1));
    let next = text(at(12, 2), "first, then more", &[at(10, 1), at(12, 2)]);
    let done = mine.absorb(&object(None, [(BODY, next)]));
    assert_eq!((done.lost, done.taken), (vec![], vec![BODY.to_string()]));
    // Two texts of the same device follow each other.
    let later = text(at(15, 2), "rewritten", &[at(15, 2)]);
    assert_eq!(mine.absorb(&object(None, [(BODY, later)])).lost, []);
}

#[test]
fn two_texts_from_before_the_link_are_versions_of_one_note() {
    let text = |clock, v: &str| object(None, [(BODY, value(at(clock, 0), json!(v)))]);
    let mut mine = absorbing(&[&text(10, "copied, then edited here")]);
    assert_eq!(mine.absorb(&text(12, "edited there")).lost, lost_body(Side::Mine, Why::Before, at(10, 0)));
    assert_eq!(mine.absorb(&text(12, "edited there")).lost, []);
    let mut mine = absorbing(&[&text(10, "same second")]);
    assert_eq!(mine.absorb(&text(10, "same second, other text")).lost[0].why, Why::Before);

    // Typed here since the link, from the text of 10: that one is known, an earlier one is a
    // version, a later one a conflict.
    let mut mine = absorbing(&[&text(10, "copied")]);
    give(&mut mine, BODY, json!("typed since"), at(20, 1));
    assert_eq!(mine.clone().absorb(&text(10, "copied")).lost, []);
    assert_eq!(mine.clone().absorb(&text(5, "older copy")).lost, lost_body(Side::Theirs, Why::Before, at(5, 0)));
    assert_eq!(mine.clone().absorb(&text(15, "edited there before")).lost, lost_body(Side::Theirs, Why::Conflict, at(15, 0)));
}

/// The deletion of an object, as it is told.
fn grave(s: &ObjectState) -> Object {
    object(s.d.clone(), [])
}

#[test]
fn a_change_the_deletion_had_not_seen_brings_the_object_back() {
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(5, 1));
    give(&mut mine, BODY, json!("text"), at(6, 1));
    let kept = mine.clone();
    mine.bury(at(7, 1));
    assert!(mine.is_dead() && mine.f.is_empty());

    // The device that had seen nothing more loses it, and announces the deletion in turn.
    let mut other = kept.clone();
    let grave = grave(&mine);
    assert!(other.absorb(&grave).changed && other.is_dead());

    // One that had changed the title keeps it, and gives all of it back.
    let mut third = kept;
    give(&mut third, "title", json!("Cygne 2"), at(6, 3));
    assert!(third.absorb(&grave).changed && !third.is_dead());
    let want = mine.wants(&third.header(Kind::Note, "u", |_| true)).unwrap();
    assert_eq!(want.p, [BODY, "title"]);

    // What the deletion had seen, sent by a device that has not heard of it, changes nothing.
    let old = object(None, [("title", value(at(5, 1), json!("Cygne")))]);
    assert_eq!(mine.absorb(&old), Absorbed::default());
    assert!(mine.is_dead() && mine.f.is_empty());
}

#[test]
fn what_went_with_the_object_does_not_take_the_place_of_what_brings_it_back() {
    let (first, unseen, later) = (at(5, 1), at(6, 3), at(8, 1));
    let written = |s, v| object(None, [("title", value(first, json!("Cygne"))), (BODY, text(s, v, &[first, s]))]);
    let header = |s: &ObjectState| s.header(Kind::Note, "u", |_| true);
    // Whoever deleted it had written the later text, and had not seen the other.
    let deleted_one = absorbing(&[&written(later, "by who deleted it")]);
    let mut gone = deleted_one.clone();
    gone.bury(at(9, 1));

    let mut back = absorbing(&[&written(unseen, "never seen")]);
    back.absorb(&grave(&gone));
    assert!(!back.is_dead());
    // A device that has not heard of the deletion still has the other text.
    assert_eq!(back.wants(&header(&deleted_one)), None);
    let was = header(&back);
    let done = back.absorb(&written(later, "by who deleted it"));
    assert_eq!((done.changed, done.taken), (false, vec![]));
    assert!(done.lost.iter().all(|lost| back.went(BODY, lost.s)), "{:?}", done.lost);
    assert_eq!(header(&back), was);

    // It takes the one that brings the object back, though it is earlier.
    let mut other = deleted_one;
    let want = other.wants(&header(&back)).unwrap();
    assert_eq!((want.all, want.p), (false, vec![BODY.to_string()]));
    let done = other.absorb(&object(back.d.clone(), [(BODY, text(unseen, "never seen", &[first, unseen]))]));
    assert_eq!((done.taken, done.lost), (vec![BODY.to_string()], lost_body(Side::Mine, Why::Conflict, later)));
    assert!(other.went(BODY, Some(later)) && !other.went(BODY, Some(unseen)) && !other.went(BODY, None));
    assert_eq!((other.is_dead(), header(&other)), (false, was));

    // So does one where the other text waits for the end of a meeting.
    let mut busy = ObjectState::default();
    busy.put_off(&written(later, "by who deleted it"), false);
    assert!(busy.wants(&header(&back)).unwrap().p.contains(&BODY.to_string()));
}

#[test]
fn who_threw_an_object_away_does_not_miss_it() {
    let mut kept = ObjectState::default();
    give(&mut kept, "created", json!("2026-03-01"), at(5, 1));
    give(&mut kept, "title", json!("Cygne"), at(5, 1));
    let mut gone = kept.clone();
    gone.bury(at(7, 1));
    let mut thrown = kept;
    give(&mut thrown, TRASHED, json!("2026-03-12"), at(8, 2));
    let all = |trashed: FieldValue| {
        object(None, [("created", value(at(5, 1), json!("2026-03-01"))), ("title", value(at(5, 1), json!("Cygne"))), (TRASHED, trashed)])
    };

    // Whichever hears of the other first.
    let header = thrown.header(Kind::Note, "u", |_| true);
    let mut here = gone.clone();
    assert!(here.wants(&header).unwrap().all, "a header does not say which way it went");
    assert!(here.absorb(&all(value(at(8, 2), json!("2026-03-12")))).changed);
    assert!(here.is_dead() && here.f.is_empty());
    assert_eq!(here.wants(&header), None);
    assert!(thrown.absorb(&grave(&gone)).changed && thrown.is_dead());
    assert_eq!(thrown.d, here.d);

    // Taken out of the trash without knowing: it comes back.
    let mut back = gone.clone();
    back.absorb(&all(value(at(9, 2), Value::Null)));
    assert!(!back.is_dead());
    // Then it goes there as anything else does.
    give(&mut back, TRASHED, json!("2026-03-14"), at(10, 1));
    back.absorb(&grave(&gone));
    assert!(!back.is_dead());
}

#[test]
fn a_value_deleted_here_on_purpose_is_neither_asked_for_nor_announced() {
    let mut mine = ObjectState::default();
    give(&mut mine, "transcript", json!(["…"]), at(5, 1));
    mine.f.get_mut("transcript").unwrap().x = true;
    let mut other = ObjectState::default();
    give(&mut other, "transcript", json!(["… again"]), at(9, 2));
    assert_eq!(mine.wants(&other.header(Kind::Note, "u", |_| true)), None);
    assert!(mine.header(Kind::Note, "u", |_| true).f.is_empty());
    // Given unasked, it is not written either.
    let done = mine.absorb(&object(None, [("transcript", value(at(9, 2), json!(["… again"])))]));
    assert!(done.taken.is_empty() && mine.f["transcript"].x);
}

#[test]
fn a_state_is_read_back_as_it_was_written() {
    let mut s = ObjectState::default();
    give(&mut s, "title", json!("Cygne"), at(5, 1));
    give(&mut s, BODY, json!("text"), at(6, 1));
    let title = s.f.get_mut("title").unwrap();
    title.l = Some(Digest::none());
    title.v = Some(json!("Cygne"));
    s.d = Some(Tombstone { by: Seen::of([at(3, 1)]), seen: [("title".to_string(), SeenValue::Value(at(2, 1)))].into_iter().collect() });
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<ObjectState>(&text).unwrap(), s);
    assert!(!text.contains("null") && !text.contains("\"x\""), "{text}");
}

#[test]
fn a_lost_text_is_told_apart_by_its_path_and_a_blank_one_is_no_loss() {
    let line = |s: Stamp, v: Value| Object {
        k: Kind::Meeting,
        u: "m".into(),
        all: true,
        d: None,
        f: [("lines/a".to_string(), value(s, v))].into(),
    };
    let mut mine = ObjectState::default();
    mine.set_here(Kind::Meeting, [("lines/a".to_string(), Digest::of(&json!("call back")))], at(5, 1), false);
    let done = mine.absorb(&line(at(6, 2), json!("call back on Monday")));
    assert_eq!(done.lost, [Lost { path: "lines/a".into(), side: Side::Mine, why: Why::Conflict, s: Some(at(5, 1)) }]);
    // A line removed there while it was never touched here leaves nothing to keep, and neither does
    // the removal of a line rewritten since.
    let mut mine = ObjectState::default();
    mine.set_here(Kind::Meeting, [("lines/a".to_string(), Digest::none())], at(5, 1), false);
    assert_eq!(mine.absorb(&line(at(6, 2), json!("call back"))).lost, []);
    // In a note, only the body is a text.
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(5, 1));
    assert_eq!(mine.absorb(&object(None, [("title", value(at(6, 2), json!("Hublot")))])).lost, []);
}

#[test]
fn what_is_given_under_a_lock_is_not_announced_until_it_is_unlocked_here() {
    let mut mine = ObjectState::default();
    give(&mut mine, BODY, json!("public"), at(5, 1));
    mine.set_here(Kind::Note, [(SECRET.to_string(), Digest::of(&json!(true)))], at(6, 1), true);
    mine.set_here(
        Kind::Note,
        [(BODY.to_string(), Digest::of(&json!("private"))), ("tags/x".into(), Digest::of(&json!("x")))],
        at(7, 1),
        true,
    );
    assert!(mine.has_private());
    let all = |s: &ObjectState| s.header(Kind::Note, "u", |_| true).f.into_keys().collect::<Vec<_>>();
    assert_eq!(all(&mine), [SECRET]);
    assert!(!mine.opened(true) && mine.has_private());
    assert!(mine.opened(false) && !mine.opened(false) && !mine.has_private());
    assert_eq!(all(&mine), [BODY, SECRET, "tags/x"]);

    // A later value from elsewhere is not a private one.
    mine.set_here(Kind::Note, [(BODY.to_string(), Digest::of(&json!("private again")))], at(8, 1), true);
    mine.absorb(&object(None, [(BODY, value(at(9, 2), json!("public there")))]));
    assert!(!mine.has_private());
    // Nor one that is said elsewhere too, whoever gave it last.
    for (s, theirs, is_private) in [(at(11, 2), "typed here", false), (at(9, 2), "typed here", false), (at(9, 2), "public there", true)] {
        let mut mine = mine.clone();
        mine.set_here(Kind::Note, [(BODY.to_string(), Digest::of(&json!("typed here")))], at(10, 1), true);
        mine.absorb(&object(None, [(BODY, value(s, json!(theirs)))]));
        assert_eq!(mine.has_private(), is_private, "{s} {theirs}");
    }
}

/// Here, a text typed under a lock, then the lock told; there, the same note before the text.
fn typed_under_a_lock() -> (ObjectState, ObjectState) {
    let mut here = ObjectState::default();
    give(&mut here, "title", json!("Cygne"), at(4, 1));
    give(&mut here, BODY, json!("public"), at(5, 1));
    let mut there = here.clone();
    here.set_here(Kind::Note, [(BODY.to_string(), Digest::of(&json!("private")))], at(10, 2), true);
    here.set_here(Kind::Note, [(SECRET.to_string(), Digest::of(&json!(true)))], at(11, 2), true);
    there.absorb(&object(None, [(SECRET, value(at(11, 2), json!(true)))]));
    (here, there)
}

#[test]
fn what_a_device_told_does_not_stand_for_what_it_held_back() {
    // Deleted there: the lock that was told is later than the text that was not.
    let (mut here, mut there) = typed_under_a_lock();
    there.bury(at(12, 1));
    assert!(here.absorb(&grave(&there)).changed && !here.is_dead());
    // Told once it is unlocked here, it brings the note back there.
    assert!(here.opened(false));
    let want = there.wants(&here.header(Kind::Note, "u", |_| true)).unwrap();
    assert_eq!(want.p, [BODY, SECRET, "title"]);

    // Thrown away there: it stays out of the trash here only, until it is unlocked.
    let (mut here, mut there) = typed_under_a_lock();
    give(&mut there, TRASHED, json!("2026-01-05T10:00:00Z"), at(12, 1));
    let trashed = FieldValue { o: there.f[TRASHED].o.clone(), ..value(at(12, 1), json!("2026-01-05T10:00:00Z")) };
    here.absorb(&object(None, [(TRASHED, trashed)]));
    assert!(here.is_missed_here(Kind::Note) && !here.is_missed(Kind::Note));
    assert!(here.opened(false) && here.is_missed(Kind::Note));
}

#[test]
fn a_deletion_counts_the_values_it_had_seen_one_by_one() {
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(5, 1));
    give(&mut mine, BODY, json!("text"), at(6, 1));
    let mut gone = mine.clone();
    gone.bury(at(9, 2));
    // An earlier text it was not written from, and a tag it had not heard of, are changes; an earlier
    // title is none.
    let dead_with = |path: &'static str, v: FieldValue| {
        let mut s = mine.clone();
        s.f.remove(path);
        s.absorb(&object(gone.d.clone(), [(path, v)]));
        s.is_dead()
    };
    assert!(dead_with("title", value(at(3, 3), json!("Hublot"))));
    assert!(!dead_with(BODY, text(at(3, 3), "written there", &[at(3, 3)])));
    assert!(!dead_with("tags/x", value(at(3, 3), json!("x"))));
    // What is kept apart here is nobody else's business.
    mine.absorb(&grave(&gone));
    give(&mut mine, "files/a", json!({"name": "a"}), at(8, 1));
    assert!(!mine.is_dead());
    mine.f.get_mut("files/a").unwrap().x = true;
    assert!(mine.is_dead());
}

#[test]
fn what_was_not_seen_when_thrown_away_takes_the_note_out_of_the_trash() {
    let mut mine = ObjectState::default();
    mine.set_here(
        Kind::Note,
        [(TRASHED.to_string(), Digest::of(&json!("2026-01-05T10:00:00Z"))), (BODY.to_string(), Digest::of(&json!("text")))],
        at(5, 1),
        false,
    );
    assert!(!mine.is_missed(Kind::Note), "thrown away with the text just typed");
    // A tag or a place is not missed, a text is, whatever its stamp.
    mine.absorb(&object(None, [("tags/x", value(at(9, 2), json!("x")))]));
    assert!(!mine.is_missed(Kind::Note));
    let mut other = mine.clone();
    other.absorb(&object(None, [("title", value(at(4, 2), json!("Cygne")))]));
    assert!(other.is_missed(Kind::Note));
    give(&mut other, TRASHED, Value::Null, at(10, 1));
    assert!(!other.is_missed(Kind::Note));
    // Thrown away again with it.
    give(&mut other, TRASHED, json!("2026-01-06T10:00:00Z"), at(11, 1));
    assert!(!other.is_missed(Kind::Note));
}

/// What the user ticked, what a check found, what replaced a decision and where either comes from say nothing the user would
/// look for: only what was said, typed or written does.
#[test]
fn what_is_ticked_or_checked_meanwhile_does_not_take_a_meeting_out_of_the_trash() {
    let mut thrown = ObjectState::default();
    let said = [(SUMMARY, json!("# Point")), ("actions/a", json!({"text": "Relire"})), ("decisions/a", json!({"text": "Livrer mardi"}))];
    now_holds(&mut thrown, &[said.as_slice(), &[(TRASHED, json!("2026-01-05T10:00:00Z"))]].concat(), at(5, 1));
    let of_an_item = ["actions/a/status", "actions/a/check", "actions/a/from", "decisions/a/replaced", "decisions/a/from"];
    for path in of_an_item.into_iter().chain([SUMMARY, "actions/a", "decisions/a", "actions/b", "lines/a", "tags/a"]) {
        let mut there = thrown.clone();
        there.absorb(&Object { k: Kind::Meeting, ..object(None, [(path, value(at(9, 2), json!("meanwhile")))]) });
        assert!(there.f.contains_key(path));
        assert_eq!(there.is_missed(Kind::Meeting), !of_an_item.contains(&path) && path != "tags/a", "{path}");
    }
}

/// Thrown away with the folder or the project it was in, by a user who had not heard that it was put elsewhere.
#[test]
fn what_was_put_elsewhere_does_not_go_to_the_trash_with_what_it_was_in() {
    let trashed = json!("2026-01-05T10:00:00Z");
    for (k, place, body, since) in [(Kind::Note, PLACE, BODY, CREATED), (Kind::Meeting, PROJECT, TRANSCRIPT, WHEN)] {
        let put_elsewhere = |n| Object { k, ..object(None, [(place, value(at(n, 2), json!({"in": n})))]) };
        let mut kept = ObjectState::default();
        let values = [(place, json!({"in": 5})), (body, json!("text")), (since, json!("2026-01-01T10:00:00Z"))];
        kept.set_here(k, values.clone().map(|(p, v)| (p.to_string(), Digest::of(&v))), at(5, 1), false);
        for fell_out in [true, false] {
            let mut thrown = kept.clone();
            let now = Reading { fell_out, ..reading(&[values[1].clone(), values[2].clone(), (TRASHED, trashed.clone())]) };
            let instead = |path: &str, was: Option<Stamp>| was.filter(|_| path == place).map_or(at(8, 1), Stamp::follow);
            assert!(thrown.notice(k, &now, instead) && !thrown.is_missed(k));
            let mut there = thrown.clone();
            there.absorb(&put_elsewhere(6));
            assert_eq!(there.is_missed(k), fell_out, "{k:?}");
            // Deleted for good somewhere, it comes back: in the trash, as it was.
            let mut gone = thrown.clone();
            gone.bury(at(9, 3));
            thrown.absorb(&Object { k, ..grave(&gone) });
            assert!(thrown.is_dead());
            thrown.give_again(k, |_| at(10, 1));
            assert!(!thrown.is_dead() && !thrown.is_missed(k));
            thrown.absorb(&put_elsewhere(11));
            assert_eq!(thrown.is_missed(k), fell_out, "{k:?}");
        }
    }
}

#[test]
fn an_object_given_again_survives_its_deletion() {
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(5, 1));
    give(&mut mine, BODY, json!("text"), at(5, 1));
    let mut gone = mine.clone();
    gone.bury(at(6, 2));
    mine.absorb(&grave(&gone));
    assert!(mine.is_dead());
    mine.give_again(Kind::Note, |over| Stamp { clock: over + STEP, ..at(0, 1) });
    assert!(!mine.is_dead());
    let want = gone.wants(&mine.header(Kind::Note, "u", |_| true)).unwrap();
    assert_eq!(want.p, [BODY, "title"]);
}

/// What brings it back is said just after what whoever deleted it had seen of that, the rest is as old as it was: what
/// neither device had heard of stays the later.
#[test]
fn an_object_given_again_is_no_more_recent_than_it_was() {
    let just_after = |over: u64| Stamp { clock: over + STEP, ..at(0, 1) };
    let mut there = ObjectState::default();
    for (path, v) in [(CREATED, json!("2026-01-01T10:00:00Z")), ("title", json!("Cygne")), (SECRET, Value::Null)] {
        give(&mut there, path, v, at(5, 1));
    }
    let deleted = |there: &ObjectState, by: Stamp| {
        let mut gone = there.clone();
        // Whoever deletes it had given it another title, that nobody else has.
        give(&mut gone, "title", json!("Hublot"), at(8, 2));
        gone.bury(by);
        let mut mine = there.clone();
        mine.absorb(&grave(&gone));
        assert!(mine.is_dead());
        (mine, gone)
    };
    let (mut mine, mut gone) = deleted(&there, at(9, 2));
    mine.give_again(Kind::Note, just_after);
    let marks = |s: &ObjectState| s.header(Kind::Note, "u", |_| true).f.into_iter().map(|(path, m)| (path, m.s)).collect::<Vec<_>>();
    let expected = [(CREATED, at(6, 1)), (SECRET, at(5, 1)), ("title", at(5, 1))].map(|(path, s)| (path.to_string(), s));
    assert_eq!(marks(&mine), expected);
    assert!(!mine.is_dead() && gone.wants(&mine.header(Kind::Note, "u", |_| true)).unwrap().all);
    let whole = [(CREATED, at(6, 1), json!("2026-01-01T10:00:00Z")), ("title", at(5, 1), json!("Cygne")), (SECRET, at(5, 1), Value::Null)];
    gone.absorb(&Object { all: true, ..object(None, whole.map(|(path, s, v)| (path, value(s, v)))) });
    assert_eq!(marks(&gone), expected);
    // A third device made something else of it.
    give(&mut there, "title", json!("Corrigé"), at(6, 3));
    give(&mut there, SECRET, json!(true), at(6, 3));
    let theirs = there.header(Kind::Note, "u", |_| true);
    assert_eq!(mine.wants(&theirs).unwrap().p, [SECRET, "title"]);

    // One this device had deleted too, before it came back, is given again after that.
    let (mut mine, _) = deleted(&mine, at(12, 1));
    mine.give_again(Kind::Note, just_after);
    assert!(!mine.is_dead());
    assert_eq!(mine.f[CREATED].s, at(13, 1));

    // Of a confidential one, only the lock is said.
    let mut locked = ObjectState::default();
    locked.set_here(
        Kind::Note,
        [(CREATED, json!("x")), (SECRET, json!(true))].map(|(p, v)| (p.to_string(), Digest::of(&v))),
        at(5, 1),
        true,
    );
    let (mut mine, _) = deleted(&locked, at(9, 2));
    mine.give_again(Kind::Note, just_after);
    assert_eq!((mine.f[SECRET].s, mine.f[CREATED].s, mine.f[CREATED].p), (at(6, 1), at(5, 1), true));
    assert!(!mine.is_dead());
}

/// Neither what is kept apart here, nor what was drawn from the rest or typed under a lock, says that it is back.
#[test]
fn an_object_comes_back_for_a_value_that_is_told_and_that_somebody_gave() {
    let mut mine = ObjectState::default();
    give_meeting(&mut mine, &[(CHAPTERS, json!([1])), ("title", json!("Point")), (WHEN, json!("2026-01-05T10:00:00Z"))], at(5, 1), false);
    give_meeting(&mut mine, &[(CONTEXT, json!("Relire"))], at(5, 1), true);
    mine.f.get_mut(WHEN).unwrap().x = true;
    let mut gone = mine.clone();
    gone.bury(at(9, 2));
    mine.absorb(&Object { k: Kind::Meeting, ..grave(&gone) });
    assert!(mine.is_dead());
    mine.give_again(Kind::Meeting, |over| Stamp { clock: over + STEP, ..at(0, 1) });
    let given = mine.f.iter().filter(|(_, f)| f.s != at(5, 1)).map(|(path, f)| (path.as_str(), f.s)).collect::<Vec<_>>();
    assert_eq!((given, mine.is_dead()), (vec![("title", at(6, 1))], false));
}

/// Just after what was known of that value, here and by whoever deleted the object, not after all it knew: what was changed
/// meanwhile elsewhere is later.
#[test]
fn what_brings_an_object_back_undoes_nothing_done_since() {
    let given = |mine: (u64, u64), d: Tombstone| {
        let mut state = ObjectState::default();
        give(&mut state, SECRET, json!(true), at(mine.0, mine.1));
        give(&mut state, "title", json!("Point"), at(3, 1));
        state.absorb(&object(Some(d), []));
        assert!(state.is_dead());
        state.give_again(Kind::Note, |over| Stamp { clock: over + STEP, ..at(0, 1) });
        assert!(!state.is_dead());
        state.f[SECRET].s
    };
    let mut seen = SeenValues::default();
    seen.add(SECRET, &SeenValue::Value(at(20, 2)));
    seen.add("title", &SeenValue::Value(at(40, 2)));
    let d = Tombstone { by: Seen::of([at(50, 2)]), seen };
    assert_eq!(given((10, 1), d.clone()), at(21, 1));
    // One it had given itself, that its deletion does not name.
    let title_alone = SeenValues::from_iter([("title".to_string(), SeenValue::Value(at(40, 2)))]);
    assert_eq!(given((30, 2), Tombstone { seen: title_alone, ..d }), at(31, 1));
}

/// Words of something withdrawn may be in what the agent wrote from it, and in what replaced a decision. Once such a value is
/// over for nothing else, whoever has files that say it is to write them again.
#[test]
fn what_quotes_something_withdrawn_is_said_too_much_once_it_is_over() {
    let took_back = |k: Kind, path: &'static str, was: Value, now: Value, s: Stamp| {
        let values = [("actions/a", json!({"text": "Relire"})), ("decisions/d", json!({"text": "Livrer mardi"})), (path, was)];
        let mut mine = absorbing(&[&Object { k, ..object(None, values.map(|(path, v)| (path, value(at(5, 2), v)))) }]);
        mine.absorb(&Object { k, ..object(None, [(path, value(s, now))]) }).took_back
    };
    let [words, over] = [json!("words"), Value::Null];
    let quotes =
        [(Kind::Project, STATUS), (Kind::Meeting, SUMMARY), (Kind::Meeting, "actions/a/check"), (Kind::Meeting, "decisions/d/replaced")];
    for (k, path) in quotes {
        assert!(took_back(k, path, words.clone(), over.clone(), at(8, 2).follow()), "{path}");
        assert!(!took_back(k, path, over.clone(), words.clone(), at(8, 2).follow()), "{path}: nothing was said");
        assert!(!took_back(k, path, words.clone(), json!("other words"), at(8, 2)), "{path}: replaced");
        assert!(!took_back(k, path, words.clone(), words.clone(), at(8, 2).follow()), "{path}: it is not over");
    }
    for (k, path) in [(Kind::Note, PLACE), (Kind::Meeting, PROJECT), (Kind::Meeting, "actions/a"), (Kind::Meeting, "actions/a/status")] {
        assert!(!took_back(k, path, words.clone(), over.clone(), at(8, 2).follow()), "{path}");
    }
}

/// The transcript may have lost the sentence before: nothing but its correction changes then.
#[test]
fn the_correction_of_a_sentence_that_goes_is_said_too_much() {
    let [typed, again] = ["On livre lundi.", "On livre jeudi."].map(|text| Fix::Text(text.into()).to_value());
    let [hidden, deleted] = [Fix::Gone, Fix::Cut].map(|fix| fix.to_value());
    for (was, now, is_too_much) in [
        (&typed, &hidden, true),
        (&typed, &deleted, true),
        // Said otherwise, or as it was heard.
        (&typed, &again, false),
        (&typed, &Value::Null, false),
        // Nothing of it was said, or no more.
        (&Value::Null, &deleted, false),
        (&hidden, &deleted, false),
        (&deleted, &typed, false),
    ] {
        let fixed = |s: Stamp, v: &Value| meeting_object([("fixes/a", value(s, v.clone()))]);
        let took_back = absorbing(&[&fixed(at(5, 2), was)]).absorb(&fixed(at(8, 2), now)).took_back;
        assert_eq!(took_back, is_too_much, "{was} {now}");
    }
}

/// What the tables hold: the note's values, by path.
fn reading(values: &[(&str, Value)]) -> Reading {
    let digests = values.iter().map(|(p, v)| ((*p).to_string(), Digest::of(v)));
    let typed = values.iter().filter_map(|(p, v)| Some(((*p).to_string(), typed(p, v)?)));
    Reading { values: digests.collect(), typed: typed.collect(), ..Default::default() }
}

#[test]
fn what_the_tables_hold_is_a_change_when_it_is_neither_the_value_nor_what_stands_for_it() {
    let mut mine = ObjectState::default();
    let first = reading(&[("title", json!("Cygne")), (BODY, json!("text"))]);
    assert!(mine.notice(Kind::Note, &first, |_, _| at(5, 1)));
    assert!(!mine.notice(Kind::Note, &first, |_, _| at(6, 1)));
    assert_eq!(mine.f["title"].s, at(5, 1));
    // A title taken away, a tag given.
    assert!(mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("tags/x", json!("x"))]), |_, _| at(7, 1)));
    assert!(mine.f["title"].h.is_none());
    assert_eq!([mine.f["title"].s, mine.f["tags/x"].s, mine.f[BODY].s], [at(7, 1), at(7, 1), at(5, 1)]);

    // Received, and shown some other way: reading that is no change, until it is changed.
    mine.absorb(&object(None, [("title", value(at(8, 2), json!("Hublot")))]));
    let shown = reading(&[("title", json!("Hublot (2)")), (BODY, json!("text")), ("tags/x", json!("x"))]);
    assert!(!mine.settle(Kind::Note, &shown, |path| (path == "title").then(|| json!("Hublot"))));
    assert!(mine.is_pending() && !mine.notice(Kind::Note, &shown, |_, _| at(9, 1)));
    assert_eq!((&mine.f["title"].h, &mine.f["title"].v), (&Digest::of(&json!("Hublot")), &Some(json!("Hublot"))));
    let free = reading(&[("title", json!("Hublot")), (BODY, json!("text")), ("tags/x", json!("x"))]);
    assert!(!mine.notice(Kind::Note, &free, |_, _| at(9, 1)) && !mine.is_pending());
    assert!(
        mine.notice(Kind::Note, &reading(&[("title", json!("Brindille")), (BODY, json!("text")), ("tags/x", json!("x"))]), |_, _| at(
            10, 1
        ))
    );
    assert_eq!((mine.f["title"].s, mine.is_pending()), (at(10, 1), false));

    // The write changed something nobody asked for: a change of this device's.
    assert!(mine.settle(Kind::Note, &reading(&[("title", json!("Brindille")), (BODY, json!("text")), (SECRET, json!(true))]), |_| None));
}

/// What this device cannot show yet is tried again, but not what is said of an action that is not there any more.
#[test]
fn what_is_said_of_an_action_that_goes_waits_for_nothing() {
    const PATH: &str = "actions/a/check";
    let check = || json!({"status": "a later version's word"});
    let told = meeting_object([("actions/a", json!("x")), (PATH, check())].map(|(path, v)| (path, value(at(5, 2), v))));
    let gone = meeting_object([("actions/a", value(at(6, 2), Value::Null))]);
    let removed = meeting_object([("actions/a", value(at(6, 2), Value::Null)), ("removed/a", value(at(6, 2), json!("x")))]);
    for (known, tables, waits) in [
        (vec![&told], vec!["actions/a"], true),
        (vec![&told, &removed], vec!["removed/a"], true),
        // The meeting itself is not there yet: its actions wait too.
        (vec![&told], vec![], true),
        (vec![&told, &gone], vec![], false),
    ] {
        let mut mine = absorbing(&known);
        let tables: Vec<_> = tables.into_iter().map(|path| (path, json!("x"))).collect();
        mine.settle(Kind::Meeting, &reading(&tables), |path| (path == PATH).then(check));
        let f = &mine.f[PATH];
        assert_eq!((mine.is_pending(), f.x, f.v.is_some()), (waits, !waits, waits), "{known:?} {tables:?}");
    }
}

/// What something else took of a value is no change of its user's: what is left is as old as it was, on every device. Of a
/// confidential object, there is nothing new to tell.
#[test]
fn what_is_left_of_a_value_only_follows_from_it() {
    let [whole, left, title] = ["Le résumé, et ce que dit la note", "Le résumé", "Point"].map(|text| json!(text));
    let now = |locked: bool| {
        let read = reading(&[(SUMMARY, left.clone()), ("title", title.clone())]);
        Reading { whole: [(SUMMARY.to_string(), Digest::of(&whole))].into(), locked, ..read }
    };
    let mut before = ObjectState::default();
    give_meeting(&mut before, &[(SUMMARY, whole.clone()), ("title", title.clone())], at(5, 1), false);
    for locked in [false, true] {
        let mut mine = before.clone();
        assert_eq!([mine.follow(Kind::Meeting, &now(locked)), mine.follow(Kind::Meeting, &now(locked))], [!locked, false]);
        assert_eq!((mine.f[SUMMARY].s, &mine.f[SUMMARY].h), (at(5, 1).follow(), &Digest::of(&left)));
        assert_eq!(mine.f["title"], before.f["title"]);
    }
    // One written since, that had nothing of it.
    let mut since = before.clone();
    give_meeting(&mut since, &[(SUMMARY, left.clone())], at(6, 1), false);
    assert!(!since.follow(Kind::Meeting, &now(false)));
    assert_eq!(since.f[SUMMARY].s, at(6, 1));
}

#[test]
fn what_may_not_leave_is_never_told_and_its_absence_is_no_deletion() {
    let mut mine = ObjectState::default();
    let apart = |paths: &[&str]| Reading { apart: paths.iter().map(|p| (*p).to_string()).collect(), ..reading(&[(BODY, json!("text"))]) };
    mine.notice(Kind::Note, &apart(&["files/a"]), |_, _| at(5, 1));
    assert!(!mine.f.contains_key("files/a"));
    // Told once, then withheld: kept apart, not taken away from the others.
    mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("files/a", json!({"name": "a"}))]), |_, _| at(6, 1));
    assert!(!mine.notice(Kind::Note, &apart(&["files/a"]), |_, _| at(7, 1)));
    assert!(mine.f["files/a"].x && !mine.f["files/a"].h.is_none());
    assert!(!mine.header(Kind::Note, "u", |_| true).f.contains_key("files/a"));
    assert!(mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("files/a", json!({"name": "a"}))]), |_, _| at(8, 1)));
    assert_eq!((mine.f["files/a"].x, mine.f["files/a"].s), (false, at(6, 1)));
}

#[test]
fn what_a_lock_held_back_is_told_again_once_it_is_off() {
    let mut mine = ObjectState::default();
    let open = reading(&[("name", json!("Ateliers"))]);
    let locked = Reading { locked: true, ..open.clone() };
    assert!(mine.notice(Kind::Folder, &open, |_, _| at(5, 1)));
    // Nothing of it changed: another device that read this one meanwhile was told nothing of it.
    assert!(!mine.notice(Kind::Folder, &locked, |_, _| at(6, 1)));
    assert!(!mine.notice(Kind::Folder, &locked, |_, _| at(7, 1)));
    assert!(mine.notice(Kind::Folder, &open, |_, _| at(8, 1)));
    assert!(!mine.notice(Kind::Folder, &open, |_, _| at(9, 1)));
    assert_eq!(mine.f["name"].s, at(5, 1));
}

#[test]
fn a_value_held_is_the_groups_while_the_tables_keep_theirs() {
    let mut mine = ObjectState::default();
    mine.hold("keep_days", at(5, 0), &json!(30), Digest::of(&json!(7)));
    assert_eq!((&mine.f["keep_days"].h, &mine.f["keep_days"].l), (&Digest::of(&json!(30)), &Some(Digest::of(&json!(7)))));
    assert!(!mine.notice(Kind::Project, &reading(&[("keep_days", json!(7))]), |_, _| at(6, 1)));
    // The same on both sides: nothing to hold.
    mine.hold("keep_days", at(5, 0), &json!(7), Digest::of(&json!(7)));
    assert!(!mine.is_pending());
    mine.hold("keep_days", at(5, 0), &Value::Null, Digest::of(&json!(7)));
    assert!(mine.f["keep_days"].h.is_none() && mine.is_pending() && mine.f["keep_days"].v.is_none());
}

#[test]
fn the_values_of_a_meeting_are_known_and_those_of_a_later_version_are_not() {
    for path in [
        "title",
        "when",
        "people",
        "origin",
        "import",
        TRANSCRIPT,
        SUMMARY,
        CHAPTERS,
        SECRET,
        TRASHED,
        "tags/à relire",
        "speakers/Eux-1",
        "speakers/Salle A/B",
        "docs/u",
        "lines/u",
        "fixes/12",
        "actions/u",
        "actions/u/status",
        "actions/u/from",
        "actions/u/check",
        "removed/u",
        "decisions/u",
        "decisions/u/from",
        "extracts/u",
    ] {
        assert!(Kind::Meeting.knows(path), "{path}");
    }
    for path in [
        "",
        "calendar",
        "lines/",
        "lines/u/later",
        "actions/u/later",
        "actions/u/from/1",
        "actions//status",
        "decisions/u/status",
        "audio/u",
    ] {
        assert!(!Kind::Meeting.knows(path), "{path}");
    }
    let texts = ["context", TRANSCRIPT, "lines/u", "title", SUMMARY, "fixes/1", "actions/u"].map(|path| Kind::Meeting.is_text(path));
    assert_eq!(texts, [true, true, true, false, false, false, false]);
}

/// The values given here of a meeting, at `s`.
fn give_meeting(state: &mut ObjectState, values: &[(&str, Value)], s: Stamp, locked: bool) {
    state.set_here(Kind::Meeting, values.iter().map(|(path, v)| ((*path).to_string(), Digest::of(v))), s, locked);
}

#[test]
fn what_a_lock_deletes_is_told_with_it() {
    let mut mine = ObjectState::default();
    let all = [(CHAPTERS, json!([1])), ("actions/a/check", json!({"status": "done"})), ("extracts/a", json!({"title": "Hublot"}))];
    let stays = ("actions/a", json!({"text": "Relire"}));
    give_meeting(&mut mine, &[&all[..], &[(SUMMARY, json!("s")), stays.clone()]].concat(), at(5, 1), false);
    let locked = Reading { locked: true, ..reading(&[(SECRET, json!(true)), (SUMMARY, json!("rewritten")), stays]) };
    assert!(mine.notice(Kind::Meeting, &locked, |_, _| at(6, 1)));
    let told = mine.header(Kind::Meeting, "u", |_| true).f;
    assert_eq!(told.keys().collect::<Vec<_>>(), ["actions/a", "actions/a/check", CHAPTERS, "extracts/a", SECRET]);
    assert!(mine.has_private(), "the summary written under the lock stays here");
    // Nothing else was typed under it: another device may unlock the meeting.
    let locked = Reading { locked: true, ..reading(&[(SECRET, json!(true)), (SUMMARY, json!("s"))]) };
    let mut other = ObjectState::default();
    give_meeting(&mut other, &[(CHAPTERS, json!([1])), (SUMMARY, json!("s"))], at(5, 1), false);
    other.notice(Kind::Meeting, &locked, |_, _| at(6, 1));
    assert!(!other.has_private());
    // Nor does the status of a project, which goes with its lock.
    let mut project = ObjectState::default();
    project.set_here(Kind::Project, [(STATUS.to_string(), Digest::of(&json!({"markdown": "ok"})))], at(5, 1), false);
    let locked = Reading { locked: true, ..reading(&[(SECRET, json!(true))]) };
    assert!(project.notice(Kind::Project, &locked, |_, _| at(6, 1)) && !project.has_private());
}

#[test]
fn what_was_said_or_written_takes_a_meeting_out_of_the_trash() {
    for (path, missed) in [
        (TRANSCRIPT, true),
        ("fixes/1", true),
        ("lines/a", true),
        (SUMMARY, true),
        (CONTEXT, true),
        ("actions/a", true),
        ("decisions/a", true),
        ("actions/a/status", false),
        ("actions/a/check", false),
        ("actions/a/from", false),
        ("decisions/a/from", false),
        (CHAPTERS, false),
        ("title", false),
        ("tags/a", false),
        ("removed/a", false),
    ] {
        let mut state = ObjectState::default();
        give_meeting(&mut state, &[("title", json!("Point")), (TRASHED, json!("2026-12-01T10:00:00Z"))], at(5, 1), false);
        assert!(!state.is_missed(Kind::Meeting));
        give_meeting(&mut state, &[(path, json!("x"))], at(6, 2), false);
        assert_eq!(state.is_missed(Kind::Meeting), missed, "{path}");
    }
}

#[test]
fn a_deletion_knows_all_its_device_did_before() {
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(3, 2));
    mine.bury(at(9, 1));
    // The end of a value that another device gives in the name of this one.
    mine.absorb(&object(None, [("title", value(at(7, 1), Value::Null))]));
    assert!(mine.is_dead());
    mine.absorb(&object(None, [("title", value(at(10, 1), json!("Hublot")))]));
    assert!(!mine.is_dead());
}

/// Someone deleted a meeting for good, without what another device had given of it: some of that brings it back.
#[test]
fn nobody_misses_what_the_agent_drew_nor_what_a_lock_deleted() {
    let (given, only_follows) = (at(6, 2), at(6, 2).follow());
    for (path, v, s, comes_back) in [
        (STATUS, json!("x"), given, false),
        (CHAPTERS, json!("x"), given, false),
        ("actions/a/check", json!("x"), given, false),
        ("actions/a/status", json!("x"), given, true),
        ("actions/a", json!("x"), given, true),
        // It quotes another meeting.
        ("decisions/a/replaced", json!("x"), given, false),
        ("decisions/a/replaced", Value::Null, given, false),
        ("decisions/a/from", json!("x"), given, true),
        ("extracts/a", json!("x"), given, true),
        // Its user took it away, not a lock.
        ("extracts/a", Value::Null, given, true),
        ("extracts/a", Value::Null, only_follows, false),
        ("decisions/a/replaced", Value::Null, only_follows, false),
        ("decisions/a", Value::Null, only_follows, true),
    ] {
        let mut there = ObjectState::default();
        give_meeting(&mut there, &[("title", json!("Point"))], at(4, 1), false);
        let mut gone = there.clone();
        gone.bury(at(5, 1));
        give_meeting(&mut there, &[(path, v.clone())], s, false);
        assert_eq!(gone.wants(&there.header(Kind::Meeting, "m", |_| true)).is_some(), comes_back, "{path} {v}");
        assert!(there.absorb(&grave(&gone)).changed);
        assert_eq!(there.is_dead(), !comes_back, "{path} {v}");
    }
}

#[test]
fn a_deletion_tells_what_went_with_the_object_since() {
    let mut there = ObjectState::default();
    give_meeting(&mut there, &[("title", json!("Point"))], at(4, 1), false);
    let mut gone = there.clone();
    gone.bury(at(9, 1));
    give_meeting(&mut there, &[("extracts/a", json!("x"))], at(6, 2), false);
    // One device still has the passage when it hears of the deletion, the lock deleted it on the other.
    let mut third = there.clone();
    assert!(third.absorb(&grave(&gone)).changed && !third.is_dead() && !third.take_along());
    give_meeting(&mut there, &[("extracts/a", Value::Null)], at(6, 2).follow(), false);
    // What only this device knows of, or nobody can date, is not told.
    give_meeting(&mut there, &[(CHAPTERS, json!("x"))], at(7, 2), true);
    give_meeting(&mut there, &[("app", json!("x"))], Stamp::before(0, 0), false);
    give_meeting(&mut there, &[("lines/a", json!("x"))], at(8, 2), false);
    there.f.get_mut("lines/a").unwrap().x = true;
    assert!(there.absorb(&grave(&gone)).changed && there.is_dead());
    assert!(there.take_along() && !there.take_along());
    let more: SeenValues = [("extracts/a".to_string(), SeenValue::Value(at(6, 2).follow()))].into_iter().collect();
    let mut told = gone.d.clone().unwrap();
    assert!(told.seen.join(&more));
    assert_eq!(there.d, Some(told));
    assert!(third.absorb(&grave(&there)).changed && third.is_dead());
}

#[test]
fn what_waits_for_the_end_of_a_meeting_is_neither_asked_for_again_nor_lost() {
    let mut other = ObjectState::default();
    give(&mut other, "title", json!("Cygne"), at(9, 2));
    let gone = Tombstone { by: Seen::of([at(3, 2)]), ..Default::default() };
    let arrived = object(Some(gone), [("title", value(at(9, 2), json!("Cygne")))]);
    other.d = arrived.d.clone();
    let header = other.header(Kind::Note, "u", |_| true);
    let mut mine = ObjectState::default();
    assert!(mine.is_blank() && !mine.is_pending());
    mine.put_off(&arrived, false);
    // Twice the same: whoever had been asked for it told it again.
    mine.put_off(&arrived, true);
    assert!(!mine.a, "nothing more came while the user is to be asked");
    assert!(!mine.is_blank() && mine.is_pending());
    assert_eq!((mine.q.len(), mine.latest_clock()), (1, at(9, 2).clock));
    assert_eq!(mine.wants(&header), None);
    assert!(!mine.lacks_deletion(&header));
    // A later value is another matter.
    give(&mut other, "title", json!("Hublot"), at(10, 2));
    let want = mine.wants(&other.header(Kind::Note, "u", |_| true)).unwrap();
    assert_eq!((want.p, want.all), (vec!["title".to_string()], false), "what waits is not told again: it is not all there is");
    let text = serde_json::to_string(&mine).unwrap();
    assert_eq!(serde_json::from_str::<ObjectState>(&text).unwrap(), mine);
    mine.bury(at(11, 1));
    assert!(mine.q.is_empty() && mine.is_dead());
}

fn meeting_object(f: impl IntoIterator<Item = (&'static str, FieldValue)>) -> Object {
    Object { k: Kind::Meeting, ..object(None, f) }
}

/// What the tables hold is `values` now: whether there is something to tell. All of it is given at `s`.
fn now_holds(state: &mut ObjectState, values: &[(&str, Value)], s: Stamp) -> bool {
    state.notice(Kind::Meeting, &reading(values), |_, _| s)
}

/// What `state` tells of its values, but their stamps.
fn tells(state: &ObjectState) -> Vec<String> {
    state.header(Kind::Meeting, "u", |_| true).f.into_keys().collect()
}

#[test]
fn what_is_said_of_an_item_goes_with_it_and_comes_back_with_it() {
    let (action, decision) = (json!({"text": "Relire"}), json!({"text": "Livrer mardi"}));
    let all = [
        ("actions/a", action.clone()),
        ("actions/a/from", json!([1])),
        ("actions/a/status", json!("done")),
        ("decisions/a", decision.clone()),
        ("decisions/a/replaced", json!({"by": "Livrer jeudi"})),
    ];
    let mut mine = ObjectState::default();
    assert!(now_holds(&mut mine, &all, at(5, 1)));
    let theirs = mine.clone();
    // Left out here: nothing is said of them any more, not even that it is over. No doubt remains of the rest.
    assert!(now_holds(&mut mine, &[], at(6, 1)));
    assert_eq!(tells(&mine), ["actions/a", "decisions/a"]);
    assert!(!mine.is_pending() && !now_holds(&mut mine, &[], at(7, 1)));
    // Another device that has not heard of it still says all: nothing of that is asked for, and nothing taken.
    assert_eq!(mine.wants(&theirs.header(Kind::Meeting, "u", |_| true)), None);
    let whole = |s: u64| meeting_object(all.iter().map(|(path, v)| (*path, value(at(s, 1), v.clone()))));
    assert_eq!(mine.absorb(&whole(5)), Absorbed::default());
    let ticked = meeting_object([("actions/a/status", value(at(9, 2), Value::Null)), ("actions/b/status", value(at(9, 2), json!("done")))]);
    assert_eq!(mine.absorb(&ticked), Absorbed::default());
    assert_eq!(tells(&mine), ["actions/a", "decisions/a"]);

    // Corrected there, it comes back: all that is said of it comes with it, though none of that is any later.
    let mut corrected = theirs.clone();
    give_meeting(&mut corrected, &[("actions/a", json!({"text": "Relire le devis"}))], at(8, 2), false);
    let want = mine.wants(&corrected.header(Kind::Meeting, "u", |_| true)).unwrap();
    assert_eq!(want.p, ["actions/a", "actions/a/from", "actions/a/status"]);
    let back = meeting_object([
        ("actions/a", value(at(8, 2), json!({"text": "Relire le devis"}))),
        ("actions/a/from", value(at(5, 1), json!([1]))),
        ("actions/a/status", value(at(5, 1), json!("done"))),
    ]);
    let done = mine.absorb(&back);
    assert_eq!((done.taken, done.changed), (want.p.clone(), true));
    assert_eq!(mine.wants(&corrected.header(Kind::Meeting, "u", |_| true)), None, "asked once");
    assert_eq!(tells(&mine), ["actions/a", "actions/a/from", "actions/a/status", "decisions/a"]);
}

#[test]
fn what_is_said_of_an_action_the_user_removed_goes_on_being_said() {
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &[("actions/a", json!("x")), ("actions/a/status", json!("done"))], at(5, 1));
    let removed = [("removed/a", json!("x")), ("actions/a/status", json!("done"))];
    assert!(now_holds(&mut mine, &removed, at(6, 1)));
    assert_eq!(tells(&mine), ["actions/a", "actions/a/status", "removed/a"]);
    // What is asked of it is asked by whoever hears that it is removed, too.
    let want = ObjectState::default().wants(&mine.header(Kind::Meeting, "u", |_| true)).unwrap();
    assert_eq!(want.p, tells(&mine));
    let mut other = absorbing(&[&meeting_object([("actions/a", value(at(6, 1), Value::Null))])]);
    let back = meeting_object([("actions/a/status", value(at(5, 1), json!("done"))), ("removed/a", value(at(6, 1), json!("x")))]);
    assert_eq!(other.absorb(&back).taken, ["removed/a", "actions/a/status"]);
}

/// An action came back without what this device had said of it: what is said of it from now on is said now.
#[test]
fn what_is_said_again_of_an_item_that_came_back_is_said_now() {
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &[("actions/a", json!("x")), ("actions/a/status", json!("done"))], at(5, 1));
    now_holds(&mut mine, &[], at(6, 1));
    assert_eq!(mine.absorb(&meeting_object([("actions/a", value(at(8, 2), json!("y")))])).taken, ["actions/a"]);
    assert!(!now_holds(&mut mine, &[("actions/a", json!("y"))], at(9, 1)), "nothing was said since");
    assert!(now_holds(&mut mine, &[("actions/a", json!("y")), ("actions/a/status", json!("done"))], at(10, 1)));
    assert_eq!(mine.header(Kind::Meeting, "u", |_| true).f["actions/a/status"].s, at(10, 1));
}

/// The sentences an action comes from are kept apart too where a retention deleted them: those of an action that comes back
/// are not asked for.
#[test]
fn a_transcript_deleted_here_does_not_come_back_with_an_action() {
    let mut mine = ObjectState::default();
    let all = [(TRANSCRIPT, json!([1])), ("actions/a", json!("x")), ("actions/a/from", json!([1])), ("actions/a/status", json!("done"))];
    now_holds(&mut mine, &all, at(5, 1));
    let mut theirs = mine.clone();
    mine.leave_transcript(Kind::Meeting);
    let apart = |all: &[(&str, Value)]| Reading { apart: [TRANSCRIPT.to_string()].into(), ..reading(all) };
    mine.notice(Kind::Meeting, &apart(&[]), |_, _| at(6, 1));
    give_meeting(&mut theirs, &[("actions/a", json!("y"))], at(8, 2), false);
    assert_eq!(mine.wants(&theirs.header(Kind::Meeting, "u", |_| true)).unwrap().p, ["actions/a", "actions/a/status"]);
    let back =
        [("actions/a", at(8, 2), json!("y")), ("actions/a/from", at(5, 1), json!([1])), ("actions/a/status", at(5, 1), json!("done"))];
    let back = meeting_object(back.map(|(path, s, v)| (path, value(s, v))));
    assert_eq!(mine.absorb(&back).taken, ["actions/a", "actions/a/status"]);
    assert_eq!(tells(&mine), ["actions/a", "actions/a/status"]);
}

/// A meeting that is listened to hears of an action that comes back: what is said of it later is asked for.
#[test]
fn what_is_said_of_an_action_that_waits_is_asked_for() {
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &[("actions/a", json!("x"))], at(5, 1));
    now_holds(&mut mine, &[], at(6, 1));
    let mut theirs = absorbing(&[&meeting_object([("actions/a", value(at(8, 2), json!("y")))])]);
    mine.put_off(&meeting_object([("actions/a", value(at(8, 2), json!("y")))]), false);
    give_meeting(&mut theirs, &[("actions/a/status", json!("done"))], at(9, 2), false);
    assert_eq!(mine.wants(&theirs.header(Kind::Meeting, "u", |_| true)).unwrap().p, ["actions/a/status"]);
    mine.put_off(&meeting_object([("actions/a/status", value(at(9, 2), json!("done")))]), false);
    assert_eq!(mine.wants(&theirs.header(Kind::Meeting, "u", |_| true)), None);

    // What had been said of it before it was left out comes with it, once.
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &[("actions/a", json!("x")), ("actions/a/status", json!("done"))], at(5, 1));
    let mut theirs = mine.clone();
    now_holds(&mut mine, &[], at(6, 1));
    give_meeting(&mut theirs, &[("actions/a", json!("y"))], at(8, 2), false);
    let header = theirs.header(Kind::Meeting, "u", |_| true);
    assert_eq!(mine.wants(&header).unwrap().p, ["actions/a", "actions/a/status"]);
    let back = [("actions/a", value(at(8, 2), json!("y"))), ("actions/a/status", value(at(5, 1), json!("done")))];
    mine.put_off(&meeting_object(back), false);
    assert_eq!(mine.wants(&header), None);

    // Nothing is asked of one that is to go.
    let mut mine = ObjectState::default();
    mine.put_off(&meeting_object([("actions/a", value(at(8, 3), Value::Null))]), false);
    let mut theirs = ObjectState::default();
    give_meeting(&mut theirs, &[("actions/a", json!("x")), ("actions/a/status", json!("done"))], at(7, 2), false);
    assert_eq!(mine.wants(&theirs.header(Kind::Meeting, "u", |_| true)), None);
}

/// It says nothing here, but was heard of: whoever deletes the meeting then had seen it.
#[test]
fn what_was_heard_of_an_action_that_is_over_goes_with_the_meeting() {
    let mut there = ObjectState::default();
    now_holds(&mut there, &[("actions/a", json!("x"))], at(5, 1));
    let mut mine = there.clone();
    now_holds(&mut mine, &[], at(6, 1));
    give_meeting(&mut there, &[("actions/a/status", json!("done"))], at(9, 2), false);
    // The latest of what was said counts, whichever is heard first.
    for (s, v) in [(at(7, 3), json!("open")), (at(9, 2), json!("done")), (at(8, 3), Value::Null)] {
        assert_eq!(mine.absorb(&meeting_object([("actions/a/status", value(s, v))])), Absorbed::default());
    }
    mine.bury(at(10, 1));
    assert!(there.absorb(&grave(&mine)).changed && there.is_dead());
}

/// Three devices whose summaries leave actions out while the others correct, remove or tick them, and that ask each other
/// only for what they lack, end the same.
#[test]
fn devices_agree_on_what_is_said_of_the_items_that_stay() {
    const PATHS: [&str; 6] = ["actions/a", "removed/a", "actions/a/status", "actions/a/check", "decisions/a", "decisions/a/from"];
    /// Reads `s` as the tables would: what is said of nothing is not there.
    fn settle(s: &mut ObjectState) {
        let here = s.f.iter().filter(|(path, f)| !f.x && !f.h.is_none() && Kind::Meeting.said_of(path).is_none_or(|item| s.has(item)));
        let read = Reading { values: here.map(|(path, f)| (path.clone(), f.h.clone())).collect(), ..Default::default() };
        assert!(!s.notice(Kind::Meeting, &read, |path, _| panic!("{path} was not given here")));
    }
    let mut dice = Dice(29);
    for case in 0..3_000 {
        let mut values: HashMap<Digest, Value> = HashMap::new();
        let mut states: [ObjectState; 3] = Default::default();
        for s in &mut states {
            for _ in 0..2 {
                let mut o = meeting_object([]);
                for path in PATHS {
                    let s = at(1 + dice.below(8), 1 + dice.below(3));
                    let v = if dice.one_in(3) { Value::Null } else { json!(format!("{path} {s}")) };
                    let is_there = |item: &str| is_somewhere(item, |path| o.f.get(path).is_some_and(|f| !f.v.is_null()));
                    if !dice.one_in(4) && Kind::Meeting.said_of(path).is_none_or(is_there) {
                        // One device gives one value at a time.
                        let v = if (s.clock / STEP).is_multiple_of(3) {
                            Value::Null
                        } else if v.is_null() {
                            json!(format!("{path} {s}"))
                        } else {
                            v
                        };
                        values.insert(Digest::of(&v), v.clone());
                        o.f.insert(path.to_string(), value(s, v));
                    }
                }
                s.absorb(&o);
                settle(s);
            }
        }
        let (mut quiet, mut rounds) = (0, 0);
        while quiet < 9 {
            let (from, to) = (rounds % 3, (rounds / 3) % 3);
            rounds += 1;
            assert!(rounds < 200, "case {case}: never quiet");
            let header = states[from].header(Kind::Meeting, "u", |_| true);
            let Some(want) = states[to].wants(&header) else {
                quiet += 1;
                continue;
            };
            quiet = 0;
            let f = want.p.iter().map(|p| (p.clone(), value(states[from].f[p].s, values[&states[from].f[p].h].clone())));
            let answer = Object { all: want.all, f: f.collect(), ..meeting_object([]) };
            assert!(states[to].absorb(&answer).changed, "case {case}: asked for nothing new");
            settle(&mut states[to]);
        }
        for s in &states[1..] {
            let marks = |s: &ObjectState| s.header(Kind::Meeting, "u", |_| true);
            assert_eq!(marks(s), marks(&states[0]), "case {case}");
        }
    }
}

/// What another device says of a sentence that is still to come waits for it, though nobody ever told this one of any.
#[test]
fn a_correction_that_comes_before_its_sentence_is_kept() {
    let mut mine = absorbing(&[&meeting_object([("fixes/0000000a", value(at(5, 2), json!("Hublot est livré.")))])]);
    let before = mine.clone();
    mine.forget_unheard(&reading(&[]), &Told::default());
    assert_eq!(mine, before);
}

#[test]
fn what_a_summary_writes_again_is_told_from_what_the_user_made_of_it() {
    let item = |v: Value| [("actions/a", v)];
    let said = json!({"text": "Relire le devis", "owner": "Camille"});
    let corrected = json!({"text": "Relire le contrat", "owner": "Camille", "summary_text": "Relire le devis"});
    let given_to = |owner: &str| json!({"text": "Relire le devis", "owner": owner, "owner_edited": true, "summary_owner": "Camille"});
    let due = |on: Value, set: &str| json!({"text": "Relire le devis", "due": on, "due_edited": set});
    let [on_monday, on_tuesday] = ["2026-11-30T09:00:00Z", "2026-12-01T09:00:00Z"];
    let with = |v: &Value, key: &str, to: Value| {
        let mut v = v.clone();
        v[key] = to;
        v
    };
    let decided = json!({"text": "Livrer mardi"});
    // What there was, what there is now, and whether the user has something to do with it.
    let cases = [
        // The words, or whom it is for, of a summary written again: what the user had made of the rest is as it was.
        (item(said.clone()), item(with(&said, "text", json!("Relire le devis du port"))), false),
        (item(said.clone()), item(with(&said, "owner", json!("Camille Martin"))), false),
        (item(corrected.clone()), item(with(&corrected, "owner", json!("Paul"))), false),
        (item(given_to("Zoé")), item(with(&given_to("Zoé"), "text", json!("Relire le devis du port"))), false),
        (item(with(&given_to("Zoé"), "owner_edited", json!(false))), item(with(&said, "owner", json!("Paul"))), false),
        // Corrected, corrected again, and taken back.
        (item(said.clone()), item(corrected.clone()), true),
        (item(corrected.clone()), item(with(&corrected, "text", json!("Signer le contrat"))), true),
        (item(corrected.clone()), item(said.clone()), true),
        (item(said.clone()), item(given_to("Zoé")), true),
        (item(given_to("Zoé")), item(given_to("Paul")), true),
        (item(due(json!("mardi"), on_monday)), item(due(json!("jeudi"), on_tuesday)), true),
        (item(due(json!("mardi"), on_monday)), item(due(Value::Null, on_tuesday)), true),
        // The date they set is moved by a later meeting.
        (item(due(json!("mardi"), on_monday)), item(with(&due(json!("jeudi"), on_monday), "restated", json!(true))), false),
        ([("decisions/a", decided.clone())], [("decisions/a", with(&decided, "text", json!("Livrer mardi !")))], false),
        ([("decisions/a", decided.clone())], [("decisions/a", with(&decided, "summary_text", json!("Livrer jeudi")))], true),
        // The title of the window of a call, and one the user typed.
        ([("title", json!({"text": "Appel"}))], [("title", json!({"text": "Point", "source": "call_window"}))], false),
        ([("title", json!({"text": "Appel"}))], [("title", json!({"text": "Point", "source": "user"}))], true),
        ([("title", json!({"text": "Point", "source": "user"}))], [("title", json!({"text": "Cygne", "source": "user"}))], true),
        // Nobody but the user writes anything else.
        ([("actions/a/status", json!("done"))], [("actions/a/status", json!("open"))], true),
        ([(SUMMARY, json!("a"))], [(SUMMARY, json!("b"))], true),
    ];
    for (was, now, by_hand) in cases {
        let mut mine = ObjectState::default();
        now_holds(&mut mine, &was, at(5, 1));
        let rewritten = mine.rewritten(Kind::Meeting, &reading(&now));
        assert_eq!(rewritten.is_empty(), by_hand, "{was:?} {now:?}");
        // The same once it was received.
        let received = absorbing(&[&meeting_object([(was[0].0, value(at(5, 1), was[0].1.clone()))])]);
        assert_eq!(received.rewritten(Kind::Meeting, &reading(&now)), rewritten, "{was:?} {now:?}");
        assert_eq!(rewritten.iter().next().map(String::as_str), (!by_hand).then_some(now[0].0));
        assert!(mine.rewritten(Kind::Meeting, &reading(&was)).is_empty());
    }
    // Left out, then said again, by a summary or by the user.
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &item(said.clone()), at(5, 1));
    now_holds(&mut mine, &[], at(6, 1));
    assert_eq!(mine.rewritten(Kind::Meeting, &reading(&item(said))).len(), 1);
    assert!(mine.rewritten(Kind::Meeting, &reading(&item(corrected.clone()))).is_empty());
    // Left out, or removed by the user, or put back by them.
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &item(corrected.clone()), at(5, 1));
    assert_eq!(mine.rewritten(Kind::Meeting, &reading(&[])).len(), 1);
    let removed = [("removed/a", corrected.clone())];
    assert!(mine.rewritten(Kind::Meeting, &reading(&removed)).is_empty());
    now_holds(&mut mine, &removed, at(6, 1));
    assert!(mine.rewritten(Kind::Meeting, &reading(&item(json!({"text": "Relire le devis"})))).is_empty());
    // A note has a title too, and nobody but the user writes it.
    let mut note = ObjectState::default();
    give(&mut note, "title", json!("Budget"), at(5, 1));
    assert!(note.rewritten(Kind::Note, &reading(&[("title", json!("Planning"))])).is_empty());
}

/// What is left of a passage, of the chapters and of where a point of the summary comes from, once a sentence they quote is
/// gone, was typed by nobody. Another summary, another title, or a passage deleted was.
#[test]
fn what_is_left_of_what_quotes_a_sentence_is_told_from_what_is_written() {
    type Values = Vec<(&'static str, Value)>;
    let passage = |title: &str, quotes: Value| ("extracts/a", json!({"title": title, "sentences": quotes}));
    let summary = |text: &str, quotes: Value| {
        let quoting = [CHAPTERS, "actions/a/from", "decisions/a/from"].map(|path| (path, quotes.clone()));
        [vec![(SUMMARY, json!(text))], quoting.to_vec()].concat()
    };
    let quoting = [CHAPTERS, "actions/a/from", "decisions/a/from"].as_slice();
    // What there was, what there is now, whether that is under a lock, and what of it nobody typed.
    let cases: [(Values, Values, bool, &[&str]); 10] = [
        (vec![passage("Le hublot", json!([2, 3]))], vec![passage("Le hublot", json!([2]))], false, &["extracts/a"]),
        (vec![passage("Le hublot", json!([2, 3]))], vec![passage("Le hublot", json!([2]))], true, &["extracts/a"]),
        (vec![passage("Le hublot", json!([2, 3]))], vec![passage("Livraison", json!([2]))], false, &[]),
        (vec![passage("Le hublot", json!([2, 3]))], vec![], false, &[]),
        (vec![("extracts/a", json!({"sentences": [2, 3]}))], vec![], false, &[]),
        (summary("a", json!([1, 2])), summary("a", json!([1])), false, quoting),
        (summary("a", json!([1])), summary("a", Value::Null)[..1].to_vec(), false, quoting),
        // They were written with it.
        (summary("a", json!([1])), summary("b", json!([2])), false, &[]),
        (summary("a", json!([1])), vec![], false, &[]),
        // What a lock deletes is over since that lock.
        (summary("a", json!([1])), summary("a", Value::Null)[..1].to_vec(), true, &[]),
    ];
    for (was, now, locked, nobody) in cases {
        let mut mine = ObjectState::default();
        now_holds(&mut mine, &was, at(5, 1));
        let now = Reading { locked, ..reading(&now) };
        let nobody: BTreeSet<String> = nobody.iter().map(|path| (*path).to_string()).collect();
        assert_eq!(mine.rewritten(Kind::Meeting, &now), nobody, "{was:?} {now:?}");
        assert!(mine.rewritten(Kind::Meeting, &reading(&was)).is_empty());
    }

    // While another summary waits to be written, it is the one that is there that they were written with.
    let mut mine = ObjectState::default();
    now_holds(&mut mine, &summary("a", json!([1, 2])), at(5, 1));
    let waits = mine.f.get_mut(SUMMARY).unwrap();
    (waits.l, waits.v) = (Some(std::mem::replace(&mut waits.h, Digest::of(&json!("b")))), Some(json!("b")));
    assert_eq!(
        mine.rewritten(Kind::Meeting, &reading(&summary("a", json!([1])))),
        quoting.iter().map(|path| (*path).to_string()).collect()
    );
}

/// The device that deletes the meeting only knows that an action is over: what is said of it elsewhere, where nobody has
/// heard of that yet, went with it.
#[test]
fn what_was_said_of_an_action_that_is_over_does_not_bring_the_meeting_back() {
    let all = [("actions/a", json!("x")), ("actions/a/from", json!([1])), ("actions/a/status", json!("done")), ("decisions/a", json!("x"))];
    let mut there = ObjectState::default();
    now_holds(&mut there, &all, at(5, 1));
    now_holds(&mut there, &[&all[..], &[("decisions/a/from", json!([1]))]].concat(), at(5, 1));
    let over = ["actions/a", "decisions/a"].map(|path| (path, value(at(5, 1).follow(), Value::Null)));
    let mut gone = absorbing(&[&meeting_object(over)]);
    gone.bury(at(9, 3));
    let grave = Object { d: gone.d.clone(), ..meeting_object([]) };
    let mut hears = there.clone();
    assert!(hears.absorb(&grave).changed && hears.is_dead());
    // What was given since is not covered.
    give_meeting(&mut there, &[("actions/a/status", Value::Null)], at(6, 2), false);
    assert!(there.absorb(&grave).changed && !there.is_dead());
    // Every path of the deletion is one of a meeting.
    let told = serde_json::to_value(&gone.d.unwrap().seen).unwrap();
    assert!(told.as_object().unwrap().keys().all(|path| Kind::Meeting.knows(path)), "{told}");
}
