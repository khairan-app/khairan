//! Spreadsheet text (xlsx, xlsb through `calamine`, ods through `ods`), cell by cell.

use super::MAX_FILE_CHARS;
use anyhow::{Context, Result, bail};

/// Excel counts days up to 31 December 9999.
const EXCEL_DAYS: f64 = 2_958_466.0;

/// Spreadsheet text, row by row, counted in characters.
#[derive(Default)]
pub(super) struct SheetText {
    pub(super) out: String,
    chars: usize,
    line: String,
    line_chars: usize,
    line_cells: usize,
    /// Row of the current sheet being written (`None`: no cell yet in this sheet).
    row: Option<u32>,
}

impl SheetText {
    fn push(&mut self, s: &str) {
        self.chars += s.chars().count();
        self.out.push_str(s);
    }

    fn cell(&mut self, text: &str) {
        let text = text.replace(['\n', '\t'], " ");
        self.line_chars += text.chars().count() + 3;
        self.line_cells += 1;
        self.line.push_str(&text);
        self.line.push_str(" | ");
    }

    fn end_row(&mut self) {
        let line = std::mem::take(&mut self.line);
        (self.line_chars, self.line_cells) = (0, 0);
        let line = line.trim_end_matches([' ', '|']);
        if !line.trim().is_empty() {
            self.push(line);
            self.push("\n");
        }
    }

    fn full(&self) -> bool {
        self.chars + self.line_chars >= MAX_FILE_CHARS
    }

    /// One cell of sheet `name`, in reading order; `true`: cap reached, stop reading.
    pub(super) fn put(&mut self, name: &str, (r, col): (u32, u32), value: &str) -> bool {
        if self.row != Some(r) {
            match self.row {
                Some(_) => self.end_row(),
                None => self.push(&format!("### Feuille « {name} »\n")),
            }
            self.row = Some(r);
        }
        // Empty cells in between (a few at most) to keep the alignment.
        for _ in self.line_cells..(col as usize).min(self.line_cells + 26) {
            self.cell("");
        }
        self.cell(value);
        if self.full() {
            self.end_row();
            return true;
        }
        false
    }

    /// End of a sheet (nothing written if it had no cell).
    pub(super) fn end_sheet(&mut self) {
        if self.row.take().is_some() {
            self.end_row();
            self.push("\n");
        }
    }

    /// Sheet read cell by cell, with no dense grid; `true`: cap reached.
    fn stream(&mut self, name: &str, mut next: impl FnMut() -> Option<((u32, u32), calamine::Data)>) -> bool {
        while let Some((pos, value)) = next() {
            if self.put(name, pos, &cell_text(&value)) {
                return true;
            }
        }
        self.end_sheet();
        false
    }
}

/// Text of a cell. Excel keeps a date as a number of days, a time as a part of a day, and only the
/// format of the cell says so (#1488): `2027-01-08`, `2026-12-26T09:30:00`, `09:30:00`, and
/// `36:30:00` for a duration. What Excel itself cannot show as a date stays a number.
fn cell_text(value: &calamine::Data) -> String {
    let calamine::Data::DateTime(date) = value else { return value.to_string() };
    let days = date.as_f64();
    if !(0.0..EXCEL_DAYS).contains(&days) {
        return value.to_string();
    }
    if date.is_duration() {
        let seconds = (days * 86_400.0).round();
        return format!("{:02}:{:02}:{:02}", (seconds / 3_600.0).floor(), (seconds % 3_600.0 / 60.0).floor(), seconds % 60.0);
    }
    let (year, month, day, hour, minute, second, _) = date.to_ymd_hms_milli();
    let time = format!("{hour:02}:{minute:02}:{second:02}");
    if days < 1.0 {
        time
    } else if (hour, minute, second) == (0, 0, 0) {
        format!("{year}-{month:02}-{day:02}")
    } else {
        format!("{year}-{month:02}-{day:02}T{time}")
    }
}

/// Text of a workbook, stopped as soon as the cap is reached (`true`: cut).
pub(super) fn spreadsheet_text(bytes: &[u8]) -> Result<(String, bool)> {
    use calamine::{Reader, Sheets, open_workbook_auto_from_rs};
    // Legacy Excel (BIFF in a compound file), whatever the extension: calamine builds the whole
    // grid while opening it, with 16-bit rows and columns (65,536 × 65,536 cells from a few
    // hundred bytes), and has no cell-by-cell reader for it.
    if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        bail!("ancien format Excel (.xls) non pris en charge : enregistrez le classeur en .xlsx");
    }
    // OpenDocument, whatever the extension: calamine reads every sheet into a dense grid while
    // opening it (repeated rows and columns expanded, up to 100 million cells).
    if super::ods::is_ods(bytes) {
        return super::ods::ods_text(bytes);
    }
    let mut wb = open_workbook_auto_from_rs(std::io::Cursor::new(bytes.to_vec())).context("classeur illisible")?;
    let mut t = SheetText::default();
    // xlsx and xlsb (picked from the content, not the extension): cell by cell.
    // `worksheet_range` would build the dense grid between the first and the last cell
    // (A1 and XFD1048576: 17 billion cells).
    macro_rules! stream_sheet {
        ($book:expr, $name:expr) => {{
            let Ok(mut cells) = $book.worksheet_cells_reader($name) else { continue };
            let next = || cells.next_cell().ok().flatten().map(|c| (c.get_position(), calamine::Data::from(c.get_value().clone())));
            if t.stream($name, next) {
                return Ok((t.out, true));
            }
        }};
    }
    for name in wb.sheet_names() {
        match &mut wb {
            Sheets::Xlsx(x) => stream_sheet!(x, &name),
            Sheets::Xlsb(x) => stream_sheet!(x, &name),
            // Legacy Excel and OpenDocument are handled above, never as a dense grid.
            _ => bail!("classeur illisible"),
        }
    }
    Ok((t.out, false))
}
