//! Tooltip: shadcn/ui `tooltip.tsx`, on the [`TooltipState`] primitive.
//!
//! - `Tooltip`: the root; provides its state to the parts (shadcn's
//!   provider sets `delayDuration = 0`, which [`TooltipOptions`]' default
//!   delay is).
//! - `TooltipTrigger`: its single element child becomes the trigger, as
//!   shadcn's `asChild` usage does; other children are wrapped in a
//!   `button`.
//! - `TooltipContent` (`data-slot="tooltip-content"`, `sideOffset = 0`):
//!   `z-50 w-fit rounded-md bg-foreground px-3 py-1.5 text-xs text-balance
//!   text-background`, with the arrow `z-50 size-2.5
//!   translate-y-[calc(-50%_-_2px)] rotate-45 rounded-[2px] bg-foreground
//!   fill-foreground`, placed by the primitive.
//!
//! Not built: the open and close animations (`animate-in fade-in-0
//! zoom-in-95` and their `data-[state=closed]` and `data-[side]` variants).
//! The content is mounted on the body, so it inherits the body's font
//! rather than an inner element's.

use div::prelude::*;

use div::typed_style::{Length, LengthValue, StyleProperty, StyleValue};

use crate::css::{set, styled};
use crate::primitives::tooltip::{Side, TooltipOptions, TooltipState};
use crate::theme::look;

/// The tooltip root: provides `state` (a new uncontrolled tooltip with no
/// delay when omitted) to the parts in `children`. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn Tooltip(
    #[prop(optional, into)] state: Option<TooltipState>,
    children: Children,
) -> ViewNode {
    let state = state.unwrap_or_else(|| TooltipState::new(TooltipOptions::default()));
    provide_context(state);
    ViewNode::Fragment(children.build())
}

fn tooltip_state(part: &str) -> TooltipState {
    use_context::<TooltipState>().unwrap_or_else(|| panic!("{part} must be inside a Tooltip"))
}

/// Flatten fragments and drop empty nodes.
fn flatten(nodes: Vec<ViewNode>, into: &mut Vec<ViewNode>) {
    for node in nodes {
        match node {
            ViewNode::Fragment(inner) => flatten(inner, into),
            ViewNode::Empty => {}
            other => into.push(other),
        }
    }
}

/// The trigger. A single element child (a `Button`) becomes the trigger
/// itself; anything else is wrapped in a `button`
/// (`data-slot="tooltip-trigger"`).
#[allow(non_snake_case)]
#[component]
pub fn TooltipTrigger(children: Vec<ViewNode>) -> ViewNode {
    let state = tooltip_state("TooltipTrigger");
    let mut nodes = Vec::new();
    flatten(children, &mut nodes);
    let trigger = match nodes.as_slice() {
        [ViewNode::Element(element)] => element.clone(),
        _ => {
            let button = Element::create(&current_document(), "button").expect("create a button");
            styled(&button, "tooltip-trigger", &[]);
            button
                .set_attribute("type", "button")
                .expect("set the button type");
            for node in nodes.drain(..) {
                mount_view(&button, node);
            }
            button
        }
    };
    state.attach_trigger(&trigger);
    ViewNode::Element(trigger)
}

