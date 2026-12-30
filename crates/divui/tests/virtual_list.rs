//! `VirtualFor`: elements for the rows in sight only, whatever their heights,
//! and a scroll offset that stays right.

use div::prelude::*;
use div::testing::TestApp;
use div::StyleSheet;

#[derive(Clone, Debug)]
struct Item {
    id: u64,
    height: Signal<f64>,
}

/// Rows from 20 to 116 pixels, in no order.
fn made_up(id: u64) -> Item {
    let height = 20.0 + (id * 7919 % 97) as f64;
    Item {
        id,
        height: create_signal(height),
    }
}

struct Page {
    app: TestApp,
    list: VirtualList,
    items: Signal<Vec<Item>>,
}

fn open_with(count: u64, options: VirtualListOptions, scale: f64, extra: &str) -> Page {
    let items = create_signal((0..count).map(made_up).collect::<Vec<_>>());
    let list = create_virtual_list(options);
    let style = format!("height: 300px; overflow-y: auto; {extra}");
    let mut app = TestApp::new(LogicalSize::new(400.0, 400.0))
        .scale(scale)
        .mount(move || {
            view! {
                <div id="port" role="list" tabindex="0" style={style.clone()} ref={list.port}>
                    {VirtualFor(
                        list,
                        move || items.with(Vec::len),
                        move |row| items.with(|all| all[row].clone()),
                        |item| item.id,
                        |item, _| view! {
                            <div role="listitem" class="row" id={format!("r{}", item.id)}
                                style:height={format!("{}px", item.height.get())}>
                                <button>{item.id}</button>
                            </div>
                        },
                    )}
                </div>
            }
        });
    app.advance_frame(16.0);
    Page { app, list, items }
}

fn open(count: u64) -> Page {
    let options = VirtualListOptions {
        row_height: 60.0,
        ..Default::default()
    };
    open_with(count, options, 1.0, "")
}

impl Page {
    fn ids(&self) -> Vec<u64> {
        let rows = self.app.document().elements_with_class("row").unwrap();
        let text = |row: &Element| row.text_content().unwrap().parse().unwrap();
        rows.iter().map(text).collect()
    }

    /// Where the row starts, from the top of the port.
    fn top(&self, id: u64) -> f64 {
        let port = self.app.by_id("port").bounding_rect().unwrap().unwrap();
        let row = self.app.by_id(&format!("r{id}"));
        f64::from(row.bounding_rect().unwrap().unwrap().y - port.y)
    }

    fn offset(&self) -> f64 {
        self.app.by_id("port").scroll_top().unwrap()
    }

    fn wheel(&mut self, by: f64) {
        self.app
            .wheel(Point::new(100.0, 100.0), Point::new(0.0, by));
        self.app.advance_frame(16.0);
    }

    /// The rows cover the port, one behind the other.
    #[track_caller]
    fn covered(&self) {
        let ids = self.ids();
        let mut end = self.top(ids[0]);
        assert!(end <= 0.01, "the first row starts at {end}");
        for id in ids {
            assert!(
                (self.top(id) - end).abs() < 0.1,
                "row {id} at {}",
                self.top(id)
            );
            end += self.items.with(|all| {
                let item = all.iter().find(|item| item.id == id).unwrap();
                item.height.get_untracked()
            });
        }
        assert!(end >= 299.99, "the last row ends at {end}");
    }
}

#[test]
fn a_million_rows_have_elements_for_those_in_sight() {
    let page = open(1_000_000);
    assert!(page.ids().len() < 20, "{:?}", page.ids());
    assert_eq!(page.list.rows_in_sight().start, 0);
    page.covered();
    let last = page.app.by_id("r0");
    assert_eq!(
        (
            last.get_attribute("aria-posinset").unwrap().as_deref(),
            last.get_attribute("aria-setsize").unwrap().as_deref()
        ),
        (Some("1"), Some("1000000"))
    );
    page.list.scroll_to_row(123_456, RowAlign::Start);
    page.covered();
    assert!(page.top(123_456).abs() < 0.6, "{}", page.top(123_456));
    let row = page.app.by_id("r123456");
    let place = row.get_attribute("aria-posinset").unwrap();
    assert_eq!(place.as_deref(), Some("123457"));
}

