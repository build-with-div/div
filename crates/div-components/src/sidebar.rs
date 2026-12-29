//! Responsive sidebar layout with a modal drawer on narrow viewports.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use div::prelude::*;

use crate::button::style_button;
use crate::css::{element, set, set_border, set_color, set_transition, with_opacity};
use crate::dialog::{black_backdrop, corner_close, display_when_open};
use crate::icons::{icon_element, Icon};
use crate::landmark_parts::{mount, name};
use crate::primitives::id::unique_id;
use crate::primitives::roving_focus::{listen, set_attribute};
use crate::primitives::{Controllable, DialogOptions, DialogState, Held, OnChange};
use crate::states::{adopt_once, ring_of, theme_name, StateRules, When};
use crate::theme::look;
use crate::{ButtonSize, ButtonVariant};

/// Behavior of the desktop sidebar when closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarCollapse {
    /// Hide the panel entirely.
    #[default]
    Offcanvas,
    /// Retain a narrow rail. Menu button labels remain available to assistive technology.
    Icon,
    /// Keep the sidebar expanded, even on narrow viewports.
    None,
}

/// Which physical side holds the sidebar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SidebarSide {
    /// Left edge (default).
    #[default]
    Left,
    /// Right edge.
    Right,
}

/// Startup options for a sidebar provider.
#[derive(Clone)]
pub struct SidebarOptions {
    /// Controlled desktop expansion, or `None` for uncontrolled state.
    pub open: Option<Signal<bool>>,
    /// The initial desktop expansion in uncontrolled mode.
    pub default_open: bool,
    /// Called when the user asks to expand or collapse on desktop.
    pub on_open_change: Option<OnChange<bool>>,
    /// How the desktop panel collapses.
    pub collapse: SidebarCollapse,
    /// Where the panel is placed.
    pub side: SidebarSide,
    /// Disable the default Ctrl/Meta+B shortcut.
    pub disable_shortcut: bool,
}

impl Default for SidebarOptions {
    fn default() -> Self {
        Self {
            open: None,
            default_open: true,
            on_open_change: None,
            collapse: SidebarCollapse::Offcanvas,
            side: SidebarSide::Left,
            disable_shortcut: false,
        }
    }
}

/// Reactive desktop expansion state. The provider manages mobile expansion separately.
#[derive(Clone)]
pub struct SidebarState {
    open: Controllable<bool>,
    collapse: SidebarCollapse,
    side: SidebarSide,
    shortcut: bool,
}

impl SidebarState {
    /// Create the state for a [`SidebarProvider`].
    pub fn new(options: SidebarOptions) -> Self {
        let open = match options.open {
            Some(signal) => Controllable::controlled_for(
                "SidebarProvider",
                "open",
                signal,
                options.on_open_change,
            ),
            None => Controllable::uncontrolled(options.default_open, options.on_open_change),
        };
        Self {
            open,
            collapse: options.collapse,
            side: options.side,
            shortcut: !options.disable_shortcut,
        }
    }

    /// Whether the desktop panel is expanded.
    pub fn is_open(&self) -> bool {
        self.collapse == SidebarCollapse::None || self.open.get()
    }

    /// Ask to change the desktop expansion.
    pub fn set_open(&self, open: bool) {
        if self.collapse != SidebarCollapse::None {
            self.open.set(open);
        }
    }
}

#[derive(Clone)]
struct SidebarContext {
    desktop: SidebarState,
    mobile: Signal<bool>,
    drawer: DialogState,
    panel_id: String,
    drawer_id: String,
    trigger: Rc<RefCell<Option<WeakElement>>>,
    target: Signal<Option<WeakElement>>,
}

impl SidebarContext {
    fn is_open(&self) -> bool {
        if self.mobile.get() {
            self.drawer.is_open()
        } else {
            self.desktop.is_open()
        }
    }

    fn toggle(&self) {
        if self.mobile.get() {
            self.drawer.set_open(!self.drawer.is_open());
        } else {
            self.desktop.set_open(!self.desktop.is_open());
        }
    }
}

