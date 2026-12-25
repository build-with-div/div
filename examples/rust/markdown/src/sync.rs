//! Which source line the text area shows at its top. A text area gives no
//! positions of its lines, so this counts how its lines wrap: its font is
//! monospaced.

/// Its width in the editor's font gives a character's.
pub const RULER: &str = "0000000000000000000000000000000000000000000000000000000000000000";
/// As in `app.css`.
pub const PADDING: f64 = 20.0;
pub const LINE_HEIGHT: f64 = 21.0;

/// The rows `line` takes in `columns`: it breaks after spaces, and inside a
/// word only when the word is longer than a row.
fn rows(line: &str, columns: usize) -> usize {
    let (mut rows, mut used) = (1, 0);
    for word in line.split_inclusive(' ') {
        let length = word.trim_end_matches(' ').chars().count();
        if used > 0 && used + length > columns {
            rows += 1;
            used = 0;
        }
        if length > columns {
            rows += (length - 1) / columns;
            used = (length - 1) % columns + 1;
        } else {
            used += length;
        }
        // Spaces hang at the end of a row.
        used += word.chars().count() - length;
    }
    rows
}

/// The line that is `rows_above` rows down, with the part of it above.
pub fn line_at(source: &str, columns: usize, rows_above: f64) -> f64 {
    let mut above = 0.0;
    for (number, line) in source.split('\n').enumerate() {
        let rows = rows(line, columns.max(1)) as f64;
        if above + rows > rows_above {
            return number as f64 + (rows_above - above) / rows;
        }
        above += rows;
    }
    source.split('\n').count() as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_lines_count_their_rows() {
        assert_eq!(rows("", 10), 1);
        assert_eq!(rows("aaaa bbbb cccc", 10), 2);
        assert_eq!(rows("aaaaaaaaaaaaaaaaaaaaa", 10), 3);
        assert_eq!(line_at("a\naaaa bbbb cccc\nb", 10, 2.0), 1.5);
        assert_eq!(line_at("a\naaaa bbbb cccc\nb", 10, 3.0), 2.0);
    }
}
