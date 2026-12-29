//! Canvas board: draw on a `<canvas>` with the mouse.
//!
//! Pick a tool in the toolbar (or press V, R, O, L, P) and drag on the board
//! to draw rectangles, ellipses, lines and freehand strokes; with Text, click
//! and type, and Enter or Escape ends the text. With Select,
//! click a shape to select it and drag it to move it; drag the empty board
//! to pan. The middle button pans with any tool, and the wheel zooms about
//! the cursor. Ctrl+Z undoes, Ctrl+Y or Ctrl+Shift+Z redoes, Delete removes
//! the selected shape, and 0 resets the view. Save PNG asks where to write
//! the drawing.
//!
//! With the `linux` or `windows` feature it opens a window; without one it
//! renders `canvas-board.png` headlessly.

// A release build with a window opens no console on Windows.
#![cfg_attr(
    all(feature = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod board;

use std::cell::RefCell;
use std::f64::consts::TAU;
use std::rc::Rc;

use board::{Board, Kind, Tool, COLORS, TEXT_LINE, TEXT_SIZE};
use div::prelude::*;
use div::{
    CanvasRenderingContext2d, CanvasRenderingContext2dSettings, HtmlCanvasElement, Modifiers,
};
use div_components::register_fonts;

/// The window's size in CSS pixels.
const SIZE: (f64, f64) = (1200.0, 800.0);

/// The signals the toolbar shows, kept in step with the board.
#[derive(Clone, Copy)]
struct Shown {
    tool: Signal<Tool>,
    color: Signal<&'static str>,
    status: Signal<String>,
}

impl Shown {
    fn sync(&self, board: &Board) {
        if self.tool.get() != board.tool {
            self.tool.set(board.tool);
        }
        if self.color.get() != board.color {
            self.color.set(board.color);
        }
        let status = board.status();
        if self.status.get() != status {
            self.status.set(status);
        }
    }
}

fn application_view(board: Rc<RefCell<Board>>) -> ViewNode {
    register_fonts(&current_document()).expect("the bundled fonts are valid");
    let shown = Shown {
        tool: create_signal(board.borrow().tool),
        color: create_signal(board.borrow().color),
        status: create_signal(board.borrow().status()),
    };
    let canvas = board_canvas(board.clone(), shown);
    let saved_canvas = canvas.clone();
    let select_tool = tool_button(Tool::Select, &board, shown);
    let rectangle_tool = tool_button(Tool::Rectangle, &board, shown);
    let ellipse_tool = tool_button(Tool::Ellipse, &board, shown);
    let line_tool = tool_button(Tool::Line, &board, shown);
    let pen_tool = tool_button(Tool::Pen, &board, shown);
    let text_tool = tool_button(Tool::Text, &board, shown);
    let color_0 = color_button("Black", COLORS[0], &board, shown);
    let color_1 = color_button("Red", COLORS[1], &board, shown);
    let color_2 = color_button("Green", COLORS[2], &board, shown);
    let color_3 = color_button("Blue", COLORS[3], &board, shown);
    let color_4 = color_button("Orange", COLORS[4], &board, shown);
    let act = {
        let board = board.clone();
        move |f: fn(&mut Board)| {
            let mut board = board.borrow_mut();
            f(&mut board);
            shown.sync(&board);
        }
    };
    let (undo, redo, clear, reset) = (act.clone(), act.clone(), act.clone(), act);
    view! {
        <div
            style:display="flex"
            style:flex-direction="column"
            style:width="100vw"
            style:height="100vh"
            style:font-family="Geist, sans-serif"
            style:font-size="13px"
            style:background-color="#ffffff"
        >
            <div
                id="toolbar"
                style:display="flex"
                style:flex-wrap="wrap"
                style:flex-shrink="0"
                style:align-items="center"
                style:gap="6px"
                style:box-sizing="border-box"
                style:min-height="52px"
                style:padding="6px 12px"
                style:border-bottom="1px solid #dee2e6"
                style:background-color="#f8f9fa"
            >
                {select_tool}
                {rectangle_tool}
                {ellipse_tool}
                {line_tool}
                {pen_tool}
                {text_tool}
                <div style:width="12px"></div>
                {color_0}
                {color_1}
                {color_2}
                {color_3}
                {color_4}
                <div style:width="12px"></div>
                <button id="undo" style:padding="6px 8px" style:white-space="nowrap" style:flex-shrink="0" style:border="1px solid #ced4da" style:border-radius="6px" style:background-color="#ffffff" on:click={move |_| undo(Board::undo)}>"Undo"</button>
                <button id="redo" style:padding="6px 8px" style:white-space="nowrap" style:flex-shrink="0" style:border="1px solid #ced4da" style:border-radius="6px" style:background-color="#ffffff" on:click={move |_| redo(Board::redo)}>"Redo"</button>
                <button id="clear" style:padding="6px 8px" style:white-space="nowrap" style:flex-shrink="0" style:border="1px solid #ced4da" style:border-radius="6px" style:background-color="#ffffff" on:click={move |_| clear(Board::clear)}>"Clear"</button>
                <button id="reset-view" style:padding="6px 8px" style:white-space="nowrap" style:flex-shrink="0" style:border="1px solid #ced4da" style:border-radius="6px" style:background-color="#ffffff" on:click={move |_| reset(Board::reset_view)}>"Reset view"</button>
                <button id="save" style:padding="6px 8px" style:white-space="nowrap" style:flex-shrink="0" style:border="1px solid #ced4da" style:border-radius="6px" style:background-color="#ffffff" on:click={move |_| save_png(&saved_canvas, shown)}>"Save PNG"</button>
            </div>
            <div id="board" style:position="relative" style:flex-grow="1" style:min-height="0px" style:overflow="hidden">
                {canvas}
                <div
                    id="status"
                    role="status"
                    style:position="absolute"
                    style:right="12px"
                    style:bottom="12px"
                    style:max-width="60%"
                    style:box-sizing="border-box"
                    style:padding="4px 10px"
                    style:border="1px solid #dee2e6"
                    style:border-radius="6px"
                    style:background-color="#f8f9fa"
                    style:color="#495057"
                    style:white-space="nowrap"
                    style:overflow="hidden"
                    style:text-overflow="ellipsis"
                    style:pointer-events="none"
                >
                    {shown.status.get()}
                </div>
            </div>
        </div>
    }
}

/// A `#rrggbb` colour; dynamic `style:` values are typed.
fn hex(value: &str) -> Color {
    Color::from_hex(
        u32::from_str_radix(&value[1..], 16).expect("a #rrggbb colour"),
        false,
    )
}

fn tool_button(tool: Tool, board: &Rc<RefCell<Board>>, shown: Shown) -> ViewNode {
    let board = board.clone();
    view! {
        <button
            id={tool.id()}
            aria-pressed={shown.tool.get() == tool}
            style:padding="6px 8px"
            style:white-space="nowrap"
            style:flex-shrink="0"
            style:border="1px solid #ced4da"
            style:border-radius="6px"
            style:background-color={if shown.tool.get() == tool { hex("#d0ebff") } else { hex("#ffffff") }}
            on:click={move |_| {
                let mut board = board.borrow_mut();
                board.set_tool(tool);
                shown.sync(&board);
            }}
        >
            {tool.label()}
        </button>
    }
}

fn color_button(
    name: &'static str,
    color: &'static str,
    board: &Rc<RefCell<Board>>,
    shown: Shown,
) -> ViewNode {
    let board = board.clone();
    view! {
        <button
            aria-label={name}
            aria-pressed={shown.color.get() == color}
            style:width="24px"
            style:height="24px"
            style:flex-shrink="0"
            style:border-radius="12px"
            style:border={if shown.color.get() == color {
                Border { width: 3.0, style: BorderStyle::Solid, color: hex("#74c0fc") }
            } else {
                Border { width: 1.0, style: BorderStyle::Solid, color: hex("#ced4da") }
            }}
            style:background-color={hex(color)}
            on:click={move |_| {
                let mut board = board.borrow_mut();
                board.set_color(color);
                shown.sync(&board);
            }}
        ></button>
    }
}

/// The board's `<canvas>`: input listeners, and a frame loop that redraws
/// whenever the board changed.
fn board_canvas(board: Rc<RefCell<Board>>, shown: Shown) -> HtmlCanvasElement {
    let document = current_document();
    let canvas = HtmlCanvasElement::create(&document).expect("a canvas element");
    let element = canvas.element().clone();
    element.set_attribute("id", "canvas").unwrap();
    // The canvas fills the board; its bitmap follows its size in device
    // pixels, as a web app sizes one with a ResizeObserver, so it stays
    // sharp on a scaled display.
    element
        .apply_style(&style!(
            "position: absolute; left: 0px; top: 0px; display: block; width: 100%; height: 100%"
        ))
        .unwrap();
    {
        let board = board.clone();
        let canvas = canvas.clone();
        let observer = ResizeObserver::new(&document, move |entries, _| {
            let Some(entry) = entries.last() else { return };
            let css = entry.content_box_size;
            let device = entry.device_pixel_content_box_size;
            if css.inline_size <= 0.0 || css.block_size <= 0.0 {
                return;
            }
            let (width, height) = (device.inline_size.round(), device.block_size.round());
            if canvas.width().ok() != Some(width as u32) {
                canvas.set_width(width as u32).unwrap();
            }
            if canvas.height().ok() != Some(height as u32) {
                canvas.set_height(height as u32).unwrap();
            }
            let mut board = board.borrow_mut();
            board.resize(css.inline_size, css.block_size, width / css.inline_size);
            // A new bitmap starts blank.
            board.dirty = true;
        });
        observer.observe(&element, ResizeObserverBox::DevicePixelContentBox);
        on_cleanup(move || observer.disconnect());
    }

    // Screen coordinates are relative to the canvas's top left corner.
    let local = {
        let element = element.clone();
        move |event: &Event| {
            let rect = element.bounding_rect().ok().flatten();
            let (x, y) = rect.map_or((0.0, 0.0), |r| (f64::from(r.x), f64::from(r.y)));
            (f64::from(event.mouse_x) - x, f64::from(event.mouse_y) - y)
        }
    };

    {
        let (board, local) = (board.clone(), local.clone());
        element
            .on("mousedown", move |event: &Event| {
                let mut board = board.borrow_mut();
                board.pointer_down(local(event), event.mouse_button);
                if board.is_dragging() {
                    event.prevent_default();
                }
                shown.sync(&board);
            })
            .unwrap();
    }
    {
        let (board, local) = (board.clone(), local.clone());
        document
            .on("mousemove", move |event: &Event| {
                let mut board = board.borrow_mut();
                if board.is_dragging() {
                    board.pointer_move(local(event));
                }
            })
            .unwrap();
    }
    {
        let board = board.clone();
        document
            .on("mouseup", move |_: &Event| {
                let mut board = board.borrow_mut();
                if board.is_dragging() {
                    board.pointer_up();
                    shown.sync(&board);
                }
            })
            .unwrap();
    }
    {
        let (board, local) = (board.clone(), local);
        element
            .on("wheel", move |event: &Event| {
                event.prevent_default();
                let mut board = board.borrow_mut();
                board.wheel(local(event), f64::from(event.delta_y));
                shown.sync(&board);
            })
            .unwrap();
    }
    {
        let board = board.clone();
        let measure = canvas
            .get_context_2d(CanvasRenderingContext2dSettings::default())
            .unwrap()
            .expect("the canvas's 2D context");
        document
            .on("keydown", move |event: &Event| {
                let modifiers = Modifiers(event.modifiers as u32);
                let command =
                    modifiers.contains(Modifiers::CTRL) || modifiers.contains(Modifiers::META);
                let shift = modifiers.contains(Modifiers::SHIFT);
                let mut board = board.borrow_mut();
                if board.editing.is_some() && !command {
                    match event.key() {
                        Some(Key::Char(c)) => board.type_char(c),
                        Some(Key::Space) => board.type_char(' '),
                        Some(Key::Backspace) => board.backspace(),
                        Some(Key::Enter | Key::Escape) => board.commit_text(),
                        _ => return,
                    }
                    if let Some(text) = board.editing_text() {
                        let width = text_width(&measure, text);
                        board.set_editing_width(width);
                    }
                    shown.sync(&board);
                    return;
                }
                match event.key() {
                    Some(Key::Char(c)) if command && c.eq_ignore_ascii_case(&'z') => {
                        if shift {
                            board.redo();
                        } else {
                            board.undo();
                        }
                    }
                    Some(Key::Char(c)) if command && c.eq_ignore_ascii_case(&'y') => board.redo(),
                    Some(Key::Char('0')) if !command => board.reset_view(),
                    Some(Key::Char(c)) if !command => match Tool::from_key(c) {
                        Some(tool) => board.set_tool(tool),
                        None => return,
                    },
                    Some(Key::Delete | Key::Backspace) => board.delete_selected(),
                    Some(Key::Escape) => board.deselect(),
                    _ => return,
                }
                shown.sync(&board);
            })
            .unwrap();
    }

    let frame_loop = canvas
        .draw_every_frame(
            CanvasRenderingContext2dSettings::default(),
            move |context, _| {
                let mut board = board.borrow_mut();
                if board.dirty {
                    board.dirty = false;
                    draw(context, &board);
                }
            },
        )
        .expect("the canvas's 2D context");
    // The loop runs as long as the canvas does.
    std::mem::forget(frame_loop);
    canvas
}

/// Asks where to save the drawing (the system's save dialog), then writes
/// the canvas there as a PNG through `toBlob`.
#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn save_png(canvas: &HtmlCanvasElement, shown: Shown) {
    let chosen = div::dialog::save_file()
        .title("Save the drawing")
        .file_name("canvas-board.png")
        .filter("PNG image", &["png"])
        .pick();
    let canvas = canvas.clone();
    div::task::spawn_local(async move {
        match chosen.await {
            Ok(Some(path)) => write_png(&canvas, path, shown),
            Ok(None) => shown.status.set("Not saved".to_owned()),
            Err(error) => shown.status.set(format!("Not saved: {error}")),
        }
    })
    .detach();
}

