//! Dialog: shadcn/ui's `Dialog` (new-york-v4), styled on the headless
//! [`crate::primitives::DialogState`], which shows a native `<dialog>` as a
//! modal dialog.
//!
//! The platform does what Radix's portal and focus scope do in a browser:
//! the content sits in the top layer above the page, everything outside it
//! is inert, opening focuses its first focusable element, Tab wraps inside
//! it, and closing returns focus to the trigger. shadcn's overlay, a
//! `fixed inset-0 bg-black/50` element behind the content, is the dialog's
//! `::backdrop` here, styled `rgb(0 0 0 / 0.5)`; a press on it closes the
//! dialog, as a press on Radix's overlay does.
//!
//! The class lists are `dialog.tsx` of shadcn/ui at tag `shadcn@4.23.0`
//! (commit 96da9cc, MIT), vendored in
//! `tests/fidelity/components/reference/shadcn/ui/`. The open and close
//! animations are tw-animate-css's, in [`crate::motion`]. Not built: the
//! close button's `data-[state=open]:` colours, which never
//! apply (Radix's close button has no `data-state`). The close button
//! draws Lucide's `XIcon`.

use div::prelude::*;

use crate::button::style_button;
use crate::css::{set, set_border, set_border_color, styled};
use crate::primitives::{DialogOptions, DialogState};
use crate::states::{declaration, StateRules, When};
use crate::{current_theme, ButtonSize, ButtonVariant};

/// Tailwind's `sm` breakpoint, `40rem`, as a media query.
const SM: &str = "(min-width: 40rem)";

/// Run `apply` on `element` with whether Tailwind's `sm:` variants apply
/// (the viewport is at least 40rem wide), now and whenever that changes.
pub(crate) fn at_sm(element: &Element, apply: impl Fn(&Element, bool) + 'static) {
    let list = current_document()
        .match_media(SM)
        .expect("match the sm breakpoint");
    apply(element, list.matches().expect("read the sm breakpoint"));
    let weak = element.downgrade();
    let listener = list
        .on_change(move |event| {
            if let Some(element) = weak.upgrade() {
                apply(&element, event.matches());
            }
        })
        .expect("listen to the sm breakpoint");
    // The document keeps a list with listeners alive: stop listening when
    // the part goes away.
    on_cleanup(move || {
        let _ = listener.remove();
    });
}

/// Tailwind's preflight for a `button` that shadcn renders without
/// classes: no background, border or padding, the parent's font, and the
/// page's text color (preflight's `color: inherit`).
pub(crate) fn plain_button(button: &Element, slot: &str) {
    button
        .set_native_appearance(false)
        .expect("authored button appearance");
    styled(
        button,
        slot,
        &[
            ("background-color", "transparent"),
            ("padding", "0"),
            // Div's literals have no `inherit`: its button inherits the
            // font already, and the color is the page's `text-foreground`.
            ("color", current_theme().foreground.css()),
        ],
    );
    set_border(button, "0");
}

/// A part's trigger or close button: shadcn's `asChild` with a `Button` of
/// `variant` and `size` when `variant` is given, else a plain button.
pub(crate) fn part_button(
    button: &Element,
    slot: &str,
    variant: Option<ButtonVariant>,
    size: Option<ButtonSize>,
) {
    match variant {
        Some(variant) => style_button(
            button,
            slot,
            variant,
            size.unwrap_or(ButtonSize::Default),
            false,
        ),
        None => plain_button(button, slot),
    }
}

