use super::{Ime, ImeState};
use crate::{ActionRequest, PlatformApplication, PlatformEvent, SoftwareFrame, TreeUpdate};

#[derive(Default)]
struct Log(Vec<PlatformEvent>);
impl PlatformApplication for Log {
    fn event(&mut self, e: PlatformEvent) -> Result<(), String> {
        self.0.push(e);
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
fn ime_xim_synthetic_clear_does_not_delete_the_preview_before_commit() {
    let mut state = ImeState::default();
    let mut log = Log::default();
    state.focus_changed(true);
    for e in [
        Ime::Enabled,
        Ime::Preedit("你好".into(), None),
        Ime::Preedit(String::new(), None),
        Ime::Commit("你好".into()),
    ] {
        state.deliver(e, &mut log);
    }
    assert_eq!(
        log.0,
        [
            PlatformEvent::CompositionStart,
            PlatformEvent::CompositionUpdate("你好".into()),
            PlatformEvent::CompositionEnd("你好".into())
        ]
    );
    assert!(!state.finish_clear(&mut log));
    log.0.clear();
    state.deliver(Ime::Preedit("に".into(), None), &mut log);
    state.deliver(Ime::Preedit(String::new(), None), &mut log);
    // The Windows recording contains two clears on Escape.
    state.deliver(Ime::Preedit(String::new(), None), &mut log);
    assert!(state.finish_clear(&mut log));
    assert!(!state.finish_clear(&mut log));
    assert_eq!(
        log.0,
        [
            PlatformEvent::CompositionStart,
            PlatformEvent::CompositionUpdate("に".into()),
            PlatformEvent::CompositionEnd(String::new())
        ]
    );
}