/// Without a window there is no dialog: the drawing goes to the Pictures
/// folder.
#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn save_png(canvas: &HtmlCanvasElement, shown: Shown) {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(std::path::PathBuf::from)
        .unwrap_or_default();
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let path = home
        .join("Pictures")
        .join(format!("canvas-board-{seconds}.png"));
    write_png(canvas, path, shown);
}

/// Writes the canvas to `path` through `toBlob` and reports it in the status.
fn write_png(canvas: &HtmlCanvasElement, path: std::path::PathBuf, shown: Shown) {
    let written = canvas.to_blob(
        move |png: Option<div::canvas::Blob>| {
            shown.status.set(match png {
                Some(png) => match std::fs::write(&path, png.bytes()) {
                    Ok(()) => format!("Saved {}", path.display()),
                    Err(error) => format!("Not saved: {error}"),
                },
                None => "Nothing to save".to_owned(),
            });
        },
        "image/png",
        None,
    );
    if let Err(error) = written {
        shown.status.set(format!("Not saved: {error}"));
    }
}

/// The board's text font.
fn text_font() -> String {
    format!("{TEXT_SIZE}px Geist, sans-serif")
}

/// A text's advance width in world units.
fn text_width(context: &CanvasRenderingContext2d, text: &str) -> f64 {
    context.save();
    context.set_font(&text_font());
    let width = context.measure_text(text).width;
    context.restore();
    width
}

