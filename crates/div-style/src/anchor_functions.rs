//! `anchor()` and `anchor-size()` inside a value (CSS Anchor Positioning 1,
//! sections 3.2 and 4.1).
//!
//! A value with one of them is kept as text until its element's anchor has a
//! place: [`substitute`] writes a length for each function, or the function's
//! fallback, and the property's grammar reads the result. `anchor-center` in
//! `align-self` and `justify-self` is kept in the same way, and is `center`
//! to the grammar.

use crate::css_math::{evaluate, is_math_function};
use crate::css_tokens::{component_values, tokenize_spans, ComponentValue, Token};
use crate::custom_property::matching_close;
use crate::StyleProperty;

/// What a function asks about an anchor.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnchorQuery {
    /// `anchor()`: where a side of the anchor lies.
    Side(AnchorSide),
    /// `anchor-size()`: how large the anchor is.
    Size(AnchorDimension),
}

/// The side in `anchor()`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnchorSide {
    Inside,
    Outside,
    Top,
    Right,
    Bottom,
    Left,
    Start,
    End,
    SelfStart,
    SelfEnd,
    /// Percent of the way from the start side to the end side; `center` is 50.
    Percentage(f64),
}

/// The dimension in `anchor-size()`.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorDimension {
    /// None is written: the dimension of the property's axis.
    Own,
    Width,
    Height,
    Block,
    Inline,
    SelfBlock,
    SelfInline,
}

/// A function whose text is not one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Malformed;

fn is_inset(property: StyleProperty) -> bool {
    use StyleProperty as P;
    matches!(property.typed_as(), P::Top | P::Right | P::Bottom | P::Left)
}

fn takes_sizes(property: StyleProperty) -> bool {
    use StyleProperty as P;
    is_inset(property)
        || matches!(
            property.typed_as(),
            P::Width
                | P::Height
                | P::MinWidth
                | P::MinHeight
                | P::MaxWidth
                | P::MaxHeight
                | P::MarginTop
                | P::MarginRight
                | P::MarginBottom
                | P::MarginLeft
        )
}

/// Whether `text` is `anchor-center`, with or without an overflow keyword.
pub(crate) fn is_anchor_center(text: &str) -> bool {
    let mut words = text.split_ascii_whitespace();
    let last = words.next_back();
    last.is_some_and(|word| word.eq_ignore_ascii_case("anchor-center"))
        && words.next().is_none_or(|word| {
            word.eq_ignore_ascii_case("safe") || word.eq_ignore_ascii_case("unsafe")
        })
        && words.next().is_none()
}

/// Whether `name` is one of the two functions.
pub(crate) fn is_anchor_function(name: &str) -> bool {
    name.eq_ignore_ascii_case("anchor") || name.eq_ignore_ascii_case("anchor-size")
}

fn percentage(values: &[ComponentValue]) -> Option<f64> {
    match values {
        [ComponentValue::Token(Token::Percentage(value))] => Some(*value),
        [ComponentValue::Function(name, arguments)] if is_math_function(name) => {
            let text = evaluate(name, arguments)?.to_css(false);
            text.strip_suffix('%')?.parse().ok()
        }
        _ => None,
    }
}

fn side(word: &str) -> Option<AnchorSide> {
    Some(match word {
        "inside" => AnchorSide::Inside,
        "outside" => AnchorSide::Outside,
        "top" => AnchorSide::Top,
        "right" => AnchorSide::Right,
        "bottom" => AnchorSide::Bottom,
        "left" => AnchorSide::Left,
        "start" => AnchorSide::Start,
        "end" => AnchorSide::End,
        "self-start" => AnchorSide::SelfStart,
        "self-end" => AnchorSide::SelfEnd,
        "center" => AnchorSide::Percentage(50.0),
        _ => return None,
    })
}

fn dimension(word: &str) -> Option<AnchorDimension> {
    Some(match word {
        "width" => AnchorDimension::Width,
        "height" => AnchorDimension::Height,
        "block" => AnchorDimension::Block,
        "inline" => AnchorDimension::Inline,
        "self-block" => AnchorDimension::SelfBlock,
        "self-inline" => AnchorDimension::SelfInline,
        _ => return None,
    })
}

