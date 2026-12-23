use super::super::memory::Dice;
use super::super::wire::FieldValue;
use super::*;
use serde_json::json;
use std::collections::HashMap;

fn device(n: u64) -> DeviceId {
    if n == 0 { DeviceId::BEFORE } else { DeviceId::parse(&format!("{n:08x}")).unwrap() }
}

fn at(clock: u64, dev: u64) -> Stamp {
    Stamp { clock, device: device(dev) }
}

fn value(s: Stamp, v: Value) -> FieldValue {
    FieldValue { s, v, b: None }
}

/// A value given here at `s`.
fn give(state: &mut ObjectState, path: &str, v: Value, s: Stamp) {
    state.set_here(Kind::Note, [(path.to_string(), Digest::of(&v))], s, false);
}

/// The text lost at [`BODY`].
fn lost_body(side: Side, why: Why) -> Vec<Lost> {
    vec![Lost { path: BODY.into(), side, why }]
}

fn object(d: Option<Tombstone>, f: impl IntoIterator<Item = (&'static str, FieldValue)>) -> Object {
    Object { k: Kind::Note, u: "u".into(), d, f: f.into_iter().map(|(p, v)| (p.to_string(), v)).collect() }
}

/// An object as three devices could have written it: one value per stamp, but for what was there
/// before.
fn any_object(dice: &mut Dice, buried: bool) -> Object {
    let mut f = Vec::new();
    for path in ["title", "place", "tags/x", BODY] {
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
        f.push((path, FieldValue { s, v, b }));
    }
    let d = (buried && dice.one_in(2))
        .then(|| Tombstone { s: at(1 + dice.below(8), 1 + dice.below(3)), seen: Seen::of((0..4).map(|n| at(dice.below(9), n))) });
    object(d, f)
}

/// What the state is made of, whatever is only this device's business.
fn shared(s: &ObjectState) -> ObjectState {
    ObjectState {
        d: s.d.clone(),
        f: s.f.iter().map(|(p, f)| (p.clone(), Field { b: f.b.clone(), ..Field::new(f.s, f.h.clone()) })).collect(),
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
                (p.clone(), FieldValue { s: f.s, v: values[&f.h].clone(), b: f.b.clone() })
            });
            let answer = Object { k: Kind::Note, u: "u".into(), d: header.d.clone(), f: f.collect() };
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
    assert_eq!(done, Absorbed { taken: vec!["title".into()], lost: vec![], changed: true });
    // The same value given again by another device: announced, but nothing to write.
    let done = s.absorb(&object(None, [("title", value(at(6, 1), json!("Hublot")))]));
    assert_eq!(done, Absorbed { taken: vec![], lost: vec![], changed: true });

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
    let theirs = object(None, [(BODY, FieldValue { s: at(12, 2), v: json!("written on 2"), b: Some(Seen::of([at(12, 2)])) })]);
    let done = mine.absorb(&theirs);
    assert_eq!(done.lost, lost_body(Side::Mine, Why::Conflict));
    assert_eq!(done.taken, [BODY]);
    // Settled: neither the same text nor the one that did not stay makes it again.
    assert_eq!(mine.absorb(&theirs).lost, []);
    let earlier = object(None, [(BODY, FieldValue { s: at(10, 1), v: json!("written on 1"), b: None })]);
    assert_eq!(mine.absorb(&earlier).lost, []);
    // What is typed next here knows both.
    give(&mut mine, BODY, json!("both"), at(13, 1));
    let known = mine.f[BODY].b.clone().unwrap();
    assert!(known.covers(at(10, 1)) && known.covers(at(12, 2)) && known.covers(at(13, 1)));

    // Theirs loses: it is a conflict all the same, for a device whose file is all that is left.
    let late = object(None, [(BODY, FieldValue { s: at(11, 3), v: json!("written on 3"), b: None })]);
    assert_eq!(mine.absorb(&late).lost, lost_body(Side::Theirs, Why::Conflict));
}

#[test]
fn a_text_written_from_the_other_replaces_it() {
    let mut mine = ObjectState::default();
    give(&mut mine, BODY, json!("first"), at(10, 1));
    let next = FieldValue { s: at(12, 2), v: json!("first, then more"), b: Some(Seen::of([at(10, 1), at(12, 2)])) };
    let done = mine.absorb(&object(None, [(BODY, next)]));
    assert_eq!((done.lost, done.taken), (vec![], vec![BODY.to_string()]));
    // Two texts of the same device follow each other.
    let later = FieldValue { s: at(15, 2), v: json!("rewritten"), b: Some(Seen::of([at(15, 2)])) };
    assert_eq!(mine.absorb(&object(None, [(BODY, later)])).lost, []);
}