fn draw(context: &CanvasRenderingContext2d, board: &Board) {
    let (width, height, scale) = board.view;
    context.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
    context.set_line_dash(&[]);
    context.set_fill_style("#ffffff");
    context.fill_rect(0.0, 0.0, width, height);

    // A grid every 40 world units, so panning and zooming show.
    let step = 40.0 * board.zoom;
    if step >= 8.0 {
        context.set_stroke_style("#eceff3");
        context.set_line_width(1.0);
        context.begin_path();
        let mut x = board.offset.0.rem_euclid(step);
        while x < width {
            context.move_to(x.floor() + 0.5, 0.0);
            context.line_to(x.floor() + 0.5, height);
            x += step;
        }
        let mut y = board.offset.1.rem_euclid(step);
        while y < height {
            context.move_to(0.0, y.floor() + 0.5);
            context.line_to(width, y.floor() + 0.5);
            y += step;
        }
        context.stroke();
    }

    if board.shapes.is_empty() {
        context.set_fill_style("#adb5bd");
        context.set_font("16px Geist, sans-serif");
        context.set_text_align("center");
        context.fill_text(
            "Drag to draw, T to type. Wheel to zoom, middle button to pan, Ctrl+Z to undo.",
            width / 2.0,
            height / 2.0,
            None,
        );
        context.set_text_align("start");
    }

    context.set_transform(
        scale * board.zoom,
        0.0,
        0.0,
        scale * board.zoom,
        scale * board.offset.0,
        scale * board.offset.1,
    );
    context.set_line_width(2.0);
    context.set_line_cap("round");
    context.set_line_join("round");
    for shape in &board.shapes {
        if shape.kind == Kind::Text {
            let (x, y) = shape.points[0];
            context.set_fill_style(shape.color);
            context.set_font(&text_font());
            context.set_text_baseline("top");
            context.fill_text(&shape.text, x, y + (TEXT_LINE - TEXT_SIZE) / 2.0, None);
            continue;
        }
        context.set_stroke_style(shape.color);
        context.begin_path();
        match shape.kind {
            Kind::Rectangle => {
                let (l, t, r, b) = shape.bounds();
                context.rect(l, t, r - l, b - t);
            }
            Kind::Ellipse => {
                let (l, t, r, b) = shape.bounds();
                let _ = context.ellipse(
                    (l + r) / 2.0,
                    (t + b) / 2.0,
                    (r - l) / 2.0,
                    (b - t) / 2.0,
                    0.0,
                    0.0,
                    TAU,
                    false,
                );
            }
            Kind::Line | Kind::Pen => {
                let (x, y) = shape.points[0];
                context.move_to(x, y);
                for &(x, y) in &shape.points[1..] {
                    context.line_to(x, y);
                }
                if shape.points.len() == 1 {
                    context.line_to(x + 0.01, y);
                }
            }
            Kind::Text => {}
        }
        context.stroke();
    }
    // The caret of the text being typed.
    if let Some(shape) = board.editing.and_then(|i| board.shapes.get(i)) {
        let (x, y) = shape.points[0];
        context.set_stroke_style(shape.color);
        context.set_line_width(1.5);
        context.begin_path();
        context.move_to(x + shape.width + 2.0, y + 2.0);
        context.line_to(x + shape.width + 2.0, y + TEXT_LINE - 2.0);
        context.stroke();
    }

    context.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
    if let Some(shape) = board.selected.and_then(|i| board.shapes.get(i)) {
        let (l, t, r, b) = shape.bounds();
        let (z, (ox, oy)) = (board.zoom, board.offset);
        context.set_stroke_style("#1971c2");
        context.set_line_width(1.0);
        context.set_line_dash(&[4.0, 4.0]);
        context.stroke_rect(
            (l * z + ox - 6.0).floor() + 0.5,
            (t * z + oy - 6.0).floor() + 0.5,
            ((r - l) * z + 12.0).round(),
            ((b - t) * z + 12.0).round(),
        );
        context.set_line_dash(&[]);
    }
}

