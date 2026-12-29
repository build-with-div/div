//! A two-pane layout with a keyboard and pointer operable splitter. Nest groups
//! to split a panel further without linking the constraints of unrelated panes.

use std::cell::Cell;
use std::rc::Rc;

use div::prelude::*;

use crate::css::{element, set, set_border, set_border_color, set_color};
use crate::icons::{icon_element, Icon};
use crate::landmark_parts::{mount, name};
use crate::primitives::id::unique_id;
use crate::primitives::roving_focus::{is_primary_press, listen, set_attribute};
use crate::primitives::{Direction, Held, Key};
use crate::states::{ring_of, theme_name, StateRules, When};
use crate::theme::look;
use crate::Orientation;

/// Constraints and starting position of the primary panel, in percent of the group.
#[derive(Clone, Copy, Debug)]
pub struct ResizableOptions {
    /// Initial share of the primary panel.
    pub initial: f64,
    /// Smallest expanded share of the primary panel.
    pub min: f64,
    /// Largest share of the primary panel.
    pub max: f64,
    /// How much a single arrow press moves the splitter, in percentage points.
    pub step: f64,
    /// Whether Enter can collapse the primary panel and restore its previous size.
    pub collapsible: bool,
    /// The panel flow. Horizontal flow has a vertical separator.
    pub orientation: Orientation,
    /// Inline direction when laid out horizontally.
    pub direction: Direction,
}

impl Default for ResizableOptions {
    fn default() -> Self {
        Self {
            initial: 50.0,
            min: 0.0,
            max: 100.0,
            step: 2.0,
            collapsible: false,
            orientation: Orientation::Horizontal,
            direction: Direction::Ltr,
        }
    }
}

/// Shared size and constraints for a splitter and its two panels.
#[derive(Clone)]
pub struct ResizableState {
    value: Signal<f64>,
    options: ResizableOptions,
    previous: Rc<Cell<f64>>,
    primary_id: Rc<str>,
    controls: Rc<crate::landmark_parts::Controls>,
}

impl ResizableState {
    /// Construct a split. Nonfinite inputs use their defaults; limits are clamped and ordered.
    pub fn new(mut options: ResizableOptions) -> Self {
        let finite = |value: f64, default| if value.is_finite() { value } else { default };
        options.min = finite(options.min, 0.0).clamp(0.0, 100.0);
        options.max = finite(options.max, 100.0).clamp(options.min, 100.0);
        options.step = finite(options.step, 2.0).abs();
        let size = finite(options.initial, 50.0).clamp(options.min, options.max);
        let initial_previous = if size > 0.0 {
            size
        } else {
            50.0_f64.clamp(options.min, options.max)
        };
        Self {
            value: create_signal(size),
            options,
            previous: Rc::new(Cell::new(initial_previous)),
            primary_id: unique_id("resizable-primary").into(),
            controls: Default::default(),
        }
    }

    /// Current share of the primary panel, in percent. Reading in an effect subscribes to changes.
    pub fn value(&self) -> f64 {
        self.value.get()
    }

    /// Set the share of the primary panel, respecting the bounds.
    pub fn resize(&self, value: f64) {
        if !value.is_finite() {
            return;
        }
        let next = if self.options.collapsible && value <= 0.0 {
            0.0
        } else {
            value.clamp(self.options.min, self.options.max)
        };
        let old = self.value();
        if old > 0.0 && next == 0.0 {
            self.previous.set(old);
        }
        self.value.set(next);
    }

    fn change(&self, key: Key) -> bool {
        let opt = self.options;
        let horizontal = opt.orientation == Orientation::Horizontal;
        let rtl = horizontal && opt.direction == Direction::Rtl;
        let step = opt.step;
        let current = self.value();
        let next = match key {
            Key::ArrowLeft if horizontal => current + if rtl { step } else { -step },
            Key::ArrowRight if horizontal => current + if rtl { -step } else { step },
            Key::ArrowUp if !horizontal => current - step,
            Key::ArrowDown if !horizontal => current + step,
            Key::Home => {
                if opt.collapsible {
                    0.0
                } else {
                    opt.min
                }
            }
            Key::End => opt.max,
            Key::Enter if opt.collapsible => {
                if current == 0.0 {
                    self.previous.get()
                } else {
                    0.0
                }
            }
            _ => return false,
        };
        self.resize(next);
        true
    }
}