#[test]
fn two_texts_from_before_the_link_are_versions_of_one_note() {
    let text = |clock, v: &str| object(None, [(BODY, FieldValue { s: at(clock, 0), v: json!(v), b: None })]);
    let mut mine = absorbing(&[&text(10, "copied, then edited here")]);
    assert_eq!(mine.absorb(&text(12, "edited there")).lost, lost_body(Side::Mine, Why::Before));
    assert_eq!(mine.absorb(&text(12, "edited there")).lost, []);
    let mut mine = absorbing(&[&text(10, "same second")]);
    assert_eq!(mine.absorb(&text(10, "same second, other text")).lost[0].why, Why::Before);

    // Typed here since the link, from the text of 10: that one is known, an earlier one is a
    // version, a later one a conflict.
    let mut mine = absorbing(&[&text(10, "copied")]);
    give(&mut mine, BODY, json!("typed since"), at(20, 1));
    assert_eq!(mine.clone().absorb(&text(10, "copied")).lost, []);
    assert_eq!(mine.clone().absorb(&text(5, "older copy")).lost, lost_body(Side::Theirs, Why::Before));
    assert_eq!(mine.clone().absorb(&text(15, "edited there before")).lost, lost_body(Side::Theirs, Why::Conflict));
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
    let grave = Object { k: Kind::Note, u: "u".into(), d: mine.d.clone(), f: BTreeMap::new() };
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
fn a_value_deleted_here_on_purpose_is_neither_asked_for_nor_announced() {
    let mut mine = ObjectState::default();
    give(&mut mine, "transcript", json!(["…"]), at(5, 1));
    mine.f.get_mut("transcript").unwrap().x = true;
    let mut other = ObjectState::default();
    give(&mut other, "transcript", json!(["… again"]), at(9, 2));
    assert_eq!(mine.wants(&other.header(Kind::Note, "u", |_| true)), None);
    assert!(mine.header(Kind::Note, "u", |_| true).f.is_empty());
    // An online space gives it unasked: still not written.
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
    title.c = Some(device(2));
    s.d = Some(Tombstone { s: at(3, 1), seen: Seen::of([at(2, 1)]) });
    let text = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<ObjectState>(&text).unwrap(), s);
    assert!(!text.contains("null") && !text.contains("\"x\""), "{text}");
}