#[cfg(any(feature = "linux", feature = "macos", feature = "windows"))]
fn main() -> Result<(), Error> {
    App::builder()
        .title("Div canvas board")
        .size(LogicalSize::new(SIZE.0, SIZE.1))
        .build()?
        .run(|| application_view(Rc::new(RefCell::new(Board::default()))))
}

#[cfg(not(any(feature = "linux", feature = "macos", feature = "windows")))]
fn main() -> Result<(), Error> {
    let mut app = HeadlessApp::new(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, 1.0)?)?;
    app.mount(|| application_view(Rc::new(RefCell::new(Board::default()))))?;
    // The canvas learns its size in the first frame and draws in the second.
    app.document().begin_frame(16.0)?;
    app.render_png_to(32.0, "canvas-board.png")?;
    println!("Rendered canvas-board.png");
    Ok(())
}

#[cfg(test)]
mod accessibility_tests;
#[cfg(all(test, feature = "drawing-bench"))]
mod drawing_bench;
#[cfg(test)]
mod tests {
    use div::testing::TestApp;
    use div::{MouseButton, Point};

    use super::*;

    /// The toolbar's height; the board fills the rest.
    const TOOLBAR: f64 = 52.0;

    fn pixel(app: &TestApp, x: usize, y: usize) -> [u8; 4] {
        let bitmap = app.document().render_to_bitmap().unwrap();
        let offset = (y * bitmap.width() as usize + x) * 4;
        bitmap.pixels()[offset..offset + 4].try_into().unwrap()
    }