#[test]
fn what_is_in_sight_moves_by_the_wheel_only() {
    for scale in [1.0, 1.25, 1.5] {
        let options = VirtualListOptions {
            row_height: 40.0,
            ..Default::default()
        };
        let mut page = open_with(5000, options, scale, "");
        page.list.scroll_to_row(2500, RowAlign::Center);
        page.app.advance_frame(16.0);
        // Up into rows that were never measured, and down again.
        for by in [-60.0].repeat(60).into_iter().chain([90.0].repeat(80)) {
            let sight = page.list.rows_in_sight();
            let seen = (sight.start + 1) as u64;
            let before = page.top(seen);
            page.wheel(by);
            page.covered();
            assert!(
                (page.top(seen) - before + by).abs() < 1.01,
                "{scale}: row {seen} went from {before} to {} by {by}",
                page.top(seen)
            );
        }
    }
}

#[test]
fn scroll_to_row_puts_the_row_in_its_place() {
    let page = open(3000);
    let height = |id: usize| page.items.with(|all| all[id].height.get_untracked());
    for row in [1500, 20, 2999, 0, 1000] {
        for align in [RowAlign::Start, RowAlign::Center, RowAlign::End] {
            page.list.scroll_to_row(row, align);
            page.covered();
            let spare = 300.0 - height(row);
            let top = page.top(row as u64);
            let want = match align {
                RowAlign::Start => 0.0,
                RowAlign::Center => spare / 2.0,
                _ => spare,
            };
            // The first and the last row cannot leave their end.
            let near_end = matches!(row, 0 | 2999);
            assert!(
                near_end || (top - want).abs() < 0.6,
                "{row} {align:?}: {top}"
            );
            assert!(
                (-0.6..=spare + 0.6).contains(&top),
                "{row} {align:?}: {top}"
            );
        }
    }
    page.list.scroll_to_row(500, RowAlign::Nearest);
    assert!(page.top(500).abs() < 0.6, "from below: {}", page.top(500));
    page.list.scroll_to_row(700, RowAlign::Nearest);
    assert!((page.top(700) + height(700) - 300.0).abs() < 0.6);
    let offset = page.offset();
    page.list.scroll_to_row(699, RowAlign::Nearest);
    assert_eq!(page.offset(), offset, "it is in sight");
    let element = page.list.row(699).unwrap();
    assert_eq!(element.text_content().unwrap(), "699");
    assert!(page.list.row(5).is_none());
    // A row there is none of is the last one.
    page.list.scroll_to_row(99_999, RowAlign::End);
    assert!(page.list.is_at_end());
}

#[test]
fn a_list_at_its_end_stays_there() {
    let options = VirtualListOptions {
        row_height: 30.0,
        stay_at_end: true,
        ..Default::default()
    };
    let mut page = open_with(400, options, 1.0, "");
    let last_ends = |page: &Page| {
        let last = page.items.with(|all| all.last().unwrap().clone());
        page.top(last.id) + last.height.get_untracked()
    };
    assert!(
        (last_ends(&page) - 300.0).abs() < 0.6,
        "{}",
        last_ends(&page)
    );
    assert!(page.list.is_at_end());
    page.items.update(|all| all.extend((400..430).map(made_up)));
    page.app.advance_frame(16.0);
    page.covered();
    assert!(
        (last_ends(&page) - 300.0).abs() < 0.6,
        "{}",
        last_ends(&page)
    );
    // The last message grows, as an answer that is still being written.
    page.items.with(|all| all[429].height.set(190.0));
    page.app.advance_frame(16.0);
    assert!(
        (last_ends(&page) - 300.0).abs() < 0.6,
        "{}",
        last_ends(&page)
    );
    // The user reads something older: new rows do not disturb that.
    page.wheel(-500.0);
    assert!(!page.list.is_at_end());
    let seen = page.list.rows_in_sight().start as u64 + 1;
    let before = page.top(seen);
    page.items.update(|all| all.extend((430..440).map(made_up)));
    page.app.advance_frame(16.0);
    assert!((page.top(seen) - before).abs() < 0.1);
    page.list.scroll_to_end();
    assert!(page.list.is_at_end());
    page.items.update(|all| all.push(made_up(440)));
    page.app.advance_frame(16.0);
    assert!((last_ends(&page) - 300.0).abs() < 0.6);
    // Paused at the end, the list stays where it is, and goes on later.
    page.list.set_stay_at_end(false);
    let offset = page.offset();
    page.items.update(|all| all.push(made_up(441)));
    page.app.advance_frame(16.0);
    assert_eq!(page.offset(), offset);
    assert!(!page.list.is_at_end());
    page.list.set_stay_at_end(true);
    page.app.advance_frame(16.0);
    assert_eq!(page.offset(), offset);
    page.list.scroll_to_end();
    page.items.update(|all| all.push(made_up(442)));
    page.app.advance_frame(16.0);
    assert!((last_ends(&page) - 300.0).abs() < 0.6);
}

