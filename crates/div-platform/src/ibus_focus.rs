//! A context belongs to one uninterrupted focus on a single editor.
//! Dropping it also discards every pending response, including late commits.
use std::time::{Duration, Instant};

// Preserve the original KeyEvent, including the text composed by winit's
// XKB state. Never synthesize text from the keysym sent to the engine.
pub(super) fn unconsumed<T>(event: T, process: impl FnOnce(&T) -> bool) -> Option<T> {
    (!process(&event)).then_some(event)
}

#[derive(Default)]
pub(super) struct Focus {
    pub owner: Option<u128>,
    retry_after: Option<Instant>,
}

impl Focus {
    pub fn change(&mut self, owner: Option<u128>, now: Instant) -> bool {
        if owner == self.owner {
            return false;
        }
        self.owner = owner;
        owner.is_some() && self.retry_after.is_none_or(|deadline| now >= deadline)
    }

    pub fn failed(&mut self, now: Instant) {
        self.retry_after = Some(now + Duration::from_secs(2));
    }
}

// X11 Lock and Mod2 are absent from winit's ModifiersState. Do not
// forward pointer buttons or replace winit's event-time shortcut state.
pub(super) fn mask(m: crate::Modifiers, locks: u16, release: bool) -> u32 {
    (u32::from(locks) & 0x12)
        | (m.shift as u32)
        | ((m.control as u32) << 2)
        | ((m.alt as u32) << 3)
        | ((m.meta as u32) << 6)
        | ((release as u32) << 30)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibus_unhandled_dead_and_compose_keys_retain_winit_text() {
        use winit::keyboard::{Key, NamedKey};
        let keys: [(Key, Option<&str>); 5] = [
            (Key::Dead(Some('´')), None),
            (Key::Character("é".into()), Some("é")),
            (Key::Named(NamedKey::Compose), None),
            (Key::Character("o".into()), None),
            (Key::Character("e".into()), Some("œ")),
        ];
        let text: String = keys
            .into_iter()
            .filter_map(|key| unconsumed(key, |_| false))
            .filter_map(|(_, text)| text)
            .collect();
        assert_eq!(text, "éœ");
    }

    #[test]
    fn ibus_restart_waits_for_new_focus_and_limits_retries() {
        let mut focus = Focus::default();
        let now = Instant::now();
        let later = now + Duration::from_secs(3);
        assert!(focus.change(Some(1), now));
        focus.failed(now);
        assert!(!focus.change(None, now));
        assert!(!focus.change(Some(1), now));
        assert!(!focus.change(Some(1), later));
        assert!(focus.change(Some(2), later));
        assert!(!focus.change(None, later));
        assert!(focus.change(Some(1), later));
    }

    #[test]
    fn ibus_locks_are_independent_of_shortcuts_and_mouse_buttons() {
        let m = crate::Modifiers {
            shift: true,
            control: true,
            ..Default::default()
        };
        assert_eq!(mask(m, 0xffff, true), 0x40000017);
        assert_eq!(mask(m, 2, false), 7);
        assert_eq!(mask(m, 16, false), 21);
    }
}
