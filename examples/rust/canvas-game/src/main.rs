//! Ember Catch: a small arcade game drawn on a `<canvas>` every frame.
//!
//! Embers and cinders fall; slide the basket with the arrow keys (or A and
//! D) to catch embers and dodge cinders. Space or Enter starts a round and
//! starts again after the game ends. The rules live in [`game`]; this file
//! wires them to the page: keyboard listeners on the document, and a frame
//! loop that feeds each frame's time to the fixed-step simulation and draws
//! the field between the last two steps.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `canvas-game.png` headlessly.
//!
//! Original work.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod game;

use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;

use div::canvas::CanvasFillRule;
use div::prelude::*;
use div::{CanvasRenderingContext2d, CanvasRenderingContext2dSettings, HtmlCanvasElement};
use div_components::register_fonts;
use game::{Game, Kind, Phase, BASKET_HEIGHT, BASKET_TOP, BASKET_WIDTH, HEIGHT, PIECE_SIZE, WIDTH};

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (640.0, 480.0);
/// The session's seed: the same seed plays the same rounds.
const SEED: u32 = 2025;

/// The field's colour.
const BACKGROUND: &str = "#101828";
/// The basket's colour.
const BASKET: &str = "#4dabf7";
/// An ember's colour.
const EMBER: &str = "#ffd43b";
/// A cinder's colour.
const CINDER: &str = "#ff6b6b";
/// The colour of the score and the card's text.
const TEXT: &str = "#f8f9fa";
/// The title and result card's colour.
const CARD: &str = "#1d2b45";
/// The card's rectangle: left, top, width, height.
const CARD_RECT: (f64, f64, f64, f64) = (90.0, 110.0, 300.0, 140.0);
/// The font of the score line.
const HUD_FONT: &str = "bold 16px Geist, sans-serif";

fn application_view(game: Rc<RefCell<Game>>) -> ViewNode {
    register_fonts(&current_document()).expect("the bundled fonts are valid");
    let canvas = field_canvas(game);
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:align-items="center"
            style:justify-content="center"
            style:gap="12px"
            style:width="100vw"
            style:height="100vh"
            style:font-family="Geist, sans-serif"
            style:font-size="13px"
            style:color="#ced4da"
            style:background-color="#0b1220"
        >
            {canvas}
            <div id="hint">"Left and Right (or A and D) move the basket. Space starts."</div>
        </div>
    }
}

/// The game's `<canvas>`, the keyboard listeners, and the frame loop.
fn field_canvas(game: Rc<RefCell<Game>>) -> HtmlCanvasElement {
    let document = current_document();
    let canvas = HtmlCanvasElement::create(&document).expect("a canvas element");
    let element = canvas.element().clone();
    element.set_attribute("id", "field").unwrap();
    canvas.set_width(WIDTH as u32).unwrap();
    canvas.set_height(HEIGHT as u32).unwrap();
    element
        .apply_style(&style!(
            "display: block; width: 480px; height: 360px; border-radius: 6px"
        ))
        .unwrap();

    {
        let game = game.clone();
        document
            .on("keydown", move |event: &Event| {
                let mut game = game.borrow_mut();
                match event.key() {
                    Some(Key::ArrowLeft) => game.left = true,
                    Some(Key::ArrowRight) => game.right = true,
                    Some(Key::Char(c)) if c.eq_ignore_ascii_case(&'a') => game.left = true,
                    Some(Key::Char(c)) if c.eq_ignore_ascii_case(&'d') => game.right = true,
                    Some(Key::Space | Key::Enter) => {
                        if !event.repeat {
                            game.start();
                        }
                    }
                    _ => return,
                }
                // The keys play the game; they do not scroll the page.
                event.prevent_default();
            })
            .unwrap();
    }
    {
        let game = game.clone();
        document
            .on("keyup", move |event: &Event| {
                let mut game = game.borrow_mut();
                match event.key() {
                    Some(Key::ArrowLeft) => game.left = false,
                    Some(Key::ArrowRight) => game.right = false,
                    Some(Key::Char(c)) if c.eq_ignore_ascii_case(&'a') => game.left = false,
                    Some(Key::Char(c)) if c.eq_ignore_ascii_case(&'d') => game.right = false,
                    _ => {}
                }
            })
            .unwrap();
    }

    let frame_loop = canvas
        .draw_every_frame(
            CanvasRenderingContext2dSettings::default(),
            move |context, time_ms| {
                let mut game = game.borrow_mut();
                let alpha = game.frame(time_ms);
                draw(context, &game, alpha);
            },
        )
        .expect("the canvas's 2D context");
    // The loop runs as long as the canvas does.
    std::mem::forget(frame_loop);
    canvas
}

