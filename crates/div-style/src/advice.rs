//! What a message about unreadable CSS adds: the name that was meant, and
//! how to write the value instead.
//!
//! Every value suggested here was given to the parser first, so Div accepts it
//! for that property.

use crate::shorthand::{expand, Shorthand};

/// The candidate that differs least from `word`, if it is near enough to be
/// a misspelling of it.
///
/// The distance counts letters left out, added or changed, and two
/// neighbours in the wrong order, each as one.
pub fn closest<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    nearest(word, candidates).first().copied()
}

/// The candidates near `word`, the nearest first.
fn nearest<'a>(word: &str, candidates: impl IntoIterator<Item = &'a str>) -> Vec<&'a str> {
    let word: Vec<char> = word.to_lowercase().chars().collect();
    let limit = (word.len() / 3).clamp(1, 3);
    let mut near: Vec<(usize, &str)> = candidates
        .into_iter()
        .filter(|candidate| candidate.chars().count().abs_diff(word.len()) <= limit)
        .map(|candidate| (distance(&word, candidate), candidate))
        .filter(|(distance, _)| (1..=limit).contains(distance))
        .collect();
    near.sort_by_key(|(distance, _)| *distance);
    near.into_iter().map(|(_, candidate)| candidate).collect()
}

fn distance(word: &[char], other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut before = Vec::new();
    let mut previous: Vec<usize> = (0..=other.len()).collect();
    for row in 0..word.len() {
        let mut current = vec![row + 1];
        for column in 0..other.len() {
            let changed = previous[column] + usize::from(word[row] != other[column]);
            let mut best = changed
                .min(previous[column + 1] + 1)
                .min(current[column] + 1);
            if row > 0
                && column > 0
                && word[row] == other[column - 1]
                && word[row - 1] == other[column]
            {
                best = best.min(before[column - 1] + 1);
            }
            current.push(best);
        }
        before = std::mem::replace(&mut previous, current);
    }
    previous[other.len()]
}

/// `backgroundColor` and `background_color` as `background-color`.
fn dashed(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    for character in name.chars() {
        if character.is_ascii_uppercase() {
            if !out.is_empty() && !out.ends_with('-') {
                out.push('-');
            }
            out.push(character.to_ascii_lowercase());
        } else {
            out.push(if character == '_' { '-' } else { character });
        }
    }
    out
}

fn is_property(name: &str) -> bool {
    expand(name, "unset").is_some()
}

fn accepts(name: &str, value: &str) -> bool {
    matches!(expand(name, value), Some(Ok(_)))
}

fn property_names() -> impl Iterator<Item = &'static str> {
    crate::PROPERTY_METADATA
        .iter()
        .map(|metadata| metadata.css_name)
        .chain(Shorthand::ALL.iter().map(|shorthand| shorthand.css_name()))
}

/// The message for a property name Div does not know.
pub fn unknown_property(name: &str) -> String {
    let message = format!("unknown Div style property `{name}`");
    let dashed = dashed(name);
    if dashed != name && is_property(&dashed) {
        return format!("{message}; CSS writes it `{dashed}`");
    }
    match closest(&dashed, property_names()) {
        Some(near) => format!("{message}; did you mean `{near}`?"),
        None => format!("{message}; it is misspelt, or Div does not support it"),
    }
}

/// The message for a piece of a block that has no `:`.
pub fn not_a_declaration(text: &str) -> String {
    let message = format!("`{text}`: expected `property: value`");
    if let Some((name, value)) = text.split_once('=') {
        let (name, value) = (dashed(name.trim()), value.trim().trim_matches('"'));
        if !value.is_empty() && accepts(&name, value) {
            return format!("{message}; write `{name}: {value}`");
        }
    }
    if let Some((name, value)) = text.split_once(char::is_whitespace) {
        let value = value.trim();
        if accepts(name, value) {
            return format!("{message}; a `:` is missing after `{name}`: `{name}: {value}`");
        }
        if is_property(name) {
            return format!("{message}; a `:` is missing after `{name}`");
        }
    }
    if is_property(text) {
        return format!("{message}; `{text}` has no value");
    }
    message
}

/// `message`, the parser's error for `name: value`, with what to write
/// instead.
pub fn invalid_value(name: &str, value: &str, message: &str) -> String {
    let (message, rust_type) = without_type(message);
    match hint(name, value.trim()).or_else(|| expected(name, rust_type?)) {
        Some(hint) => format!("{message}; {hint}"),
        None => message.to_owned(),
    }
}

