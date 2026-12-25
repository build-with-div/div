//! The blinking of the focused text field's caret in a window. Headless
//! documents have no clock of their own, so their caret stays shown.

use crate::Document;
use std::time::{Duration, Instant};

/// When the caret is next shown or hidden.
#[derive(Debug, Default)]
pub(crate) struct CaretBlink {
    phase: Option<Phase>,
}

#[derive(Debug)]
struct Phase {
    /// The caret position this phase belongs to: a caret that moves is shown
    /// for a whole interval again.
    generation: u64,
    interval: Duration,
    next: Instant,
    visible: bool,
}

impl CaretBlink {
    /// Show or hide the caret if it is time, and return when it is next.
    /// `interval` is asked for when a caret appears.
    pub(crate) fn advance(
        &mut self,
        document: &Document,
        now: Instant,
        interval: impl FnOnce() -> Option<Duration>,
    ) -> Option<Instant> {
        let generation = document
            .with_engine(div_engine::Engine::caret_generation)
            .ok()
            .flatten();
        let Some(generation) = generation else {
            self.phase = None;
            return None;
        };
        if self
            .phase
            .as_ref()
            .is_none_or(|phase| phase.generation != generation)
        {
            self.phase = interval().map(|interval| Phase {
                generation,
                interval,
                next: now + interval,
                visible: true,
            });
        }
        let phase = self.phase.as_mut()?;
        if now >= phase.next {
            phase.visible = !phase.visible;
            phase.next = now + phase.interval;
            let visible = phase.visible;
            // A borrowed document is handling something else; the next turn
            // sets the caret.
            let _ = document.with_engine_mut(|engine| Ok(engine.set_caret_visible(visible)));
        }
        Some(phase.next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Element;

    /// How many pixels of the field are painted in the caret's colour.
    fn caret_pixels(document: &Document) -> usize {
        let bitmap = document.render_to_bitmap().unwrap();
        bitmap
            .pixels()
            .chunks_exact(4)
            .filter(|pixel| pixel[..3] == [255, 0, 0])
            .count()
    }

    #[test]
    fn the_caret_blinks_and_a_key_shows_it_again() {
        let document = Document::new(200, 60).unwrap();
        let field = Element::create(&document, "input").unwrap();
        field.set_style("color", "#f00").unwrap();
        field.set_style("outline-style", "none").unwrap();
        document.body().append_child(&field).unwrap();
        let mut blink = CaretBlink::default();
        let interval = || Some(Duration::from_millis(500));
        let start = Instant::now();
        assert_eq!(blink.advance(&document, start, interval), None);

        field.focus().unwrap();
        let shown = caret_pixels(&document);
        assert!(shown > 0);
        let at = |milliseconds| start + Duration::from_millis(milliseconds);
        assert_eq!(blink.advance(&document, at(0), interval), Some(at(500)));
        assert_eq!(blink.advance(&document, at(499), interval), Some(at(500)));
        assert_eq!(caret_pixels(&document), shown);
        assert_eq!(blink.advance(&document, at(500), interval), Some(at(1000)));
        assert_eq!(caret_pixels(&document), 0);
        assert_eq!(blink.advance(&document, at(1000), interval), Some(at(1500)));
        assert_eq!(caret_pixels(&document), shown);

        blink.advance(&document, at(1500), interval);
        assert_eq!(caret_pixels(&document), 0);
        document.dispatch_text_input(" ").unwrap();
        assert_eq!(caret_pixels(&document), shown);
        assert_eq!(blink.advance(&document, at(1600), interval), Some(at(2100)));
        assert_eq!(caret_pixels(&document), shown);

        // A selection has no caret, and neither has a field without the focus.
        document
            .dispatch_key(
                crate::KeyEventType::Down,
                crate::Key::Char('a'),
                crate::Modifiers::CTRL,
                false,
            )
            .unwrap();
        assert_eq!(blink.advance(&document, at(1700), interval), None);
        field.blur().unwrap();
        assert_eq!(blink.advance(&document, at(1800), interval), None);
    }
}
