//! Combobox: the headless combobox behind shadcn/ui's combobox example, a
//! [`super::popover`] whose content is a [`super::command`] menu. Written
//! for Div from the WAI-ARIA Authoring Practices Guide's "Select-Only
//! Combobox" and combobox-with-listbox patterns. It is not a port.
//!
//! - The trigger is the popover's button with `role="combobox"`; it keeps
//!   the popover's `aria-expanded`, `aria-controls` and `data-state`.
//! - Opening shows the popover and moves focus to the command's input,
//!   with the search cleared and the first item active. Escape, a press
//!   outside and choosing close it; focus returns to the trigger.
//! - Choosing an item makes its value the combobox's value, or clears
//!   the value when it was already chosen (as shadcn's example does,
//!   unless [`ComboboxOptions::deselect`] is off), then closes. The chosen
//!   item has `data-checked="true"`, for the styled layer's check mark.
//!
//! The styled layer builds the trigger's label from [`ComboboxState::value`]
//! and adds classes. Not built: several values, typing into the trigger
//! itself (an editable combobox).

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::{create_effect, untrack, Element, Signal};

use super::command::{CommandOptions, CommandState, OnCommandSelect};
use super::controllable::{Controllable, OnChange};
use super::popover::{PopoverOptions, PopoverState};
use super::roving_focus::set_attribute;
use crate::bool_prop::{BoolProp, Disabled};

/// How a [`ComboboxState`] starts.
#[derive(Clone)]
pub struct ComboboxOptions {
    /// The chosen value, held by the caller (controlled), or `None`.
    pub value: Option<Signal<String>>,
    /// The value when uncontrolled.
    pub default_value: String,
    /// Called with the new value when the user chooses.
    pub on_value_change: Option<OnChange<String>>,
    /// Whether choosing the chosen item clears the value.
    pub deselect: bool,
    /// The popover's open state and its callbacks.
    pub popover: PopoverOptions,
    /// The command menu's options (its filter, looping, label).
    pub command: CommandOptions,
}

impl Default for ComboboxOptions {
    fn default() -> Self {
        Self {
            value: None,
            default_value: String::new(),
            on_value_change: None,
            deselect: true,
            popover: PopoverOptions::default(),
            command: CommandOptions::default(),
        }
    }
}

/// The state of one combobox, shared by its parts. Clones share it.
#[derive(Clone)]
pub struct ComboboxState {
    value: Controllable<String>,
    deselect: bool,
    disabled: Disabled,
    popover: PopoverState,
    command: CommandState,
}

impl ComboboxState {
    /// Create state for a combobox using the given initial options.
    pub fn new(options: ComboboxOptions) -> Self {
        let value = match options.value {
            Some(signal) => {
                Controllable::controlled_for("Combobox", "value", signal, options.on_value_change)
            }
            None => Controllable::uncontrolled(options.default_value, options.on_value_change),
        };
        let state = Self {
            value,
            deselect: options.deselect,
            disabled: Disabled::new(false),
            popover: PopoverState::new(options.popover),
            command: CommandState::new(options.command),
        };
        // Closing forgets the search and the active item, as unmounting
        // the content does: cmdk mounts again with the first item active.
        // The pointer can make another one active as the content fades out.
        let (again, was_closed) = (state.clone(), Cell::new(false));
        create_effect(move || {
            let closed = !again.popover.is_open();
            untrack(|| {
                if closed {
                    again.command.set_search("");
                }
                if closed || was_closed.get() {
                    again.command.filter_and_activate_first();
                }
            });
            was_closed.set(closed);
        });
        state
    }

    /// The chosen value, or empty. Inside an effect, the effect reruns
    /// when it changes.
    pub fn value(&self) -> String {
        self.value.get()
    }

    /// Whether the list is open.
    pub fn is_open(&self) -> bool {
        self.popover.is_open()
    }

    /// Open or close the list, as the user does.
    pub fn set_open(&self, open: bool) {
        self.popover.set_open(open);
    }

    /// The popover, for its placement.
    pub fn popover(&self) -> &PopoverState {
        &self.popover
    }

    /// The command menu, for its root, input, list, groups, separators
    /// and empty element. Build items with [`Self::item`].
    pub fn command(&self) -> &CommandState {
        &self.command
    }

    /// The trigger: the popover's button with `role="combobox"`.
    pub fn trigger(&self) -> Element {
        let trigger = self.popover.trigger();
        set_attribute(&trigger, "role", "combobox");
        self.disabled
            .prop()
            .attributes(&trigger, &[("disabled", "")]);
        let state = self.clone();
        create_effect(move || {
            if state.is_disabled() {
                untrack(|| {
                    if state.is_open() {
                        state.set_open(false);
                    }
                });
            }
        });
        trigger
    }