/// `message` without the Rust type a parser names as `(expected Type)`, and
/// that type.
fn without_type(message: &str) -> (&str, Option<&str>) {
    let Some((start, rest)) = message.rsplit_once(" (expected ") else {
        return (message, None);
    };
    match rest.strip_suffix(')') {
        Some(rust_type) => (start, Some(rust_type)),
        None => (message, None),
    }
}

/// What a value of `rust_type` is in words, with the examples that the
/// property `name` accepts.
fn expected(name: &str, rust_type: &str) -> Option<String> {
    let (kind, examples): (&str, &[&str]) = match rust_type {
        "LengthValue" | "Length" | "Option<Length>" | "Edges<LengthValue>" => {
            ("a length", &["16px", "1.5rem", "50%"])
        }
        "StyleColor" | "Color" | "Option<StyleColor>" | "Option<Color>" => {
            ("a color", &["#3366ff", "rgb(51 102 255)", "red"])
        }
        // The property table keeps border and outline widths as whole pixels.
        "i32" if name.ends_with("-width") || name == "outline-offset" => {
            ("a length", &["2px", "0.5rem"])
        }
        "f32" => ("a number", &["1", "0.5"]),
        "i32" | "u32" => ("a whole number", &["2"]),
        "Vec<BoxShadow>" => ("a shadow", &["0 1px 2px rgb(0 0 0 / 0.2)"]),
        "TransformList" => ("transform functions", &["translate(4px, 0) scale(2)"]),
        "BorderStyle" => ("a line style", &["solid", "dashed", "none"]),
        "GridTrackList" => ("track sizes", &["200px 1fr"]),
        _ => return None,
    };
    let examples: Vec<String> = examples
        .iter()
        .filter(|example| accepts(name, example))
        .map(|example| format!("`{example}`"))
        .collect();
    let (last, others) = examples.split_last()?;
    Some(if others.is_empty() {
        format!("expected {kind}, such as {last}")
    } else {
        format!("expected {kind}, such as {} or {last}", others.join(", "))
    })
}

fn hint(name: &str, value: &str) -> Option<String> {
    if value.is_empty() {
        return None;
    }
    let try_value =
        |other: &str| (other != value && accepts(name, other)).then(|| other.to_owned());
    if let Some(plain) = value
        .strip_suffix(';')
        .and_then(|plain| try_value(plain.trim_end()))
    {
        return Some(format!("leave out the `;`: `{plain}`"));
    }
    if let (plain, true) = crate::declaration_block::split_important(value) {
        if accepts(name, plain) {
            return Some(format!("`!important` has no meaning here, write `{plain}`"));
        }
    }
    if let Some(next) = next_declaration(value) {
        return Some(format!("a `;` is missing before `{next}`"));
    }
    for quote in ['"', '\''] {
        if let Some(plain) = value
            .strip_prefix(quote)
            .and_then(|rest| rest.strip_suffix(quote))
            .and_then(try_value)
        {
            return Some(format!("write it without quotes: `{plain}`"));
        }
    }
    if let Some(hex) = try_value(&format!("#{value}")) {
        return Some(format!("a hex color starts with `#`: `{hex}`"));
    }
    if let Some(joined) = try_value(&map_words(value, |word| {
        is_number(word).then(|| format!("{word}px"))
    })) {
        return Some(format!("a length needs a unit: `{joined}`"));
    }
    if let Some(joined) = joined_units(value).and_then(|joined| try_value(&joined)) {
        return Some(format!("a unit follows its number directly: `{joined}`"));
    }
    if let Some(plain) = try_value(&map_words(value, |word| Some(dashed(word)))) {
        return Some(format!("CSS writes it `{plain}`"));
    }
    misspelt(name, value).map(|other| format!("did you mean `{other}`?"))
}

/// The property of a second declaration inside `value`, which a missing `;`
/// leaves there.
fn next_declaration(value: &str) -> Option<&str> {
    let mut depth = 0_usize;
    for (index, byte) in value.bytes().enumerate() {
        match byte {
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b':' if depth == 0 => {
                let before = value[..index].trim_end();
                let start = before.rfind(char::is_whitespace)? + 1;
                return is_property(&before[start..]).then(|| &before[start..]);
            }
            _ => {}
        }
    }
    None
}

fn is_number(word: &str) -> bool {
    word.bytes().any(|byte| byte.is_ascii_digit())
        && word
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'-' | b'+'))
}