    /// On a scaled display the bitmap has the board's size in device pixels,
    /// so a line lands on whole device pixels instead of being stretched.
    #[test]
    fn the_bitmap_follows_the_device_pixel_ratio() {
        for scale in [1.25, 1.5] {
            let board = Rc::new(RefCell::new(Board::default()));
            let model = board.clone();
            let mut app = TestApp::new(LogicalSize::new(SIZE.0, SIZE.1))
                .mount(move || application_view(model));
            app.document()
                .set_viewport(ViewportMetrics::from_logical_size(SIZE.0, SIZE.1, scale).unwrap())
                .unwrap();
            app.advance_frame(16.0);
            app.advance_frame(16.0);
            let canvas = HtmlCanvasElement::from_element(&app.by_id("canvas")).unwrap();
            assert_eq!(canvas.width().unwrap(), (SIZE.0 * scale).round() as u32);
            assert_eq!(
                canvas.height().unwrap(),
                ((SIZE.1 - TOOLBAR) * scale).round() as u32
            );
            assert_eq!(board.borrow().view.2, scale);

            let top = TOOLBAR;
            app.pointer_down(
                Point::new(100.0, top + 100.0),
                MouseButton::Main,
                Modifiers::NONE,
            );
            app.pointer_move(Point::new(200.0, top + 160.0), Modifiers::NONE);
            app.pointer_up(
                Point::new(200.0, top + 160.0),
                MouseButton::Main,
                Modifiers::NONE,
            );
            app.advance_frame(16.0);
            // The rectangle's 2px left edge covers device pixels
            // 99*scale..101*scale; its middle one is fully dark.
            let x = (100.0 * scale).floor() as usize;
            let y = ((top + 130.0) * scale) as usize;
            let edge = pixel(&app, x, y);
            assert!(
                edge[0] < 64 && edge[1] < 64 && edge[2] < 64,
                "{scale}: {edge:?}"
            );
            let outside = pixel(&app, (97.0 * scale) as usize - 1, y);
            assert!(outside[0] > 200, "{scale}: outside the edge {outside:?}");
        }
    }

