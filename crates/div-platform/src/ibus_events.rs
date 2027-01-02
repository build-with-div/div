#[cfg(any(test, target_os = "linux"))]
use super::Ime;
use super::ImeState;
use crate::PlatformEvent;

/// XIM may report a replayed accelerator (Ctrl+A is SOH) as a commit.
pub(super) fn shortcut(text: &str) -> bool {
    matches!(text.as_bytes(), [0..=8 | 11..=12 | 14..=31 | 127])
}

impl ImeState {
    pub(super) fn cancel_preview(&mut self) -> Vec<PlatformEvent> {
        if std::mem::take(&mut self.composing) {
            vec![PlatformEvent::CompositionEnd(String::new())]
        } else {
            vec![]
        }
    }
}

#[cfg(any(test, target_os = "linux"))]
pub(super) fn preview(text: String, cursor: u32) -> Ime {
    let offset = text
        .char_indices()
        .nth(cursor as usize)
        .map_or(text.len(), |(i, _)| i);
    Ime::Preedit(text, Some((offset, offset)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibus_another_preview_can_follow_escape_or_commit() {
        let mut ime = ImeState::default();
        ime.focus_changed(true);
        ime.events(Ime::Enabled);
        for value in ["日本", "你好"] {
            for commit in [false, true] {
                let update = preview(value.into(), 1);
                assert!(matches!(update, Ime::Preedit(_, Some((3, 3)))));
                assert!(
                    matches!(ime.events(update).as_slice(), [PlatformEvent::CompositionStart, PlatformEvent::CompositionUpdate(s)] if s == value)
                );
                let end = if commit { value } else { "" };
                assert!(
                    matches!(ime.events(Ime::Commit(end.into())).as_slice(), [PlatformEvent::CompositionEnd(s)] if s == end)
                );
                assert!(ime.cancel_preview().is_empty());
            }
        }
    }

    #[test]
    fn ibus_cancel_does_not_commit_the_next_shortcut() {
        let mut ime = ImeState::default();
        ime.focus_changed(true);
        ime.events(Ime::Enabled);
        ime.events(Ime::Preedit("にほん".into(), Some((9, 9))));
        ime.events(Ime::Preedit(String::new(), None));
        let events = ime.events(Ime::Commit("\u{1}".into()));
        assert!(
            matches!(events.as_slice(), [PlatformEvent::CompositionEnd(s)] if s.is_empty()),
            "{events:?}"
        );
    }
}