/// Draws the field at blend factor `alpha` between the last two steps.
fn draw(context: &CanvasRenderingContext2d, game: &Game, alpha: f64) {
    context.set_fill_style(BACKGROUND);
    context.fill_rect(0.0, 0.0, WIDTH, HEIGHT);

    let half = PIECE_SIZE / 2.0;
    for piece in &game.pieces {
        let (x, y) = (piece.x, piece.y_at(alpha));
        context.begin_path();
        match piece.kind {
            Kind::Ember => {
                context.set_fill_style(EMBER);
                context
                    .arc(x + half, y + half, half - 1.0, 0.0, TAU, false)
                    .expect("a positive radius");
            }
            Kind::Cinder => {
                context.set_fill_style(CINDER);
                context.move_to(x + half, y);
                context.line_to(x + PIECE_SIZE, y + half);
                context.line_to(x + half, y + PIECE_SIZE);
                context.line_to(x, y + half);
                context.close_path();
            }
        }
        context.fill(CanvasFillRule::NonZero);
    }

    context.set_fill_style(BASKET);
    context.fill_rect(
        game.basket_at(alpha),
        BASKET_TOP,
        BASKET_WIDTH,
        BASKET_HEIGHT,
    );

    context.set_fill_style(TEXT);
    context.set_font(HUD_FONT);
    context.set_text_baseline("alphabetic");
    context.set_text_align("left");
    context.fill_text(&format!("Score {}", game.score), 12.0, 24.0, None);
    context.set_text_align("right");
    context.fill_text(&format!("Lives {}", game.lives), WIDTH - 12.0, 24.0, None);

    let lines: [String; 3] = match game.phase {
        Phase::Playing => return,
        Phase::Title => [
            "Ember Catch".to_owned(),
            "Catch the embers, dodge the cinders".to_owned(),
            "Press Space to start".to_owned(),
        ],
        Phase::Over => [
            "Game over".to_owned(),
            format!("Score {}, best {}", game.score, game.best),
            "Press Space to play again".to_owned(),
        ],
    };
    let (left, top, width, height) = CARD_RECT;
    context.set_fill_style(CARD);
    context.fill_rect(left, top, width, height);
    context.set_fill_style(TEXT);
    context.set_text_align("center");
    let middle = left + width / 2.0;
    context.set_font("bold 24px Geist, sans-serif");
    context.fill_text(&lines[0], middle, top + 48.0, None);
    context.set_font("15px Geist, sans-serif");
    context.fill_text(&lines[1], middle, top + 82.0, None);
    context.fill_text(&lines[2], middle, top + 112.0, None);
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Ember Catch")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(|| application_view(Rc::new(RefCell::new(Game::new(SEED)))))
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(|| application_view(Rc::new(RefCell::new(Game::new(SEED)))))?;
    app.render_png_to(16.0, "canvas-game.png")?;
    println!("Rendered canvas-game.png");
    Ok(())
}

#[cfg(test)]
mod tests {
    use div::testing::TestApp;
    use div::{KeyEventType, Modifiers};

    use super::*;

    /// An `rgba` pixel from a `#rrggbb` colour, fully opaque.
    fn opaque(hex: &str) -> [u8; 4] {
        let value = u32::from_str_radix(&hex[1..], 16).unwrap();
        [(value >> 16) as u8, (value >> 8) as u8, value as u8, 255]
    }

    fn context(app: &TestApp) -> CanvasRenderingContext2d {
        HtmlCanvasElement::from_element(&app.by_id("field"))
            .unwrap()
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .unwrap()
            .unwrap()
    }

    /// The canvas pixel at `(x, y)`, read back with `getImageData`.
    fn pixel(app: &TestApp, x: f64, y: f64) -> [u8; 4] {
        let data = context(app)
            .get_image_data(x as i32, y as i32, 1, 1)
            .unwrap();
        data.data()[..4].try_into().unwrap()
    }

    /// The rules' generator, written again from its definition (xorshift32
    /// with shifts 13, 17 and 5) so the test does not trust the game's.
    fn xorshift(state: &mut u32) -> u32 {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        *state
    }

    /// A piece as the rules spawn it: `x`, whether it is a cinder, and its
    /// speed, from three draws each.
    struct Spawn {
        x: f64,
        cinder: bool,
        speed: f64,
    }

    /// The first `count` pieces of round `round` of a session seeded with
    /// `seed`.
    fn spawns(seed: u32, round: u32, count: usize) -> Vec<Spawn> {
        let mut state = seed.wrapping_add(round.wrapping_mul(0x9E37_79B9));
        if state == 0 {
            state = 1;
        }
        (0..count)
            .map(|_| Spawn {
                x: f64::from(xorshift(&mut state) % 465),
                cinder: xorshift(&mut state) % 4 == 0,
                speed: f64::from(2 + xorshift(&mut state) % 2),
            })
            .collect()
    }