/// The content, shown on `side` of the trigger (top when omitted),
/// `side_offset` CSS pixels (0 when omitted) plus the arrow away. It renders
/// nothing in place: the primitive mounts it on the body while open.
#[allow(non_snake_case)]
#[component]
pub fn TooltipContent(
    #[prop(optional, into)] side: Option<Side>,
    #[prop(optional, into)] side_offset: Option<f32>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = tooltip_state("TooltipContent");
    state.set_placement(side.unwrap_or_default(), side_offset.unwrap_or(0.0));
    let theme = look();
    let content = state.content();
    // `rounded-md`: calc(var(--radius) * 0.8) in the pinned theme.
    let radius = theme.radius(0.8);
    styled(
        &content,
        "tooltip-content",
        &[
            ("z-index", "50"),
            ("border-radius", &radius),
            ("background-color", theme.foreground.css()),
            // `px-3 py-1.5`
            ("padding", "6px 12px"),
            // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
            ("text-wrap", "balance"),
            ("color", theme.background.css()),
        ],
    );
    // `w-fit`: Div's `width` literal has no keywords, so the typed value.
    content
        .set_property(
            StyleProperty::Width,
            StyleValue::Length(LengthValue::Computed(Length::fit_content())),
        )
        .expect("set width: fit-content");
    // `animate-in fade-in-0 zoom-in-95`, the side's `slide-in-from-*-2`,
    // and `data-[state=closed]:animate-out fade-out-0 zoom-out-95`.
    crate::motion::animate(&content, crate::motion::Motion::Tooltip);
    for child in children {
        mount_view(&content, child);
    }
    let arrow = state.square_arrow();
    set(
        &arrow,
        &[
            ("box-sizing", "border-box"),
            ("display", "block"),
            ("z-index", "50"),
            // `size-2.5`
            ("width", "10px"),
            ("height", "10px"),
            ("border-radius", "2px"),
            ("background-color", theme.foreground.css()),
        ],
    );
    content
        .append_child(&arrow)
        .expect("append the tooltip arrow");
    ViewNode::Empty
}