#[test]
fn rows_that_come_and_go_above_move_nothing_in_sight() {
    let mut page = open(300);
    page.list.scroll_to_row(100, RowAlign::Start);
    page.app.advance_frame(16.0);
    let before = page.top(101);
    page.items.update(|all| {
        let new = (1000..1025).map(made_up).collect::<Vec<_>>();
        all.splice(0..0, new);
    });
    page.app.advance_frame(16.0);
    assert!((page.top(101) - before).abs() < 0.6, "{}", page.top(101));
    page.covered();
    page.items.update(|all| drop(all.drain(3..40)));
    page.app.advance_frame(16.0);
    assert!((page.top(101) - before).abs() < 0.6, "{}", page.top(101));
    // A row out of sight, but with an element, grows.
    let above = page.ids()[0];
    page.items.with(|all| {
        let item = all.iter().find(|item| item.id == above).unwrap();
        item.height.set(400.0);
    });
    page.app.advance_frame(16.0);
    assert!((page.top(101) - before).abs() < 0.6, "{}", page.top(101));
    // The row at the edge goes: the next one stays.
    page.items.update(|all| all.retain(|item| item.id != 100));
    page.app.advance_frame(16.0);
    assert!((page.top(101) - before).abs() < 0.6, "{}", page.top(101));
    // At its start, a list shows what comes in there.
    page.list.scroll_to_row(0, RowAlign::Start);
    page.items.update(|all| all.insert(0, made_up(5000)));
    page.app.advance_frame(16.0);
    assert_eq!(page.top(5000), 0.0);
}

#[test]
fn a_list_can_shrink_to_nothing_and_grow_again() {
    let mut page = open(5000);
    page.list.scroll_to_end();
    page.items.update(|all| all.truncate(3));
    page.app.advance_frame(16.0);
    assert_eq!(page.ids(), [0, 1, 2]);
    assert_eq!(page.offset(), 0.0);
    page.items.set(Vec::new());
    page.app.advance_frame(16.0);
    assert!(page.ids().is_empty());
    assert_eq!(page.list.rows_in_sight(), 0..0);
    page.items.set((0..5000).map(made_up).collect());
    page.app.advance_frame(16.0);
    page.covered();
    // The same number of rows in another order.
    page.items.update(|all| all.reverse());
    page.app.advance_frame(16.0);
    assert!(page.ids().contains(&4999) || page.ids().windows(2).all(|two| two[0] > two[1]));
}

#[test]
fn the_row_with_the_focus_keeps_it_out_of_sight() {
    let mut page = open(2000);
    page.list.scroll_to_row(1000, RowAlign::Center);
    let button = page.app.by_text("1000");
    button.focus().unwrap();
    for to in [1500, 200] {
        page.list.scroll_to_row(to, RowAlign::Start);
        page.app.advance_frame(16.0);
        assert!(page.ids().contains(&1000));
        assert!(
            page.top(to as u64).abs() < 0.6,
            "{to}: {}",
            page.top(to as u64)
        );
        let focused = page.app.document().focused_element().unwrap().unwrap();
        assert!(focused.is_same_node(&button).unwrap());
        // It is as far away as its place in the list says.
        let far = page.top(1000) - page.top(to as u64);
        assert_eq!(far > 0.0, to < 1000);
        assert!(far.abs() > 20_000.0, "{far}");
    }
    // The Tab key goes on from there.
    page.app.press(Key::Tab);
    page.app.advance_frame(16.0);
    let focused = page.app.document().focused_element().unwrap().unwrap();
    assert!(!focused.is_same_node(&button).unwrap());
}