/// The responsive layout and context for a sidebar, its trigger, and its main content.
#[allow(non_snake_case)]
#[component]
pub fn SidebarProvider(
    #[prop(builder_default = SidebarState::new(Default::default()))] state: SidebarState,
    children: Children,
) -> ViewNode {
    let document = current_document();
    let media = document
        .match_media("(max-width: 767px)")
        .expect("sidebar mobile breakpoint");
    let responsive = state.collapse != SidebarCollapse::None;
    let mobile = create_signal(responsive && media.matches().expect("read sidebar breakpoint"));
    if responsive {
        let listener = media
            .on_change(move |event| mobile.set(event.matches()))
            .expect("watch sidebar breakpoint");
        on_cleanup(move || {
            let _ = listener.remove();
        });
    }
    let context = SidebarContext {
        desktop: state,
        mobile,
        drawer: DialogState::new(DialogOptions::default()),
        panel_id: unique_id("sidebar"),
        drawer_id: unique_id("sidebar-drawer"),
        trigger: Default::default(),
        target: create_signal(None),
    };
    let root = element(
        "div",
        "sidebar-wrapper",
        &[
            ("display", "flex"),
            ("width", "100%"),
            ("min-height", "100vh"),
        ],
    );
    if context.desktop.shortcut && responsive {
        let state = context.clone();
        let weak = root.downgrade();
        let listener = document
            .document_element()
            .on("keydown", move |event| {
                let held = Held::of(event);
                let b = event.key_code == 66 || event.key_text.eq_ignore_ascii_case("b");
                if b && (held.ctrl || held.meta)
                    && !held.shift
                    && !held.alt
                    && !event.repeat
                    && !event.default_prevented()
                    && weak
                        .upgrade()
                        .is_some_and(|root| root.is_connected().unwrap_or(false))
                {
                    event.prevent_default();
                    state.toggle();
                }
            })
            .expect("listen for sidebar shortcut");
        on_cleanup(move || {
            let _ = listener.remove();
        });
    }
    provide_context(context);
    mount(root, children.build())
}

/// The sidebar panel. Its subtree is moved, not rebuilt, when switching between
/// the desktop rail and the modal drawer. `label` names the panel and drawer.
#[allow(non_snake_case)]
#[component]
pub fn Sidebar(#[prop(into)] label: String, children: Vec<ViewNode>) -> ViewNode {
    let context = use_context::<SidebarContext>().expect("Sidebar needs SidebarProvider");
    let theme = look();
    let modal = context.drawer.content();
    set_attribute(&modal, "id", &context.drawer_id);
    set_attribute(&modal, "data-slot", "sidebar-drawer");
    name(&modal, &label);
    let right = context.desktop.side == SidebarSide::Right;
    set(
        &modal,
        &[
            ("position", "fixed"),
            ("margin", "0px"),
            ("padding", "0px"),
            ("top", "0px"),
            ("bottom", "0px"),
            ("height", "100%"),
            ("max-height", "none"),
            ("max-width", "100%"),
            ("width", "288px"),
            ("overflow", "hidden"),
            ("left", if right { "auto" } else { "0px" }),
            ("right", if right { "0px" } else { "auto" }),
        ],
    );
    set_border(&modal, "0");
    display_when_open(&modal, "div-sidebar-drawer", "flex");
    black_backdrop(&modal);
    let close = context.drawer.close_button();
    corner_close(&close, "sidebar-close");
    modal.append_child(&close).expect("sidebar drawer close");
    let frame = element("div", "sidebar-host", &[("flex-shrink", "0")]);
    if right {
        set(&frame, &[("order", "1")]);
    }
    let panel = element(
        "aside",
        "sidebar",
        &[
            ("position", "sticky"),
            ("top", "0px"),
            ("height", "100vh"),
            ("display", "flex"),
            ("flex-direction", "column"),
            ("overflow", "hidden"),
        ],
    );
    adopt_once("div-sidebar-rail", &rail::SHEET);
    set_attribute(&panel, "id", &context.panel_id);
    name(&panel, &label);
    crate::landmark_parts::role(&panel, div::AccessibilityRole::Complementary);
    set_color(&panel, "background-color", theme.sidebar);
    set_color(&panel, "color", theme.sidebar_foreground);
    let edge = if right { "left" } else { "right" };
    set(
        &panel,
        &[
            (&format!("border-{edge}-width"), "1"),
            (&format!("border-{edge}-color"), theme.sidebar_border.css()),
        ],
    );
    for child in children {
        mount_view(&panel, child);
    }
    frame.append_child(&modal).expect("attach sidebar drawer");
    let weak_panel = panel.downgrade();
    let weak_modal = modal.downgrade();
    let weak_frame = frame.downgrade();
    let desktop_document = current_document();
    let previous = Cell::new(None);
    create_effect(move || {
        let mobile = context.mobile.get();
        let expanded = context.desktop.is_open();
        let (Some(panel), Some(modal), Some(frame)) = (
            weak_panel.upgrade(),
            weak_modal.upgrade(),
            weak_frame.upgrade(),
        ) else {
            return;
        };
        if previous.replace(Some(mobile)) != Some(mobile) {
            if mobile {
                modal
                    .append_child(&panel)
                    .expect("move sidebar to its drawer");
            } else {
                context.drawer.set_open(false);
                frame.append_child(&panel).expect("move sidebar to desktop");
            }
        }
        context.target.set(Some(if mobile {
            modal.downgrade()
        } else {
            panel.downgrade()
        }));
        let rail = !mobile && !expanded && context.desktop.collapse == SidebarCollapse::Icon;
        let hidden = !mobile && !expanded && !rail;
        if hidden
            && desktop_document
                .focused_element()
                .ok()
                .flatten()
                .is_some_and(|focused| panel.contains(&focused).unwrap_or(false))
        {
            if let Some(trigger) = context
                .trigger
                .borrow()
                .as_ref()
                .and_then(WeakElement::upgrade)
            {
                let _ = trigger.focus_with(crate::primitives::focus::KEEP_SCROLL);
            }
        }
        set_attribute(
            &panel,
            "data-state",
            if mobile || expanded {
                "expanded"
            } else {
                "collapsed"
            },
        );
        set_attribute(&panel, "data-rail", if rail { "true" } else { "false" });
        set_attribute(&panel, "data-mobile", if mobile { "true" } else { "false" });
        set(
            &panel,
            &[
                ("display", if hidden { "none" } else { "flex" }),
                ("position", if mobile { "relative" } else { "sticky" }),
                (
                    "width",
                    if mobile {
                        "100%"
                    } else if rail {
                        "48px"
                    } else {
                        "256px"
                    },
                ),
                ("height", if mobile { "100%" } else { "100vh" }),
            ],
        );
    });
    ViewNode::Element(frame)
}