/// `value` with each word that `change` gives another form of replaced.
fn map_words(value: &str, change: impl Fn(&str) -> Option<String>) -> String {
    value
        .split_whitespace()
        .map(|word| change(word).unwrap_or_else(|| word.to_owned()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `10 px 2 em` as `10px 2em`.
fn joined_units(value: &str) -> Option<String> {
    const UNITS: &[&str] = &[
        "px", "rem", "em", "%", "vw", "vh", "ch", "ex", "pt", "pc", "cm", "mm", "in", "vmin",
        "vmax", "fr", "deg", "turn", "rad", "s", "ms",
    ];
    let mut out = String::with_capacity(value.len());
    let mut joined = false;
    let mut after_number = false;
    for word in value.split_whitespace() {
        if after_number && UNITS.contains(&word) {
            joined = true;
        } else if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
        after_number = is_number(word);
    }
    joined.then_some(out)
}

/// `value` with one word corrected to the nearest keyword that makes it
/// readable.
fn misspelt(name: &str, value: &str) -> Option<String> {
    /// How many near keywords are tried for one word.
    const TRIES: usize = 8;
    let words: Vec<&str> = value.split_whitespace().collect();
    if words.len() > 8 {
        return None;
    }
    for (index, word) in words.iter().enumerate() {
        if !word
            .bytes()
            .all(|byte| byte.is_ascii_alphabetic() || byte == b'-')
        {
            continue;
        }
        for near in nearest(word, KEYWORDS.iter().copied())
            .into_iter()
            .take(TRIES)
        {
            let mut other = words.clone();
            other[index] = near;
            let other = other.join(" ");
            if accepts(name, &other) {
                return Some(other);
            }
        }
    }
    None
}

/// Keywords of common properties, and the color names people write most.
const KEYWORDS: &[&str] = &[
    "absolute",
    "alias",
    "all",
    "allow-discrete",
    "auto",
    "backwards",
    "balance",
    "baseline",
    "black",
    "block",
    "blue",
    "bold",
    "bolder",
    "border-box",
    "both",
    "bottom",
    "break-all",
    "break-word",
    "brown",
    "capitalize",
    "center",
    "circle",
    "clip",
    "coarse",
    "collapse",
    "column",
    "column-reverse",
    "contain",
    "contents",
    "content-box",
    "copy",
    "cover",
    "crimson",
    "crosshair",
    "currentcolor",
    "cursive",
    "cyan",
    "dashed",
    "decimal",
    "default",
    "dense",
    "disc",
    "dotted",
    "double",
    "ease",
    "ease-in",
    "ease-in-out",
    "ease-out",
    "ellipsis",
    "end",
    "fill",
    "fit-content",
    "fixed",
    "flex",
    "flex-end",
    "flex-start",
    "flow-root",
    "forwards",
    "fuchsia",
    "gold",
    "grab",
    "grabbing",
    "gray",
    "green",
    "grey",
    "grid",
    "groove",
    "help",
    "hidden",
    "indigo",
    "infinite",
    "inherit",
    "initial",
    "inline",
    "inline-block",
    "inline-flex",
    "inline-grid",
    "inset",
    "inside",
    "italic",
    "justify",
    "large",
    "larger",
    "left",
    "lighter",
    "lime",
    "line-through",
    "linear",
    "list-item",
    "local",
    "lowercase",
    "ltr",
    "magenta",
    "manipulation",
    "maroon",
    "max-content",
    "medium",
    "middle",
    "min-content",
    "monospace",
    "move",
    "navy",
    "no-drop",
    "no-repeat",
    "none",
    "normal",
    "not-allowed",
    "nowrap",
    "oblique",
    "olive",
    "orange",
    "outset",
    "outside",
    "overline",
    "padding-box",
    "paused",
    "pink",
    "pointer",
    "pre",
    "pre-line",
    "pre-wrap",
    "pretty",
    "progress",
    "purple",
    "red",
    "relative",
    "repeat",
    "repeat-x",
    "repeat-y",
    "reverse",
    "revert",
    "ridge",
    "right",
    "row",
    "row-reverse",
    "rtl",
    "running",
    "sans-serif",
    "scale-down",
    "scroll",
    "serif",
    "silver",
    "small",
    "smaller",
    "smooth",
    "solid",
    "space-around",
    "space-between",
    "space-evenly",
    "square",
    "start",
    "static",
    "sticky",
    "stretch",
    "sub",
    "super",
    "system-ui",
    "table",
    "table-cell",
    "table-row",
    "teal",
    "text",
    "thick",
    "thin",
    "top",
    "transparent",
    "underline",
    "unset",
    "uppercase",
    "visible",
    "wait",
    "wavy",
    "white",
    "wrap",
    "wrap-reverse",
    "x-large",
    "x-small",
    "yellow",
    "zoom-in",
    "zoom-out",
];

/// Why `view!` and `Element::create` take no element of this name, and what
/// to use instead. `None` for any other name.
pub fn refused_element(name: &str) -> Option<&'static str> {
    Some(match name {
        "html" | "body" => {
            "every document has its own; style them in a sheet with `html { .. }` and \
             `body { .. }`, or use `Document::body()`"
        }
        "head" | "base" | "link" | "meta" => {
            "a Div document has no head; `Document::adopt_stylesheet` adds a style sheet and \
             the app builder sets the window's title and icon"
        }
        "title" => "the window's title is set on the app builder, with `.title(\"..\")`",
        "style" => {
            "write the CSS with `stylesheet!` and add it with `Document::adopt_stylesheet`, or \
             give one element a `css!` block"
        }
        "script" | "noscript" => "Div runs no JavaScript; write the behavior in Rust",
        "template" => "write a component, or a Rust function that returns a view",
        "area" => "Div has no image maps; put links or buttons over the image",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(name: &str, text: &str) -> String {
        let Some(Err(message)) = expand(name, text) else {
            panic!("`{name}: {text}` is accepted or no property");
        };
        invalid_value(name, text, &message)
    }

    #[test]
    fn a_misspelt_property_names_the_one_meant() {
        for (name, meant) in [
            ("colr", "did you mean `color`?"),
            ("widht", "did you mean `width`?"),
            ("backgruond-color", "did you mean `background-color`?"),
            ("backgroundColor", "CSS writes it `background-color`"),
            ("flex_direction", "CSS writes it `flex-direction`"),
        ] {
            let message = unknown_property(name);
            assert!(
                message.starts_with(&format!("unknown Div style property `{name}`; ")),
                "{message}"
            );
            assert!(message.ends_with(meant), "{message}");
        }
        assert!(unknown_property("zzzzzzzz").ends_with("or Div does not support it"));
    }

    #[test]
    fn an_unreadable_value_says_what_to_write() {
        for (name, text, expected) in [
            ("width", "100", "a length needs a unit: `100px`"),
            ("margin", "8 16", "a length needs a unit: `8px 16px`"),
            (
                "width",
                "10 px",
                "a unit follows its number directly: `10px`",
            ),
            ("color", "ff0000", "a hex color starts with `#`: `#ff0000`"),
            ("color", "\"red\"", "write it without quotes: `red`"),
            ("color", "red;", "leave out the `;`: `red`"),
            ("color", "red !important", "write `red`"),
            (
                "color",
                "red\n    background: blue",
                "a `;` is missing before `background`",
            ),
            ("display", "flx", "did you mean `flex`?"),
            (
                "justify-content",
                "spaceBetween",
                "CSS writes it `space-between`",
            ),
            ("border", "1px sold red", "did you mean `1px solid red`?"),
        ] {
            let message = value(name, text);
            assert!(message.ends_with(expected), "{name}: {text}: {message}");
        }
    }

    #[test]
    fn a_rust_type_is_not_part_of_the_message() {
        let message = value("width", "wide");
        assert!(!message.contains("LengthValue"), "{message}");
        assert!(message.contains("expected a length"), "{message}");
        assert_eq!(without_type("no type"), ("no type", None));
        assert_eq!(without_type("a (expected Unheard)"), ("a", Some("Unheard")));
        assert_eq!(expected("width", "Unheard"), None);
    }

    #[test]
    fn the_examples_are_values_the_property_takes() {
        let message = value("width", "wide");
        assert!(
            message.ends_with("such as `16px`, `1.5rem` or `50%`"),
            "{message}"
        );
        let message = value("border-top-width", "wide");
        assert!(
            message.contains("expected a length, such as `2px`"),
            "{message}"
        );
    }

    #[test]
    fn a_declaration_without_a_colon_says_so() {
        assert!(not_a_declaration("color = red").ends_with("write `color: red`"));
        assert!(not_a_declaration("width 10px").ends_with("`width: 10px`"));
        assert!(not_a_declaration("width wide").ends_with("missing after `width`"));
        assert!(not_a_declaration("width").ends_with("`width` has no value"));
        assert_eq!(
            not_a_declaration("zz y"),
            "`zz y`: expected `property: value`"
        );
    }

    #[test]
    fn a_far_word_has_no_suggestion() {
        assert_eq!(closest("card", ["button", "input"]), None);
        assert_eq!(closest("buton", ["button", "input"]), Some("button"));
        assert_eq!(closest("sapn", ["span"]), Some("span"));
        assert_eq!(closest("span", ["span"]), None);
    }
}