    /// The first step at which a piece spawned at step `spawned` falling at
    /// `speed` reaches the basket's top edge: its top starts at -16, moves
    /// in the step it appears, and touches the basket once below 320.
    fn arrival(spawned: u64, speed: f64) -> u64 {
        spawned - 1 + (336.0 / speed).floor() as u64 + 1
    }

    #[test]
    fn a_scripted_round_scores_ends_and_restarts() {
        let game = Rc::new(RefCell::new(Game::new(SEED)));
        let model = game.clone();
        let mut app =
            TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(move || application_view(model));
        let card_probe = (CARD_RECT.0 + 6.0, CARD_RECT.1 + 6.0);

        // The first frame only sets the clock: the title card shows.
        app.advance_frame(20.0);
        assert_eq!(game.borrow().phase, Phase::Title);
        assert_eq!(pixel(&app, card_probe.0, card_probe.1), opaque(CARD));
        assert_eq!(pixel(&app, 4.0, 352.0), opaque(BACKGROUND));
        assert_eq!(pixel(&app, 240.0, 342.0), opaque(BASKET));

        app.press(Key::Space);
        assert_eq!(game.borrow().phase, Phase::Playing);
        assert_eq!((game.borrow().score, game.borrow().lives), (0, 3));

        // 20 ms frames are two 10 ms steps each: step 30 brings the first
        // piece, which fell once in that step.
        app.advance_frames(15, 20.0);
        let expected = spawns(SEED, 1, 4);
        let first = &expected[0];
        assert!(!first.cinder, "the seed starts with an ember");
        {
            let game = game.borrow();
            assert_eq!(game.step, 30);
            assert_eq!(game.pieces.len(), 1);
            let piece = &game.pieces[0];
            assert_eq!(piece.kind, Kind::Ember);
            assert_eq!(piece.x, first.x);
            assert_eq!(piece.speed, first.speed);
            assert_eq!(piece.y, -16.0 + first.speed);
        }
        // The card is gone; at step 50 the ember has fallen 21 times. With
        // no time left over, a frame draws the step before the last one, so
        // the ember shows one fall higher.
        app.advance_frames(10, 20.0);
        let y = -16.0 + first.speed * 21.0;
        assert_eq!(game.borrow().pieces[0].y, y);
        assert_eq!(pixel(&app, card_probe.0, card_probe.1), opaque(BACKGROUND));
        let shown = y - first.speed;
        assert_eq!(pixel(&app, first.x + 8.0, shown + 8.0), opaque(EMBER));
        assert_eq!(pixel(&app, first.x + 8.0, shown - 1.0), opaque(BACKGROUND));
        assert_eq!(pixel(&app, first.x + 8.0, shown + 16.0), opaque(BACKGROUND));

        // Hold a direction key until the basket is under the ember: 4 px a
        // step, in an even number of steps.
        let target = (first.x + 8.0 - 32.0).clamp(0.0, 416.0);
        let dx = target - 208.0;
        let steps = 2.0 * (dx.abs() / 8.0).round();
        assert!(steps >= 4.0, "the script moves the basket: {steps}");
        let (key, sign) = if dx > 0.0 {
            (Key::ArrowRight, 1.0)
        } else {
            (Key::ArrowLeft, -1.0)
        };
        let document = app.document().clone();
        document
            .dispatch_key(KeyEventType::Down, key, Modifiers::NONE, false)
            .unwrap();
        // A 15 ms frame runs one step and leaves half a step: the basket is
        // drawn halfway between its last two positions, 2 px from the start.
        app.advance_frame(15.0);
        assert_eq!(game.borrow().basket_x, 208.0 + sign * 4.0);
        let drawn = 208.0 + sign * 2.0;
        let row = BASKET_TOP + 6.0;
        assert_eq!(pixel(&app, drawn - 1.0, row), opaque(BACKGROUND));
        assert_eq!(pixel(&app, drawn, row), opaque(BASKET));
        assert_eq!(pixel(&app, drawn + 63.0, row), opaque(BASKET));
        assert_eq!(pixel(&app, drawn + 64.0, row), opaque(BACKGROUND));
        // 5 ms more completes the second step, with nothing left over.
        app.advance_frame(5.0);
        app.advance_frames(((steps - 2.0) / 2.0) as usize, 20.0);
        document
            .dispatch_key(KeyEventType::Up, key, Modifiers::NONE, false)
            .unwrap();
        let basket = (208.0 + sign * 4.0 * steps).clamp(0.0, 416.0);
        let moved_until = 50 + steps as u64;
        {
            let game = game.borrow();
            assert_eq!(game.step, moved_until);
            assert_eq!(game.basket_x, basket);
        }
        assert!(
            first.x < basket + 64.0 && basket < first.x + 16.0,
            "the basket is under the ember"
        );
        // Drawn one step behind: where the last step started.
        let shown = (208.0 + sign * 4.0 * (steps - 1.0)).clamp(0.0, 416.0);
        assert_eq!(pixel(&app, shown, row), opaque(BASKET));
        assert_eq!(pixel(&app, shown - 1.0, row), opaque(BACKGROUND));

        // Run to the step before the catch. At score 0 a piece comes every
        // 45 steps; none of the later ones may reach the basket first.
        let caught_at = arrival(30, first.speed);
        for (index, later) in expected.iter().enumerate().skip(1) {
            let spawned = 30 + 45 * index as u64;
            assert!(
                arrival(spawned, later.speed) > caught_at + 1
                    || !(later.x < basket + 64.0 && basket < later.x + 16.0),
                "piece {index} stays out of the way"
            );
        }
        let before = (caught_at - 1 - moved_until) / 2;
        app.advance_frames(before as usize, 20.0);
        assert!(game.borrow().step < caught_at);
        assert_eq!(game.borrow().score, 0);
        let score_area = |app: &TestApp| context(app).get_image_data(8, 4, 120, 28).unwrap();
        let score_zero = score_area(&app);
        app.advance_frame(20.0);
        {
            let game = game.borrow();
            assert!(game.step >= caught_at);
            assert_eq!((game.score, game.lives), (1, 3));
            assert!(game.pieces.iter().all(|piece| piece.x != first.x));
        }
        // The score is canvas text: it changed, and it is drawn in the text
        // colour on the field.
        let score_one = score_area(&app);
        assert_ne!(score_zero.data(), score_one.data(), "the score was redrawn");
        assert!(
            score_one
                .data()
                .chunks_exact(4)
                .any(|pixel| pixel == opaque(TEXT)),
            "the score's glyphs are drawn in the text colour"
        );
        assert_eq!(pixel(&app, 8.0, 4.0), opaque(BACKGROUND));

        // Left alone, the basket lets embers land: the round ends.
        let mut frames = 0;
        while game.borrow().phase == Phase::Playing {
            app.advance_frame(20.0);
            frames += 1;
            assert!(frames < 20_000, "the round ended");
        }
        {
            let game = game.borrow();
            assert_eq!(game.phase, Phase::Over);
            assert_eq!(game.lives, 0);
            assert!(game.score >= 1);
            assert_eq!(game.best, game.score);
        }
        app.advance_frame(20.0);
        assert_eq!(pixel(&app, card_probe.0, card_probe.1), opaque(CARD));

        // Space starts round 2 from a fresh field, with its own pieces.
        app.press(Key::Space);
        {
            let game = game.borrow();
            assert_eq!(
                (game.phase, game.round, game.score, game.lives),
                (Phase::Playing, 2, 0, 3)
            );
            assert_eq!(game.basket_x, 208.0);
            assert!(game.pieces.is_empty());
        }
        app.advance_frame(20.0);
        assert_eq!(pixel(&app, card_probe.0, card_probe.1), opaque(BACKGROUND));
        app.advance_frames(14, 20.0);
        let first = &spawns(SEED, 2, 1)[0];
        let game = game.borrow();
        assert_eq!(game.step, 30);
        assert_eq!(game.pieces.len(), 1);
        assert_eq!(game.pieces[0].x, first.x);
        assert_eq!(game.pieces[0].speed, first.speed);
    }

    #[test]
    fn frames_run_fixed_steps_and_a_stall_is_capped() {
        let mut game = Game::new(7);
        game.frame(0.0);
        assert_eq!(game.frame(500.0), 0.0, "the title card does not step");
        assert_eq!(game.step, 0);
        game.start();
        // A one-second stall feeds at most 250 ms: 25 steps.
        assert_eq!(game.frame(1500.0), 0.0);
        assert_eq!(game.step, 25);
        // 12 ms: one step, and a fifth of the next.
        assert_eq!(game.frame(1512.0), 0.2);
        assert_eq!(game.step, 26);
        // 8 ms more completes it.
        assert_eq!(game.frame(1520.0), 0.0);
        assert_eq!(game.step, 27);
    }

    #[test]
    fn held_keys_move_the_basket_within_the_field() {
        let mut game = Game::new(7);
        game.start();
        game.left = true;
        for _ in 0..60 {
            game.update();
        }
        assert_eq!(game.basket_x, 0.0, "52 steps reach the left wall");
        game.left = false;
        game.right = true;
        game.update();
        assert_eq!(game.basket_x, 4.0);
        assert_eq!(game.basket_at(0.5), 2.0);
    }
}