/// A button that toggles the panel or drawer: the panel icon, or `children`.
/// Put it outside the sidebar so it remains reachable when the sidebar is closed.
#[allow(non_snake_case)]
#[component]
pub fn SidebarTrigger(
    #[prop(default = String::from("Toggle Sidebar"), into)] label: String,
    #[prop(optional)] children: Vec<ViewNode>,
) -> ViewNode {
    let context = use_context::<SidebarContext>().expect("SidebarTrigger needs SidebarProvider");
    let button = Element::create(&current_document(), "button").expect("sidebar trigger");
    set_attribute(&button, "type", "button");
    let disabled = context.desktop.collapse == SidebarCollapse::None;
    style_button(
        &button,
        "sidebar-trigger",
        ButtonVariant::Ghost,
        ButtonSize::Icon,
        disabled,
    );
    name(&button, &label);
    if disabled {
        set_attribute(&button, "disabled", "");
    }
    // `size-7`. Children of its own may be wider.
    let own_width = if children.is_empty() {
        "28px"
    } else {
        "fit-content"
    };
    set(
        &button,
        &[
            ("height", "28px"),
            ("width", own_width),
            ("min-width", "28px"),
            ("padding", "0px"),
        ],
    );
    let weak = button.downgrade();
    *context.trigger.borrow_mut() = Some(weak.clone());
    let state = context.clone();
    create_effect(move || {
        let mobile = state.mobile.get();
        let open = state.is_open();
        let target = state.target.get().and_then(|weak| weak.upgrade());
        if let Some(button) = weak.upgrade() {
            if let Some(target) = target {
                button
                    .set_accessibility_relation(div::AccessibilityRelation::Controls, &[target])
                    .expect("name sidebar controller target");
            }
            set_attribute(
                &button,
                "aria-controls",
                if mobile {
                    &state.drawer_id
                } else {
                    &state.panel_id
                },
            );
            set_attribute(
                &button,
                "aria-expanded",
                if open { "true" } else { "false" },
            );
            if mobile {
                set_attribute(&button, "aria-haspopup", "dialog");
            } else {
                button
                    .remove_attribute("aria-haspopup")
                    .expect("desktop disclosure trigger");
            }
        }
    });
    listen(&button, "click", move |_| context.toggle());
    if children.is_empty() {
        button
            .append_child(&icon_element(Icon::PanelLeft, 16.0))
            .expect("sidebar trigger icon");
    }
    mount(button, children)
}