/// The name and the question before the comma of a function's arguments.
fn query(size: bool, text: &str) -> Result<(Option<String>, AnchorQuery), Malformed> {
    let mut name = None;
    let mut asked = None;
    let values: Vec<_> = component_values(text)
        .into_iter()
        .filter(|value| !matches!(value, ComponentValue::Token(Token::Whitespace)))
        .collect();
    for value in &values {
        let word = match value {
            ComponentValue::Token(Token::Ident(word)) => Some(word),
            _ => None,
        };
        let found = match word {
            Some(word) if word.starts_with("--") => {
                if name.replace(word.clone()).is_some() {
                    return Err(Malformed);
                }
                continue;
            }
            Some(word) if size => dimension(&word.to_ascii_lowercase()).map(AnchorQuery::Size),
            Some(word) => side(&word.to_ascii_lowercase()).map(AnchorQuery::Side),
            None if size => None,
            None => percentage(std::slice::from_ref(value))
                .map(|percent| AnchorQuery::Side(AnchorSide::Percentage(percent))),
        };
        if asked.replace(found.ok_or(Malformed)?).is_some() {
            return Err(Malformed);
        }
    }
    let asked = match asked {
        Some(asked) => asked,
        None if size => AnchorQuery::Size(AnchorDimension::Own),
        None => return Err(Malformed),
    };
    Ok((name, asked))
}

/// `text`, a value of `property`, with a length for each anchor function:
/// what `find` gives in pixels for its name and question, or its fallback.
/// `Ok(None)` when a function has neither: the declaration is then invalid at
/// computed-value time.
pub(crate) fn substitute(
    property: StyleProperty,
    text: &str,
    find: &dyn Fn(Option<&str>, AnchorQuery) -> Option<f64>,
) -> Result<Option<String>, Malformed> {
    if matches!(
        property,
        StyleProperty::AlignSelf | StyleProperty::JustifySelf
    ) && is_anchor_center(text)
    {
        return Ok(Some(
            text.to_ascii_lowercase().replace("anchor-center", "center"),
        ));
    }
    let tokens = tokenize_spans(text);
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut index = 0;
    let mut missing = false;
    while let Some((token, span)) = tokens.get(index) {
        if let Token::Function(name) = token {
            if is_anchor_function(name) {
                let size = name.eq_ignore_ascii_case("anchor-size");
                if !(if size {
                    takes_sizes(property)
                } else {
                    is_inset(property)
                }) {
                    return Err(Malformed);
                }
                let close = matching_close(&tokens, index);
                let inside_end = tokens
                    .get(close)
                    .map_or(text.len(), |(_, close)| close.start);
                let end = tokens.get(close).map_or(text.len(), |(_, close)| close.end);
                let mut depth = 0;
                let comma = tokens[index + 1..close.min(tokens.len())]
                    .iter()
                    .find(|(token, _)| {
                        match token {
                            Token::Function(_) | Token::OpenParen => depth += 1,
                            Token::CloseParen => depth -= 1,
                            _ => {}
                        }
                        depth == 0 && *token == Token::Comma
                    })
                    .map(|(_, range)| range.clone());
                let question =
                    &text[span.end..comma.as_ref().map_or(inside_end, |comma| comma.start)];
                let (name, asked) = query(size, question)?;
                let fallback = match comma {
                    Some(comma) => {
                        let fallback = text[comma.end..inside_end].trim();
                        if fallback.is_empty() {
                            return Err(Malformed);
                        }
                        Some(substitute(property, fallback, find)?)
                    }
                    None => None,
                };
                out.push_str(&text[copied..span.start]);
                match (find(name.as_deref(), asked), fallback) {
                    (Some(pixels), _) => out.push_str(&format!("{}px", pixels + 0.0)),
                    (None, Some(Some(fallback))) => {
                        // One length, percentage or function: a sum would
                        // be more than one operand, and a word is no length.
                        let values = component_values(&fallback);
                        if matches!(values.as_slice(), [one] if !matches!(one, ComponentValue::Token(Token::Ident(_))))
                        {
                            out.push_str(&fallback);
                        } else {
                            return Err(Malformed);
                        }
                    }
                    (None, _) => missing = true,
                }
                copied = end;
                index = close;
            }
        }
        index += 1;
    }
    out.push_str(&text[copied..]);
    Ok((!missing).then_some(out))
}

