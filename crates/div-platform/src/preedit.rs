//! Forward the native input method's preview to its window.
use super::{window_recovery, Ime, ImeState};
use crate::{PlatformApplication, PlatformEvent};

impl ImeState {
    pub(super) fn deliver(&mut self, ime: Ime, app: &mut dyn PlatformApplication) -> bool {
        #[cfg(any(test, target_os = "linux", target_os = "windows"))]
        if self.defer_xim_clear(&ime) {
            return false;
        }
        let cursor = match &ime {
            Ime::Preedit(_, cursor) => *cursor,
            _ => None,
        };
        let events = self.events(ime);
        let redraw = !events.is_empty();
        for event in events {
            if let PlatformEvent::CompositionUpdate(text) = event {
                window_recovery::call(app, "an input method preview", |app| {
                    app.preedit(text, cursor)
                });
            } else {
                window_recovery::send(app, event);
            }
        }
        redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActionRequest, SoftwareFrame, TreeUpdate};

    #[derive(Default)]
    struct Recorder(Vec<(String, Option<(usize, usize)>)>);

    impl PlatformApplication for Recorder {
        fn event(&mut self, event: PlatformEvent) -> Result<(), String> {
            match event {
                PlatformEvent::CompositionStart => self.0.push(("start".into(), None)),
                PlatformEvent::CompositionUpdate(text) => self.0.push((text, None)),
                _ => unreachable!(),
            }
            Ok(())
        }
        fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) -> Result<(), String> {
            self.0.push((text, cursor));
            Ok(())
        }
        fn render(&mut self, _: f64) -> Result<SoftwareFrame, String> {
            unreachable!()
        }
        fn exit_requested(&self) -> bool {
            false
        }
        fn accessibility_update(&mut self) -> Result<TreeUpdate, String> {
            unreachable!()
        }
        fn accessibility_action(&mut self, _: ActionRequest) -> Result<(), String> {
            unreachable!()
        }
    }

    #[test]
    fn ime_forwards_each_utf8_cursor_even_when_only_the_cursor_changes() {
        let mut app = Recorder::default();
        let mut state = ImeState::default();
        state.focus_changed(true);
        state.deliver(Ime::Enabled, &mut app);
        for cursor in [Some((3, 3)), Some((0, 3)), None] {
            state.deliver(Ime::Preedit("日本".into(), cursor), &mut app);
        }
        assert_eq!(
            app.0,
            [
                ("start".into(), None),
                ("日本".into(), Some((3, 3))),
                ("日本".into(), Some((0, 3))),
                ("日本".into(), None)
            ]
        );
    }
}
