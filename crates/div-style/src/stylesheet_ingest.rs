//! Style sheets from CSS text while the application runs.
//!
//! [`StyleSheet::from_css`] reads a sheet as a browser does and reports what
//! it left out; [`StyleSheet::parse`] refuses a sheet with anything wrong in
//! it, as `stylesheet!` does at compile time. Both use the parser of
//! `stylesheet!`.

use crate::declaration_block::{BlockDeclaration, BlockTarget};
use crate::stylesheet::{CascadeOrigin, LayeredKeyframes, StyleRule, StyleSheet};
use crate::stylesheet_parser::{
    parse_stylesheet, parse_stylesheet_as_browser, SheetError, SheetItem,
};
use crate::{Declaration, KeyframesRule, Style};

/// Something in a style sheet that has no effect, and where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetProblem {
    /// Counted from 1.
    pub line: usize,
    /// In characters, counted from 1.
    pub column: usize,
    /// The start of the text concerned.
    pub text: String,
    pub reason: String,
    /// Whether this is valid CSS that Div does not implement. A browser
    /// applies it; it drops everything else reported here too.
    pub unsupported: bool,
}

impl std::fmt::Display for SheetProblem {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "line {}, column {}: {}",
            self.line, self.column, self.reason
        )
    }
}

/// What [`StyleSheet::from_css`] left out of a sheet, in source order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DropReport {
    pub items: Vec<SheetProblem>,
}

impl DropReport {
    /// Whether the whole sheet applies.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items a browser would have kept: known gaps of Div.
    pub fn unsupported(&self) -> impl Iterator<Item = &SheetProblem> {
        self.items.iter().filter(|item| item.unsupported)
    }
}

impl std::fmt::Display for DropReport {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (index, item) in self.items.iter().enumerate() {
            if index > 0 {
                formatter.write_str("\n")?;
            }
            item.fmt(formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for DropReport {}

impl StyleSheet {
    /// Read an author sheet as a browser does (CSS Syntax 3): a declaration,
    /// selector or rule that is wrong is left out, and the rest applies.
    ///
    /// Adopt the result with `Document::adopt_stylesheet`. An `@font-face`
    /// rule keeps only its `local()` sources working here: a sheet read at
    /// run time has no folder to load `url()` from.
    pub fn from_css(text: &str) -> (Self, DropReport) {
        let (items, errors) = parse_stylesheet_as_browser(text);
        (build(items), report(text, errors))
    }

    /// Read an author sheet in which everything must be CSS that Div
    /// supports. The error lists everything that is not.
    pub fn parse(text: &str) -> Result<Self, DropReport> {
        match parse_stylesheet(text) {
            Ok(items) => Ok(build(items)),
            Err(errors) => Err(report(text, errors)),
        }
    }
}

/// The problems of a sheet, in source order.
#[doc(hidden)]
pub fn report(text: &str, errors: Vec<SheetError>) -> DropReport {
    let mut errors = errors;
    errors.sort_by_key(|error| error.source.start);
    // Each position is counted from the one before it.
    let (mut at, mut line, mut column) = (0, 1, 1);
    let items = errors
        .into_iter()
        .map(|error| {
            let start = crate::stylesheet_parser::floor_char_boundary(text, error.source.start);
            let between = &text[at..start];
            if let Some(newline) = between.rfind('\n') {
                line += between.matches('\n').count();
                column = 1 + between[newline + 1..].chars().count();
            } else {
                column += between.chars().count();
            }
            at = start;
            SheetProblem {
                line,
                column,
                text: crate::stylesheet_parser::snippet(text, &error.source),
                reason: error.message,
                unsupported: error.unsupported,
            }
        })
        .collect();
    DropReport { items }
}

fn build(items: Vec<SheetItem>) -> StyleSheet {
    let mut sheet = StyleSheet::new(CascadeOrigin::Author);
    for item in items {
        match item {
            SheetItem::Layers { names, media } => sheet.declare_layers_in(names, &media),
            SheetItem::Rule(rule) => {
                let (important, normal): (Vec<_>, Vec<_>) =
                    rule.declarations.into_iter().partition(|one| one.important);
                let mut built = StyleRule::new(rule.selectors, style(normal));
                if !important.is_empty() {
                    built = built.with_important(style(important));
                }
                if let Some(layer) = rule.layer {
                    built = built.in_layer(layer);
                }
                for media in rule.media {
                    built = built.with_media(media);
                }
                for query in rule.containers {
                    built = built.with_container(query);
                }
                for scope in rule.scopes {
                    built = built.with_scope(scope);
                }
                if rule.starting_style {
                    built = built.as_starting_style();
                }
                sheet.push(built);
            }
            SheetItem::Keyframes(keyframes) => {
                let mut rule = KeyframesRule::new(keyframes.name);
                for (offsets, declarations) in keyframes.frames {
                    rule = rule.with_keyframe(offsets, style(declarations));
                }
                sheet.push_layered_keyframes(LayeredKeyframes {
                    rule,
                    layer: keyframes.layer,
                    media: keyframes.media,
                });
            }
            SheetItem::FontFace(face) => sheet.push_layered_font_face(face),
            SheetItem::Property(property) => sheet.push_property(property),
            SheetItem::CounterStyle(style) => sheet.push_counter_style(style),
            SheetItem::Page(page) => sheet.push_page(page),
        }
    }
    sheet
}

/// The normal declarations of a block and the `!important` ones.
pub(crate) fn styles(declarations: Vec<BlockDeclaration>) -> (Style, Style) {
    let (important, normal): (Vec<_>, Vec<_>) =
        declarations.into_iter().partition(|one| one.important);
    (style(normal), style(important))
}

fn style(declarations: Vec<BlockDeclaration>) -> Style {
    let mut style = Style::default();
    for declaration in declarations {
        style = match declaration.target {
            BlockTarget::Property(property, value) => {
                style.with_declaration(Declaration { property, value })
            }
            BlockTarget::Custom(custom) => {
                style.with_custom_property(custom.name().clone(), custom.value().clone())
            }
        };
    }
    style
}
