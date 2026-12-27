use super::*;
use crate::device_sync::stamp::{DeviceId, Seen, Stamp};

/// The stamp number `n` of the device `d`.
fn at(d: u32, n: u64) -> Stamp {
    Stamp { clock: n * 2, device: DeviceId::parse(&format!("{d:08x}")).unwrap() }
}

/// A text with what is known of it.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    text: String,
    a: Option<Ends>,
    b: Seen,
}

impl Held {
    fn of(&self) -> Text<'_> {
        Text { text: &self.text, a: self.a.as_ref(), b: &self.b }
    }

    /// `text`, written from this one and given at `s`.
    fn then(&self, text: &str, s: Stamp) -> Held {
        let before = kept(&self.text).unwrap_or_else(|| Digest::of(&self.text.as_str().into()));
        let previous = self.b.latest().map(|last| Previous { kept: &before, a: self.a.as_ref(), s: last });
        let a = ends_after(previous, text, s);
        let mut b = self.b.clone();
        b.add(s);
        Held { text: text.to_string(), a, b }
    }

    fn line(&self, line: &str, s: Stamp) -> Held {
        self.then(&with_item(&self.text, line), s)
    }
}

fn empty() -> Held {
    Held { text: String::new(), a: None, b: Seen::default() }
}

fn begun(line: &str, s: Stamp) -> Held {
    let a = ends_after(None, line, s);
    Held { text: line.to_string(), a, b: Seen::of([s]) }
}

/// The two put together, whichever is read first.
#[track_caller]
fn together(x: &Held, y: &Held) -> Option<Held> {
    let (one, two) = (merge(&x.of(), &y.of()), merge(&y.of(), &x.of()));
    assert_eq!(one, two, "{x:?}\n{y:?}");
    one.map(|merged| {
        let mut b = x.b.clone();
        b.join(&y.b);
        Held { text: merged.text, a: merged.a, b }
    })
}

#[track_caller]
fn text(x: &Held, y: &Held) -> Option<String> {
    together(x, y).map(|h| h.text)
}

#[test]
fn a_line_is_known_to_end_the_text_it_was_added_to() {
    let one = begun("- **09:10** a", at(1, 1));
    assert_eq!(one.a, Some(Ends { since: None, lines: vec![(at(1, 1), 1)] }));
    let two = one.line("- **09:20** b\n  more", at(1, 2)).line("- **09:30** c", at(1, 3));
    assert_eq!(two.a.as_ref().unwrap().lines.iter().map(|(_, n)| *n).collect::<Vec<_>>(), [1, 1, 1]);
    // Blank lines at the end of what was known do not count.
    let spaced = one.then("- **09:10** a\n\n\n", at(1, 4)).line("- **09:20** b", at(1, 5));
    assert_eq!(spaced.a, Some(Ends { since: None, lines: vec![(at(1, 1), 1), (at(1, 5), 1)] }));
    // A line changed or taken away: the text was edited.
    for changed in ["- **09:10** z\n- **09:20** b\n  more", "- **09:10** a", "Libre"] {
        assert_eq!(two.then(changed, at(1, 6)).a, Some(Ends { since: Some(at(1, 6)), lines: vec![] }), "{changed}");
    }
    assert_eq!(begun("Libre", at(1, 1)).a, Some(Ends { since: Some(at(1, 1)), lines: vec![] }));
    // A text from before the link has nothing to say of its end, and what is added to it comes after it.
    let before = Stamp::before(0, 0);
    assert_eq!(begun("- **09:10** a", before).a, None);
    let added = begun("- **09:10** a", before).line("- **09:20** b", at(1, 7));
    assert_eq!(added.a, Some(Ends { since: Some(before), lines: vec![(at(1, 7), 1)] }));
}

#[test]
fn lines_added_apart_are_put_together_in_order_of_time() {
    // The stamp says when a line was taken in, which may be long after it was written.
    let x = begun("- **10:00** a", at(1, 1));
    let y = begun("- **09:00** b", at(2, 2));
    assert_eq!(text(&x, &y).unwrap(), "- **09:00** b\n- **10:00** a");
    // Those of one time keep the order of their stamps.
    let (x, y) = (x.line("- **11:00** c", at(2, 4)), x.line("- **11:00** d", at(1, 3)));
    assert_eq!(text(&x, &y).unwrap(), "- **10:00** a\n- **11:00** d\n- **11:00** c");
}

/// Lines taken in at once, as after a while without the sync, share a stamp: they stay together, at the place of the time
/// of the first one.
#[test]
fn groups_of_lines_are_put_together_by_the_time_of_their_first_one() {
    let x = begun("- **09:00** a\n  more\n- **11:00** c", at(1, 1));
    let y = begun("- **10:00** b", at(2, 2));
    let z = begun("- **08:00** z\n- **12:00** w", at(3, 3));
    let xy = together(&x, &y).unwrap();
    assert_eq!(xy.text, "- **09:00** a\n  more\n- **11:00** c\n- **10:00** b");
    let all = together(&xy, &z).unwrap();
    assert_eq!(all.text, "- **08:00** z\n- **12:00** w\n- **09:00** a\n  more\n- **11:00** c\n- **10:00** b");
    for (one, two, three) in [(&x, &y, &z), (&x, &z, &y), (&y, &x, &z), (&y, &z, &x), (&z, &x, &y), (&z, &y, &x)] {
        let other = together(&together(one, two).unwrap(), three).unwrap();
        assert_eq!((&other.text, &other.a), (&all.text, &all.a));
    }
    for side in [&x, &y, &z, &xy, &all] {
        assert_eq!(together(&all, side).map(|h| (h.text, h.a)), Some((all.text.clone(), all.a.clone())), "{side:?}");
    }
}