#[cfg(test)]
mod tests {
    use div::prelude::{with_document, Document, Element};
    use div::{Key as InputKey, KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::tooltip::ARROW_HEIGHT;
    use crate::{Button, ButtonProps, ButtonSize, ButtonVariant};

    /// A box's edges and center, from `bounding_rect`.
    #[derive(Debug, Clone, Copy)]
    struct Edges {
        left: f32,
        top: f32,
        right: f32,
        bottom: f32,
    }

    impl Edges {
        fn of(element: &Element) -> Edges {
            let rect = element.bounding_rect().unwrap().expect("a box");
            Edges {
                left: rect.x,
                top: rect.y,
                right: rect.x + rect.width,
                bottom: rect.y + rect.height,
            }
        }

        fn center(self) -> (f32, f32) {
            (
                (self.left + self.right) / 2.0,
                (self.top + self.bottom) / 2.0,
            )
        }
    }

    /// Equal within one layout unit (1/64 px).
    fn near(actual: f32, expected: f32) -> bool {
        (actual - expected).abs() <= 1.0 / 64.0
    }

    struct Page {
        document: Document,
        time_ms: f64,
        state: TooltipState,
        trigger: Element,
    }

    impl Page {
        /// An outline button "Hover" 200px into the page, with the content
        /// "Add to library" on `side`, `side_offset` away.
        fn new(side: Side, side_offset: f32, options: TooltipOptions) -> Self {
            Self::at("200px", side, side_offset, options)
        }

        /// The same with the trigger's wrapper given `padding`.
        fn at(padding: &str, side: Side, side_offset: f32, options: TooltipOptions) -> Self {
            let document = Document::new(800, 600).unwrap();
            let padding = padding.to_owned();
            let state = TooltipState::new(options);
            let wrapper = with_document(&document, || {
                let state = state.clone();
                let view = view! {
                    <div style:padding={padding}>
                        <Tooltip state={state}>
                            <TooltipTrigger>
                                <Button
                                    variant={ButtonVariant::Outline}
                                    size={ButtonSize::Default}
                                    disabled={false}
                                >
                                    "Hover"
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent side={side} side_offset={side_offset}>
                                <p>"Add to library"</p>
                            </TooltipContent>
                        </Tooltip>
                    </div>
                };
                let ViewNode::Element(wrapper) = view else {
                    panic!("an element");
                };
                wrapper
            });
            document.body().append_child(&wrapper).unwrap();
            let trigger = wrapper.first_child().unwrap().expect("the trigger");
            let mut page = Page {
                document,
                time_ms: 0.0,
                state,
                trigger,
            };
            page.frame();
            page
        }

        fn run<R>(&self, f: impl FnOnce() -> R) -> R {
            with_document(&self.document, f)
        }

        fn frame(&mut self) {
            self.time_ms += 1000.0 / 60.0;
            self.document.begin_frame(self.time_ms).unwrap();
        }

        /// Runs frames for about 500ms, past the open and close animations.
        fn settle(&mut self) {
            for _ in 0..31 {
                self.frame();
            }
        }

        fn mouse(&self, kind: MouseEventType, (x, y): (f32, f32)) {
            self.run(|| {
                self.document
                    .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                    .unwrap()
            });
        }

        fn hover_trigger(&self) {
            self.mouse(MouseEventType::Move, Edges::of(&self.trigger).center());
        }

        fn key(&self, key: InputKey) {
            self.run(|| {
                for kind in [KeyEventType::Down, KeyEventType::Up] {
                    self.document
                        .dispatch_key(kind, key, Modifiers::NONE, false)
                        .unwrap();
                }
            });
        }

        /// The content, while it is in the document.
        fn content(&self) -> Option<Element> {
            self.document
                .element_by_id(self.state.content_id())
                .unwrap()
                .filter(|element| element.is_connected().unwrap())
        }

        fn trigger_attr(&self, name: &str) -> Option<String> {
            self.trigger.get_attribute(name).unwrap()
        }
    }

    #[test]
    fn hovering_the_trigger_opens_and_leaving_closes() {
        let mut page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        assert!(page.content().is_none());
        assert_eq!(page.trigger_attr("data-state").as_deref(), Some("closed"));
        assert_eq!(page.trigger_attr("aria-describedby"), None);
        assert_eq!(
            page.trigger.get_attribute("data-slot").unwrap().as_deref(),
            Some("button"),
            "the button itself is the trigger"
        );

        page.hover_trigger();
        assert!(page.state.is_open());
        let content = page.content().expect("the content is mounted");
        assert_eq!(
            content.get_attribute("role").unwrap().as_deref(),
            Some("tooltip")
        );
        assert_eq!(
            content.get_attribute("data-slot").unwrap().as_deref(),
            Some("tooltip-content")
        );
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("delayed-open")
        );
        assert_eq!(
            page.trigger_attr("data-state").as_deref(),
            Some("delayed-open")
        );
        assert_eq!(
            page.trigger_attr("aria-describedby").as_deref(),
            Some(page.state.content_id())
        );
        assert_eq!(content.text_content().unwrap(), "Add to library");

        page.mouse(MouseEventType::Move, (5.0, 5.0));
        assert!(!page.state.is_open());
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("closed"),
            "the content stays for its exit animation"
        );
        page.settle();
        assert!(page.content().is_none());
        assert_eq!(page.trigger_attr("aria-describedby"), None);
        assert_eq!(page.trigger_attr("data-state").as_deref(), Some("closed"));

