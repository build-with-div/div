use div::Element;

/// The declarations in Tailwind's recorded `line-clamp-*` utility.
pub(crate) fn clamp(element: &Element, lines: u32) {
    for (name, value) in [
        ("overflow", "hidden"),
        ("display", "-webkit-box"),
        ("-webkit-box-orient", "vertical"),
        ("-webkit-line-clamp", &lines.to_string()),
    ] {
        element.set_style(name, value).expect("set line clamp");
    }
}