/// A split panel group. Place the primary panel, handle, and secondary panel in that order.
#[allow(non_snake_case)]
#[component]
pub fn ResizablePanelGroup(
    #[prop(builder_default = ResizableState::new(Default::default()))] state: ResizableState,
    children: Children,
) -> ViewNode {
    let root = element(
        "div",
        "resizable-panel-group",
        &[
            ("display", "flex"),
            ("height", "100%"),
            ("width", "100%"),
            ("min-width", "0px"),
            ("min-height", "0px"),
            (
                "flex-direction",
                if state.options.orientation == Orientation::Vertical {
                    "column"
                } else {
                    "row"
                },
            ),
        ],
    );
    set_attribute(&root, "data-orientation", state.options.orientation.name());
    set_attribute(&root, "dir", state.options.direction.name());
    provide_context(state);
    mount(root, children.build())
}

/// A panel in the group. Exactly one panel should be marked `primary`.
#[allow(non_snake_case)]
#[component]
pub fn ResizablePanel(
    #[prop(optional)] primary: bool,
    #[prop(builder_default = Vec::new())] children: Vec<ViewNode>,
) -> ViewNode {
    let state = use_context::<ResizableState>().expect("ResizablePanel needs ResizablePanelGroup");
    let panel = element(
        "div",
        "resizable-panel",
        &[
            ("min-width", "0px"),
            ("min-height", "0px"),
            ("overflow", "hidden"),
            ("flex-basis", "0px"),
            ("flex-shrink", "1"),
        ],
    );
    if primary {
        set_attribute(&panel, "id", &state.primary_id);
        state.controls.target(&panel);
    }
    let weak = panel.downgrade();
    create_effect(move || {
        let current = state.value();
        let share = if primary { current } else { 100.0 - current };
        if let Some(panel) = weak.upgrade() {
            if share == 0.0 {
                set_attribute(&panel, "hidden", "");
                set(&panel, &[("display", "none")]);
            } else {
                panel.remove_attribute("hidden").expect("show panel");
                set(
                    &panel,
                    &[("display", "block"), ("flex-grow", &share.to_string())],
                );
            }
        }
    });
    mount(panel, children)
}

