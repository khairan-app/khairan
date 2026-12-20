//! Comma-separated values from outside (a Granola export, `inbound::granola`): RFC 4180 records,
//! fields between double quotes holding separators, line breaks and doubled quotes. The separator
//! is the comma, or the semicolon when the first line holds more of them (spreadsheets set to
//! French write those).

use anyhow::{Result, bail};

/// Most fields in one record.
pub(crate) const MAX_FIELDS: usize = 200;

/// The records of `text`, each a list of fields; empty lines are skipped. At most `max_records`
/// records are read, and the second value says whether more were left out.
///
/// # Errors
///
/// Refuses a quote left open at the end, and a record of more than [`MAX_FIELDS`] fields.
pub(crate) fn records(text: &str, max_records: usize) -> Result<(Vec<Vec<String>>, bool)> {
    let first = text.lines().next().unwrap_or_default();
    let sep = if first.matches(';').count() > first.matches(',').count() { ';' } else { ',' };
    let mut out: Vec<Vec<String>> = vec![];
    let mut record: Vec<String> = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    let end_record = |record: &mut Vec<String>, field: &mut String, out: &mut Vec<Vec<String>>| -> Result<bool> {
        record.push(std::mem::take(field));
        if record.len() > MAX_FIELDS {
            bail!("fichier CSV invalide : plus de {MAX_FIELDS} colonnes");
        }
        let fields = std::mem::take(record);
        if !(fields.len() == 1 && fields[0].trim().is_empty()) {
            if out.len() == max_records {
                return Ok(false);
            }
            out.push(fields);
        }
        Ok(true)
    };
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        match c {
            '"' if field.is_empty() => quoted = true,
            c if c == sep => {
                record.push(std::mem::take(&mut field));
                if record.len() > MAX_FIELDS {
                    bail!("fichier CSV invalide : plus de {MAX_FIELDS} colonnes");
                }
            }
            '\r' => {}
            '\n' => {
                if !end_record(&mut record, &mut field, &mut out)? {
                    return Ok((out, true));
                }
            }
            _ => field.push(c),
        }
    }
    if quoted {
        bail!("fichier CSV invalide : guillemet non fermé");
    }
    if !field.is_empty() || !record.is_empty() {
        let more = !end_record(&mut record, &mut field, &mut out)?;
        return Ok((out, more));
    }
    Ok((out, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_fields_hold_separators_line_breaks_and_quotes() {
        let text = "title,notes\r\n\"Point, Cygne\",\"Ligne 1\nLigne \"\"2\"\"\"\n\nSimple,\n";
        let (r, more) = records(text, 10).unwrap();
        assert!(!more);
        assert_eq!(r, [vec!["title", "notes"], vec!["Point, Cygne", "Ligne 1\nLigne \"2\""], vec!["Simple", ""]]);
    }

    #[test]
    fn semicolons_when_the_first_line_has_more_of_them() {
        let (r, _) = records("titre;date\nA, B;2026-10-05", 10).unwrap();
        assert_eq!(r, [vec!["titre", "date"], vec!["A, B", "2026-10-05"]]);
    }

    #[test]
    fn limits_and_refusals() {
        let (r, more) = records("a\nb\nc\n", 2).unwrap();
        assert_eq!((r.len(), more), (2, true));
        let (r, more) = records("a\nb", 2).unwrap();
        assert_eq!((r.len(), more), (2, false));
        assert!(records("a,\"b\n", 10).unwrap_err().to_string().contains("guillemet"));
        assert!(records(&",".repeat(MAX_FIELDS), 10).unwrap_err().to_string().contains("colonnes"));
        assert_eq!(records("", 10).unwrap().0.len(), 0);
    }
}