pub(crate) fn holding(element: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The given state, else the nearest [`Dialog`]'s.
///
/// # Panics
///
/// If neither exists, naming the part.
fn part_state(state: Option<DialogState>, part: &str) -> DialogState {
    part_state_in(state, part, "Dialog")
}

/// The given state, else the nearest root's (`root` names it in the panic
/// message): the alert dialog and the sheet share the dialog's state.
///
/// # Panics
///
/// If neither exists, naming the part and its root.
pub(crate) fn part_state_in(state: Option<DialogState>, part: &str, root: &str) -> DialogState {
    state.unwrap_or_else(|| {
        use_context::<DialogState>()
            .unwrap_or_else(|| panic!("{part} must be inside a {root}, or be given state"))
    })
}

/// Give a top-layer `<dialog>` shadcn's overlay as its `::backdrop`:
/// `bg-black/50`.
pub(crate) fn black_backdrop(content: &Element) {
    let style =
        Style::default().with_declaration(declaration("background-color", "rgb(0 0 0 / 0.5)"));
    content
        .set_backdrop_style(&style)
        .expect("style the backdrop");
}

/// Show `content` only while the `<dialog>` is open: the UA hides a closed
/// dialog with `display: none`, which an inline `display` would override.
pub(crate) fn display_when_open(content: &Element, class: &str, display: &'static str) {
    StateRules::default()
        .rule(&[When::Present("open")], |rule| {
            rule.set("display", display)
        })
        .apply(content, class);
}

/// The close button in the content's corner: `absolute top-4 right-4
/// rounded-xs opacity-70 hover:opacity-100 focus:ring-2 focus:ring-ring
/// focus:ring-offset-2 ring-offset-background focus:outline-hidden`, with
/// a screen-reader-only "Close".
pub(crate) fn corner_close(button: &Element, slot: &str) {
    let theme = current_theme();
    plain_button(button, slot);
    set(
        button,
        &[
            ("position", "absolute"),
            ("top", "16px"),
            ("right", "16px"),
            // `rounded-xs`: Tailwind's 0.125rem; shadcn's theme leaves it.
            ("border-radius", "2px"),
            ("outline-style", "none"),
        ],
    );
    let offset = crate::states::ring_of(theme.background.color(), 2.0);
    let ring = crate::states::ring_of(theme.ring.color(), 4.0);
    StateRules::default()
        .rule(&[], |rule| rule.set("opacity", "0.7"))
        .rule(&[When::Hover], |rule| rule.set("opacity", "1"))
        .rule(&[When::Focus], move |rule| rule.shadow(vec![offset, ring]))
        .apply(
            button,
            &format!("div-dialog-close-{}", crate::states::theme_name(theme)),
        );
    // `transition-opacity`.
    crate::css::set_transition(button, "opacity");
    // `<XIcon />`, `size-4` by `[&_svg:not([class*='size-'])]:size-4`, with
    // `[&_svg]:pointer-events-none [&_svg]:shrink-0`.
    let icon = crate::icons::icon_element(crate::icons::Icon::X, 16.0);
    set(&icon, &[("pointer-events", "none")]);
    button.append_child(&icon).expect("append the icon");
    let label = Element::create(&current_document(), "span").expect("create a span");
    // Tailwind's `sr-only`, without its `clip-path: inset(50%)`: Div has
    // no `clip-path` yet (a named gap), so only the 1px box clips it.
    set(
        &label,
        &[
            ("position", "absolute"),
            ("width", "1px"),
            ("height", "1px"),
            ("padding", "0"),
            ("margin", "-1px"),
            ("overflow", "hidden"),
            ("white-space", "nowrap"),
        ],
    );
    set_border(&label, "0");
    label.set_text("Close").expect("set the label");
    button.append_child(&label).expect("append the label");
}

/// The dialog root: holds the open state (`state`, or a new uncontrolled
/// one) and provides it to the parts in `children`. It renders no element.
#[allow(non_snake_case)]
#[component]
pub fn Dialog(#[prop(optional, into)] state: Option<DialogState>, children: Children) -> ViewNode {
    provide_context(state.unwrap_or_else(|| DialogState::new(DialogOptions::default())));
    ViewNode::Fragment(children.build())
}

/// The button that opens the dialog. Given `variant` (and `size`), it
/// looks like that [`crate::Button`], as shadcn's `asChild` trigger does;
/// else it is a plain button.
#[allow(non_snake_case)]
#[component]
pub fn DialogTrigger(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let trigger = part_state(state, "DialogTrigger").trigger();
    part_button(&trigger, "dialog-trigger", variant, size);
    holding(trigger, children)
}

/// A button that closes the dialog, styled as [`DialogTrigger`] is.
#[allow(non_snake_case)]
#[component]
pub fn DialogClose(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] variant: Option<ButtonVariant>,
    #[prop(optional, into)] size: Option<ButtonSize>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let close = part_state(state, "DialogClose").close_button();
    part_button(&close, "dialog-close", variant, size);
    holding(close, children)
}

