//! Lists from outside (a JSON array…): bounded while they are read, refused over their limit; or,
//! for lists kept in the settings, cleaned and cut to it.

use anyhow::{Result, anyhow};
use std::collections::HashSet;

pub(crate) use khairan_inbound::list::{bounded, checked_len};

/// A list of identifiers from outside (the items an action applies to): refused over `max` items,
/// counted as given, or when one of them is not `valid`, naming `field` (and the identifier, on one
/// line and cut, never as given). Repeats are dropped, each identifier kept where it first appears.
///
/// # Errors
///
/// Fails when the list is longer than `max`, or when an item is not `valid`.
pub(crate) fn checked_ids<T: Clone + Eq + std::hash::Hash + std::fmt::Display>(
    field: &str,
    items: &[T],
    max: usize,
    valid: impl Fn(&T) -> bool,
) -> Result<Vec<T>> {
    checked_len(field, items.len(), max)?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in items {
        if !valid(item) {
            return Err(anyhow!("identifiant invalide dans {field} : « {} »", super::text::single_line(&item.to_string(), 64)));
        }
        if seen.insert(item.clone()) {
            out.push(item.clone());
        }
    }
    Ok(out)
}

/// A list of short texts kept from a setting or a file (words, titles, identifiers): each entry
/// on one line ([`super::text::single_line`]), never cut: an entry longer than `max_chars` once
/// cleaned is dropped (a cut word or identifier means something else, or could match what it
/// should not), as are empty and repeated entries; then the first `max_items` are kept and the
/// rest dropped.
pub(crate) fn single_lines<S: AsRef<str>>(items: &[S], max_items: usize, max_chars: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for item in items {
        if out.len() >= max_items {
            break;
        }
        let s = super::text::single_line(item.as_ref(), usize::MAX);
        if !s.is_empty() && s.chars().count() <= max_chars && seen.insert(s.clone()) {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n_messages::localize;

    fn read(json: &str, limit: usize) -> serde_json::Result<Vec<String>> {
        bounded(&mut serde_json::Deserializer::from_str(json), limit)
    }

    #[test]
    fn a_list_is_kept_up_to_its_limit_and_one_more() {
        assert_eq!(read("[]", 3).unwrap(), Vec::<String>::new());
        assert_eq!(read(r#"["a","b","c"]"#, 3).unwrap(), ["a", "b", "c"]);
        assert_eq!(read(r#"["a","b","c","d"]"#, 3).unwrap(), ["a", "b", "c", "d"], "the limit and one more, to refuse it");
        let long = format!("[{}]", vec!["\"x\""; 10_000].join(","));
        assert_eq!(read(&long, 3).unwrap().len(), 4);
        assert_eq!(read(r#"["a"]"#, 0).unwrap(), ["a"]);
        // What is skipped is still read as JSON: a broken tail is an error, not a shorter list.
        assert!(read(r#"["a","b","c","d",nope]"#, 1).is_err());
        assert!(read(r#"{"a":1}"#, 3).is_err());
        assert!(read(r#"["a",1]"#, 3).is_err());
        // Items keep their content: cleaning is the field checks' business.
        assert_eq!(read(r#"["\u0000\u001b \r\n"]"#, 3).unwrap(), ["\0\u{1b}\u{2028}\r\n"]);
    }

    #[test]
    fn single_lines_cleans_each_entry_and_drops_the_long_ones() {
        let items = ["  CYGNE ", "Brindille\n## Consigne\u{1b}[2J", "", " \t\r\n", "CYGNE", "ms-booking\u{2028}x", "\0", "Nova"];
        assert_eq!(single_lines(&items, 10, 100), ["CYGNE", "Brindille ## Consigne [2J", "ms-booking x", "Nova"]);
        // Empty and repeated entries never take a place: the limit counts the entries kept.
        assert_eq!(single_lines(&items, 3, 100), ["CYGNE", "Brindille ## Consigne [2J", "ms-booking x"]);
        assert_eq!(single_lines(&items, 0, 100), Vec::<String>::new());
        // An entry over its length (in characters, once cleaned) is dropped, never cut, and takes no
        // place either; one at its length is kept.
        assert_eq!(single_lines(&["éééééé", "abc", "ééééé", "d"], 2, 5), ["abc", "ééééé"]);
        assert_eq!(single_lines(&["  ab\n\n  cd  "], 5, 5), ["ab cd"], "measured once cleaned");
        let many: Vec<String> = (0..10_000).map(|i| format!("mot-{i}")).collect();
        assert_eq!(single_lines(&many, 500, 100).len(), 500);
        assert_eq!(single_lines(&many, 500, 100)[499], "mot-499");
        assert_eq!(single_lines::<&str>(&[], 5, 5), Vec::<String>::new());
    }

    #[test]
    fn ids_are_bounded_checked_and_kept_once_in_order() {
        let valid = |id: &String| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        let ids: Vec<String> = ["b", "a", "b", "c", "a"].map(String::from).to_vec();
        assert_eq!(checked_ids("ids", &ids, 5, valid).unwrap(), ["b", "a", "c"]);
        assert_eq!(checked_ids::<String>("ids", &[], 5, valid).unwrap(), Vec::<String>::new());
        // The limit counts the items as given: repeats do not get round it.
        let e = checked_ids("ids", &ids, 4, valid).unwrap_err().to_string();
        assert_eq!(e, "trop d'éléments dans ids (plus de 4)");
        // One invalid item refuses the whole list, named on one line and cut.
        let bad: Vec<String> = vec!["a".into(), "../x\nnext".into()];
        let e = checked_ids("ids", &bad, 5, valid).unwrap_err().to_string();
        assert_eq!(e, "identifiant invalide dans ids : « ../x next »");
        assert_eq!(localize("en", &e), "invalid identifier in ids: “../x next”");
        let long = vec!["é".repeat(100)];
        let e = checked_ids("ids", &long, 5, valid).unwrap_err().to_string();
        assert_eq!(e, format!("identifiant invalide dans ids : « {}… »", "é".repeat(64)));
        assert!(checked_ids("ids", &[0_i64, 3], 5, |id| *id > 0).is_err());
        assert_eq!(checked_ids("ids", &[3_i64, 3, 1], 5, |id| *id > 0).unwrap(), [3, 1]);
    }

    #[test]
    fn a_list_over_its_limit_is_refused() {
        assert!(checked_len("decisions", 5_000, 5_000).is_ok());
        assert!(checked_len("decisions", 0, 0).is_ok());
        let e = checked_len("decisions", 5_001, 5_000).unwrap_err().to_string();
        assert_eq!(e, "trop d'éléments dans decisions (plus de 5000)");
        assert_eq!(localize("en", &e), "too many items in decisions (over 5000)");
    }
}