        // It opens again.
        page.hover_trigger();
        assert!(page.content().is_some());
    }

    #[test]
    fn the_pointer_may_move_onto_the_open_tooltip() {
        let page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        page.hover_trigger();
        let content = page.content().expect("open");
        page.mouse(MouseEventType::Move, Edges::of(&content).center());
        assert!(page.state.is_open(), "the tooltip is hoverable");
        page.mouse(MouseEventType::Move, (5.0, 5.0));
        assert!(!page.state.is_open());
    }

    #[test]
    fn keyboard_focus_opens_at_once_and_blur_closes() {
        let mut page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        page.run(|| page.trigger.focus().unwrap());
        assert!(page.state.is_open());
        assert_eq!(
            page.trigger_attr("data-state").as_deref(),
            Some("instant-open")
        );
        assert_eq!(
            page.trigger_attr("aria-describedby").as_deref(),
            Some(page.state.content_id())
        );
        page.run(|| page.trigger.blur().unwrap());
        assert!(!page.state.is_open());
        page.settle();
        assert!(page.content().is_none());
    }

    #[test]
    fn a_press_closes_and_its_focus_does_not_reopen() {
        let page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        page.hover_trigger();
        assert!(page.state.is_open());
        let point = Edges::of(&page.trigger).center();
        page.mouse(MouseEventType::Down, point);
        assert!(
            page.document
                .focused_element()
                .unwrap()
                .is_some_and(|focused| focused.is_same_node(&page.trigger).unwrap()),
            "the press focuses the button"
        );
        assert!(!page.state.is_open());
        page.mouse(MouseEventType::Up, point);
        assert!(!page.state.is_open());
    }

    #[test]
    fn escape_closes() {
        let mut page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        page.hover_trigger();
        assert!(page.state.is_open());
        page.key(InputKey::Escape);
        assert!(!page.state.is_open());
        page.settle();
        assert!(page.content().is_none());

        page.run(|| page.trigger.focus().unwrap());
        // Focus arrives while the pointer still rests on the trigger.
        assert!(page.state.is_open());
        page.key(InputKey::Escape);
        assert!(!page.state.is_open());
    }

    #[test]
    fn existing_described_by_ids_are_kept() {
        let page = Page::new(Side::Top, 0.0, TooltipOptions::default());
        page.trigger
            .set_attribute("aria-describedby", "hint")
            .unwrap();
        page.hover_trigger();
        assert_eq!(
            page.trigger_attr("aria-describedby"),
            Some(format!("hint {}", page.state.content_id()))
        );
        page.mouse(MouseEventType::Move, (5.0, 5.0));
        assert_eq!(
            page.trigger_attr("aria-describedby").as_deref(),
            Some("hint")
        );
    }

    #[test]
    fn the_content_sits_on_each_side_of_the_trigger() {
        for (side, offset) in [
            (Side::Top, 0.0),
            (Side::Right, 0.0),
            (Side::Bottom, 4.0),
            (Side::Left, 8.0),
        ] {
            let mut page = Page::new(side, offset, TooltipOptions::default());
            page.hover_trigger();
            page.settle();
            let content = page.content().expect("open");
            assert_eq!(
                content.get_attribute("data-side").unwrap().as_deref(),
                Some(side.name())
            );
            let anchor = Edges::of(&page.trigger);
            let own = Edges::of(&content);
            let gap = offset + ARROW_HEIGHT;
            let (width, height) = (own.right - own.left, own.bottom - own.top);
            let (across, down) = anchor.center();
            let wanted = match side {
                Side::Top => (across - width / 2.0, anchor.top - gap - height),
                Side::Bottom => (across - width / 2.0, anchor.bottom + gap),
                Side::Left => (anchor.left - gap - width, down - height / 2.0),
                Side::Right => (anchor.right + gap, down - height / 2.0),
            };
            // On a whole pixel, and what is lined up with it moves along.
            let moved = (wanted.0.round() - wanted.0, wanted.1.round() - wanted.1);
            let (anchor_x, anchor_y) = (across + moved.0, down + moved.1);
            let placed = own.left == wanted.0.round() && own.top == wanted.1.round();
            assert!(placed, "{side:?}: content {own:?}, trigger {anchor:?}");

            // The arrow's center: on the trigger's center line, 2px inside
            // the content's edge facing the trigger.
            let arrow = content.last_child_element();
            let (arrow_x, arrow_y) = Edges::of(&arrow).center();
            let arrow_placed = match side {
                Side::Top => near(arrow_x, anchor_x) && near(arrow_y, own.bottom - 2.0),
                Side::Bottom => near(arrow_x, anchor_x) && near(arrow_y, own.top + 2.0),
                Side::Left => near(arrow_y, anchor_y) && near(arrow_x, own.right - 2.0),
                Side::Right => near(arrow_y, anchor_y) && near(arrow_x, own.left + 2.0),
            };
            assert!(
                arrow_placed,
                "{side:?}: arrow center ({arrow_x}, {arrow_y}), content {own:?}"
            );
        }
    }

    #[test]
    fn a_delay_waits_for_the_frame_clock() {
        let mut page = Page::new(
            Side::Top,
            0.0,
            TooltipOptions {
                delay_ms: 300.0,
                ..TooltipOptions::default()
            },
        );
        page.hover_trigger();
        assert!(!page.state.is_open());
        page.frame();
        assert!(!page.state.is_open());
        // Leaving before the delay ends cancels it.
        page.mouse(MouseEventType::Move, (5.0, 5.0));
        for _ in 0..30 {
            page.frame();
        }
        assert!(!page.state.is_open());

        page.hover_trigger();
        let start = page.time_ms;
        while page.time_ms < start + 300.0 {
            assert!(!page.state.is_open());
            page.frame();
        }
        assert!(page.state.is_open());
        assert_eq!(
            page.trigger_attr("data-state").as_deref(),
            Some("delayed-open")
        );
    }

    trait LastChild {
        fn last_child_element(&self) -> Element;
    }

    impl LastChild for Element {
        fn last_child_element(&self) -> Element {
            let mut child = self.first_child().unwrap().expect("a child");
            while let Some(next) = child.next_sibling().unwrap() {
                child = next;
            }
            child
        }
    }

    /// A tooltip whose component goes away while it is open goes with it,
    /// and a later Escape is harmless (the state's signal is gone then).
    #[test]
    fn a_tooltip_disposed_while_open_leaves_nothing_behind() {
        let document = Document::new(800, 600).unwrap();
        let mut wrapper = None;
        let scope = with_document(&document, || {
            div::prelude::create_scope(|| {
                let view = view! {
                    <div style:padding="200px">
                        <Tooltip>
                            <TooltipTrigger>
                                <Button
                                    variant={ButtonVariant::Outline}
                                    size={ButtonSize::Default}
                                    disabled={false}
                                >
                                    "Delete"
                                </Button>
                            </TooltipTrigger>
                            <TooltipContent>
                                <p>"Delete the row"</p>
                            </TooltipContent>
                        </Tooltip>
                    </div>
                };
                let ViewNode::Element(element) = view else {
                    panic!("an element");
                };
                wrapper = Some(element);
            })
        });
        let wrapper = wrapper.expect("the view");
        document.body().append_child(&wrapper).unwrap();
        document.begin_frame(16.0).unwrap();
        let trigger = wrapper.first_child().unwrap().expect("the trigger");
        with_document(&document, || trigger.focus().unwrap());
        document.begin_frame(33.0).unwrap();
        let tooltips = || {
            let mut found = 0;
            let mut stack = vec![document.body()];
            while let Some(element) = stack.pop() {
                if element.get_attribute("role").unwrap().as_deref() == Some("tooltip") {
                    found += 1;
                }
                let mut child = element.first_child().unwrap();
                while let Some(node) = child {
                    stack.push(node.clone());
                    child = node.next_sibling().unwrap();
                }
            }
            found
        };
        assert_eq!(tooltips(), 1, "focus opens it");
        // Outside any document, as when the app goes away with it open.
        wrapper.detach().unwrap();
        div::prelude::dispose_scope(scope);
        assert_eq!(tooltips(), 0, "the content went with the component");
        with_document(&document, || {
            for kind in [KeyEventType::Down, KeyEventType::Up] {
                document
                    .dispatch_key(kind, InputKey::Escape, Modifiers::NONE, false)
                    .unwrap();
            }
        });
        document.begin_frame(50.0).unwrap();
    }

    /// A tooltip on a button inside an open dialog shows in the dialog,
    /// above its trigger.
    #[test]
    fn a_tooltip_in_a_dialog_shows_in_the_dialog() {
        use crate::primitives::{DialogOptions, DialogState};
        use crate::{Dialog, DialogContent, DialogContentProps, DialogProps};
        let document = Document::new(800, 600).unwrap();
        let dialog = with_document(&document, || DialogState::new(DialogOptions::default()));
        let given = dialog.clone();
        with_document(&document, || {
            let view = view! {
                <div>
                    <Dialog state={given}>
                        <DialogContent>
                            <Tooltip>
                                <TooltipTrigger>
                                    <Button variant={ButtonVariant::Outline} size={ButtonSize::Default} disabled={false}>
                                        "Copy"
                                    </Button>
                                </TooltipTrigger>
                                <TooltipContent>
                                    <p>"Copy the link"</p>
                                </TooltipContent>
                            </Tooltip>
                        </DialogContent>
                    </Dialog>
                </div>
            };
            mount_view(&document.body(), view);
        });
        with_document(&document, || dialog.set_open(true));
        document.begin_frame(16.0).unwrap();
        let mut stack = vec![document.body()];
        let (mut trigger, mut dialog_content) = (None, None);
        while let Some(element) = stack.pop() {
            match element.get_attribute("data-slot").unwrap().as_deref() {
                Some("button") => trigger = Some(element.clone()),
                Some("dialog-content") => dialog_content = Some(element.clone()),
                _ => {}
            }
            let mut child = element.first_child().unwrap();
            while let Some(node) = child {
                stack.push(node.clone());
                child = node.next_sibling().unwrap();
            }
        }
        let (trigger, dialog_content) = (trigger.unwrap(), dialog_content.unwrap());
        // Focus once the dialog's 200 ms zoom has ended: a tooltip placed
        // during it would face the scaled trigger.
        document.begin_frame(500.0).unwrap();
        with_document(&document, || trigger.focus().unwrap());
        document.begin_frame(517.0).unwrap();
        let content = document
            .body()
            .first_child()
            .unwrap()
            .and_then(|_| {
                let mut stack = vec![dialog_content.clone()];
                while let Some(element) = stack.pop() {
                    if element.get_attribute("role").unwrap().as_deref() == Some("tooltip") {
                        return Some(element);
                    }
                    let mut child = element.first_child().unwrap();
                    while let Some(node) = child {
                        stack.push(node.clone());
                        child = node.next_sibling().unwrap();
                    }
                }
                None
            })
            .expect("the tooltip is in the dialog");
        let (trigger, tooltip) = (Edges::of(&trigger), Edges::of(&content));
        assert!(
            near(tooltip.bottom + ARROW_HEIGHT, trigger.top),
            "above the trigger: {tooltip:?} over {trigger:?}"
        );
        let half = (tooltip.right - tooltip.left) / 2.0;
        assert_eq!(tooltip.left, (trigger.center().0 - half).round());
    }

    #[test]
    fn the_content_flips_when_it_fits_only_across() {
        let mut page = Page::at("4px 300px", Side::Top, 0.0, TooltipOptions::default());
        page.hover_trigger();
        page.settle();
        let content = page.content().expect("open");
        assert_eq!(
            content.get_attribute("data-side").unwrap().as_deref(),
            Some("bottom"),
            "no room above"
        );
        let (anchor, own) = (Edges::of(&page.trigger), Edges::of(&content));
        assert!(
            near(own.top, anchor.bottom + ARROW_HEIGHT),
            "{own:?} under {anchor:?}"
        );
        let arrow = Edges::of(&content.last_child_element());
        assert!(
            near(arrow.center().1, own.top + 2.0),
            "the arrow faces the trigger"
        );
    }

    #[test]
    fn the_content_shifts_into_the_viewport() {
        let mut page = Page::at("200px 0 0 720px", Side::Top, 0.0, TooltipOptions::default());
        page.hover_trigger();
        page.settle();
        let content = page.content().expect("open");
        let (anchor, own) = (Edges::of(&page.trigger), Edges::of(&content));
        assert!(
            anchor.right <= 800.0,
            "the trigger is on the page: {anchor:?}"
        );
        let wanted = 800.0 - (own.right - own.left);
        assert_eq!(own.left, wanted.round(), "at the right edge: {own:?}");
        assert!(near(own.bottom + ARROW_HEIGHT, anchor.top), "still above");
        let arrow = Edges::of(&content.last_child_element());
        let moved = own.left - wanted;
        assert!(
            near(arrow.center().0, anchor.center().0 + moved),
            "the arrow points at the trigger: {arrow:?}, {anchor:?}"
        );
    }
}
