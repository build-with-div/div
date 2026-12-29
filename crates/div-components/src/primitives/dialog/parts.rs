//! The dialog as components, for `view!` markup: a [`Dialog`] root and its
//! parts, a trigger, the content, its title and description, and a close
//! button, each built from a [`DialogState`] by the method of the same name.
//! They set no style; a styled dialog wraps them.
//!
//! The root provides its state to the parts built inside it (RFC 0003, the
//! amendment of 11 December 2026). A part uses the `state` it is given,
//! else its nearest root's, so a part outside a `Dialog` must be given
//! `state`.
//!
//! The title and description may be built before or after the content:
//! each sets the content's `aria-labelledby` or `aria-describedby` when the
//! content exists, and the content sets them when they already exist.

use div::prelude::*;

use super::DialogState;

/// The given state, else the nearest [`Dialog`]'s.
///
/// # Panics
///
/// If neither exists, naming the part.
fn part_state(state: Option<DialogState>, part: &str) -> DialogState {
    state.unwrap_or_else(|| {
        use_context::<DialogState>()
            .unwrap_or_else(|| panic!("{part} must be inside a Dialog, or be given state"))
    })
}

fn holding(element: Element, children: Vec<ViewNode>) -> ViewNode {
    for child in children {
        mount_view(&element, child);
    }
    ViewNode::Element(element)
}

/// The dialog root: provides `state` to the parts in `children`, and, like
/// Radix's root, renders no element of its own.
#[allow(non_snake_case)]
#[component]
pub fn Dialog(
    #[prop(builder_default = DialogState::new(Default::default()))] state: DialogState,
    children: Children,
) -> ViewNode {
    provide_context(state);
    ViewNode::Fragment(children.build())
}

/// The button that opens and closes the dialog, holding `children`:
/// [`DialogState::trigger`]. It must be inside a [`Dialog`] unless it is
/// given `state`.
#[allow(non_snake_case)]
#[component]
pub fn DialogTrigger(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    holding(part_state(state, "DialogTrigger").trigger(), children)
}

/// The `<dialog>` element, shown as a modal dialog while the state is open,
/// holding `children`: [`DialogState::content`]. Build one per state. It
/// must be inside a [`Dialog`] unless it is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn DialogContent(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    holding(part_state(state, "DialogContent").content(), children)
}

/// The `h2` that labels the content, holding `children`:
/// [`DialogState::title`]. It must be inside a [`Dialog`] unless it is
/// given `state`.
#[allow(non_snake_case)]
#[component]
pub fn DialogTitle(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    holding(part_state(state, "DialogTitle").title(), children)
}

/// The `p` that describes the content, holding `children`:
/// [`DialogState::description`]. It must be inside a [`Dialog`] unless it
/// is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn DialogDescription(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    holding(
        part_state(state, "DialogDescription").description(),
        children,
    )
}

/// A button that closes the dialog, holding `children`:
/// [`DialogState::close_button`]. It must be inside a [`Dialog`] unless it
/// is given `state`.
#[allow(non_snake_case)]
#[component]
pub fn DialogClose(
    #[prop(optional, into)] state: Option<DialogState>,
    children: Vec<ViewNode>,
) -> ViewNode {
    holding(part_state(state, "DialogClose").close_button(), children)
}

#[cfg(test)]
mod tests {
    use div::prelude::{create_signal, with_document, Document, Element};
    use div::{Modifiers, MouseButton, MouseEventType};

    use super::*;
    use crate::primitives::DialogOptions;

    struct Built {
        state: DialogState,
        trigger: Element,
        content: Element,
        title: Element,
        description: Element,
        close: Element,
    }

    fn first_child(element: &Element) -> Element {
        element.first_child().unwrap().expect("a first child")
    }

    fn next(element: &Element) -> Element {
        element.next_sibling().unwrap().expect("a next sibling")
    }

    /// How the example passes the state to its parts.
    #[derive(Clone, Copy)]
    enum Markup {
        /// `state={..}` on every part, without a root.
        Explicit,
        /// A `Dialog` root, and no `state` on the parts.
        InRoot,
    }

