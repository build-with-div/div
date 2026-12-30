//! Every popup opens and closes without a flash. From one frame to the next
//! it only comes closer to being shown or to being gone, also while a list
//! elsewhere on the page scrolls; and so does the dark layer behind a dialog.

use super::*;

/// What a frame shows of a popup.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    opacity: f32,
    left: f32,
    top: f32,
    width: f32,
}

fn first(element: &Element, test: &dyn Fn(&Element) -> bool) -> Option<Element> {
    if test(element) {
        return Some(element.clone());
    }
    let mut child = element.first_child().unwrap();
    while let Some(node) = child {
        if let Some(found) = first(&node, test) {
            return Some(found);
        }
        child = node.next_sibling().unwrap();
    }
    None
}

fn find(element: &Element, slot: &str) -> Option<Element> {
    first(element, &|node| {
        node.get_attribute("data-slot").unwrap().as_deref() == Some(slot)
    })
}

/// Whether `element` is a list with more to show below, which now shows it.
fn scrolls(element: &Element) -> bool {
    if element.scroll_height().unwrap() <= element.client_height().unwrap() + 200 {
        return false;
    }
    element.scroll_to(0.0, 50.0).unwrap();
    element.scroll_top().unwrap() == 50.0
}

struct Page {
    _app: HeadlessApp,
    document: Document,
    /// The list of components beside the examples.
    sidebar: Element,
    scale: f64,
    /// Whether the sidebar scrolls on every frame.
    busy: bool,
    frames: usize,
    time: f64,
}

impl Page {
    fn new(name: &str, busy: bool, scale: f64) -> Self {
        let index = COMPONENTS
            .iter()
            .position(|entry| entry.name == name)
            .expect("a component");
        let metrics = ViewportMetrics::from_logical_size(700.0, 520.0, scale).unwrap();
        let mut app = HeadlessApp::new(metrics).unwrap();
        app.mount(move || gallery(index, Themes::Light)).unwrap();
        let document = app.document().clone();
        document.set_window_focus(true).unwrap();
        document.update_all().unwrap();
        let sidebar = first(&document.body(), &scrolls).expect("a list that scrolls");
        let mut page = Self {
            _app: app,
            document,
            sidebar,
            scale,
            busy,
            frames: 0,
            time: 0.0,
        };
        for _ in 0..3 {
            page.frame();
        }
        page
    }

    /// One frame, 8 to 33 ms after the last.
    fn frame(&mut self) {
        self.time += [16.7, 16.7, 33.3, 8.3][self.frames % 4];
        self.frames += 1;
        if self.busy {
            let top = (self.frames % 20 * 9) as f64;
            self.sidebar.scroll_to(0.0, top).unwrap();
        }
        self.document.dispatch_pending_events().unwrap();
        self.document.begin_frame(self.time).unwrap();
    }

    fn mouse(&self, kind: MouseEventType, at: (f32, f32), button: MouseButton) {
        self.document
            .dispatch_mouse_event(kind, at.0, at.1, button, Modifiers::NONE)
            .unwrap();
    }

    fn seen(&self, content: &str) -> Option<Seen> {
        let element = find(&self.document.body(), content)?;
        let rect = element.bounding_rect().unwrap()?;
        Some(Seen {
            opacity: element.computed_style().unwrap().opacity,
            left: rect.x,
            top: rect.y,
            width: rect.width,
        })
    }

    /// How light the page is beside a dialog.
    fn page_light(&self) -> u8 {
        let bitmap = self.document.render_to_bitmap().unwrap();
        let at = |position: f64| (position * self.scale) as usize;
        bitmap.pixels()[at(510.0) * bitmap.stride() as usize + at(250.0) * 4]
    }
}

/// The frames in which a value turns back.
fn turns<T: PartialOrd + Copy + std::fmt::Debug>(values: &[T], up: bool) -> Vec<(usize, T, T)> {
    (1..values.len())
        .filter(|&at| {
            if up {
                values[at] < values[at - 1]
            } else {
                values[at] > values[at - 1]
            }
        })
        .map(|at| (at, values[at - 1], values[at]))
        .collect()
}

const POPUPS: &[(&str, &str, &str)] = &[
    ("Dialog", "dialog-trigger", "dialog-content"),
    (
        "Alert Dialog",
        "alert-dialog-trigger",
        "alert-dialog-content",
    ),
    ("Sheet", "sheet-trigger", "sheet-content"),
    (
        "Dropdown Menu",
        "dropdown-menu-trigger",
        "dropdown-menu-content",
    ),
    ("Popover", "popover-trigger", "popover-content"),
    ("Select", "select-trigger", "select-content"),
    ("Combobox", "popover-trigger", "popover-content"),
    ("Menubar", "menubar-trigger", "menubar-content"),
    (
        "Context Menu",
        "context-menu-trigger",
        "context-menu-content",
    ),
    ("Hover Card", "hover-card-trigger", "hover-card-content"),
    ("Tooltip", "Hover", "tooltip-content"),
];