#[test]
fn the_tab_key_goes_from_row_to_row() {
    let mut page = open(200);
    page.app.by_text("0").focus().unwrap();
    for row in 1..60 {
        page.app.press(Key::Tab);
        page.app.advance_frame(16.0);
        let focused = page.app.document().focused_element().unwrap().unwrap();
        assert_eq!(focused.text_content().unwrap(), row.to_string());
        assert!(page.ids().len() < 25);
    }
}

#[test]
fn an_animated_scroll_arrives_at_the_row() {
    let options = VirtualListOptions {
        row_height: 40.0,
        ..Default::default()
    };
    let mut page = open_with(3000, options, 1.0, "scroll-behavior: smooth");
    page.list.scroll_to_row(400, RowAlign::Start);
    let mut offsets = vec![page.offset()];
    for _ in 0..400 {
        page.app.advance_frame(16.0);
        page.covered();
        offsets.push(page.offset());
    }
    let between = offsets.iter().filter(|at| **at > 0.0).count();
    assert!(offsets[1] < 20_000.0 && between > 10, "it is animated");
    assert!(page.top(400).abs() < 0.6, "{}", page.top(400));
    // Another scroll takes its place.
    page.list.scroll_to_row(0, RowAlign::Start);
    page.app.advance_frames(5, 16.0);
    page.list.scroll_to_row(390, RowAlign::Start);
    page.app.advance_frames(200, 16.0);
    assert!(page.top(390).abs() < 0.6, "{}", page.top(390));
}

#[test]
fn margins_paddings_and_what_is_around_the_list_count() {
    let list = create_virtual_list(VirtualListOptions {
        row_height: 20.0,
        ..Default::default()
    });
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0)).mount(move || {
        view! {
            // A dialog that opens is smaller while it does.
            <div style="transform: scale(0.5)">
                <div id="port" ref={list.port}
                    style="height: 200px; overflow-y: auto; border: 3px solid; padding: 7px">
                    <h2 style="height: 90px; margin: 0">"Title"</h2>
                    {VirtualFor(list, || 1000, |row| row, |row| *row, |row, _| view! {
                        <p id={format!("p{row}")} style="height: 30px; margin: 12px 0">{row}</p>
                    })}
                    <p id="end" style="height: 50px; margin: 0">"End"</p>
                </div>
            </div>
        }
    });
    app.advance_frame(16.0);
    let top = |app: &TestApp, id: &str| {
        let at = |id: &str| app.by_id(id).bounding_rect().unwrap().unwrap().y;
        (at(id) - at("port")) * 2.0 - 3.0
    };
    assert_eq!(top(&app, "p0"), 7.0 + 90.0 + 12.0);
    list.scroll_to_row(500, RowAlign::Start);
    app.advance_frame(16.0);
    // The place of a row starts with the margin above it.
    assert!(
        (top(&app, "p500") - 12.0).abs() < 1.1,
        "{}",
        top(&app, "p500")
    );
    list.scroll_to_end();
    app.advance_frame(16.0);
    assert!(list.is_at_end());
    assert!((top(&app, "end") + 50.0 + 7.0 - 214.0).abs() < 1.1);
    assert_eq!(top(&app, "end") - top(&app, "p999"), 30.0 + 12.0);
}

