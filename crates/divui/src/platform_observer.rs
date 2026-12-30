//! Observe a delivered desktop event once, including cursor-aware previews.
use super::App;
use div_platform::PlatformEvent;

impl App {
    pub(super) fn observe_platform_event(&mut self, event: PlatformEvent) {
        if let Some(handler) = self.platform_event_handler.as_mut() {
            crate::context::run_callback(
                &self.document,
                || "a platform event handler".into(),
                || handler(&event),
            );
        }
    }

    pub(super) fn deliver_preedit(
        &mut self,
        text: String,
        cursor: Option<(usize, usize)>,
    ) -> Result<(), String> {
        self.document
            .dispatch_preedit(&text, cursor)
            .map_err(|error| error.to_string())?;
        self.observe_platform_event(PlatformEvent::CompositionUpdate(text));
        Ok(())
    }
}
