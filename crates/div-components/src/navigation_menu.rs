//! Disclosure navigation: buttons show lists of ordinary links, not application menus.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;

use crate::bool_prop::BoolProp;
use crate::css::{
    black_shadow, element, set, set_border, set_color, set_transition, with_opacity,
};
use crate::icons::{icon_element, Icon};
use crate::landmark_parts::{mount, name};
use crate::primitives::collection::sort_in_tree_order;
use crate::primitives::id::unique_id;
use crate::primitives::roving_focus::{listen, same, set_attribute};
use crate::theme::look;

// `list-none`, which the typed setters cannot express.
div::stylesheet!(list {
    [data-slot="navigation-menu-list"] { list-style: none }
});
use crate::primitives::timer::{after, FrameTimer};
use crate::primitives::{Direction, Held, Key};
use crate::states::{adopt_once, ring, theme_name, Rule, StateRules, Target, When};

#[derive(Clone)]
struct Menu {
    open: Signal<Option<String>>,
    entry: Signal<Option<bool>>,
    top: Rc<RefCell<Vec<WeakElement>>>,
    timer: Rc<RefCell<Option<FrameTimer>>>,
    hover_open: Rc<Cell<bool>>,
    direction: Direction,
    hover: bool,
    viewport: bool,
}

impl Menu {
    fn stop_timer(&self) {
        if let Some(timer) = self.timer.borrow_mut().take() {
            timer.cancel();
        }
    }

    fn show(&self, next: Option<String>, hover: bool) {
        self.stop_timer();
        self.hover_open.set(hover);
        self.entry.set(None);
        self.open.set(next);
    }

    fn register(&self, node: &Element) {
        self.top.borrow_mut().push(node.downgrade());
    }
}

#[derive(Clone)]
struct Item {
    key: String,
    trigger_id: String,
    content_id: String,
    trigger: Rc<RefCell<Option<WeakElement>>>,
    links: Rc<RefCell<Vec<WeakElement>>>,
    controls: Rc<crate::landmark_parts::Controls>,
    menu: Menu,
}

impl Item {
    fn is_open(&self) -> bool {
        self.menu.open.get().as_ref() == Some(&self.key)
    }

    fn focus_link(&self, last: bool) {
        let mut candidates = connected(&self.links);
        if last {
            candidates.reverse();
        }
        for candidate in candidates {
            if candidate.focus().is_ok() {
                break;
            }
        }
    }

    fn close(&self, restore: bool) {
        if self.is_open() {
            if restore {
                if let Some(trigger) = self
                    .trigger
                    .borrow()
                    .as_ref()
                    .and_then(|weak| weak.upgrade())
                {
                    let _ = trigger.focus();
                }
            }
            self.menu.show(None, false);
        }
    }
}

fn connected(list: &RefCell<Vec<WeakElement>>) -> Vec<Element> {
    let mut list = list.borrow_mut();
    list.retain(|weak| weak.upgrade().is_some());
    let mut nodes: Vec<_> = list
        .iter()
        .filter_map(|weak| weak.upgrade())
        .filter(|node| {
            node.is_connected().unwrap_or(false)
                && node.get_attribute("disabled").ok().flatten().is_none()
        })
        .collect();
    sort_in_tree_order(&mut nodes, Element::clone);
    nodes
}

fn move_focus(
    list: &RefCell<Vec<WeakElement>>,
    key: Key,
    target: &Element,
    vertical: bool,
    dir: Direction,
) -> bool {
    let nodes = connected(list);
    let Some(index) = nodes.iter().position(|node| same(node, target)) else {
        return false;
    };
    let count = nodes.len();
    let next = match key {
        Key::Home => 0,
        Key::End => count - 1,
        Key::ArrowUp if vertical => (index + count - 1) % count,
        Key::ArrowDown if vertical => (index + 1) % count,
        Key::ArrowLeft if !vertical => {
            (index + if dir == Direction::Rtl { 1 } else { count - 1 }) % count
        }
        Key::ArrowRight if !vertical => {
            (index + if dir == Direction::Rtl { count - 1 } else { 1 }) % count
        }
        _ => return false,
    };
    nodes[next].focus().is_ok()
}