/// The anchor names that the functions in `text` give.
#[doc(hidden)]
pub fn names_in_functions(text: &str) -> Vec<String> {
    let mut inside = 0_usize;
    let mut names = Vec::new();
    for (token, _) in tokenize_spans(text) {
        match token {
            Token::Function(name) => inside += usize::from(inside > 0 || is_anchor_function(&name)),
            Token::OpenParen => inside += usize::from(inside > 0),
            Token::CloseParen => inside = inside.saturating_sub(1),
            Token::Ident(word) if inside > 0 && word.starts_with("--") => names.push(word),
            _ => {}
        }
    }
    names
}

/// How the words in anchor functions change when a box changes sides
/// (section 5.2): `reversed` when the property moves to the opposite side,
/// `transposed` when it moves to the other axis. A fallback stays, except for
/// the anchor functions in it.
#[doc(hidden)]
pub fn flip_anchor_functions(text: &str, reversed: bool, transposed: bool) -> String {
    /// What an open bracket belongs to.
    #[derive(Clone, Copy, PartialEq)]
    enum Open {
        /// The name and side of `anchor()`.
        Side,
        /// The name and dimension of `anchor-size()`.
        Size,
        /// A percentage of `anchor()` that is a sum or another function.
        Percentage,
        Other,
    }
    let tokens = tokenize_spans(text);
    let mut out = String::with_capacity(text.len());
    let mut copied = 0;
    let mut open: Vec<Open> = Vec::new();
    for (token, span) in &tokens {
        let within = open.last().copied().unwrap_or(Open::Other);
        let replacement = match token {
            Token::Function(name) if name.eq_ignore_ascii_case("anchor") => {
                open.push(Open::Side);
                continue;
            }
            Token::Function(name) if is_anchor_function(name) => {
                open.push(Open::Size);
                continue;
            }
            Token::Function(_) if reversed && within == Open::Side => {
                open.push(Open::Percentage);
                format!("calc(100% - {}", &text[span.clone()])
            }
            Token::Function(_) | Token::OpenParen => {
                open.push(Open::Other);
                continue;
            }
            Token::CloseParen => {
                if open.pop() != Some(Open::Percentage) {
                    continue;
                }
                "))".to_owned()
            }
            Token::Comma => {
                if let (Open::Side | Open::Size, Some(last)) = (within, open.last_mut()) {
                    *last = Open::Other;
                }
                continue;
            }
            Token::Percentage(value) if reversed && within == Open::Side => {
                format!("{}%", 100.0 - value)
            }
            Token::Ident(word)
                if matches!(within, Open::Side | Open::Size) && !word.starts_with("--") =>
            {
                let size = within == Open::Size;
                let mut now = word.to_ascii_lowercase();
                if transposed {
                    now = transposed_word(&now, size).to_owned();
                }
                if reversed && !size {
                    now = reversed_word(&now).to_owned();
                }
                now
            }
            _ => continue,
        };
        out.push_str(&text[copied..span.start]);
        out.push_str(&replacement);
        copied = span.end;
    }
    out.push_str(&text[copied..]);
    out
}

fn reversed_word(word: &str) -> &str {
    match word {
        "top" => "bottom",
        "bottom" => "top",
        "left" => "right",
        "right" => "left",
        "start" => "end",
        "end" => "start",
        "self-start" => "self-end",
        "self-end" => "self-start",
        other => other,
    }
}