fn check(name: &str, trigger: &str, content: &str, busy: bool, scale: f64) -> Vec<String> {
    let mut page = Page::new(name, busy, scale);
    let modal = matches!(name, "Dialog" | "Alert Dialog" | "Sheet");
    // A tooltip's trigger has no name of its own: it is the button "Hover".
    let trigger = first(&page.document.body(), &|node| {
        node.get_attribute("data-slot").unwrap().as_deref() == Some(trigger)
            || trigger == "Hover" && node.text_content().unwrap() == "Hover"
    });
    let trigger = trigger.unwrap_or_else(|| panic!("{name} has no trigger"));
    let rect = trigger.bounding_rect().unwrap().expect("a box");
    let at = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
    let button = if name == "Context Menu" {
        MouseButton::Secondary
    } else {
        MouseButton::Main
    };
    page.mouse(MouseEventType::Move, at, button);
    page.frame();
    if !matches!(name, "Hover Card" | "Tooltip") {
        page.mouse(MouseEventType::Down, at, button);
        page.mouse(MouseEventType::Up, at, button);
    }
    let (mut opening, mut darker) = (Vec::new(), Vec::new());
    let mut rest = 0;
    while rest < 12 {
        page.frame();
        opening.extend(page.seen(content));
        if modal {
            darker.push(page.page_light());
        }
        let last = opening.len().checked_sub(2).map(|at| opening[at]);
        rest = if last.is_some() && last == opening.last().copied() {
            rest + 1
        } else {
            0
        };
        assert!(page.frames < 300, "{name} does not open");
    }
    let open = *opening.last().unwrap();

    page.document
        .dispatch_key(KeyEventType::Down, Key::Escape, Modifiers::NONE, false)
        .unwrap();
    let (mut closing, mut lighter) = (vec![Some(open)], vec![*darker.last().unwrap_or(&0)]);
    for _ in 0..30 {
        page.frame();
        closing.push(page.seen(content));
        if modal {
            lighter.push(page.page_light());
        }
    }

    let mut wrong = Vec::new();
    let mut expect = |what: &str, turned: Vec<String>| {
        if !turned.is_empty() {
            wrong.push(format!(
                "{name}, scrolling {busy}, {what} turns back: {}",
                turned.join(" ")
            ));
        }
    };
    fn text<T: std::fmt::Debug>(turned: Vec<T>) -> Vec<String> {
        turned.iter().map(|turn| format!("{turn:?}")).collect()
    }
    let of = |frames: &[Seen], value: fn(&Seen) -> f32| -> Vec<f32> {
        frames.iter().map(value).collect()
    };
    let gone = closing
        .iter()
        .position(Option::is_none)
        .unwrap_or(closing.len());
    let back = closing[gone..].iter().flatten().count();
    let closing: Vec<Seen> = closing[..gone].iter().flatten().copied().collect();
    let opacity = |seen: &Seen| seen.opacity;
    let width = |seen: &Seen| seen.width;
    expect("opening opacity", text(turns(&of(&opening, opacity), true)));
    expect(
        "closing opacity",
        text(turns(&of(&closing, opacity), false)),
    );
    if name == "Sheet" {
        let left = |seen: &Seen| seen.left;
        expect("opening place", text(turns(&of(&opening, left), false)));
        expect("closing place", text(turns(&of(&closing, left), true)));
    } else {
        expect("opening size", text(turns(&of(&opening, width), true)));
        expect("closing size", text(turns(&of(&closing, width), false)));
    }
    expect("the page behind it, opening,", text(turns(&darker, false)));
    expect("the page behind it, closing,", text(turns(&lighter, true)));
    if back > 0 {
        wrong.push(format!("{name}, scrolling {busy}: gone and back"));
    }
    if gone > 24 {
        wrong.push(format!("{name}, scrolling {busy}: does not close"));
    }
    if open.opacity != 1.0 {
        wrong.push(format!("{name}, scrolling {busy}: opens to {open:?}"));
    }
    // Between two pixels, its text would jump as the opening zoom ends.
    if !modal {
        for position in [open.left, open.top] {
            let device = f64::from(position) * scale;
            if (device - device.round()).abs() > 0.001 {
                wrong.push(format!("{name}: {position} is no whole pixel at {scale}"));
            }
        }
    }
    wrong
}

fn check_all(busy: bool, scale: f64) {
    let wrong: Vec<_> = POPUPS
        .iter()
        .flat_map(|(name, trigger, content)| check(name, trigger, content, busy, scale))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn popups_open_and_close_without_a_flash() {
    check_all(false, 1.0);
}

#[test]
fn popups_do_not_start_again_while_a_list_scrolls() {
    check_all(true, 1.5);
}