/// A labeled navigation landmark. Disclosure panels appear below the whole menu by default.
/// With `inline_panels`, each panel instead anchors to its own item.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenu(
    #[prop(default = String::from("Main navigation"), into)] label: String,
    #[prop(optional)] dir: Direction,
    #[prop(optional)] disable_hover: bool,
    #[prop(optional)] inline_panels: bool,
    children: Children,
) -> ViewNode {
    let state = Menu {
        open: create_signal(None),
        entry: create_signal(None),
        top: Default::default(),
        timer: Default::default(),
        hover_open: Default::default(),
        direction: dir,
        hover: !disable_hover,
        viewport: !inline_panels,
    };
    let root = element(
        "nav",
        "navigation-menu",
        &[
            // `relative flex max-w-max flex-1 items-center justify-center`.
            ("position", "relative"),
            ("display", "flex"),
            ("max-width", "max-content"),
            ("flex-grow", "1"),
            ("flex-shrink", "1"),
            ("flex-basis", "0%"),
            ("align-items", "center"),
            ("justify-content", "center"),
        ],
    );
    name(&root, &label);
    crate::landmark_parts::role(&root, div::AccessibilityRole::Navigation);
    set_attribute(&root, "dir", dir.name());
    set_attribute(
        &root,
        "data-viewport",
        if inline_panels { "false" } else { "true" },
    );
    let doc_root = current_document().document_element();
    for kind in ["pointerdown", "focusin"] {
        let state = state.clone();
        let weak = root.downgrade();
        let handle = doc_root
            .on(kind, move |event| {
                if let (Some(root), Some(target)) = (weak.upgrade(), event.target()) {
                    if !root.contains(&target).unwrap_or(false) {
                        state.show(None, false);
                    }
                }
            })
            .expect("listen for outside navigation");
        on_cleanup(move || {
            let _ = handle.remove();
        });
    }
    let leaving = state.clone();
    listen(&root, "pointerleave", move |_| {
        leaving.stop_timer();
        if leaving.hover_open.get() {
            let state = leaving.clone();
            let timer = after(150.0, move || state.show(None, false));
            *leaving.timer.borrow_mut() = Some(timer);
        }
    });
    let entering = state.clone();
    listen(&root, "pointerenter", move |_| entering.stop_timer());
    let cleanup = state.clone();
    on_cleanup(move || cleanup.stop_timer());
    provide_context(state);
    mount(root, children.build())
}

/// The top-level list of links and disclosure buttons.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenuList(children: Vec<ViewNode>) -> ViewNode {
    adopt_once("div-navigation-menu-list", &list::SHEET);
    mount(
        element(
            "ul",
            "navigation-menu-list",
            // `group flex flex-1 list-none items-center justify-center gap-1`.
            &[
                ("display", "flex"),
                ("flex-grow", "1"),
                ("flex-shrink", "1"),
                ("flex-basis", "0%"),
                ("align-items", "center"),
                ("justify-content", "center"),
                ("gap", "4px"),
            ],
        ),
        children,
    )
}

/// An item containing either a top-level link or a trigger and its content.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenuItem(children: Children) -> ViewNode {
    let menu = use_context::<Menu>().expect("NavigationMenuItem needs NavigationMenu");
    let root = element("li", "navigation-menu-item", &[]);
    if !menu.viewport {
        set(&root, &[("position", "relative")]);
    }
    provide_context(Item {
        key: unique_id("nav-item"),
        trigger_id: unique_id("nav-trigger"),
        content_id: unique_id("nav-panel"),
        trigger: Default::default(),
        links: Default::default(),
        controls: crate::landmark_parts::Controls::named_target().into(),
        menu,
    });
    mount(root, children.build())
}

