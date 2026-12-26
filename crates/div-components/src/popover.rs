//! Popover: shadcn/ui's `Popover` (new-york-v4), styled on the headless
//! [`crate::primitives::PopoverState`], a native `popover="auto"` element
//! placed beside its trigger in the top layer. A press outside or Escape
//! closes it (the platform's light dismiss); the trigger toggles it.
//!
//! The class lists are `popover.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`: the content `z-50
//! w-72 origin-(--radix-popover-content-transform-origin) rounded-md border
//! bg-popover p-4 text-popover-foreground shadow-md outline-hidden`, centred
//! 4px from the trigger; the header `flex flex-col gap-1 text-sm`, the title
//! `font-medium`, the description `text-muted-foreground`. The open and
//! close animations are tw-animate-css's, in [`crate::motion`]; a light
//! dismiss hides the popover at once (the platform's popover has no exit
//! of its own), so only closes through the state animate out.

use div::prelude::*;

use crate::css::{black_shadow, set_border, set_border_color, set_box_shadow, set_color, styled};
use crate::dialog::{holding, part_button};
use crate::primitives::tooltip::Side;
use crate::primitives::Align;
use crate::primitives::{PopoverOptions, PopoverState};
use crate::theme::look;
use crate::{ButtonSize, ButtonVariant};

/// The given state, else the nearest [`Popover`]'s.
///
/// # Panics
///
/// If neither exists, naming the part.
fn part_state(state: Option<PopoverState>, part: &str) -> PopoverState {
    state.unwrap_or_else(|| {
        use_context::<PopoverState>()
            .unwrap_or_else(|| panic!("{part} must be inside a Popover, or be given state"))
    })
}

/// The popover root: holds the open state (`state`, or a new uncontrolled
/// one, modal when `modal` is set, as shadcn's `<Popover modal>`) and
/// provides it to the parts in `children`. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn Popover(
    #[prop(optional, into)] state: Option<PopoverState>,
    #[prop(optional)] modal: bool,
    children: Children,
) -> ViewNode {
    provide_context(state.unwrap_or_else(|| {
        PopoverState::new(PopoverOptions {
            modal,
            ..PopoverOptions::default()
        })
    }));
    ViewNode::Fragment(children.build())
}

/// The trigger: shadcn's `asChild` with a `Button` of `variant` and `size`
/// when `variant` is given, else a plain button.
#[allow(non_snake_case)]
#[component]
pub fn PopoverTrigger(
    #[prop(optional, into)] state: Option<PopoverState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let trigger = part_state(state, "PopoverTrigger").trigger();
    part_button(&trigger, "popover-trigger", variant, size);
    holding(trigger, children)
}

/// The card both the popover and the hover card show: `rounded-md border
/// bg-popover p-4 text-popover-foreground shadow-md outline-hidden`, `width`
/// wide (`w-72`, `w-64`), with tw-animate's popup animations.
pub(crate) fn style_card(content: &Element, slot: &str, width: &str) {
    let theme = look();
    // `rounded-md`: calc(var(--radius) * 0.8).
    let radius = theme.radius(0.8);
    styled(
        content,
        slot,
        &[
            ("z-index", "50"),
            ("width", width),
            ("border-radius", &radius),
            ("padding", "16px"),
            ("outline-style", "none"),
            // The UA's `[popover]` rule sets `overflow: auto` and
            // `height: fit-content`; Radix's `div` has neither.
            ("overflow", "visible"),
        ],
    );
    set_border(content, "1");
    set_border_color(content, theme.border);
    set_color(content, "background-color", theme.popover);
    set_color(content, "color", theme.popover_foreground);
    // `shadow-md`.
    set_box_shadow(
        content,
        vec![
            black_shadow(0.0, 4.0, 6.0, -1.0, 0.1),
            black_shadow(0.0, 2.0, 4.0, -2.0, 0.1),
        ],
    );
    crate::motion::animate(content, crate::motion::Motion::Popup);
}

/// The content, `side_offset` pixels from the trigger on `side` (below by
/// default), aligned by `align` (centred by default).
#[allow(non_snake_case)]
#[component]
pub fn PopoverContent(
    #[prop(optional, into)] state: Option<PopoverState>,
    #[prop(optional, into)] side: Option<Side>,
    #[prop(optional, into)] align: Option<Align>,
    #[prop(optional, into)] side_offset: Option<f32>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "PopoverContent");
    state.set_placement(
        side.unwrap_or(Side::Bottom),
        align.unwrap_or(Align::Center),
        side_offset.unwrap_or(4.0),
        0.0,
    );
    let content = state.content();
    style_card(&content, "popover-content", "288px");
    holding(content, children)
}

/// The title and description: `flex flex-col gap-1 text-sm`.
#[allow(non_snake_case)]
#[component]
pub fn PopoverHeader(children: Vec<ViewNode>) -> ViewNode {
    let header = crate::css::element(
        "div",
        "popover-header",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", "4px"),
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
        ],
    );
    holding(header, children)
}