/// The modal content: a `<dialog>` centred in the viewport over a
/// darkened backdrop, `grid gap-4 rounded-lg border bg-background p-6
/// shadow-lg`, at most `calc(100% - 2rem)` wide (`sm:` 32rem). It ends with
/// a close button unless `show_close_button` is `false`.
#[allow(non_snake_case)]
#[component]
pub fn DialogContent(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] show_close_button: Option<bool>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let state = part_state(state, "DialogContent");
    let theme = current_theme();
    let content = state.content();
    let radius = format!("{}px", theme.radius);
    styled(
        &content,
        "dialog-content",
        &[
            // `fixed top-[50%] left-[50%] translate-x-[-50%]
            // translate-y-[-50%]`, over the UA's centring of a modal
            // dialog (`inset: 0; margin: auto`). Tailwind 4's `translate-*`
            // set the `translate` property, so the zoom's `transform`
            // leaves the centring alone.
            ("position", "fixed"),
            ("top", "50%"),
            ("left", "50%"),
            ("right", "auto"),
            ("bottom", "auto"),
            ("translate", "-50% -50%"),
            ("z-index", "50"),
            ("width", "100%"),
            // The UA's modal `max-height` and `overflow: auto` don't apply
            // to Radix's `div`.
            ("max-height", "none"),
            ("overflow", "visible"),
            ("gap", "16px"),
            ("border-radius", &radius),
            ("background-color", theme.background.css()),
            // The page's `text-foreground`, over the UA's `CanvasText`.
            ("color", theme.foreground.css()),
            ("padding", "24px"),
            ("outline-style", "none"),
        ],
    );
    set_border(&content, "1");
    set_border_color(&content, theme.border.css());
    crate::css::set_box_shadow(&content, shadow_lg());
    if use_context::<BareContent>().is_some() {
        set(&content, &[("overflow", "hidden"), ("padding", "0")]);
    }
    at_sm(&content, |content, sm| {
        set(
            content,
            &[("max-width", if sm { "32rem" } else { "calc(100% - 2rem)" })],
        );
    });
    display_when_open(&content, "div-dialog-content", "grid");
    black_backdrop(&content);
    // `data-[state=open]:animate-in fade-in-0 zoom-in-95 duration-200` and
    // the closing ones; the overlay's `fade-in-0`/`fade-out-0`.
    crate::motion::animate(&content, crate::motion::Motion::Dialog);
    crate::motion::animate(&content, crate::motion::Motion::Overlay);
    for child in children {
        mount_view(&content, child);
    }
    if show_close_button.unwrap_or(true) {
        let close = state.close_button();
        corner_close(&close, "dialog-close");
        content
            .append_child(&close)
            .expect("append the close button");
    }
    ViewNode::Element(content)
}

/// Provided by [`crate::CommandDialog`]: its content is `overflow-hidden
/// p-0`.
#[derive(Clone, Copy)]
pub(crate) struct BareContent;

/// Tailwind's `shadow-lg`.
pub(crate) fn shadow_lg() -> Vec<div::typed_style::BoxShadow> {
    vec![
        crate::css::black_shadow(0.0, 10.0, 15.0, -3.0, 0.1),
        crate::css::black_shadow(0.0, 4.0, 6.0, -4.0, 0.1),
    ]
}

/// The title and description: `flex flex-col gap-2 text-center
/// sm:text-left`.
#[allow(non_snake_case)]
#[component]
pub fn DialogHeader(children: Vec<ViewNode>) -> ViewNode {
    let header = crate::css::element(
        "div",
        "dialog-header",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", "8px"),
        ],
    );
    at_sm(&header, |header, sm| {
        set(
            header,
            &[("text-align", if sm { "left" } else { "center" })],
        );
    });
    holding(header, children)
}

