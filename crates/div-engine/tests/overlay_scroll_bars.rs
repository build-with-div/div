//! When the overlay scroll bars of macOS show, and for how long. How they look
//! is compared with Chrome in `crates/divui/tests/mac_scrollbars_oracle.rs`.

use div_compositor::SoftwareCompositor;
use div_dom::{ElementTag, ScrollBarLook};
use div_engine::{Engine, NodeHandle, PointerEventKind};
use div_geometry::{Length, ViewportMetrics};
use div_style::{Display, Overflow, RendererStyleValue};

const SIZE: (f32, f32) = (200.0, 100.0);

struct Page {
    engine: Engine,
    scroller: NodeHandle,
}

impl Page {
    /// A white page with a box that scrolls down.
    fn new() -> Self {
        let metrics = ViewportMetrics::from_logical_size(240.0, 140.0, 1.0).unwrap();
        let mut engine = Engine::new(metrics).unwrap();
        engine.set_scroll_bar_look(ScrollBarLook::MacOverlay);
        let root = engine.root();
        let scroller = block(&mut engine, root, SIZE.0, SIZE.1);
        let scrolls = RendererStyleValue::OverflowY(Overflow::Auto);
        engine.set_renderer_style(scroller, scrolls).unwrap();
        block(&mut engine, scroller, 50.0, 1000.0);
        engine.scene().unwrap();
        Self { engine, scroller }
    }

    fn scroll(&mut self, y: f64) {
        self.engine.scroll_to(self.scroller, 0.0, y).unwrap();
    }

    fn mouse(&mut self, x: f32, y: f32) {
        let moves = PointerEventKind::Move;
        self.engine.pointer_event(1, moves, x, y).unwrap();
    }

    /// How dark the thumb is at a time, and how many pixels wide.
    fn thumb_at(&mut self, time_ms: f64) -> (u8, usize) {
        self.engine.set_animation_time(time_ms).unwrap();
        let scene = self.engine.scene().unwrap();
        let frame = SoftwareCompositor::default().render(&scene).unwrap();
        let row = 12 * frame.stride;
        let darkness = |x: usize| 255 - frame.pixels[row + 4 * x];
        // A track is much lighter than a thumb.
        let bar = (SIZE.0 as usize - 16..SIZE.0 as usize).map(darkness);
        let bar: Vec<u8> = bar.collect();
        let darkest = bar.iter().copied().max().unwrap();
        let wide = bar.iter().filter(|&&at| at > darkest / 2).count();
        (darkest, if darkest == 0 { 0 } else { wide })
    }
}

fn block(engine: &mut Engine, parent: NodeHandle, w: f32, h: f32) -> NodeHandle {
    let node = engine.create_native_element(ElementTag::Div).unwrap();
    for value in [
        RendererStyleValue::Display(Display::Block),
        RendererStyleValue::Width(Length::px(w)),
        RendererStyleValue::Height(Length::px(h)),
    ] {
        engine.set_renderer_style(node, value).unwrap();
    }
    engine.append_child(parent, node).unwrap();
    node
}

#[test]
fn a_bar_shows_while_its_box_scrolls_and_fades_after_half_a_second() {
    let mut page = Page::new();
    assert_eq!(page.thumb_at(0.0), (0, 0), "nothing scrolled yet");
    assert!(!page.engine.is_animating());
    page.scroll(5.0);
    assert!(page.engine.is_animating());
    assert_eq!(page.thumb_at(100.0), (128, 7));
    page.scroll(6.0);
    assert_eq!(page.thumb_at(500.0), (128, 7));
    assert_eq!(page.thumb_at(999.0), (128, 7), "not yet half a second");
    let (half, _) = page.thumb_at(1125.0);
    assert!(
        (62..=66).contains(&half),
        "{half} in the middle of the fade"
    );
    assert_eq!(page.thumb_at(1250.0), (0, 0));
    assert!(!page.engine.is_animating(), "the window can rest");
}

#[test]
fn the_mouse_keeps_a_bar_and_makes_it_wide() {
    let mut page = Page::new();
    page.scroll(5.0);
    page.thumb_at(0.0);
    page.mouse(195.0, 12.0);
    assert_eq!(page.thumb_at(16.0).1, 7);
    let (_, half) = page.thumb_at(141.0);
    assert!((8..=10).contains(&half), "{half} wide halfway");
    assert_eq!(page.thumb_at(266.0).1, 11);
    assert!(!page.engine.is_animating(), "it stays without more frames");
    assert_eq!(page.thumb_at(9000.0).1, 11);
    // It keeps its width until it is gone.
    page.mouse(20.0, 12.0);
    assert!(page.engine.is_animating());
    assert_eq!(page.thumb_at(9010.0).1, 11);
    assert_eq!(page.thumb_at(9509.0).1, 11);
    assert_eq!(page.thumb_at(9760.0), (0, 0));
    page.scroll(6.0);
    assert_eq!(page.thumb_at(9800.0), (128, 7), "the next one begins thin");
}

#[test]
fn a_hidden_bar_is_not_there_for_the_mouse() {
    let mut page = Page::new();
    page.mouse(195.0, 12.0);
    assert_eq!(page.thumb_at(0.0), (0, 0));
    for event in [PointerEventKind::Down, PointerEventKind::Up] {
        page.engine.pointer_event(1, event, 195.0, 90.0).unwrap();
        assert!(!page.engine.holds_scroll_bar());
    }
    assert_eq!(page.thumb_at(300.0), (0, 0));
    page.scroll(1.0);
    page.thumb_at(310.0);
    let down = PointerEventKind::Down;
    page.engine.pointer_event(1, down, 195.0, 90.0).unwrap();
    assert!(page.engine.holds_scroll_bar());
}

/// The setting "Click in the scroll bar to", and the Option key with it.
#[test]
fn option_turns_the_press_on_the_track_around() {
    let mut page = Page::new();
    for (jumps, option, expected) in [
        (false, false, false),
        (false, true, true),
        (true, false, true),
        (true, true, false),
    ] {
        page.engine.set_scroll_bar_track_jumps(jumps);
        for shift in [false, true] {
            let found = page.engine.scroll_bar_jumps_with(shift, option);
            assert_eq!(found, expected, "{jumps} {option} {shift}");
        }
    }
    page.engine.set_scroll_bar_look(ScrollBarLook::Fluent);
    assert!(page.engine.scroll_bar_jumps_with(true, false));
    assert!(!page.engine.scroll_bar_jumps_with(false, true));
}
