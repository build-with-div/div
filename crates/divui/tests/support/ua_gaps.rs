//! What `ua_defaults_oracle.rs` knows to differ from Chromium.

use super::ua_compare::{gap, Gap};

pub const GAPS: &[Gap] = &[
    gap(
        "date-buttons|dark-date-buttons",
        "time|big|rtl",
        "pixels",
        "picker clock: Div draws a circular ring and perpendicular hands; Chromium differs in the ring edges and hand shape",
    ),
    gap(
        "date-buttons|dark-date-buttons",
        "plain|tall|bare|month",
        "pixels",
        "picker calendar: Div's rounded sheet, header and binding tabs differ from Chromium's glyph",
    ),
    gap(
        "date-fields",
        "wide-after",
        "box",
        "text beside a date field with a height of its own is 1/64 pixel lower",
    ),
    gap(
        "dark-look-*",
        "button|submit|lines|tiny|color|swatch",
        "pixels",
        "smoothed corners differ by up to three levels",
    ),
    gap(
        "dark-look-*",
        "meter",
        "pixels",
        "the dark bar's round corners are lighter than Chromium's",
    ),
    gap(
        "dark-look-*",
        "*",
        "pixels-by-one-level",
        "smoothed corners round to the neighbouring level",
    ),
    gap(
        "look-*",
        "button|submit|lines|tiny|color|swatch|meter",
        "pixels-by-one-level",
        "smoothed corners round to the neighbouring level",
    ),
    // Not recorded on Windows, where the part has the user's own colour.
    #[cfg(not(windows))]
    gap(
        "look-focus-date|look-focus-time|dark-look-focus-date|dark-look-focus-time",
        "date|time",
        "pixels",
        "Chromium smooths the edited part's text for the display's subpixels",
    ),
    // Two captures of the same page differ in this pixel too.
    gap(
        "look-focus-*",
        "button|input|textarea|select",
        "pixels",
        "one smoothed pixel of the outer ring's corner differs by up to seven levels",
    ),
    // On Windows the same picture differs by two levels.
    gap(
        "look-disabled",
        "select|noselect",
        if cfg!(windows) {
            "pixels"
        } else {
            "pixels-by-one-level"
        },
        "`opacity` on a frame that is itself translucent rounds otherwise",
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
        "look-*|dark-look-*",
        "listbox",
        "pixels",
        "a scrollbar's arrows are Linux Chromium's, not the larger ones on Windows",
    ),
    #[cfg(not(windows))]
    gap(
        "look-sized",
        "listbox",
        "pixels",
        "a tall list box's scrollbar corner differs in two pixels",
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
    ("border-bottom-left-radius", "a list box's; not compared"),
    ("border-bottom-right-radius", "a list box's; not compared"),
    ("border-top-left-radius", "a list box's; not compared"),
    ("border-top-right-radius", "a list box's; not compared"),
    ("box-shadow", "an author's, in the case's own style"),
    ("bottom", "a used value; the box is compared"),
    ("inset-block-end", "a used value; the box is compared"),
    ("inset-block-start", "a used value; the box is compared"),
    ("inset-inline-end", "a used value; the box is compared"),
    ("inset-inline-start", "a used value; the box is compared"),
    ("left", "a used value; the box is compared"),
    ("max-width", "a used value; the box is compared"),
    ("right", "a used value; the box is compared"),
    ("top", "a used value; the box is compared"),
    ("column-gap", "an option's; it has one child"),
    (
        "grid-template-columns",
        "a grid's used tracks; its box is compared",
    ),
    (
        "grid-template-rows",
        "a grid's used tracks; its box is compared",
    ),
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