    /// Whether the trigger is disabled. Inside an effect, the effect reruns
    /// when that changes.
    pub fn is_disabled(&self) -> bool {
        self.disabled.get()
    }

    /// Disable the trigger while `disabled` is true, for as long as the
    /// component that calls this is there. An open list closes.
    pub fn disable_while(&self, disabled: impl Into<BoolProp>) {
        self.disabled.add(disabled.into());
    }

    /// The popover's content, to hold the command's root.
    pub fn content(&self) -> Element {
        self.popover.content()
    }

    /// An item that chooses `value`; `on_select` runs after.
    pub fn item(
        &self,
        value: &str,
        keywords: &[&str],
        disabled: impl Into<BoolProp>,
        on_select: Option<OnCommandSelect>,
    ) -> Element {
        let state = self.clone();
        let choose: OnCommandSelect = Rc::new(move |chosen: &str| {
            // The list still takes presses while it fades: the second press
            // of a double click would clear what the first one chose.
            if !state.popover.is_still_open() {
                return;
            }
            let current = state.value.try_get().unwrap_or_default();
            let next = if state.deselect && current == chosen {
                String::new()
            } else {
                chosen.to_owned()
            };
            state.value.set(next);
            state.popover.set_open(false);
            if let Some(on_select) = &on_select {
                on_select(chosen);
            }
        });
        let item = self.command.item(value, keywords, disabled, Some(choose));
        let (state, weak, own) = (self.clone(), item.downgrade(), value.to_owned());
        create_effect(move || {
            let checked = state.value.get() == own;
            if let Some(item) = weak.upgrade() {
                set_attribute(
                    &item,
                    "data-checked",
                    if checked { "true" } else { "false" },
                );
            }
        });
        item
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use div::prelude::{with_document, Document};

    use super::*;
    use crate::primitives::popover::tests::Driver;
    use crate::primitives::Key;

    const FRAMEWORKS: [(&str, &str); 5] = [
        ("next.js", "Next.js"),
        ("sveltekit", "SvelteKit"),
        ("nuxt.js", "Nuxt.js"),
        ("remix", "Remix"),
        ("astro", "Astro"),
    ];

    struct Page {
        driver: Driver,
        state: ComboboxState,
        trigger: Element,
        content: Element,
        input: Element,
        items: Vec<Element>,
        changes: Rc<RefCell<Vec<String>>>,
    }

    fn page() -> Page {
        let document = Document::new(800, 600).unwrap();
        let changes = Rc::new(RefCell::new(Vec::new()));
        let recorded = changes.clone();
        let (state, trigger, content, input, items) = with_document(&document, || {
            let state = ComboboxState::new(ComboboxOptions {
                on_value_change: Some(Rc::new(move |value: String| {
                    recorded.borrow_mut().push(value)
                })),
                ..ComboboxOptions::default()
            });
            let wrapper = Element::create(&document, "div").unwrap();
            wrapper.set_attribute("style", "padding: 40px").unwrap();
            let trigger = state.trigger();
            trigger.set_text("Select framework...").unwrap();
            let content = state.content();
            content.set_attribute("style", "width: 200px").unwrap();
            let command = state.command();
            let root = command.root();
            let input = command.input();
            let list = command.list();
            let empty = command.empty();
            empty.set_text("No framework found.").unwrap();
            list.append_child(&empty).unwrap();
            let group = command.group(None);
            let items: Vec<Element> = FRAMEWORKS
                .iter()
                .map(|(value, label)| {
                    let item = state.item(label, &[value], false, None);
                    item.set_attribute("style", "height: 28px").unwrap();
                    item.set_text(label).unwrap();
                    group.items.append_child(&item).unwrap();
                    item
                })
                .collect();
            list.append_child(&group.element).unwrap();
            root.append_child(&input).unwrap();
            root.append_child(&list).unwrap();
            content.append_child(&root).unwrap();
            wrapper.append_child(&trigger).unwrap();
            wrapper.append_child(&content).unwrap();
            document.body().append_child(&wrapper).unwrap();
            (state, trigger, content, input, items)
        });
        let mut driver = Driver::new(document);
        driver.frames(32.0);
        Page {
            driver,
            state,
            trigger,
            content,
            input,
            items,
            changes,
        }
    }

    fn focused_is(page: &Page, element: &Element) -> bool {
        page.driver
            .focused()
            .is_some_and(|focused| focused.is_same_node(element).unwrap())
    }

    fn attr(element: &Element, name: &str) -> Option<String> {
        element.get_attribute(name).unwrap()
    }

    fn type_text(page: &mut Page, text: &str) {
        page.driver.document.dispatch_text_input(text).unwrap();
        page.driver.document.update_all().unwrap();
        page.driver.frames(16.0);
    }

    #[test]
    fn a_second_click_on_the_closing_list_chooses_nothing() {
        let mut page = page();
        let motion = div::StyleSheet::parse(
            "@keyframes leave { from { opacity: 1 } to { opacity: 0 } }
             [popover][data-state='closed'] { animation: leave 150ms }",
        )
        .unwrap();
        page.driver.document.adopt_stylesheet(&motion).unwrap();
        page.driver.click(&page.trigger);
        page.driver.frames(200.0);
        page.driver.click(&page.items[1]);
        assert_eq!(page.state.value(), "SvelteKit");
        page.driver.frames(32.0);
        assert!(!page.state.is_open());
        assert!(page.content.is_popover_open().unwrap(), "still fading out");
        page.driver.click(&page.items[1]);
        page.driver.press(Key::Enter);
        assert_eq!(page.state.value(), "SvelteKit");
        assert_eq!(*page.changes.borrow(), ["SvelteKit"]);
        page.driver.hover(&page.items[3]);
        page.driver.frames(400.0);
        assert!(!page.content.is_popover_open().unwrap());
        // Open, a click on the chosen item clears it, and the pointer's last
        // way over the list left nothing behind.
        page.driver.click(&page.trigger);
        page.driver.frames(200.0);
        assert_eq!(
            attr(&page.input, "aria-activedescendant"),
            attr(&page.items[0], "id")
        );
        page.driver.click(&page.items[1]);
        assert_eq!(page.state.value(), "");
    }

    #[test]
    fn opening_focuses_the_search_and_choosing_closes_with_the_value() {
        let mut page = page();
        assert_eq!(attr(&page.trigger, "role").as_deref(), Some("combobox"));
        assert_eq!(
            attr(&page.trigger, "aria-expanded").as_deref(),
            Some("false")
        );
        page.driver.click(&page.trigger);
        assert!(page.state.is_open());
        assert!(page.content.is_popover_open().unwrap());
        assert_eq!(
            attr(&page.trigger, "aria-expanded").as_deref(),
            Some("true")
        );
        assert!(focused_is(&page, &page.input), "the search takes focus");
        assert_eq!(
            attr(&page.input, "aria-activedescendant"),
            attr(&page.items[0], "id"),
            "the first item is active"
        );
        type_text(&mut page, "nu");
        page.driver.press(Key::Enter);
        assert_eq!(page.state.value(), "Nuxt.js");
        assert_eq!(*page.changes.borrow(), ["Nuxt.js"]);
        assert!(!page.state.is_open(), "choosing closes it");
        assert!(!page.content.is_popover_open().unwrap());
        assert!(
            focused_is(&page, &page.trigger),
            "focus returns to the trigger"
        );
        assert_eq!(
            attr(&page.items[2], "data-checked").as_deref(),
            Some("true")
        );
        assert_eq!(
            attr(&page.items[0], "data-checked").as_deref(),
            Some("false")
        );
    }

    #[test]
    fn reopening_forgets_the_search_and_choosing_again_clears_the_value() {
        let mut page = page();
        page.driver.click(&page.trigger);
        type_text(&mut page, "astro");
        page.driver.press(Key::Enter);
        assert_eq!(page.state.value(), "Astro");
        page.driver.click(&page.trigger);
        assert_eq!(page.state.command().search(), "", "the search starts empty");
        assert_eq!(page.input.control_value().unwrap().as_deref(), Some(""));
        page.driver.press(Key::End);
        page.driver.press(Key::Enter);
        assert_eq!(page.state.value(), "", "choosing the chosen item clears it");
    }

    #[test]
    fn escape_closes_without_choosing() {
        let page = page();
        page.trigger.focus().unwrap();
        page.driver.press(Key::Enter);
        assert!(page.state.is_open());
        page.driver.press(Key::ArrowDown);
        page.driver.press(Key::Escape);
        assert!(!page.state.is_open());
        assert_eq!(page.state.value(), "");
        assert!(focused_is(&page, &page.trigger));
    }

    #[test]
    fn a_click_on_an_item_chooses_it() {
        let page = page();
        page.driver.click(&page.trigger);
        page.driver.click(&page.items[1]);
        assert_eq!(page.state.value(), "SvelteKit");
        assert!(!page.state.is_open());
    }
}