/// The actions: `flex flex-col-reverse gap-2 sm:flex-row sm:justify-end`,
/// ending with an outline "Close" button when `show_close_button` is
/// `true`.
#[allow(non_snake_case)]
#[component]
pub fn DialogFooter(
    #[prop(optional, into)] state: Option<DialogState>,
    #[prop(optional, into)] show_close_button: Option<bool>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let footer = crate::css::element(
        "div",
        "dialog-footer",
        &[("display", "flex"), ("gap", "8px")],
    );
    at_sm(&footer, |footer, sm| {
        set(
            footer,
            &[
                ("flex-direction", if sm { "row" } else { "column-reverse" }),
                ("justify-content", if sm { "flex-end" } else { "normal" }),
            ],
        );
    });
    for child in children {
        mount_view(&footer, child);
    }
    if show_close_button.unwrap_or(false) {
        let close = part_state(state, "DialogFooter").close_button();
        style_button(
            &close,
            "button",
            ButtonVariant::Outline,
            ButtonSize::Default,
            false,
        );
        close.set_text("Close").expect("set the label");
        footer
            .append_child(&close)
            .expect("append the close button");
    }
    ViewNode::Element(footer)
}

/// The `h2` that labels the dialog: `text-lg leading-none font-semibold`.
#[allow(non_snake_case)]
#[component]
pub fn DialogTitle(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let title = part_state(state, "DialogTitle").title();
    styled(
        &title,
        "dialog-title",
        &[
            ("font-size", "18px"),
            ("line-height", "1"),
            ("font-weight", "600"),
        ],
    );
    holding(title, children)
}

/// The `p` that describes the dialog: `text-sm text-muted-foreground`.
#[allow(non_snake_case)]
#[component]
pub fn DialogDescription(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    let theme = current_theme();
    let description = part_state(state, "DialogDescription").description();
    styled(
        &description,
        "dialog-description",
        &[
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("color", theme.muted_foreground.css()),
        ],
    );
    holding(description, children)
}

#[cfg(test)]
mod tests {
    use div::prelude::*;
    use div::{KeyEventType, Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::Key;
    use crate::test_support::end_motion;
    use crate::{with_theme, Theme};

    fn page(width: i32, build: impl FnOnce() -> ViewNode) -> Document {
        let document = Document::new(width, 600).unwrap();
        with_document(&document, || {
            let view = with_theme(Theme::LIGHT, build);
            mount_view(&document.body(), view);
        });
        document.update_all().unwrap();
        document
    }

    fn example() -> ViewNode {
        view! {
            <Dialog>
                <DialogTrigger variant={ButtonVariant::Outline}>"Open"</DialogTrigger>
                <DialogContent>
                    <DialogHeader>
                        <DialogTitle>"Edit profile"</DialogTitle>
                        <DialogDescription>"Make changes here."</DialogDescription>
                    </DialogHeader>
                    <DialogFooter show_close_button={true}>
                        <button>"Save"</button>
                    </DialogFooter>
                </DialogContent>
            </Dialog>
        }
    }

    struct Parts {
        trigger: Element,
        content: Element,
    }

    fn parts(document: &Document) -> Parts {
        let trigger = document.body().first_child().unwrap().unwrap();
        let content = trigger.next_sibling().unwrap().unwrap();
        assert_eq!(
            content.get_attribute("data-slot").unwrap().as_deref(),
            Some("dialog-content")
        );
        Parts { trigger, content }
    }

    fn click(document: &Document, element: &Element) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        click_at(document, x, y);
    }