/// The title: `font-medium`.
#[allow(non_snake_case)]
#[component]
pub fn PopoverTitle(children: Vec<ViewNode>) -> ViewNode {
    let title = crate::css::element("div", "popover-title", &[("font-weight", "500")]);
    holding(title, children)
}

/// The description: `text-muted-foreground`.
#[allow(non_snake_case)]
#[component]
pub fn PopoverDescription(children: Vec<ViewNode>) -> ViewNode {
    let description = crate::css::element("p", "popover-description", &[("margin", "0")]);
    set_color(&description, "color", look().muted_foreground);
    holding(description, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;
    use crate::test_support::slot;
    use crate::{
        with_theme, Select, SelectContent, SelectContentProps, SelectItem, SelectItemProps,
        SelectProps, SelectTrigger, SelectTriggerProps, SelectValue, SelectValueProps, Theme,
    };

    fn demo() -> Driver {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 100px 300px">
                        <Popover>
                            <PopoverTrigger variant={ButtonVariant::Outline}>"Open popover"</PopoverTrigger>
                            <PopoverContent>
                                <PopoverHeader>
                                    <PopoverTitle>"Dimensions"</PopoverTitle>
                                    <PopoverDescription>"Set the dimensions for the layer."</PopoverDescription>
                                </PopoverHeader>
                            </PopoverContent>
                        </Popover>
                    </div>
                }
            });
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        driver
    }

    #[test]
    fn a_select_that_closes_leaves_the_page_to_its_modal_popover() {
        let document = Document::new(800, 600).unwrap();
        let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
        let behind = with_document(&document, || {
            let view = with_theme(Theme::LIGHT, || {
                view! {
                    <div style="padding: 100px 300px">
                        <Popover modal={true}>
                            <PopoverTrigger variant={ButtonVariant::Outline}>"Open popover"</PopoverTrigger>
                            <PopoverContent>
                                <Select>
                                    <SelectTrigger width={"180px"}>
                                        <SelectValue placeholder={"Theme"} />
                                    </SelectTrigger>
                                    <SelectContent>
                                        <SelectItem value={"light"}>"Light"</SelectItem>
                                        <SelectItem value={"dark"}>"Dark"</SelectItem>
                                    </SelectContent>
                                </Select>
                            </PopoverContent>
                        </Popover>
                    </div>
                }
            });
            mount_view(&document.body(), view);
            let behind = Element::create(&document, "button").unwrap();
            behind
                .set_attribute(
                    "style",
                    "position: absolute; left: 0; top: 0; width: 80px; height: 30px",
                )
                .unwrap();
            let counted = clicks.clone();
            behind
                .on("click", move |_| counted.set(counted.get() + 1))
                .unwrap();
            document.body().append_child(&behind).unwrap();
            behind
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        let body = driver.document.body();
        let content = slot(&body, "popover-content").unwrap();
        for close in [Key::Enter, Key::Escape] {
            driver.click(&slot(&body, "popover-trigger").unwrap());
            driver.frames(500.0);
            let select = slot(&content, "select-trigger").unwrap();
            let expanded = || select.get_attribute("aria-expanded").unwrap();
            select.focus().unwrap();
            driver.press(Key::ArrowDown);
            driver.frames(500.0);
            assert_eq!(expanded().as_deref(), Some("true"));
            driver.press(close);
            driver.frames(500.0);
            assert_eq!(expanded().as_deref(), Some("false"));
            assert!(content.is_popover_open().unwrap());
            let before = clicks.get();
            driver.click(&behind);
            assert_eq!(clicks.get(), before, "the popover still holds the page");
            driver.frames(500.0);
            assert!(!content.is_popover_open().unwrap(), "the press closes it");
            driver.click(&behind);
            assert_eq!(clicks.get(), before + 1, "the page takes input again");
        }
    }

    #[test]
    fn the_card_opens_w_72_p_4_rounded_md_4px_below_its_trigger() {
        let mut driver = demo();
        let body = driver.document.body();
        let trigger = slot(&body, "popover-trigger").expect("a trigger");
        let content = slot(&body, "popover-content").expect("a content");
        assert!(!content.is_popover_open().unwrap());
        driver.click(&trigger);
        driver.frames(500.0);
        assert!(content.is_popover_open().unwrap());
        let (anchor, own) = (
            trigger.bounding_rect().unwrap().unwrap(),
            content.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(own.width, 288.0, "w-72");
        assert!(
            (own.y - (anchor.y + anchor.height + 4.0)).abs() < 0.5,
            "sideOffset 4: {own:?} under {anchor:?}"
        );
        assert!(
            ((own.x + own.width / 2.0) - (anchor.x + anchor.width / 2.0)).abs() < 0.5,
            "align center"
        );
        let style = content.computed_style().unwrap();
        assert_eq!(style.opacity, 1.0, "the opening ended");
        let title = slot(&content, "popover-title").unwrap();
        let description = slot(&content, "popover-description").unwrap();
        let (t, d) = (
            title.bounding_rect().unwrap().unwrap(),
            description.bounding_rect().unwrap().unwrap(),
        );
        assert_eq!(t.x, own.x + 1.0 + 16.0, "border 1 and p-4");
        assert_eq!(t.y, own.y + 1.0 + 16.0);
        assert_eq!(d.y, t.y + t.height + 4.0, "gap-1");
        assert_eq!(t.height, 20.0, "text-sm's 20px line");
        let radius = Theme::LIGHT.radius * 0.8;
        assert_eq!(style.border_top_left_radius, (radius, radius), "rounded-md");
    }

    #[test]
    fn a_second_press_closes_it_after_its_exit_animation() {
        let mut driver = demo();
        let body = driver.document.body();
        let trigger = slot(&body, "popover-trigger").unwrap();
        let content = slot(&body, "popover-content").unwrap();
        driver.click(&trigger);
        driver.frames(500.0);
        driver.click(&trigger);
        driver.frames(64.0);
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("closed")
        );
        assert!(content.is_popover_open().unwrap(), "still fading out");
        let opacity = content.computed_style().unwrap().opacity;
        assert!(opacity > 0.0 && opacity < 1.0, "fading: {opacity}");
        driver.frames(200.0);
        assert!(!content.is_popover_open().unwrap(), "hidden once it ends");
    }

    fn mounted(build: impl FnOnce() -> ViewNode) -> Driver {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, build);
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        driver
    }

    fn slots(root: &Element, name: &str, found: &mut Vec<Element>) {
        if root.get_attribute("data-slot").unwrap().as_deref() == Some(name) {
            found.push(root.clone());
        }
        let mut child = root.first_child().unwrap();
        while let Some(node) = child {
            slots(&node, name, found);
            child = node.next_sibling().unwrap();
        }
    }

    #[test]
    fn escape_closes_the_topmost_of_two_nested_popovers_first() {
        let mut driver = mounted(|| {
            view! {
                <div style="padding: 100px 300px">
                    <Popover>
                        <PopoverTrigger>"Outer"</PopoverTrigger>
                        <PopoverContent>
                            <Popover>
                                <PopoverTrigger>"Inner"</PopoverTrigger>
                                <PopoverContent>"Inner content"</PopoverContent>
                            </Popover>
                        </PopoverContent>
                    </Popover>
                </div>
            }
        });
        let body = driver.document.body();
        let (mut triggers, mut contents) = (Vec::new(), Vec::new());
        slots(&body, "popover-trigger", &mut triggers);
        slots(&body, "popover-content", &mut contents);
        driver.click(&triggers[0]);
        driver.frames(300.0);
        driver.click(&triggers[1]);
        driver.frames(300.0);
        assert!(contents[0].is_popover_open().unwrap());
        assert!(contents[1].is_popover_open().unwrap());
        assert!(
            driver
                .focused()
                .is_some_and(|f| contents[1].contains(&f).unwrap()),
            "the inner content has focus"
        );
        driver.press(crate::primitives::Key::Escape);
        driver.frames(300.0);
        assert!(!contents[1].is_popover_open().unwrap(), "the inner closes");
        assert!(contents[0].is_popover_open().unwrap(), "the outer stays");
        assert!(
            driver
                .focused()
                .is_some_and(|f| f.is_same_node(&triggers[1]).unwrap()),
            "focus returns to the inner trigger"
        );
        driver.press(crate::primitives::Key::Escape);
        driver.frames(300.0);
        assert!(!contents[0].is_popover_open().unwrap());
        assert!(
            driver
                .focused()
                .is_some_and(|f| f.is_same_node(&triggers[0]).unwrap()),
            "focus returns to the outer trigger"
        );
    }

    #[test]
    fn escape_in_a_popover_inside_a_dialog_leaves_the_dialog_open() {
        use crate::{
            Dialog, DialogContent, DialogContentProps, DialogProps, DialogTitle, DialogTitleProps,
            DialogTrigger, DialogTriggerProps,
        };
        let mut driver = mounted(|| {
            view! {
                <Dialog>
                    <DialogTrigger>"Open dialog"</DialogTrigger>
                    <DialogContent>
                        <DialogTitle>"Settings"</DialogTitle>
                        <Popover>
                            <PopoverTrigger>"More"</PopoverTrigger>
                            <PopoverContent>"Details"</PopoverContent>
                        </Popover>
                    </DialogContent>
                </Dialog>
            }
        });
        let body = driver.document.body();
        driver.click(&slot(&body, "dialog-trigger").unwrap());
        driver.frames(500.0);
        let dialog = slot(&body, "dialog-content").unwrap();
        assert!(crate::test_support::is_open(&dialog));
        driver.click(&slot(&body, "popover-trigger").unwrap());
        driver.frames(300.0);
        let content = slot(&body, "popover-content").unwrap();
        assert!(content.is_popover_open().unwrap());
        driver.press(crate::primitives::Key::Escape);
        driver.frames(300.0);
        assert!(!content.is_popover_open().unwrap(), "the popover closes");
        assert!(crate::test_support::is_open(&dialog), "the dialog stays");
        driver.press(crate::primitives::Key::Escape);
        driver.frames(500.0);
        assert!(!crate::test_support::is_open(&dialog), "then the dialog");
    }
}