/// The splitter handle. Its label should identify the primary panel it resizes.
#[allow(non_snake_case)]
#[component]
pub fn ResizableHandle(
    #[prop(into)] label: String,
    #[prop(optional)] with_handle: bool,
) -> ViewNode {
    let state = use_context::<ResizableState>().expect("ResizableHandle needs ResizablePanelGroup");
    let theme = look();
    let horizontal = state.options.orientation == Orientation::Horizontal;
    let handle = element(
        "div",
        "resizable-handle",
        &[
            ("position", "relative"),
            ("display", "flex"),
            ("align-items", "center"),
            ("justify-content", "center"),
            ("flex-shrink", "0"),
            ("user-select", "none"),
            ("touch-action", "none"),
            ("z-index", "1"),
            (
                "cursor",
                if horizontal {
                    "col-resize"
                } else {
                    "row-resize"
                },
            ),
            // `w-px`, or `h-px w-full` between stacked panels.
            ("width", if horizontal { "1px" } else { "100%" }),
            ("height", if horizontal { "auto" } else { "1px" }),
            ("outline-style", "none"),
            ("touch-action", "none"),
        ],
    );
    set_color(&handle, "background-color", theme.border);
    set_attribute(&handle, "role", "separator");
    crate::landmark_parts::role(&handle, div::AccessibilityRole::Splitter);
    state.controls.controller(&handle);
    set_attribute(&handle, "tabindex", "0");
    set_attribute(&handle, "aria-controls", &state.primary_id);
    set_attribute(
        &handle,
        "aria-orientation",
        if horizontal { "vertical" } else { "horizontal" },
    );
    name(&handle, &label);
    let min = if state.options.collapsible {
        0.0
    } else {
        state.options.min
    };
    set_attribute(&handle, "aria-valuemin", &min.to_string());
    set_attribute(&handle, "aria-valuemax", &state.options.max.to_string());
    // Where the pointer finds the line: 9px across, as wide as Div makes it
    // for a 1px line. shadcn's `after:w-1` is 4px, which its library widens.
    let grab = element(
        "div",
        "resizable-grab",
        &[
            ("position", "absolute"),
            ("top", if horizontal { "0px" } else { "-4px" }),
            ("bottom", if horizontal { "0px" } else { "-4px" }),
            ("left", if horizontal { "-4px" } else { "0px" }),
            ("right", if horizontal { "-4px" } else { "0px" }),
        ],
    );
    handle
        .append_child(&grab)
        .expect("the splitter's pointer area");
    if with_handle {
        // `z-10 flex h-4 w-3 items-center justify-center rounded-xs border
        // bg-border`.
        let grip = element(
            "div",
            "resizable-grip",
            &[
                ("z-index", "10"),
                ("display", "flex"),
                ("flex-shrink", "0"),
                ("align-items", "center"),
                ("justify-content", "center"),
                ("width", "12px"),
                ("height", "16px"),
                ("border-radius", "2px"),
            ],
        );
        set_border(&grip, "1");
        set_border_color(&grip, theme.border);
        set_color(&grip, "background-color", theme.border);
        if !horizontal {
            set(&grip, &[("transform", "rotate(90deg)")]);
        }
        set_attribute(&grip, "aria-hidden", "true");
        grip.append_child(&icon_element(Icon::GripVertical, 10.0))
            .expect("splitter grip icon");
        handle.append_child(&grip).expect("splitter grip");
    }
    // `focus-visible:ring-1 focus-visible:ring-ring
    // focus-visible:ring-offset-1`, over the offset's default white.
    StateRules::default()
        .rule(&[When::FocusVisible], |r| {
            r.shadow(vec![ring_of("#fff", 1.0), ring_of(theme.ring, 2.0)])
        })
        .apply(
            &handle,
            &format!("div-resizable-handle-{}", theme_name(theme)),
        );
    let weak = handle.downgrade();
    let values = state.clone();
    create_effect(move || {
        let value = values.value();
        if let Some(handle) = weak.upgrade() {
            set_attribute(&handle, "aria-valuenow", &value.to_string());
            handle
                .set_accessibility_value(&value.to_string())
                .expect("splitter accessibility value");
        }
    });
    let keys = state.clone();
    listen(&handle, "keydown", move |event| {
        if !Held::of(event).any() && Key::of(event).is_some_and(|key| keys.change(key)) {
            event.prevent_default();
        }
    });
    attach_drag(&handle, state);
    ViewNode::Element(handle)
}

fn attach_drag(handle: &Element, state: ResizableState) {
    use div::PointerId;
    let drag = Rc::new(Cell::new(None::<(PointerId, f32, f64, f64)>));
    let horizontal = state.options.orientation == Orientation::Horizontal;
    let rtl = horizontal && state.options.direction == Direction::Rtl;
    let at = move |event: &Event| {
        if horizontal {
            event.mouse_x
        } else {
            event.mouse_y
        }
    };
    let weak = handle.downgrade();
    let active = drag.clone();
    let start = state.clone();
    listen(handle, "pointerdown", move |event| {
        if !is_primary_press(event) || active.get().is_some() {
            return;
        }
        let (Some(info), Some(handle)) = (event.pointer_info(), weak.upgrade()) else {
            return;
        };
        let Some(parent) = handle.parent().ok().flatten() else {
            return;
        };
        let Some(rect) = parent.bounding_rect().ok().flatten() else {
            return;
        };
        let size = if horizontal { rect.width } else { rect.height } - 1.0;
        if size > 0.0 && handle.set_pointer_capture(info.pointer_id).is_ok() {
            active.set(Some((
                info.pointer_id,
                at(event),
                start.value(),
                f64::from(size),
            )));
        }
    });
    let active = drag.clone();
    listen(handle, "pointermove", move |event| {
        if let (Some(info), Some((pointer, from, share, size))) =
            (event.pointer_info(), active.get())
        {
            if pointer == info.pointer_id {
                let passed = f64::from(at(event) - from) * if rtl { -1.0 } else { 1.0 };
                state.resize(share + passed / size * 100.0);
            }
        }
    });
    for end in ["pointerup", "pointercancel", "lostpointercapture"] {
        let active = drag.clone();
        listen(handle, end, move |event| {
            if event
                .pointer_info()
                .is_some_and(|info| active.get().is_some_and(|drag| drag.0 == info.pointer_id))
            {
                active.set(None);
            }
        });
    }
}