#[test]
fn rules_for_the_rows_leave_the_empty_boxes_alone() {
    let list = create_virtual_list(VirtualListOptions {
        row_height: 30.0,
        ..Default::default()
    });
    let (sheet, report) = StyleSheet::from_css(
        "#port { height: 200px; overflow-y: auto }
         #port div { min-height: 25px; padding: 3px; border-top: 1px solid; margin: 2px 0 }
         #port > div { padding: 0; border: 0; margin: 0 }
         #port .row:first-child { border-top-width: 11px }
         #port .row:last-child { border-top-width: 21px }",
    );
    assert!(report.is_empty(), "{report}");
    let app = TestApp::new(LogicalSize::new(400.0, 400.0));
    app.document().adopt_stylesheet(&sheet).unwrap();
    let app = &mut app.mount(move || {
        view! {
            <div id="port" ref={list.port}>
                {VirtualFor(list, || 1000, |row| row, |row| *row, |row, _| view! {
                    <div class="row" id={format!("r{row}")}>{row}</div>
                })}
            </div>
        }
    });
    let rect = |app: &TestApp, id: String| app.by_id(&id).bounding_rect().unwrap().unwrap();
    let heights = |app: &TestApp| {
        let rows = app.document().elements_with_class("row").unwrap();
        let height = |row: &Element| row.bounding_rect().unwrap().unwrap().height;
        rows.iter().map(height).collect::<Vec<_>>()
    };
    app.advance_frame(16.0);
    let first = heights(app);
    let usual = first[1];
    assert!((first[0] - usual - 10.0).abs() < 0.01, "{first:?}");
    assert!(
        first[1..].iter().all(|height| *height == usual),
        "{first:?}"
    );
    // Away from both ends no row is the first or the last child.
    list.scroll_to_row(500, RowAlign::Start);
    app.advance_frame(16.0);
    assert!(heights(app).iter().all(|height| *height == usual));
    let port = rect(app, "port".into()).y;
    // The margin above the row is in sight too.
    let row = rect(app, "r500".into()).y;
    assert!((row - port - 2.0).abs() < 0.1, "{row}");
    assert!((rect(app, "r501".into()).y - row - usual - 2.0).abs() < 0.1);
    list.scroll_to_end();
    app.advance_frame(16.0);
    let last = heights(app);
    assert!(
        (last[last.len() - 1] - usual - 20.0).abs() < 0.01,
        "{last:?}"
    );
    assert!(app.take_reported_errors().is_empty());
}

#[test]
fn a_port_without_a_height_and_a_missing_port_are_reported() {
    let rows = |list| {
        VirtualFor(
            list,
            || 100_000,
            |row| row,
            |row| *row,
            |row, _| view! { <p>{row}</p> },
        )
    };
    let list = create_virtual_list(VirtualListOptions::default());
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0))
        .mount(move || view! { <div ref={list.port}>{rows(list)}</div> });
    app.advance_frame(16.0);
    let errors = app.take_reported_errors();
    let text = format!("{errors:?}");
    assert!(text.contains("nothing limits the height"), "{text}");
    let list = create_virtual_list(VirtualListOptions::default());
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0)).mount(move || rows(list));
    app.advance_frame(16.0);
    let text = format!("{:?}", app.take_reported_errors());
    assert!(text.contains("no element has `ref={list.port}`"), "{text}");
}

#[test]
fn the_list_goes_with_its_view() {
    let shown = create_signal(true);
    let items = create_signal(50_usize);
    let mut app = TestApp::new(LogicalSize::new(300.0, 300.0)).mount(move || {
        Show(
            move || shown.get(),
            || view! { <p>"none"</p> },
            move || {
                let list = create_virtual_list(VirtualListOptions::default());
                view! {
                    <div ref={list.port} style="height: 100px; overflow: auto">
                        {VirtualFor(list, move || items.get(), |row| row, |row| *row, |row, _| {
                            view! { <p class="row">{row}</p> }
                        })}
                    </div>
                }
            },
        )
    });
    for _ in 0..3 {
        app.advance_frame(16.0);
        assert!(!app
            .document()
            .elements_with_class("row")
            .unwrap()
            .is_empty());
        shown.set(false);
        items.update(|count| *count += 10);
        app.advance_frame(16.0);
        assert!(app
            .document()
            .elements_with_class("row")
            .unwrap()
            .is_empty());
        shown.set(true);
    }
    assert!(app.take_reported_errors().is_empty());
}