/// The main-content flex item next to a sidebar.
#[allow(non_snake_case)]
#[component]
pub fn SidebarInset(children: Vec<ViewNode>) -> ViewNode {
    // `relative flex w-full flex-1 flex-col bg-background`.
    let inset = element(
        "main",
        "sidebar-inset",
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("flex-direction", "column"),
            ("flex-grow", "1"),
            ("flex-shrink", "1"),
            ("flex-basis", "0%"),
            ("width", "100%"),
        ],
    );
    set_color(&inset, "background-color", look().background);
    mount(inset, children)
}

fn region(slot: &str, children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "div",
            slot,
            &[
                ("display", "flex"),
                ("flex-direction", "column"),
                ("gap", "8px"),
                ("padding", "8px"),
            ],
        ),
        children,
    )
}

/// A padded sidebar header above its scrolling content.
#[allow(non_snake_case)]
#[component]
pub fn SidebarHeader(children: Vec<ViewNode>) -> ViewNode {
    region("sidebar-header", children)
}

/// A padded sidebar footer below its scrolling content.
#[allow(non_snake_case)]
#[component]
pub fn SidebarFooter(children: Vec<ViewNode>) -> ViewNode {
    region("sidebar-footer", children)
}

/// The scrolling part of the sidebar between the header and footer.
#[allow(non_snake_case)]
#[component]
pub fn SidebarContent(children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "div",
            "sidebar-content",
            &[
                ("display", "flex"),
                ("flex-direction", "column"),
                ("gap", "8px"),
                ("flex-grow", "1"),
                ("flex-shrink", "1"),
                ("flex-basis", "0%"),
                ("min-height", "0px"),
            ],
        ),
        children,
    )
}

/// A padded group of sidebar controls or links.
#[allow(non_snake_case)]
#[component]
pub fn SidebarGroup(children: Vec<ViewNode>) -> ViewNode {
    // `relative flex w-full min-w-0 flex-col p-2`.
    mount(
        element(
            "div",
            "sidebar-group",
            &[
                ("position", "relative"),
                ("display", "flex"),
                ("flex-direction", "column"),
                ("width", "100%"),
                ("min-width", "0px"),
                ("padding", "8px"),
            ],
        ),
        children,
    )
}

/// A visible group caption. Use the group's items' own labels in a collapsed rail.
#[allow(non_snake_case)]
#[component]
pub fn SidebarGroupLabel(children: Vec<ViewNode>) -> ViewNode {
    let theme = look();
    let label = element(
        "div",
        "sidebar-group-label",
        &[
            ("display", "flex"),
            ("flex-shrink", "0"),
            ("align-items", "center"),
            ("height", "32px"),
            ("padding", "0px 8px"),
            ("border-radius", &theme.radius(0.8)),
            // `text-xs`: 0.75rem with line-height calc(1 / 0.75).
            ("font-size", "12px"),
            ("line-height", "calc(1 / 0.75)"),
            ("font-weight", "500"),
        ],
    );
    // `text-sidebar-foreground/70`.
    set_color(&label, "color", with_opacity(theme.sidebar_foreground, 70));
    mount(label, children)
}

/// A native list of sidebar navigation items.
#[allow(non_snake_case)]
#[component]
pub fn SidebarMenu(children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "ul",
            "sidebar-menu",
            &[
                ("display", "flex"),
                ("width", "100%"),
                ("min-width", "0px"),
                ("flex-direction", "column"),
                ("gap", "4px"),
            ],
        ),
        children,
    )
}

/// A sidebar list entry.
#[allow(non_snake_case)]
#[component]
pub fn SidebarMenuItem(children: Vec<ViewNode>) -> ViewNode {
    mount(
        element(
            "li",
            "sidebar-menu-item",
            &[("position", "relative"), ("display", "block")],
        ),
        children,
    )
}