    fn click_at(document: &Document, x: f32, y: f32) {
        for kind in [
            MouseEventType::Move,
            MouseEventType::Down,
            MouseEventType::Up,
        ] {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
        document.update_all().unwrap();
    }

    fn press(document: &Document, name: &str) {
        let key = Key::from_text(name).unwrap();
        let (code, text) = (key.code(), key.text());
        document
            .dispatch_key_input(KeyEventType::Down, code, text, text, Modifiers::NONE)
            .unwrap();
        document
            .dispatch_key_input(KeyEventType::Up, code, text, None, Modifiers::NONE)
            .unwrap();
        document.update_all().unwrap();
    }

    fn last_child(element: &Element) -> Element {
        let mut child = element.first_child().unwrap().expect("a child");
        while let Some(next) = child.next_sibling().unwrap() {
            child = next;
        }
        child
    }

    fn focused(document: &Document) -> Element {
        document
            .focused_element()
            .unwrap()
            .expect("a focused element")
    }

    #[test]
    fn the_trigger_opens_a_centred_modal_over_a_half_black_backdrop() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        assert_eq!(
            content.computed_style().unwrap().display,
            div::typed_style::Display::None
        );
        assert!(content.backdrop_style().unwrap().is_none());

        click(&document, &trigger);

        end_motion(&document);
        let style = content.computed_style().unwrap();
        assert_eq!(style.display, div::typed_style::Display::Grid);
        let backdrop = content.backdrop_style().unwrap().expect("in the top layer");
        // Alpha is stored in 8 bits: 0.5 is 128/255.
        assert_eq!(backdrop.background_color, Color::from_rgba8(0, 0, 0, 128));
        // `sm:max-w-lg` at 800px: 32rem wide, centred.
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!(rect.width, 512.0);
        assert_eq!(rect.x + rect.width / 2.0, 400.0);
        assert_eq!(rect.y + rect.height / 2.0, 300.0);
        // Focus moves to the first focusable element: the save button.
        assert_eq!(focused(&document).text_content().unwrap(), "Save");
    }

    /// tw-animate's `zoom-in-95`/`fade-in-0` over 200 ms, and the reverse
    /// on closing, the dialog staying in the top layer until it ends.
    #[test]
    fn it_zooms_in_and_out_and_stays_until_its_exit_ends() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        let start = content.bounding_rect().unwrap().unwrap();
        assert!(
            (start.width - 512.0 * 0.95).abs() < 0.01,
            "zoom-in-95: {start:?}"
        );
        assert!(
            (start.x + start.width / 2.0 - 400.0).abs() < 0.01,
            "about its centre"
        );
        assert_eq!(content.computed_style().unwrap().opacity, 0.0, "fade-in-0");
        end_motion(&document);
        assert_eq!(content.bounding_rect().unwrap().unwrap().width, 512.0);
        assert_eq!(content.computed_style().unwrap().opacity, 1.0);

