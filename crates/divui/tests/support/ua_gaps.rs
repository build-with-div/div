//! What `ua_defaults_oracle.rs` knows to differ from Chromium.

/// Values that differ, by case, element id and longhand (or `box`). `*`
/// matches any text and `|` separates alternatives.
pub struct Gap {
    pub case: &'static str,
    pub element: &'static str,
    pub property: &'static str,
    #[allow(dead_code)] // Read by people.
    pub reason: &'static str,
}

const fn gap(
    case: &'static str,
    element: &'static str,
    property: &'static str,
    reason: &'static str,
) -> Gap {
    Gap {
        case,
        element,
        property,
        reason,
    }
}

pub const GAPS: &[Gap] = &[
    gap(
        "look-*",
        "button|submit|lines|tiny|color|swatch|meter",
        "pixels-by-one-level",
        "smoothed corners round to the neighbouring level",
    ),
    gap(
        "look-disabled",
        "select|noselect",
        "pixels",
        "`opacity` on a frame that is itself translucent rounds otherwise",
    ),
    gap(
        "look-shadow",
        "button|submit|lines|tiny|color|swatch",
        "pixels",
        "the shadow doesn't show around the native frame's round corners",
    ),
    gap(
        "look-radius",
        "button|submit|lines|tiny|input",
        "pixels",
        "two sides overlap by a pixel where they meet in a round corner",
    ),
    gap(
        "look-large|look-sized",
        "meter",
        "pixels",
        "the bar's corners differ by two levels",
    ),
    gap(
        "look-padded",
        "meter",
        "pixels",
        "padding doesn't make the native bar smaller",
    ),
    #[cfg(windows)]
    gap(
        "look-*",
        "listbox",
        "pixels",
        "a scrollbar's arrows are Linux Chromium's, not the larger ones on Windows",
    ),
    #[cfg(not(windows))]
    gap(
        "look-focus-listbox",
        "listbox",
        "pixels",
        "a list box has its focus ring outside its border, not on it",
    ),
    gap(
        "input-hidden",
        "*",
        "*",
        "no box; the other values of a text field stay",
    ),
    gap(
        "misc",
        "ruby|rt",
        "display",
        "Div lays ruby out by the element, not by `display`",
    ),
    gap(
        "misc",
        "img|iframe|video|canvas",
        "display",
        "Div makes them `inline-block`",
    ),
    gap(
        "table-cells",
        "table|tr|just",
        "box",
        "an automatic table ignores a column's percentage",
    ),
];

/// Longhands Chromium's defaults set that Div does not model or that are not
/// compared, each with the reason.
pub const NOT_COMPARED: &[(&str, &str)] = &[
    (
        "-webkit-text-security",
        "Div has no such property; the painter hides a password",
    ),
    ("align-items", "the control's own layout places its content"),
    ("appearance", "Div has no such property yet"),
    ("border-bottom-left-radius", "a list box's; not compared"),
    ("border-bottom-right-radius", "a list box's; not compared"),
    ("border-top-left-radius", "a list box's; not compared"),
    ("border-top-right-radius", "a list box's; not compared"),
    ("box-shadow", "an author's, in the case's own style"),
    ("column-gap", "an option's; it has one child"),
    ("grid-template-columns", "a grid's used tracks; its box is compared"),
    ("grid-template-rows", "a grid's used tracks; its box is compared"),
    ("counter-increment", "list items count without a counter"),
    ("cursor", "`ComputedStyle` has no public accessor for it"),
    ("justify-self", "a legend's; its box is not compared either"),
    (
        "margin-left",
        "a table's `auto` margin has a used value there",
    ),
    (
        "margin-right",
        "a table's `auto` margin has a used value there",
    ),
    ("min-height", "an option's; a closed select draws none"),
    ("min-width", "an option's and a fieldset's"),
    ("object-fit", "Div draws a canvas and a video with `fill`"),
    ("overflow-clip-margin", "Div has no such property"),
    ("row-gap", "an option's; it has one child"),
    (
        "unicode-bidi",
        "Chromium isolates every block, which shows nowhere",
    ),
    ("user-select", "Div has no such property"),
    ("height", "the box is compared instead"),
    ("width", "the box is compared instead"),
];
