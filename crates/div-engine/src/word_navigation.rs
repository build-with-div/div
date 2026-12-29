//! Word movement in desktop text controls. Chrome on Windows stops before
//! the next word or punctuation, including the asterisk in "Buy *fresh*".
use super::{after_spaces, line_range, word_move};
use crate::{ControlState, Engine};

impl Engine {
    /// Use Windows forward word stops in text controls. Standalone engines
    /// default to word ends. This does not change the range of word deletion.
    pub fn set_windows_word_navigation(&mut self, enabled: bool) {
        self.windows_word_navigation = enabled;
    }
}

pub(crate) fn forward(control: &mut ControlState, extend: bool) {
    let from = control.selection_focus;
    let value = &control.value;
    let to = next_start(value, from, control.password);
    control.user_select(if extend { control.selection_anchor } else { to }, to);
}

fn next_start(value: &str, from: usize, password: bool) -> usize {
    if password {
        return value.len();
    }
    let end = line_range(value, from).1;
    let next = after_spaces(value, from, end);
    if next != from || from == end {
        return if from == end && end < value.len() {
            end + 1
        } else {
            next
        };
    }
    after_spaces(value, word_move(value, from, true, false), end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_word_stops_do_not_cross_lines_or_reveal_passwords() {
        let value = "Buy *fresh* bread\nNext";
        assert_eq!(next_start(value, 0, false), 4);
        assert_eq!(next_start(value, 4, false), 5);
        assert_eq!(next_start(value, 12, false), 17);
        assert_eq!(next_start(value, 17, false), 18);
        assert_eq!(next_start(value, 0, true), value.len());
        assert_eq!(super::super::word_deletion(value, 0, true, false), 3);
    }
}