/// A trigger for the panel in the same item. Up or Down opens and enters it.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenuTrigger(
    #[prop(optional, into)] disabled: BoolProp,
    children: Vec<ViewNode>,
) -> ViewNode {
    let item = use_context::<Item>().expect("NavigationMenuTrigger needs NavigationMenuItem");
    let trigger = element(
        "button",
        "navigation-menu-trigger",
        &[
            ("display", "inline-flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("height", "36px"),
            ("width", "max-content"),
            ("padding", "8px 16px"),
            ("font-weight", "500"),
        ],
    );
    trigger
        .set_native_appearance(false)
        .expect("authored navigation button");
    set_attribute(&trigger, "type", "button");
    set_attribute(&trigger, "id", &item.trigger_id);
    set_attribute(&trigger, "aria-controls", &item.content_id);
    item.controls.controller(&trigger);
    disabled.attributes(&trigger, &[("disabled", "")]);
    nav_surface(&trigger, Surface::Trigger);
    *item.trigger.borrow_mut() = Some(trigger.downgrade());
    item.menu.register(&trigger);
    let icon = icon_element(Icon::ChevronDown, 12.0);
    set(
        &icon,
        &[
            ("margin-left", "4px"),
            ("pointer-events", "none"),
        ],
    );
    // `transition duration-300`; only its turn changes.
    set_transition(&icon, "transform");
    set(&icon, &[("transition-duration", "300ms")]);
    let weak = trigger.downgrade();
    let weak_icon = icon.downgrade();
    let expanded = item.clone();
    create_effect(move || {
        let open = expanded.is_open();
        if let Some(trigger) = weak.upgrade() {
            set_attribute(
                &trigger,
                "aria-expanded",
                if open { "true" } else { "false" },
            );
            set_attribute(&trigger, "data-state", if open { "open" } else { "closed" });
        }
        if let Some(icon) = weak_icon.upgrade() {
            set(
                &icon,
                &[(
                    "transform",
                    if open {
                        "translateY(1px) rotate(180deg)"
                    } else {
                        "translateY(1px)"
                    },
                )],
            );
        }
    });
    let toggle = item.clone();
    let blocked = disabled.clone();
    listen(&trigger, "click", move |_| {
        if blocked.get_untracked() {
            return;
        }
        let next =
            (!toggle.is_open() || toggle.menu.hover_open.get()).then(|| toggle.key.clone());
        toggle.menu.show(next, false);
    });
    let keyboard = item.clone();
    listen(&trigger, "keydown", move |event| {
        if event.default_prevented() || Held::of(event).any() {
            return;
        }
        match Key::of(event) {
            Some(Key::ArrowDown | Key::ArrowUp) => {
                let last = Key::of(event) == Some(Key::ArrowUp);
                if keyboard.is_open() {
                    keyboard.menu.stop_timer();
                    keyboard.menu.hover_open.set(false);
                    keyboard.focus_link(last);
                } else {
                    keyboard.menu.show(Some(keyboard.key.clone()), false);
                    keyboard.menu.entry.set(Some(last));
                }
                event.prevent_default();
            }
            Some(Key::Escape) if keyboard.is_open() => {
                keyboard.close(false);
                event.prevent_default();
            }
            Some(key) => {
                if let Some(target) = event.target() {
                    if move_focus(
                        &keyboard.menu.top,
                        key,
                        &target,
                        false,
                        keyboard.menu.direction,
                    ) {
                        event.prevent_default();
                    }
                }
            }
            _ => {}
        }
    });
    if item.menu.hover {
        let hover = item.clone();
        listen(&trigger, "pointerenter", move |event| {
            if event
                .pointer_info()
                .is_some_and(|info| info.pointer_type != div::PointerType::Mouse)
            {
                return;
            }
            hover.menu.stop_timer();
            if hover.is_open() || disabled.get_untracked() {
                return;
            }
            let (item, blocked) = (hover.clone(), disabled.clone());
            let timer = after(200.0, move || {
                if !blocked.get_untracked() {
                    item.menu.show(Some(item.key.clone()), true);
                }
            });
            *hover.menu.timer.borrow_mut() = Some(timer);
        });
        let hover = item.clone();
        listen(&trigger, "pointerleave", move |_| {
            if !hover.is_open() {
                hover.menu.stop_timer();
            }
        });
    }
    for child in children {
        mount_view(&trigger, child);
    }
    trigger
        .append_child(&icon)
        .expect("append navigation chevron");
    ViewNode::Element(trigger)
}

#[derive(Clone)]
struct Panel;

/// A panel of navigation links opened by the trigger in the same item.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenuContent(children: Children) -> ViewNode {
    let item = use_context::<Item>().expect("NavigationMenuContent needs NavigationMenuItem");
    let theme = look();
    let panel = element(
        "div",
        "navigation-menu-content",
        &[
            ("position", "absolute"),
            // `top-full left-0 z-50 mt-1.5`.
            ("top", "100%"),
            ("margin-top", "6px"),
            ("inset-inline-start", "0px"),
            ("z-index", "50"),
            ("padding", "8px 10px 8px 8px"),
            ("border-radius", &theme.radius(0.8)),
            ("width", "max-content"),
            ("overflow", "hidden"),
        ],
    );
    set_color(&panel, "background-color", theme.popover);
    set_color(&panel, "color", theme.popover_foreground);
    set_border(&panel, "1");
    crate::css::set_border_color(&panel, theme.border);
    // `shadow`.
    crate::css::set_box_shadow(
        &panel,
        vec![
            black_shadow(0.0, 1.0, 3.0, 0.0, 0.1),
            black_shadow(0.0, 1.0, 2.0, -1.0, 0.1),
        ],
    );
    set_attribute(&panel, "id", &item.content_id);
    set_attribute(&panel, "role", "group");
    crate::landmark_parts::role(&panel, div::AccessibilityRole::Group);
    item.controls.target(&panel);
    set_attribute(&panel, "aria-labelledby", &item.trigger_id);
    let weak = panel.downgrade();
    let visible = item.clone();
    create_effect(move || {
        let open = visible.is_open();
        if let Some(panel) = weak.upgrade() {
            set_attribute(&panel, "data-state", if open { "open" } else { "closed" });
            set(&panel, &[("display", if open { "block" } else { "none" })]);
            if open {
                panel.remove_attribute("hidden").expect("show menu panel");
            } else {
                set_attribute(&panel, "hidden", "");
            }
        }
        if open {
            if let Some(last) = visible.menu.entry.get() {
                visible.focus_link(last);
            }
        }
    });
    listen(&panel, "keydown", move |event| {
        if event.default_prevented() || Held::of(event).any() {
            return;
        }
        match Key::of(event) {
            Some(Key::Escape) if item.is_open() => {
                item.close(true);
                event.prevent_default();
            }
            Some(key) => {
                if let Some(target) = event.target() {
                    if move_focus(&item.links, key, &target, true, item.menu.direction) {
                        event.prevent_default();
                    }
                }
            }
            _ => {}
        }
    });
    provide_context(Panel);
    mount(panel, children.build())
}

