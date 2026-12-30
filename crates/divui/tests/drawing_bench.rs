//! The list and board from the Div side of the five-scene benchmark.
//! The offscreen driver supplies the frame clock instead of a window.
use div::prelude::*;
use std::rc::Rc;

#[cfg(feature = "drawing-bench-vulkan")]
#[path = "drawing_bench/changes.rs"]
mod changes;
#[path = "drawing_bench/media.rs"]
mod media;
#[path = "drawing_bench/scene.rs"]
mod scene;
stylesheet!(sheet, "tests/drawing_bench/bench.css");
const SPARE: usize = 10;

/// Run `step` in every frame's callback, with the number of the frame.
fn each_frame(document: Document, frame: u64, step: Rc<dyn Fn(u64)>) {
    let next = document.clone();
    document.request_animation_frame(move |_| {
        step(frame);
        each_frame(next, frame + 1, step);
    });
}

fn color(rgb: u32) -> Color {
    Color::from_hex(rgb, false)
}

/// A row of the list, at its place.
fn placed_row(row: &scene::Row, top: String) -> ViewNode {
    let scene::Row {
        initials,
        name,
        detail,
        amount,
        color: ground,
    } = row.clone();
    let ground = color(ground);
    view! {
        <div class="row" style:top={top}>
            <div class="avatar" style:background-color={ground}>{initials}</div>
            <div class="words">
                <div class="name">{name}</div>
                <div class="detail">{detail}</div>
            </div>
            <div class="amount">{amount}</div>
        </div>
    }
}

/// 10,000 rows, of which only the ones in sight have elements.
fn list() -> ViewNode {
    let document = current_document();
    let rows = Rc::new(scene::rows(scene::LIST_ROWS));
    let port = create_node_ref();
    let (top, height) = (create_signal(0.0_f64), create_signal(0.0_f64));
    let sizes = ResizeObserver::new(&document, move |entries, _| {
        height.set(entries[0].content_box_size.block_size);
    });
    let window = create_memo(move || {
        let first = (top.get() / f64::from(scene::ROW)) as usize;
        let count = (height.get() / f64::from(scene::ROW)).ceil() as usize + 1;
        first.saturating_sub(SPARE)..(first + count + SPARE).min(scene::LIST_ROWS)
    });
    let view = view! {
        <div class="port" ref={port} on:scroll={move |_| {
            let port = port.get().expect("the list is there");
            top.set(port.scroll_top().expect("the list scrolls"));
        }}>
            <div class="all" style:height={format!("{}px", scene::LIST_ROWS as f32 * scene::ROW)}>
                {For(move || window.get().collect::<Vec<_>>(), |at| *at, move |at| {
                    placed_row(&rows[at], format!("{}px", at as f32 * scene::ROW))
                })}
            </div>
        </div>
    };
    let element = port.get().expect("the view has made it");
    sizes.observe(&element, ResizeObserverBox::ContentBox);
    on_cleanup(move || sizes.disconnect());
    scroll(document, port, scene::LIST_ROWS);
    view
}

fn scroll(document: Document, port: NodeRef, rows: usize) {
    let step = move |frame| {
        let port = port.get().expect("the page is there");
        port.scroll_to(0.0, f64::from(scene::scroll_top(frame, rows)))
            .expect("the page scrolls");
    };
    each_frame(document, 0, Rc::new(step));
}

fn board() -> ViewNode {
    let (board, cells) = scene::Board::new();
    let cells: Rc<Vec<_>> = Rc::new(cells.into_iter().map(create_signal).collect());
    let shown = cells.clone();
    let cell = move |at: usize| {
        let cell = shown[at];
        view! {
            <div class="cell" style:background-color={color(cell.get().color)}>{cell.get().number}</div>
        }
    };
    let board = std::cell::RefCell::new(board);
    let step = move |_| {
        batch(|| {
            for (at, cell) in board.borrow_mut().changes() {
                cells[at].set(cell);
            }
        });
    };
    each_frame(current_document(), 0, Rc::new(step));
    view! { <div class="board">{For(|| (0..scene::CELLS).collect::<Vec<_>>(), |at| *at, cell)}</div> }
}

fn run(name: &str, view: fn() -> ViewNode) {
    div::drawing_bench::run(name, (1000., 800.), |app| {
        app.document().adopt_stylesheet(&sheet::SHEET).unwrap();
        app.mount(view).unwrap();
        |_: &div::Document, _: u32| {}
    });
}
#[test]
fn drawing_bench_list() {
    run("list", list)
}
#[test]
fn drawing_bench_board() {
    run("board", board)
}
