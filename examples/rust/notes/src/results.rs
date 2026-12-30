//! Both the list and its empty state use the same search. While the set
//! of matches stays the same, only the edited row needs to follow its text.
use super::*;

impl PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.text.id() == other.text.id()
    }
}

pub(super) fn matching(notes: Notes) -> div::Memo<Vec<Note>> {
    create_memo(move || notes.found())
}