/// The parts of the menu that look like buttons.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Surface {
    /// `navigationMenuTriggerStyle`.
    Trigger,
    /// A link in the list.
    Link,
    /// A link in a panel, which shows no ring:
    /// `**:data-[slot=navigation-menu-link]:focus:ring-0` and
    /// `focus:outline-none` on the panel.
    PanelLink,
}

fn nav_surface(node: &Element, surface: Surface) {
    let theme = look();
    let trigger = surface == Surface::Trigger;
    set(
        node,
        &[
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            (
                "border-radius",
                &theme.radius(if trigger { 0.8 } else { 0.6 }),
            ),
        ],
    );
    let accent = |rule: Rule| {
        rule.set("background-color", theme.accent)
            .set("color", theme.accent_foreground)
    };
    // `data-[state=open]:` on a trigger, `data-[active=true]:` on a link.
    let on = if trigger {
        When::Attribute("data-state", "open")
    } else {
        When::Attribute("data-active", "true")
    };
    let mut rules = StateRules::default()
        .rule(&[], |r| {
            r.set("color", theme.foreground)
                .set(
                    "background-color",
                    if trigger {
                        theme.background.css()
                    } else {
                        "transparent"
                    },
                )
                .set("outline-style", "none")
        })
        .rule(&[When::Hover], accent)
        .rule(&[When::Focus], accent);
    if surface != Surface::PanelLink {
        // `focus-visible:outline-1` in the base layer's `outline-ring/50`.
        rules = rules.rule(&[When::FocusVisible], |r| {
            r.shadow(vec![ring(with_opacity(theme.ring, 50))])
                .set("outline-style", "solid")
                .set("outline-width", "1")
                .set("outline-color", with_opacity(theme.ring, 50))
        });
    }
    rules = rules
        .rule(&[When::Disabled], |r| {
            r.set("pointer-events", "none").set("opacity", "0.5")
        })
        .rule(&[on], |r| {
            r.set("background-color", with_opacity(theme.accent, 50))
                .set("color", theme.accent_foreground)
        })
        .rule(&[on, When::Hover], |r| {
            r.set("background-color", theme.accent)
        })
        .rule(&[on, When::Focus], |r| {
            r.set("background-color", theme.accent)
        });
    let name = match surface {
        Surface::Trigger => "trigger",
        Surface::Link => "link",
        Surface::PanelLink => "panel-link",
    };
    if !trigger {
        // `[&_svg:not([class*='size-'])]:size-4
        // [&_svg:not([class*='text-'])]:text-muted-foreground`.
        rules = rules
            .rule_on(Target::UnsizedIcon, &[], |r| {
                r.set("width", "16px").set("height", "16px")
            })
            .rule_on(Target::Descendant("svg"), &[], |r| {
                r.set("color", theme.muted_foreground)
            });
    }
    rules.apply(
        node,
        &format!("div-navigation-{name}-{}", theme_name(theme)),
    );
    set_transition(node, if trigger { "color, box-shadow" } else { "all" });
}

