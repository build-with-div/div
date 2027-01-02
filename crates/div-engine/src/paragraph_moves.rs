//! The edges of a paragraph among laid-out lines, for the keys that move the
//! caret there (`text_caret.rs` and `editing_moves.rs`).

/// The first line of the paragraph with `line`, or its last if `forward`.
/// `ends` tells whether a paragraph ends with a line; the `last` line always
/// ends one.
pub(crate) fn edge_line(
    ends: impl Fn(usize) -> bool,
    last: usize,
    line: usize,
    forward: bool,
) -> usize {
    if forward {
        (line..last).find(|line| ends(*line)).unwrap_or(last)
    } else {
        (0..line)
            .rev()
            .find(|line| ends(*line))
            .map_or(0, |line| line + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines 0 and 1 are a paragraph, and 2 and 3 to 5 are others.
    #[test]
    fn a_paragraph_reaches_to_the_lines_that_end_one() {
        let ends = |line| [1, 2].contains(&line);
        for (line, first, last) in [(0, 0, 1), (1, 0, 1), (2, 2, 2), (3, 3, 5), (5, 3, 5)] {
            let found = [false, true].map(|forward| edge_line(ends, 5, line, forward));
            assert_eq!(found, [first, last], "{line}");
        }
    }
}