div::stylesheet!(rail {
    [data-slot="sidebar"][data-rail="true"] [data-slot="sidebar-menu-button"][data-icon] [data-slot="sidebar-menu-label"],
    [data-slot="sidebar"][data-rail="true"] [data-slot="sidebar-group-label"] { display: none }
    [data-slot="sidebar-content"] { overflow: auto }
    [data-slot="sidebar"][data-rail="true"] [data-slot="sidebar-content"] { overflow: hidden }
});

/// A sidebar action or link. `label` supplies the accessible name in the icon rail.
/// Use `href` for navigation, or omit it for a native button. `on_activate` can
/// implement app routing or run a command.
#[allow(non_snake_case)]
#[component]
pub fn SidebarMenuButton(
    #[prop(into)] label: String,
    #[prop(optional, into)] href: String,
    #[prop(optional)] active: bool,
    #[prop(optional, into)] icon: Option<ViewNode>,
    #[prop(optional)] on_activate: Option<OnChange<Event>>,
    #[prop(optional)] children: Vec<ViewNode>,
) -> ViewNode {
    let state = use_context::<SidebarContext>().expect("SidebarMenuButton needs SidebarProvider");
    let theme = look();
    let link = !href.is_empty();
    let node = element(
        if link { "a" } else { "button" },
        "sidebar-menu-button",
        &[
            ("display", "flex"),
            ("align-items", "center"),
            ("gap", "8px"),
            ("width", "100%"),
            ("height", "32px"),
            ("padding", "8px"),
            // `text-sm`: 0.875rem with line-height calc(1.25 / 0.875).
            ("font-size", "14px"),
            ("line-height", "calc(1.25 / 0.875)"),
            ("text-align", "left"),
            ("white-space", "nowrap"),
            ("text-decoration-line", "none"),
            ("overflow", "hidden"),
            ("outline-style", "none"),
            ("border-radius", &theme.radius(0.8)),
        ],
    );
    // `transition-[width,height,padding]`.
    set_transition(&node, "width, height, padding");
    name(&node, &label);
    if link {
        set_attribute(&node, "href", &href);
        crate::landmark_parts::role(&node, div::AccessibilityRole::Link);
    } else {
        set_attribute(&node, "type", "button");
        node.set_native_appearance(false)
            .expect("authored menu button");
    }
    if active {
        set_attribute(&node, "data-active", "true");
        if link {
            set_attribute(&node, "aria-current", "page");
        }
    }
    StateRules::default()
        .rule(&[], |r| {
            r.set("color", theme.sidebar_foreground)
                .set("background-color", "transparent")
        })
        .rule(&[When::Hover], |r| {
            r.set("background-color", theme.sidebar_accent)
                .set("color", theme.sidebar_accent_foreground)
        })
        .rule(&[When::Attribute("data-active", "true")], |r| {
            r.set("background-color", theme.sidebar_accent)
                .set("color", theme.sidebar_accent_foreground)
                .set("font-weight", "500")
        })
        .rule(&[When::FocusVisible], |r| {
            // `focus-visible:ring-2` in `ring-sidebar-ring`.
            r.shadow(vec![ring_of(theme.sidebar_ring, 2.0)])
        })
        .apply(
            &node,
            &format!("div-sidebar-menu-button-{}", theme_name(theme)),
        );
    if let Some(icon) = icon {
        set_attribute(&node, "data-icon", "");
        let icon_slot = element(
            "span",
            "sidebar-menu-icon",
            &[
                ("display", "inline-flex"),
                ("flex-shrink", "0"),
                ("width", "16px"),
            ],
        );
        set_attribute(&icon_slot, "aria-hidden", "true");
        mount_view(&icon_slot, icon);
        node.append_child(&icon_slot)
            .expect("append sidebar menu icon");
    }
    let caption = element(
        "span",
        "sidebar-menu-label",
        &[("overflow", "hidden"), ("text-overflow", "ellipsis")],
    );
    if children.is_empty() {
        mount_view(&caption, view! { {label} });
    } else {
        for child in children {
            mount_view(&caption, child);
        }
    }
    node.append_child(&caption)
        .expect("append sidebar menu caption");
    listen(&node, "click", move |event| {
        if let Some(action) = &on_activate {
            action(event.clone());
        }
        if link && state.mobile.get() && !Held::of(event).any() {
            state.drawer.set_open(false);
        }
    });
    ViewNode::Element(node)
}