/// A native link in a top-level item or inside a disclosure panel.
#[allow(non_snake_case)]
#[component]
pub fn NavigationMenuLink(
    #[prop(into)] href: String,
    #[prop(optional)] active: bool,
    children: Vec<ViewNode>,
) -> ViewNode {
    let item = use_context::<Item>().expect("NavigationMenuLink needs NavigationMenuItem");
    let nested = use_context::<Panel>().is_some();
    let node = element(
        "a",
        "navigation-menu-link",
        &[
            ("display", "flex"),
            ("flex-direction", "column"),
            ("gap", "4px"),
            ("padding", "8px"),
            ("text-decoration-line", "none"),
        ],
    );
    set_attribute(&node, "href", &href);
    crate::landmark_parts::role(&node, div::AccessibilityRole::Link);
    if active {
        set_attribute(&node, "aria-current", "page");
        set_attribute(&node, "data-active", "true");
    }
    nav_surface(
        &node,
        if nested {
            Surface::PanelLink
        } else {
            Surface::Link
        },
    );
    if nested {
        item.links.borrow_mut().push(node.downgrade());
        listen(&node, "click", move |_| item.close(true));
    } else {
        item.menu.register(&node);
        let menu = item.menu.clone();
        listen(&node, "keydown", move |event| {
            if Held::of(event).any() || event.default_prevented() {
                return;
            }
            if let (Some(key), Some(target)) = (Key::of(event), event.target()) {
                let handled = if key == Key::Escape && menu.open.get().is_some() {
                    menu.show(None, false);
                    true
                } else {
                    move_focus(&menu.top, key, &target, false, menu.direction)
                };
                if handled {
                    event.prevent_default();
                }
            }
        });
        listen(&node, "click", move |_| item.menu.show(None, false));
    }
    mount(node, children)
}
