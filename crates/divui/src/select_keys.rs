//! Typing in a drop-down select: the engine finds the option (`div_engine`'s
//! `select_keys`), this makes `input` and `change` of it.

use std::time::Instant;

use div_dom::FormControlRole;
use div_engine::NodeHandle;

use crate::document::Document;
use crate::{Error, Event, Modifiers};

impl Document {
    /// Text typed while a closed select has the focus. A space only belongs
    /// to it after other characters; else it is the key that opens the list.
    pub(crate) fn select_text(&self, target: NodeHandle, text: &str) -> Result<bool, Error> {
        let typed = self.with_engine(|engine| {
            engine
                .control_state(target)
                .ok()
                .flatten()
                .is_some_and(|control| {
                    control.role == FormControlRole::Select && !control.disabled && !control.open
                })
                && (text != " " || engine.types_in_select(target, Instant::now()))
        })?;
        if !typed || text.chars().any(char::is_control) {
            return Ok(false);
        }
        for character in text.chars() {
            let now = Instant::now();
            if self.with_engine_mut(|engine| engine.type_in_select(target, character, now))? {
                for name in ["input", "change"] {
                    self.dispatch_to(target, &Event::keyboard(name, 0, None, Modifiers::NONE))?;
                }
            }
        }
        Ok(true)
    }
}