fn transposed_word(word: &str, size: bool) -> &str {
    match (word, size) {
        ("top", false) => "left",
        ("left", false) => "top",
        ("bottom", false) => "right",
        ("right", false) => "bottom",
        ("width", true) => "height",
        ("height", true) => "width",
        ("block", true) => "inline",
        ("inline", true) => "block",
        ("self-block", true) => "self-inline",
        ("self-inline", true) => "self-block",
        (other, _) => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(
        property: StyleProperty,
        text: &str,
        found: Option<f64>,
    ) -> Result<Option<String>, Malformed> {
        substitute(property, text, &|_, _| found)
    }

    #[test]
    fn a_function_becomes_a_length_or_its_fallback() {
        let top = StyleProperty::Top;
        assert_eq!(
            at(top, "anchor(bottom)", Some(12.5)),
            Ok(Some("12.5px".into()))
        );
        assert_eq!(at(top, "anchor(bottom)", None), Ok(None));
        assert_eq!(
            at(top, "anchor(--x bottom, 3px)", None),
            Ok(Some("3px".into()))
        );
        assert_eq!(
            at(top, "calc(anchor(bottom --x) + 4px)", Some(1.0)),
            Ok(Some("calc(1px + 4px)".into()))
        );
        assert_eq!(
            at(top, "anchor(--x top, anchor(--y top, 10%))", None),
            Ok(Some("10%".into()))
        );
    }

    #[test]
    fn anchor_center_is_center_to_the_grammar() {
        let justify = StyleProperty::JustifySelf;
        assert_eq!(
            at(justify, "anchor-center", None),
            Ok(Some("center".into()))
        );
        assert_eq!(
            at(justify, "unsafe  Anchor-Center", None),
            Ok(Some("unsafe  center".into()))
        );
        for text in ["safe", "", "first anchor-center", "safe safe anchor-center"] {
            assert!(!is_anchor_center(text), "{text}");
        }
        assert_eq!(
            at(StyleProperty::Width, "anchor-center", None),
            Ok(Some("anchor-center".into()))
        );
    }

    #[test]
    fn a_function_belongs_to_its_properties() {
        assert_eq!(
            at(StyleProperty::Width, "anchor(top)", Some(1.0)),
            Err(Malformed)
        );
        assert_eq!(
            at(StyleProperty::PaddingLeft, "anchor-size(width)", Some(1.0)),
            Err(Malformed)
        );
        for text in [
            "anchor()",
            "anchor(top, )",
            "anchor(10px)",
            "anchor(--x)",
            "anchor(top top)",
            "anchor-size(top)",
        ] {
            assert_eq!(
                at(StyleProperty::Top, text, Some(1.0)),
                Err(Malformed),
                "{text}"
            );
        }
        // A fallback counts without an anchor, and a value is read for both.
        assert_eq!(
            at(StyleProperty::Top, "anchor(top, auto)", None),
            Err(Malformed)
        );
        assert!(crate::contextual::parse(StyleProperty::Top, "anchor(top, auto)").is_none());
        assert!(crate::contextual::parse(StyleProperty::Top, "anchor(top, 1px)").is_some());
        assert_eq!(
            at(StyleProperty::Left, "anchor-size()", Some(7.0)),
            Ok(Some("7px".into()))
        );
    }

    #[test]
    fn flips_change_the_words_inside_the_functions_only() {
        assert_eq!(
            flip_anchor_functions("calc(anchor(--top top) + 25%)", true, false),
            "calc(anchor(--top bottom) + 25%)"
        );
        assert_eq!(
            flip_anchor_functions("anchor(25%)", true, false),
            "anchor(75%)"
        );
        assert_eq!(
            flip_anchor_functions("anchor(bottom, 4px)", false, true),
            "anchor(right, 4px)"
        );
        // A percentage that is a sum counts from the other side as a whole,
        // and one in a fallback is no side.
        assert_eq!(
            flip_anchor_functions("anchor(calc(20% + 5%))", true, false),
            "anchor(calc(100% - calc(20% + 5%)))"
        );
        assert_eq!(
            flip_anchor_functions("anchor(--x top, max(90%, anchor(10%, 20%)))", true, false),
            "anchor(--x bottom, max(90%, anchor(90%, 20%)))"
        );
        assert_eq!(
            flip_anchor_functions("anchor-size(self-block)", false, true),
            "anchor-size(self-inline)"
        );
    }
}
