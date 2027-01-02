//! The keyboard in date and time fields. The engine keeps their parts
//! (`div_engine`'s `date_fields`); this turns keys into its edits and a new
//! value into `input` and `change`.

use div_dom::DateKey;
use div_engine::NodeHandle;

use crate::document::Document;
use crate::{Error, Modifiers};

impl Document {
    /// Tab goes through a field's parts before it leaves the field.
    pub(crate) fn tab_in_date_field(
        &self,
        target: NodeHandle,
        forward: bool,
    ) -> Result<bool, Error> {
        if !self.target_is_live(target)? {
            return Ok(false);
        }
        self.with_engine_mut(|engine| engine.move_in_date_field(target, forward))
    }

    /// A key that moves or steps in a field, or clears a part of it.
    pub(crate) fn date_field_key(
        &self,
        target: NodeHandle,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        if [Modifiers::ALT, Modifiers::CTRL, Modifiers::META]
            .into_iter()
            .any(|held| modifiers.contains(held))
        {
            return Ok(false);
        }
        let key = match (key_code, key) {
            (37, _) | (_, "ArrowLeft") => DateKey::Previous,
            (38, _) | (_, "ArrowUp") => DateKey::Up,
            (39, _) | (_, "ArrowRight") => DateKey::Next,
            (40, _) | (_, "ArrowDown") => DateKey::Down,
            (8 | 46, _) | (_, "Backspace" | "Delete") => DateKey::Clear,
            _ => return Ok(false),
        };
        self.press_date_key(target, key)
    }

    /// Text typed into a field.
    pub(crate) fn date_field_text(&self, target: NodeHandle, text: &str) -> Result<bool, Error> {
        let mut used = false;
        for character in text.chars() {
            used |= self.press_date_key(target, DateKey::Character(character))?;
        }
        Ok(used)
    }

    fn press_date_key(&self, target: NodeHandle, key: DateKey) -> Result<bool, Error> {
        if !self.target_is_live(target)? {
            return Ok(false);
        }
        let changed = self.with_engine_mut(|engine| engine.press_date_key(target, key))?;
        if changed == Some(true) {
            self.notify_control_activation(target)?;
        }
        Ok(changed.is_some())
    }

    /// Where date fields read the time on this computer's clock, in seconds
    /// since 1970. A test can set a date of its own.
    #[doc(hidden)]
    pub fn set_local_time(&self, local_time: fn() -> i64) -> Result<(), Error> {
        self.with_engine_mut(|engine| {
            engine.set_local_time(local_time);
            Ok(())
        })
    }

    /// The texts a date or time field shows, and the index of the one that is
    /// edited.
    #[cfg(feature = "testing")]
    #[doc(hidden)]
    pub fn date_field_parts(
        &self,
        field: &crate::Element,
    ) -> Result<(Vec<String>, Option<usize>), Error> {
        self.update_all()?;
        let handle = field.handle;
        self.with_engine(|engine| {
            let parts = engine.shown_date_parts(handle)?;
            Ok((
                parts.iter().map(|part| part.text.clone()).collect(),
                parts.iter().position(|part| part.current),
            ))
        })?
    }
}
