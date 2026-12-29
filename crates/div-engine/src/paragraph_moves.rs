//! The edges of a paragraph among laid-out lines, for the keys that move the
//! caret there (`text_caret.rs` and `editing_moves.rs`).

/// The first line of the paragraph with `line`, or its last if `forward`.
/// `ends` tells whether a paragraph ends with a line; the `last` line always
/// ends one.
fn edge_line(ends: impl Fn(usize) -> bool, last: usize, line: usize, forward: bool) -> usize {
    if forward {
        (line..last).find(|line| ends(*line)).unwrap_or(last)
    } else {
        (0..line)
            .rev()
            .find(|line| ends(*line))
            .map_or(0, |line| line + 1)
    }
}

/// Where the caret goes from `line`: to the edge of its paragraph, or from
/// there to that of the next one in the same direction. `edge` gives the place
/// of a line's edge on that side, and `from` is the caret's.
pub(crate) fn paragraph_edge<P: PartialEq>(
    ends: impl Fn(usize) -> bool,
    edge: impl Fn(usize) -> P,
    last: usize,
    line: usize,
    from: P,
    forward: bool,
) -> P {
    let own = edge_line(&ends, last, line, forward);
    let place = edge(own);
    let next = if forward {
        Some(own + 1).filter(|line| *line <= last)
    } else {
        own.checked_sub(1)
    };
    match next {
        Some(next) if place == from => edge(edge_line(&ends, last, next, forward)),
        _ => place,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines of ten places each: 0 and 1 are a paragraph, 2 and 3 to 5 others.
    #[test]
    fn a_move_stops_at_every_edge_of_a_paragraph() {
        let ends = |line| [1, 2].contains(&line);
        let go = |line: usize, from: usize, forward: bool| {
            let edge = |line: usize| line * 10 + if forward { 9 } else { 0 };
            paragraph_edge(ends, edge, 5, line, from, forward)
        };
        for (line, from, back, on) in [
            (0, 0, 0, 19),
            (0, 4, 0, 19),
            (1, 19, 0, 29),
            (2, 20, 0, 29),
            (2, 25, 20, 29),
            (2, 29, 20, 59),
            (3, 30, 20, 59),
            (5, 55, 30, 59),
            (5, 59, 30, 59),
        ] {
            assert_eq!((go(line, from, false), go(line, from, true)), (back, on));
        }
    }
}
