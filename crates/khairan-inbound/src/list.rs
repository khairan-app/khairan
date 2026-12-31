//! Lists from outside (a JSON array…): bounded while they are read, refused over their limit.

use anyhow::{Result, anyhow};
use serde::{Deserialize, Deserializer};

/// A list of at most `limit` items is kept whole; a longer one is kept up to `limit + 1` items and
/// the rest is skipped without being kept, for [`checked_len`] to refuse it: an input cannot make
/// the reader hold more than that, whatever it declares. Used through a
/// `#[serde(deserialize_with = "…")]` wrapper that names the limit.
///
/// # Errors
///
/// Fails when the value is not a list, or when an item cannot be read.
pub fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D, limit: usize) -> Result<Vec<T>, D::Error> {
    struct Bounded<T>(usize, std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Bounded<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a list")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut out = Vec::new();
            while out.len() <= self.0 {
                match seq.next_element()? {
                    Some(x) => out.push(x),
                    None => return Ok(out),
                }
            }
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(out)
        }
    }
    d.deserialize_seq(Bounded(limit, std::marker::PhantomData))
}

/// Refuses a list of more than `max` items.
///
/// # Errors
///
/// Fails when `len` is above `max`, naming `field`.
pub fn checked_len(field: &str, len: usize, max: usize) -> Result<()> {
    if len > max {
        return Err(anyhow!("trop d'éléments dans {field} (plus de {max})"));
    }
    Ok(())
}