        press(&document, "Escape");
        // Frames, as the app runs them: an animation starts on the next.
        let start = document.get_time().unwrap();
        document.begin_frame(start + 16.0).unwrap();
        document.begin_frame(start + 116.0).unwrap();
        assert!(content.backdrop_style().unwrap().is_some(), "still shown");
        assert_eq!(
            content.get_attribute("data-state").unwrap().as_deref(),
            Some("closed")
        );
        let opacity = content.computed_style().unwrap().opacity;
        assert!(opacity > 0.0 && opacity < 1.0, "fading: {opacity}");
        document.begin_frame(start + 248.0).unwrap();
        assert!(content.backdrop_style().unwrap().is_none(), "closed");
        assert!(trigger.is_same_node(&focused(&document)).unwrap());
    }

    /// shadcn's overlay fades in over 150 ms: here the `::backdrop`, which
    /// takes the animation's name but does not run it yet.
    #[test]
    #[ignore = "engine gap: CSS animations do not run on ::backdrop (the computed animation-name is set, the opacity stays 1)"]
    fn the_overlay_fades_in() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        let backdrop = content.backdrop_style().unwrap().expect("a backdrop");
        assert_eq!(backdrop.opacity, 0.0, "fade-in-0");
        end_motion(&document);
        let backdrop = content.backdrop_style().unwrap().expect("a backdrop");
        assert_eq!(backdrop.opacity, 1.0);
    }

    #[test]
    fn escape_closes_and_focus_returns_to_the_trigger() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        press(&document, "Escape");
        end_motion(&document);
        assert_eq!(
            content.computed_style().unwrap().display,
            div::typed_style::Display::None
        );
        assert!(trigger.is_same_node(&focused(&document)).unwrap());
        assert_eq!(
            trigger.get_attribute("aria-expanded").unwrap().as_deref(),
            Some("false")
        );
    }

    #[test]
    fn a_press_on_the_backdrop_or_the_footer_close_button_closes() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        click_at(&document, 10.0, 10.0);
        end_motion(&document);
        assert!(
            content.backdrop_style().unwrap().is_none(),
            "the backdrop press"
        );

        click(&document, &trigger);

        end_motion(&document);
        let footer = content
            .first_child()
            .unwrap()
            .unwrap()
            .next_sibling()
            .unwrap()
            .unwrap();
        let close = last_child(&footer);
        assert_eq!(close.text_content().unwrap(), "Close");
        click(&document, &close);
        end_motion(&document);
        assert!(
            content.backdrop_style().unwrap().is_none(),
            "the footer's close"
        );
    }

    #[test]
    fn below_the_sm_breakpoint_the_header_centres_and_the_footer_stacks() {
        let narrow = page(600, example);
        let wide = page(800, example);
        for (document, align, direction, width) in [
            (&narrow, "center", "column-reverse", 600.0 - 32.0),
            (&wide, "left", "row", 512.0),
        ] {
            let Parts { trigger, content } = parts(document);
            click(document, &trigger);
            end_motion(document);
            let header = content.first_child().unwrap().unwrap();
            let footer = header.next_sibling().unwrap().unwrap();
            let text_align = format!("{:?}", header.computed_style().unwrap().text_align);
            assert!(text_align.to_lowercase().contains(align), "{text_align}");
            let flex = format!("{:?}", footer.computed_style().unwrap().flex_direction);
            assert_eq!(
                flex.to_lowercase().replace('_', "-").contains("reverse"),
                direction == "column-reverse",
                "{flex}"
            );
            assert_eq!(content.bounding_rect().unwrap().unwrap().width, width);
        }
    }

    #[test]
    fn the_corner_close_button_rings_on_focus() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        let close = last_child(&content);
        assert_eq!(close.computed_style().unwrap().opacity, 0.7);
        assert!(close.computed_style().unwrap().box_shadow.is_empty());
        close.focus().unwrap();
        document.update_all().unwrap();
        assert_eq!(close.computed_style().unwrap().box_shadow.len(), 2);
        // Its X icon gives it a 16px box; Enter presses it.
        let rect = close.bounding_rect().unwrap().expect("a box");
        assert_eq!((rect.width, rect.height), (16.0, 16.0));
        press(&document, "Enter");
        end_motion(&document);
        assert!(content.backdrop_style().unwrap().is_none());
    }

    /// `absolute top-4 right-4`: the close button's border box is 16px in
    /// from the content's padding edge (inside its 1px border) at the top
    /// and the right.
    #[test]
    fn the_corner_close_button_sits_16px_from_the_top_right_padding_edge() {
        let document = page(800, example);
        let Parts { trigger, content } = parts(&document);
        click(&document, &trigger);
        end_motion(&document);
        let close = last_child(&content).bounding_rect().unwrap().unwrap();
        let rect = content.bounding_rect().unwrap().unwrap();
        assert_eq!(close.y, rect.y + 1.0 + 16.0, "top-4");
        assert_eq!(
            close.x + close.width,
            rect.x + rect.width - 1.0 - 16.0,
            "right-4"
        );
    }

    /// The `sm:` listener goes with the part that registered it: the
    /// document no longer holds its callback.
    #[test]
    fn a_disposed_part_stops_listening_to_the_breakpoint() {
        let document = div::Document::new(800, 600).unwrap();
        let marker = std::rc::Rc::new(());
        let held = marker.clone();
        div::with_document(&document, || {
            let element = Element::create(&document, "div").unwrap();
            let scope = create_scope(move || {
                at_sm(&element, move |_, _| {
                    let _ = &held;
                });
            });
            assert_eq!(std::rc::Rc::strong_count(&marker), 2, "listening");
            dispose_scope(scope);
        });
        assert_eq!(
            std::rc::Rc::strong_count(&marker),
            1,
            "the callback is gone"
        );
    }
}
