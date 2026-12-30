//! Choosing the still frame for DIV_RENDER_PNG.

use crate::{Document, Error};

impl Document {
    pub(crate) fn prepare_png_frame(&self) -> Result<(), Error> {
        const LIMIT_MS: u32 = 3000;
        self.begin_frame(0.0)?;
        let mut time = 0;
        while time < LIMIT_MS
            && (self.inner.animation_frames.borrow().has_finite()
                || self.with_engine(div_engine::Engine::has_finite_preview_animation)?)
        {
            time = (time + 16).min(LIMIT_MS);
            self.run_frame(f64::from(time), true)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::prelude::*;
    use div_style::{IterationCount, PlayState};
    use std::{cell::Cell, rc::Rc};

    fn app() -> App {
        let mut app = App::builder()
            .size(LogicalSize::new(64.0, 48.0))
            .build()
            .unwrap();
        // These tests exercise running animations even on a host that
        // requests reduced motion. Real apps keep their system preference.
        app.document().set_prefers_reduced_motion(false).unwrap();
        app.mount(|| view! { <div id="box" style="width:20px;height:20px;background:red"></div> })
            .unwrap();
        app
    }

    fn capture(app: &App, name: &str) {
        let path = std::env::temp_dir().join(format!("div-png-{name}-{}.png", std::process::id()));
        app.render_first_frame_to(&path).unwrap();
        let image = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(image, app.document().render_to_png_buffer().unwrap());
    }

    fn animate(app: &App, options: AnimationOptions) -> crate::AnimationId {
        app.document()
            .element_by_id("box")
            .unwrap()
            .unwrap()
            .animate(
                StyleProperty::Opacity,
                Keyframes::from_values(0.0_f32, 1.0),
                options,
            )
            .unwrap()
    }

    #[test]
    fn finite_callbacks_finish_and_cancel_in_request_order() {
        fn step(doc: &Document, turn: usize, seen: Rc<Cell<usize>>) {
            doc.request_finite_animation_frame(move |time| {
                assert_eq!(seen.get(), turn);
                assert_eq!(time, current_document().get_time().unwrap());
                seen.set(turn + 1);
                if turn < 3 {
                    step(&current_document(), turn + 1, seen);
                }
            });
        }
        let app = app();
        let seen = Rc::new(Cell::new(0));
        let doc = app.document();
        step(doc, 0, seen.clone());
        let cancelled = doc.request_finite_animation_frame(|_| panic!("cancelled"));
        doc.cancel_animation_frame(cancelled);
        capture(&app, "callbacks");
        assert_eq!(seen.get(), 4);
        assert!(!doc.has_animation_frame_callbacks());
    }

    #[test]
    fn css_entrance_reaches_the_same_image_as_a_static_box() {
        stylesheet!(fade {
            @keyframes appear { from { opacity: 0; } to { opacity: 1; } }
            #box { animation: appear 240ms linear; }
        });
        let app = app();
        let doc = app.document();
        let expected = doc.render_to_png_buffer().unwrap();
        doc.adopt_stylesheet(&fade::SHEET).unwrap();
        capture(&app, "css");
        assert_eq!(doc.get_time().unwrap(), 240.0);
        assert_eq!(doc.render_to_png_buffer().unwrap(), expected);
    }

    #[test]
    fn finite_and_looping_gifs_keep_different_frames() {
        let mut app = app();
        let once = crate::Image::from_bytes(include_bytes!(
            "../../../tests/fidelity/fixtures/animated-image-v1/once.gif"
        ))
        .unwrap();
        let looping = crate::Image::from_bytes(include_bytes!(
            "../../../tests/fidelity/fixtures/animated-image-v1/clock.gif"
        ))
        .unwrap();
        app.mount(|| {
            view! {
                <div>
                    <img src={once} style="display:block;width:16px;height:16px" />
                    <img src={looping} style="display:block;width:16px;height:16px" />
                </div>
            }
        })
        .unwrap();
        capture(&app, "gif");
        let bitmap = app.document().render_to_bitmap().unwrap();
        let pixel = |y: usize| {
            let at = y * bitmap.stride() + 4;
            &bitmap.pixels()[at..at + 3]
        };
        // animated-image-v1, "a second element after the end": once.gif
        // ends on colour 3 of the clock. The loop stays on colour 0.
        assert_eq!(pixel(1), [255, 255, 0]);
        assert_eq!(pixel(17), [255, 0, 0]);
    }

    #[test]
    fn a_delayed_entrance_finishes_while_a_loop_stays_at_its_start() {
        let app = app();
        let doc = app.document();
        let intro = animate(
            &app,
            AnimationOptions {
                duration_ms: 240.0,
                delay_ms: 80.0,
                fill: FillMode::Both,
                ..Default::default()
            },
        );
        let looping = animate(
            &app,
            AnimationOptions {
                duration_ms: 93.0,
                iterations: IterationCount::Infinite,
                ..Default::default()
            },
        );
        let frames = Rc::new(Cell::new(0));
        fn repeat(document: &Document, count: Rc<Cell<usize>>) {
            document.request_animation_frame(move |_| {
                count.set(count.get() + 1);
                repeat(&current_document(), count);
            });
        }
        repeat(doc, frames.clone());
        capture(&app, "mixed");
        assert!(doc.animation_state(intro).unwrap().finished);
        assert_eq!(doc.get_time().unwrap(), 320.0);
        assert_eq!(doc.animation_state(looping).unwrap().current_time_ms, 0.0);
        assert_eq!(frames.get(), 1);
        doc.begin_frame(336.0).unwrap();
        assert!(doc.animation_state(looping).unwrap().current_time_ms > 0.0);
        assert_eq!(frames.get(), 2);
    }

    #[test]
    fn a_finite_scroll_reaches_its_destination() {
        let mut app = app();
        app.mount(|| view! { <div style="height:300px"></div> })
            .unwrap();
        let root = app.document().document_element();
        root.smooth_scroll_to(0.0, 120.0, 100.0, Easing::Linear)
            .unwrap();
        capture(&app, "scroll");
        assert_eq!(root.scroll_top().unwrap(), 120.0);
    }

    #[test]
    fn the_limit_is_three_seconds_of_document_time() {
        let app = app();
        let id = animate(
            &app,
            AnimationOptions {
                duration_ms: 6000.0,
                ..Default::default()
            },
        );
        capture(&app, "long");
        assert_eq!(app.document().get_time().unwrap(), 3000.0);
        assert!(!app.document().animation_state(id).unwrap().finished);
    }

    #[test]
    fn paused_and_endless_effects_do_not_advance_the_clock() {
        let app = app();
        animate(
            &app,
            AnimationOptions {
                duration_ms: 240.0,
                play_state: PlayState::Paused,
                ..Default::default()
            },
        );
        animate(
            &app,
            AnimationOptions {
                duration_ms: 125.0,
                iterations: IterationCount::Infinite,
                ..Default::default()
            },
        );
        capture(&app, "still");
        assert_eq!(app.document().get_time().unwrap(), 0.0);
    }
}