    #[test]
    fn dragging_on_the_board_draws_and_undo_removes_it() {
        let board = Rc::new(RefCell::new(Board::default()));
        let model = board.clone();
        let mut app =
            TestApp::new(LogicalSize::new(SIZE.0, SIZE.1)).mount(move || application_view(model));
        app.advance_frame(16.0);
        let top = TOOLBAR;
        app.pointer_down(
            Point::new(100.0, top + 100.0),
            MouseButton::Main,
            Modifiers::NONE,
        );
        app.pointer_move(Point::new(200.0, top + 160.0), Modifiers::NONE);
        app.pointer_up(
            Point::new(200.0, top + 160.0),
            MouseButton::Main,
            Modifiers::NONE,
        );
        assert_eq!(board.borrow().shapes.len(), 1, "a rectangle was drawn");
        app.advance_frame(16.0);
        let edge = pixel(&app, 100, TOOLBAR as usize + 130);
        assert!(
            edge[0] < 128 && edge[1] < 128,
            "the rectangle's left edge is dark: {edge:?}"
        );
        assert!(app
            .by_id("status")
            .text_content()
            .unwrap()
            .starts_with("1 shape"));

        app.click(&app.by_id("tool-text"));
        app.pointer_down(
            Point::new(400.0, top + 300.0),
            MouseButton::Main,
            Modifiers::NONE,
        );
        app.pointer_up(
            Point::new(400.0, top + 300.0),
            MouseButton::Main,
            Modifiers::NONE,
        );
        for key in [Key::H, Key::I] {
            app.press(key);
        }
        app.press(Key::Enter);
        {
            let board = board.borrow();
            let text = board.shapes.last().unwrap();
            assert_eq!(text.text.to_lowercase(), "hi");
            assert!(text.width > 5.0, "measured: {}", text.width);
        }
        app.press_with(Modifiers::CTRL, Key::Z);
        assert_eq!(board.borrow().shapes.len(), 1, "Ctrl+Z removed the text");
        app.press_with(Modifiers::CTRL, Key::Z);
        assert!(board.borrow().shapes.is_empty(), "Ctrl+Z undid it");
        app.advance_frame(16.0);
        let edge = pixel(&app, 100, TOOLBAR as usize + 130);
        assert!(edge[0] > 200, "the board is light again: {edge:?}");
    }
}