    /// shadcn's dialog example in `view!` markup, with its block structure:
    /// the fields sit in a block of their own. (An open `<dialog>` whose
    /// block child is followed by inline content is too short in Div, an
    /// engine gap named in the components track.) The parts' children are
    /// built before the part, so the title and description exist before
    /// the content does, the opposite order of the primitive's own tests.
    fn build(document: &Document, options: DialogOptions, markup: Markup) -> Built {
        with_document(document, || {
            let state = DialogState::new(options);
            let view = match markup {
                Markup::Explicit => view! {
                    <div>
                        <DialogTrigger state={state.clone()}>"Open"</DialogTrigger>
                        <DialogContent state={state.clone()}>
                            <div>
                                <DialogTitle state={state.clone()}>"Edit profile"</DialogTitle>
                                <DialogDescription state={state.clone()}>
                                    "Make changes to your profile."
                                </DialogDescription>
                            </div>
                            <div>
                                <input />
                            </div>
                            <div>
                                <DialogClose state={state.clone()}>"Close"</DialogClose>
                            </div>
                        </DialogContent>
                    </div>
                },
                Markup::InRoot => view! {
                    <div>
                        <Dialog state={state.clone()}>
                            <DialogTrigger>"Open"</DialogTrigger>
                            <DialogContent>
                                <div>
                                    <DialogTitle>"Edit profile"</DialogTitle>
                                    <DialogDescription>
                                        "Make changes to your profile."
                                    </DialogDescription>
                                </div>
                                <div>
                                    <input />
                                </div>
                                <div>
                                    <DialogClose>"Close"</DialogClose>
                                </div>
                            </DialogContent>
                        </Dialog>
                    </div>
                },
            };
            let body = document.body();
            mount_view(&body, view);
            let wrapper = first_child(&body);
            let trigger = first_child(&wrapper);
            let content = next(&trigger);
            let header = first_child(&content);
            let title = first_child(&header);
            let description = next(&title);
            let footer = next(&next(&header));
            let close = first_child(&footer);
            Built {
                state,
                trigger,
                content,
                title,
                description,
                close,
            }
        })
    }

