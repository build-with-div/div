//! `accesskey`: Alt with a letter, as pinned Windows Chromium 147 handles it
//! (`tests/fidelity/fixtures/access-key-v1/chromium-windows.json`, recorded
//! by `tools/qualification/capture_access_key_oracle.py`).
//!
//! - Alt, or Alt with Shift, and a letter or digit that an element's
//!   `accesskey` names, in either case, after the key's `keydown`, even a
//!   cancelled one. No `keypress` follows.
//! - When several elements share the key, the last in tree order.
//! - A label focuses its control. A text field or a `select` takes focus
//!   only. Any other element that can take focus takes it, as from the
//!   keyboard, and is clicked with `detail` 0 at (0, 0). An element that
//!   can't take focus is only clicked. A disabled control does nothing.
//!
//! On macOS Option alone types characters, so Control is held with it, as in
//! the browsers there
//! (<https://developer.mozilla.org/docs/Web/HTML/Reference/Global_attributes/accesskey>).
//! The letter is the one of the key's code, as Option gives the key another
//! character.

use div_dom::FormControlRole;
use div_engine::{FocusOrigin, NodeHandle};

use crate::{Document, Error, Modifiers};

impl Document {
    /// Run the access key that `key` names with `modifiers`, after its
    /// `keydown`. Returns whether one ran.
    pub(crate) fn run_access_key(
        &self,
        key_code: i32,
        key: &str,
        modifiers: Modifiers,
    ) -> Result<bool, Error> {
        let mac = self.inner.mac_keys.get();
        if !modifiers.contains(Modifiers::ALT)
            || modifiers.contains(Modifiers::CTRL) != mac
            || modifiers.contains(Modifiers::META)
        {
            return Ok(false);
        }
        let mut characters = key.chars();
        let of_the_code = u8::try_from(key_code)
            .ok()
            .filter(|code| mac && matches!(code, b'0'..=b'9' | b'A'..=b'Z'));
        let letter = match (of_the_code, characters.next(), characters.next()) {
            (Some(code), ..) => char::from(code),
            (None, Some(letter), None) => letter,
            _ => return Ok(false),
        };
        if !letter.is_alphanumeric() {
            return Ok(false);
        }
        let Some(element) = self.access_key_element(letter)? else {
            return Ok(false);
        };
        self.access_key_action(element, modifiers)?;
        Ok(true)
    }

    /// The last element in tree order whose `accesskey` names `letter`.
    fn access_key_element(&self, letter: char) -> Result<Option<NodeHandle>, Error> {
        let letter: String = letter.to_lowercase().collect();
        self.with_engine(|engine| {
            let mut found = None;
            let mut stack = vec![engine.root()];
            while let Some(node) = stack.pop() {
                if let Ok(Some(keys)) = engine.attribute(node, "accesskey") {
                    // HTML's access key is the first token that is one
                    // character.
                    let key = keys.split_ascii_whitespace().find(|token| {
                        let mut characters = token.chars();
                        characters.next().is_some() && characters.next().is_none()
                    });
                    if key.is_some_and(|key| key.to_lowercase() == letter) {
                        found = Some(node);
                    }
                }
                let mut children = engine.children(node).unwrap_or_default();
                children.reverse();
                stack.extend(children);
            }
            found
        })
    }

    fn access_key_action(&self, element: NodeHandle, modifiers: Modifiers) -> Result<(), Error> {
        let (disabled, role, labeled, focusable) = self.with_engine(|engine| {
            let role = engine
                .control_state(element)
                .ok()
                .flatten()
                .map(|state| state.role);
            let labeled = engine
                .labeled_control(element)
                .ok()
                .flatten()
                .filter(|_| engine.local_name(element) == Ok(Some("label")));
            (
                engine.is_effectively_disabled(element).unwrap_or(false),
                role,
                labeled,
                engine.can_focus(element).unwrap_or(false),
            )
        })?;
        if disabled {
            return Ok(());
        }
        if let Some(control) = labeled {
            return self.focus_by_access_key(control);
        }
        let focus_only = matches!(
            role,
            Some(
                FormControlRole::TextInput
                    | FormControlRole::TextArea
                    | FormControlRole::DateInput
                    | FormControlRole::Select
            )
        );
        if focusable {
            self.focus_by_access_key(element)?;
            if focus_only {
                return Ok(());
            }
        }
        if self.target_is_live(element)? {
            self.dispatch_keyboard_click(element, modifiers)?;
        }
        Ok(())
    }

    fn focus_by_access_key(&self, element: NodeHandle) -> Result<(), Error> {
        if self.with_engine(|engine| engine.can_focus(element))?? {
            self.change_focus(Some(element), FocusOrigin::Keyboard)?;
        }
        Ok(())
    }
}