#[test]
fn a_lost_text_is_told_apart_by_its_path_and_a_blank_one_is_no_loss() {
    let line = |s: Stamp, v: Value| Object { k: Kind::Meeting, u: "m".into(), d: None, f: [("lines/a".to_string(), value(s, v))].into() };
    let mut mine = ObjectState::default();
    mine.set_here(Kind::Meeting, [("lines/a".to_string(), Digest::of(&json!("call back")))], at(5, 1), false);
    let done = mine.absorb(&line(at(6, 2), json!("call back on Monday")));
    assert_eq!(done.lost, [Lost { path: "lines/a".into(), side: Side::Mine, why: Why::Conflict }]);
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
    assert!(mine.unlock() && !mine.unlock() && !mine.has_private());
    assert_eq!(all(&mine), [BODY, SECRET, "tags/x"]);

    // A later value from elsewhere is not a private one.
    mine.set_here(Kind::Note, [(BODY.to_string(), Digest::of(&json!("private again")))], at(8, 1), true);
    mine.absorb(&object(None, [(BODY, value(at(9, 2), json!("public there")))]));
    assert!(!mine.has_private());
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

#[test]
fn an_object_given_again_survives_its_deletion() {
    let mut mine = ObjectState::default();
    give(&mut mine, "title", json!("Cygne"), at(5, 1));
    give(&mut mine, BODY, json!("text"), at(5, 1));
    let mut gone = mine.clone();
    gone.bury(at(6, 2));
    let grave = Object { k: Kind::Note, u: "u".into(), d: gone.d.clone(), f: BTreeMap::new() };
    mine.absorb(&grave);
    assert!(mine.is_dead());
    mine.give_again(Kind::Note, at(7, 1));
    assert!(!mine.is_dead());
    let want = gone.wants(&mine.header(Kind::Note, "u", |_| true)).unwrap();
    assert_eq!(want.p, [BODY, "title"]);
}

/// What the tables hold: the note's values, by path.
fn reading(values: &[(&str, Value)]) -> Reading {
    Reading { values: values.iter().map(|(p, v)| ((*p).to_string(), Digest::of(v))).collect(), ..Default::default() }
}

#[test]
fn what_the_tables_hold_is_a_change_when_it_is_neither_the_value_nor_what_stands_for_it() {
    let mut mine = ObjectState::default();
    let first = reading(&[("title", json!("Cygne")), (BODY, json!("text"))]);
    assert!(mine.notice(Kind::Note, &first, |_| at(5, 1)));
    assert!(!mine.notice(Kind::Note, &first, |_| at(6, 1)));
    assert_eq!(mine.f["title"].s, at(5, 1));
    // A title taken away, a tag given.
    assert!(mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("tags/x", json!("x"))]), |_| at(7, 1)));
    assert!(mine.f["title"].h.is_none());
    assert_eq!([mine.f["title"].s, mine.f["tags/x"].s, mine.f[BODY].s], [at(7, 1), at(7, 1), at(5, 1)]);

    // Received, and shown some other way: reading that is no change, until it is changed.
    mine.absorb(&object(None, [("title", value(at(8, 2), json!("Hublot")))]));
    let shown = reading(&[("title", json!("Hublot (2)")), (BODY, json!("text")), ("tags/x", json!("x"))]);
    assert!(!mine.settle(&shown, |path| (path == "title").then(|| json!("Hublot"))));
    assert!(mine.is_pending() && !mine.notice(Kind::Note, &shown, |_| at(9, 1)));
    assert_eq!((&mine.f["title"].h, &mine.f["title"].v), (&Digest::of(&json!("Hublot")), &Some(json!("Hublot"))));
    let free = reading(&[("title", json!("Hublot")), (BODY, json!("text")), ("tags/x", json!("x"))]);
    assert!(!mine.notice(Kind::Note, &free, |_| at(9, 1)) && !mine.is_pending());
    assert!(
        mine.notice(Kind::Note, &reading(&[("title", json!("Brindille")), (BODY, json!("text")), ("tags/x", json!("x"))]), |_| at(10, 1))
    );
    assert_eq!((mine.f["title"].s, mine.is_pending()), (at(10, 1), false));

    // The write changed something nobody asked for: a change of this device's.
    assert!(mine.settle(&reading(&[("title", json!("Brindille")), (BODY, json!("text")), (SECRET, json!(true))]), |_| None));
}

#[test]
fn what_may_not_leave_is_never_told_and_its_absence_is_no_deletion() {
    let mut mine = ObjectState::default();
    let apart = |paths: &[&str]| Reading { apart: paths.iter().map(|p| (*p).to_string()).collect(), ..reading(&[(BODY, json!("text"))]) };
    mine.notice(Kind::Note, &apart(&["files/a"]), |_| at(5, 1));
    assert!(!mine.f.contains_key("files/a"));
    // Told once, then withheld: kept apart, not taken away from the others.
    mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("files/a", json!({"name": "a"}))]), |_| at(6, 1));
    assert!(!mine.notice(Kind::Note, &apart(&["files/a"]), |_| at(7, 1)));
    assert!(mine.f["files/a"].x && !mine.f["files/a"].h.is_none());
    assert!(!mine.header(Kind::Note, "u", |_| true).f.contains_key("files/a"));
    assert!(mine.notice(Kind::Note, &reading(&[(BODY, json!("text")), ("files/a", json!({"name": "a"}))]), |_| at(8, 1)));
    assert_eq!((mine.f["files/a"].x, mine.f["files/a"].s), (false, at(6, 1)));
}

#[test]
fn a_value_held_is_the_groups_while_the_tables_keep_theirs() {
    let mut mine = ObjectState::default();
    mine.hold("keep_days", at(5, 0), &json!(30), Digest::of(&json!(7)));
    assert_eq!((&mine.f["keep_days"].h, &mine.f["keep_days"].l), (&Digest::of(&json!(30)), &Some(Digest::of(&json!(7)))));
    assert!(!mine.notice(Kind::Project, &reading(&[("keep_days", json!(7))]), |_| at(6, 1)));
    // The same on both sides: nothing to hold.
    mine.hold("keep_days", at(5, 0), &json!(7), Digest::of(&json!(7)));
    assert!(!mine.is_pending());
    mine.hold("keep_days", at(5, 0), &Value::Null, Digest::of(&json!(7)));
    assert!(mine.f["keep_days"].h.is_none() && mine.is_pending() && mine.f["keep_days"].v.is_none());
}