    fn attribute(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    fn click(document: &Document, element: &Element) {
        let rect = element.bounding_rect().unwrap().expect("a box");
        let (x, y) = (rect.x + rect.width / 2.0, rect.y + rect.height / 2.0);
        for kind in [MouseEventType::Down, MouseEventType::Up] {
            document
                .dispatch_mouse_event(kind, x, y, MouseButton::Main, Modifiers::NONE)
                .unwrap();
        }
    }

    fn the_parts_relate_as_the_methods_do(markup: Markup) {
        let document = Document::new(800, 600).unwrap();
        let built = build(&document, DialogOptions::default(), markup);

        assert_eq!(
            built.trigger.local_name().unwrap().as_deref(),
            Some("button")
        );
        assert_eq!(
            built.content.local_name().unwrap().as_deref(),
            Some("dialog")
        );
        assert_eq!(
            attribute(&built.trigger, "aria-controls"),
            attribute(&built.content, "id")
        );
        assert_eq!(
            attribute(&built.trigger, "aria-haspopup").as_deref(),
            Some("dialog")
        );
        // The title and description were built first, so the content set
        // the relations itself.
        let title_id = attribute(&built.title, "id").expect("the title has an id");
        let description_id =
            attribute(&built.description, "id").expect("the description has an id");
        assert_eq!(
            attribute(&built.content, "aria-labelledby").as_deref(),
            Some(title_id.as_str())
        );
        assert_eq!(
            attribute(&built.content, "aria-describedby").as_deref(),
            Some(description_id.as_str())
        );
        assert_eq!(built.close.local_name().unwrap().as_deref(), Some("button"));
    }

    fn the_trigger_opens_and_the_close_button_closes(markup: Markup) {
        let document = Document::new(800, 600).unwrap();
        let built = build(&document, DialogOptions::default(), markup);
        document.begin_frame(16.0).unwrap();
        assert!(!built.state.is_open());
        assert_eq!(attribute(&built.content, "open"), None);

        click(&document, &built.trigger);
        document.begin_frame(33.0).unwrap();
        assert!(built.state.is_open());
        assert!(attribute(&built.content, "open").is_some());
        assert_eq!(
            attribute(&built.trigger, "aria-expanded").as_deref(),
            Some("true")
        );

        click(&document, &built.close);
        document.begin_frame(50.0).unwrap();
        assert!(!built.state.is_open());
        assert_eq!(attribute(&built.content, "open"), None);
    }

    fn a_controlled_dialog_reports_and_follows_its_signal(markup: Markup) {
        let document = Document::new(800, 600).unwrap();
        let open = with_document(&document, || create_signal(false));
        let built = build(
            &document,
            DialogOptions {
                open: Some(open),
                ..DialogOptions::default()
            },
            markup,
        );
        document.begin_frame(16.0).unwrap();
        // The trigger asks; the caller decides.
        click(&document, &built.trigger);
        assert!(!built.state.is_open());
        open.set(true);
        document.begin_frame(33.0).unwrap();
        assert!(attribute(&built.content, "open").is_some());
    }

    /// The example's tests, once for each markup: the parts behave the same
    /// whether they are given the state or find it in their root.
    macro_rules! for_each_markup {
        ($($name:ident),* $(,)?) => {
            mod explicit {
                $(#[test]
                fn $name() {
                    super::$name(super::Markup::Explicit);
                })*
            }
            mod in_root {
                $(#[test]
                fn $name() {
                    super::$name(super::Markup::InRoot);
                })*
            }
        };
    }

    for_each_markup!(
        the_parts_relate_as_the_methods_do,
        the_trigger_opens_and_the_close_button_closes,
        a_controlled_dialog_reports_and_follows_its_signal,
    );

    /// The tree under `element`: each node's name, attributes and text.
    fn dump(element: &Element) -> String {
        let mut out = format!(
            "<{:?} {:?} {:?}>",
            element.local_name().unwrap(),
            element.attributes().unwrap(),
            element.text_content().unwrap()
        );
        let mut child = element.first_child().unwrap();
        while let Some(node) = child {
            out.push_str(&dump(&node));
            child = node.next_sibling().unwrap();
        }
        out
    }

    /// `text` with each number in a generated id (a quoted value starting
    /// `div-`) replaced by the order of its first appearance, so two trees
    /// that differ only in their unique ids' counters compare equal.
    fn canonical_numbers(text: &str) -> String {
        let mut seen: Vec<String> = Vec::new();
        let mut out = String::new();
        let mut digits = String::new();
        let mut flush = |digits: &mut String, out: &mut String| {
            let quoted = out.rsplit('"').next().unwrap_or_default();
            if !digits.is_empty() && !quoted.starts_with("div-") {
                out.push_str(digits);
                digits.clear();
            } else if !digits.is_empty() {
                let index = seen
                    .iter()
                    .position(|seen| seen == digits)
                    .unwrap_or_else(|| {
                        seen.push(digits.clone());
                        seen.len() - 1
                    });
                out.push_str(&format!("#{index}"));
                digits.clear();
            }
        };
        for character in text.chars() {
            if character.is_ascii_digit() {
                digits.push(character);
            } else {
                flush(&mut digits, &mut out);
                out.push(character);
            }
        }
        flush(&mut digits, &mut out);
        out
    }

    /// Both markups build the same elements, attributes and ids.
    #[test]
    fn both_markups_build_the_same_dom() {
        let serialize = |markup| {
            let document = Document::new(800, 600).unwrap();
            build(&document, DialogOptions::default(), markup);
            canonical_numbers(&dump(&document.body()))
        };
        assert_eq!(serialize(Markup::Explicit), serialize(Markup::InRoot));
    }

    /// A part given `state` uses it over its root's.
    #[test]
    fn a_given_state_overrides_the_root() {
        let document = Document::new(800, 600).unwrap();
        with_document(&document, || {
            let outer = DialogState::new(DialogOptions::default());
            let given = DialogState::new(DialogOptions::default());
            let view = view! {
                <div>
                    <Dialog state={outer.clone()}>
                        <DialogTrigger>"Outer"</DialogTrigger>
                        <DialogTrigger state={given.clone()}>"Given"</DialogTrigger>
                        <DialogContent>"Outer content"</DialogContent>
                    </Dialog>
                    <DialogContent state={given.clone()}>"Given content"</DialogContent>
                </div>
            };
            mount_view(&document.body(), view);
        });
        // The root renders no element, so its parts are the wrapper's
        // children: two triggers, then the two contents.
        let own = first_child(&first_child(&document.body()));
        let other = next(&own);
        let outer_content = next(&other);
        let given_content = next(&outer_content);
        assert_eq!(
            attribute(&own, "aria-controls"),
            attribute(&outer_content, "id")
        );
        assert_eq!(
            attribute(&other, "aria-controls"),
            attribute(&given_content, "id")
        );
        assert_ne!(
            attribute(&outer_content, "id"),
            attribute(&given_content, "id")
        );
    }

    /// Each part, outside a `Dialog` and without `state`, panics naming
    /// itself.
    macro_rules! panics_outside_a_dialog {
        ($($test:ident: $part:ident, $message:literal;)*) => {$(
            #[test]
            #[should_panic(expected = $message)]
            fn $test() {
                let document = Document::new(800, 600).unwrap();
                with_document(&document, || view! { <$part>"Part"</$part> });
            }
        )*};
    }

    panics_outside_a_dialog!(
        a_trigger_outside_a_dialog_panics: DialogTrigger,
            "DialogTrigger must be inside a Dialog, or be given state";
        content_outside_a_dialog_panics: DialogContent,
            "DialogContent must be inside a Dialog, or be given state";
        a_title_outside_a_dialog_panics: DialogTitle,
            "DialogTitle must be inside a Dialog, or be given state";
        a_description_outside_a_dialog_panics: DialogDescription,
            "DialogDescription must be inside a Dialog, or be given state";
        a_close_button_outside_a_dialog_panics: DialogClose,
            "DialogClose must be inside a Dialog, or be given state";
    );
}
