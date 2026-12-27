//! Table rows and the row of dashes under the header.

use super::Align;

/// The source of each cell in a row. A `|` with a backslash before it is
/// text, also inside a code span.
pub fn cells(row: &str) -> Vec<String> {
    let row = row.trim();
    let row = row.strip_prefix('|').unwrap_or(row);
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut characters = row.chars().peekable();
    let mut ended = false;
    while let Some(character) = characters.next() {
        ended = false;
        match character {
            '\\' if characters.peek() == Some(&'|') => {
                characters.next();
                cell.push('|');
            }
            '\\' => {
                cell.push('\\');
                if let Some(next) = characters.next() {
                    cell.push(next);
                }
            }
            '|' => {
                cells.push(std::mem::take(&mut cell).trim().to_owned());
                ended = true;
            }
            other => cell.push(other),
        }
    }
    if !ended {
        cells.push(cell.trim().to_owned());
    }
    cells
}

/// The columns' alignment, when `line` is a row such as `| :-- | --: |`.
pub fn delimiter_row(line: &str) -> Option<Vec<Align>> {
    let line = line.trim();
    if !line.contains('-') || !line.bytes().all(|b| b"|-: \t".contains(&b)) {
        return None;
    }
    // One column needs a `|`: `---` alone is a heading's underline.
    if !line.contains('|') && !line.contains(':') {
        return None;
    }
    cells(line)
        .iter()
        .map(|cell| {
            let left = cell.starts_with(':');
            let dashes = cell.strip_prefix(':').unwrap_or(cell);
            let right = dashes.ends_with(':');
            let dashes = dashes.strip_suffix(':').unwrap_or(dashes);
            if dashes.is_empty() || !dashes.bytes().all(|b| b == b'-') {
                return None;
            }
            Some(match (left, right) {
                (true, true) => Align::Center,
                (true, false) => Align::Left,
                (false, true) => Align::Right,
                (false, false) => Align::None,
            })
        })
        .collect()
}
