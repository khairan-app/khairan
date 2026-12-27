//! The values devices exchange (JSON without floating-point numbers) and their digests.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use std::fmt;

/// What names a value: `-` for no value, else the first 32 hexadecimal digits of the SHA-256 of its
/// canonical text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Digest(String);

impl Digest {
    /// The digest of no value (an absent path, `null`).
    pub(crate) fn none() -> Digest {
        Digest("-".into())
    }

    pub(crate) fn of(value: &Value) -> Digest {
        if value.is_null() { Digest::none() } else { Digest(hex_prefix(canonical(value).as_bytes(), 16)) }
    }

    /// Those of the texts `text[..end]`, for each of `ends`, which go up: `text` is read once.
    pub(crate) fn of_prefixes(text: &str, ends: &[usize]) -> Vec<Digest> {
        // As `canonical` writes a text, one piece at a time: a character is escaped the same wherever it is.
        let mut hash = Sha256::new();
        hash.update(b"\"");
        let mut done = 0;
        let digest = |end: &usize| {
            let piece = Value::from(&text[done..*end]).to_string();
            hash.update(&piece.as_bytes()[1..piece.len() - 1]);
            done = *end;
            let mut whole = hash.clone();
            whole.update(b"\"");
            Digest(whole.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect())
        };
        ends.iter().map(digest).collect()
    }

    pub(crate) fn is_none(&self) -> bool {
        self.0 == "-"
    }

    /// Its first bits, as a number; zero for that of no value.
    pub(crate) fn start(&self) -> u64 {
        self.0.get(..8).and_then(|start| u64::from_str_radix(start, 16).ok()).unwrap_or(0)
    }
}

impl fmt::Display for Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The first `bytes` bytes of the SHA-256 of `data`, in hexadecimal.
pub(crate) fn hex_prefix(data: &[u8], bytes: usize) -> String {
    Sha256::digest(data).iter().take(bytes).map(|b| format!("{b:02x}")).collect()
}

/// The text of `value` with the keys of every object sorted: the same on every device, whatever the
/// order they were written in.
pub(crate) fn canonical(value: &Value) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn write(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_unstable();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(&Value::String(key.clone()), out);
                out.push(':');
                if let Some(v) = map.get(key) {
                    write(v, out);
                }
            }
            out.push('}');
        }
        Value::Array(list) => {
            out.push('[');
            for (i, v) in list.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(v, out);
            }
            out.push(']');
        }
        // `Display` of the scalars is their JSON text.
        scalar => out.push_str(&scalar.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_digest_does_not_depend_on_the_order_of_the_keys() {
        let a: Value = serde_json::from_str(r#"{"b":[{"z":1,"a":"é\n"}],"a":null}"#).unwrap();
        let b: Value = serde_json::from_str(r#"{"a":null,"b":[{"a":"é\n","z":1}]}"#).unwrap();
        assert_eq!(canonical(&a), r#"{"a":null,"b":[{"a":"é\n","z":1}]}"#);
        assert_eq!(Digest::of(&a), Digest::of(&b));
        // What other versions of Khairan find too.
        assert_eq!(Digest::of(&a).to_string(), "fedbb539a5a6446932d60e1953084442");
        assert_ne!(Digest::of(&json!("1")), Digest::of(&json!(1)));
        assert_ne!(Digest::of(&json!([])), Digest::of(&json!("")));
    }

    #[test]
    fn no_value_has_its_own_digest() {
        assert_eq!(Digest::of(&Value::Null), Digest::none());
        assert!(Digest::none().is_none() && !Digest::of(&json!("")).is_none());
    }
}