#[test]
fn a_line_deleted_or_edited_on_one_side_does_not_come_back() {
    let both = begun("- **09:10** a", at(1, 1)).line("- **09:20** b", at(1, 2));
    let added = both.line("- **11:00** c", at(2, 5));
    for changed in ["- **09:10** a", "- **09:10** [x] a\n- **09:20** b", "- **09:20** b", "- **09:10** a\n- **09:20** b\n\nVu.", ""] {
        let edited = both.then(changed, at(1, 4));
        let expected = if changed.is_empty() { "- **11:00** c".to_string() } else { with_item(changed, "- **11:00** c") };
        assert_eq!(text(&edited, &added).unwrap(), expected, "{changed}");
    }
}

#[test]
fn two_free_texts_are_not_put_together() {
    let both = begun("- **09:10** a", at(1, 1));
    assert_eq!(text(&both.then("Du premier", at(1, 2)), &both.then("Du second", at(2, 3))), None);
    assert_eq!(text(&empty().then("Du premier", at(1, 2)), &empty().then("Du second", at(2, 3))), None);
}

#[test]
fn without_stamps_the_texts_are_compared() {
    let plain = |text: &str, d, n| Held { text: text.into(), a: None, b: Seen::of([at(d, n)]) };
    for (x, y, expected) in [
        (
            "Matin\n\n- **09:10** a\n- **10:00** b",
            "Matin\n\n- **09:10** a\n- **09:30** c",
            Some("Matin\n\n- **09:10** a\n- **09:30** c\n- **10:00** b"),
        ),
        // Never cut inside an item.
        ("- **09:10** a\n  one", "- **09:10** a\n  two", Some("- **09:10** a\n  one\n- **09:10** a\n  two")),
        ("- **09:10** a\n  one\n  x", "- **09:10** a\n  one\n  y", Some("- **09:10** a\n  one\n  x\n- **09:10** a\n  one\n  y")),
        ("Libre", "- **09:10** a", Some("Libre\n\n- **09:10** a")),
        ("Libre\n\n- **09:10** a", "- **09:10** a\n- **09:20** b", Some("Libre\n\n- **09:10** a\n- **09:20** b")),
        ("- **09:10** a", "- **09:10** a\n- **09:20** b", Some("- **09:10** a\n- **09:20** b")),
        ("Un", "Deux", None),
    ] {
        assert_eq!(text(&plain(x, 1, 1), &plain(y, 2, 2)).as_deref(), expected, "{x:?} {y:?}");
    }
    // What says more than the text ends with counts as nothing said.
    let wrong = Held { a: Some(Ends { since: None, lines: vec![(at(1, 1), 3)] }), ..plain("Libre", 1, 1) };
    assert_eq!(text(&wrong, &plain("- **09:10** a", 2, 2)).as_deref(), Some("Libre\n\n- **09:10** a"));
}

/// Merged again, or with one of the two it was made of, nothing changes; and three texts give the same in any order.
#[test]
fn it_does_not_matter_how_often_nor_in_which_order() {
    let start = begun("- **08:00** a", at(1, 1));
    let x = start.line("- **09:00** b", at(1, 2));
    let y = start.line("- **10:00** c", at(2, 3));
    let z = start.line("- **11:00** d", at(3, 4)).line("- **12:00** e", at(3, 5));
    let edited = start.then("- **08:00** a (fait)", at(3, 6));
    for (x, y, z) in [(&x, &y, &z), (&x, &edited, &y)] {
        let xy = together(x, y).unwrap();
        for side in [x, y, &xy] {
            assert_eq!(together(&xy, side).map(|h| (h.text, h.a)), Some((xy.text.clone(), xy.a.clone())), "{side:?}");
        }
        let all = together(&xy, z).unwrap();
        for (one, two, three) in [(x, z, y), (y, z, x)] {
            let other = together(&together(one, two).unwrap(), three).unwrap();
            assert_eq!((&other.text, &other.a), (&all.text, &all.a));
        }
        for word in ["b", "c"] {
            assert!(all.text.contains(&format!("** {word}")), "{}", all.text);
        }
    }
}

/// A note may be as large as 1 MiB: its items are looked at once.
#[test]
fn a_note_of_one_mebibyte_is_put_together_at_once() {
    let many = (0..40_000).map(|i| format!("- **09:00** {i:08}")).collect::<Vec<_>>().join("\n");
    let start = begun(&many, at(1, 1));
    let (x, y) = (start.line("- **10:00** x", at(1, 2)), start.line("- **11:00** y", at(2, 3)));
    let began = std::time::Instant::now();
    for _ in 0..3 {
        assert!(text(&x, &y).unwrap().ends_with("x\n- **11:00** y"));
        ignore(start.then("Libre", at(1, 4)));
    }
    assert!(began.elapsed() < std::time::Duration::from_secs(5), "{:?}", began.elapsed());
    // Over the maximum once put together: left to the usual rule.
    let half = |mark: &str, s| begun(&format!("- **09:00** {}", mark.repeat(600_000)), s);
    assert_eq!(text(&half("a", at(1, 1)), &half("b", at(2, 2))), None);
}

fn ignore<T>(_: T) {}
