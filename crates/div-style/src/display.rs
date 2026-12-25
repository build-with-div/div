//! CSS Display 3: parse and serialize `display` independently of its layout encoding.

use crate::{shorthand::parts, ComputedStyle, Display, LineClamp, WebkitBoxOrient};

macro_rules! display_keywords {
    ($($variant:ident => $keyword:literal),+ $(,)?) => {
        impl Display {
            /// The canonical CSS spelling of this `display` value.
            pub fn css_text(self) -> &'static str {
                match self {
                    $(Self::$variant => $keyword,)+
                }
            }

            fn from_keyword(keyword: &str) -> Option<Self> {
                match keyword {
                    $($keyword => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

display_keywords! {
    None => "none",
    Inline => "inline",
    Block => "block",
    Flex => "flex",
    Grid => "grid",
    InlineBlock => "inline-block",
    InlineFlex => "inline-flex",
    InlineGrid => "inline-grid",
    FlowRoot => "flow-root",
    Table => "table",
    ListItem => "list-item",
    Contents => "contents",
    InlineTable => "inline-table",
    TableRowGroup => "table-row-group",
    TableHeaderGroup => "table-header-group",
    TableFooterGroup => "table-footer-group",
    TableRow => "table-row",
    TableCell => "table-cell",
    TableColumnGroup => "table-column-group",
    TableColumn => "table-column",
    TableCaption => "table-caption",
    WebkitBox => "-webkit-box",
    WebkitInlineBox => "-webkit-inline-box",
}

pub(crate) fn parse(input: &str) -> Option<Display> {
    let tokens = parts(input);
    match tokens.as_slice() {
        [part] if part.is_ident() => Display::from_keyword(&part.decoded().to_ascii_lowercase()),
        [a, b] if a.is_ident() && b.is_ident() => {
            let a = a.decoded().to_ascii_lowercase();
            let b = b.decoded().to_ascii_lowercase();
            let (outside, inside) = if matches!(b.as_str(), "block" | "inline") {
                (b.as_str(), a.as_str())
            } else {
                (a.as_str(), b.as_str())
            };
            Some(match (outside, inside) {
                ("block", "flow") => Display::Block,
                ("block", "flow-root") => Display::FlowRoot,
                ("block", "flex") => Display::Flex,
                ("block", "grid") => Display::Grid,
                ("block", "table") => Display::Table,
                ("inline", "flow") => Display::Inline,
                ("inline", "flow-root") => Display::InlineBlock,
                ("inline", "flex") => Display::InlineFlex,
                ("inline", "grid") => Display::InlineGrid,
                ("inline", "table") => Display::InlineTable,
                _ => return None,
            })
        }
        _ => None,
    }
}

impl ComputedStyle {
    pub(crate) fn set_authored_display(&mut self, display: Display) {
        let (layout, legacy) = match display {
            Display::WebkitBox => (Display::FlowRoot, true),
            Display::WebkitInlineBox => (Display::InlineBlock, true),
            _ => (display, false),
        };
        self.fields.display = layout;
        self.fields.original_display = None;
        self.set_legacy_box_display(legacy);
    }

    pub(crate) fn set_legacy_box_display(&mut self, legacy: bool) {
        self.fields.webkit_box_display = legacy;
        self.fields.legacy_webkit_box = legacy;
        self.compose_legacy_text_limits();
    }

    pub(crate) fn resolved_display(&self) -> Display {
        // Native layout snapshots can supply the normalized legacy box directly.
        let legacy = self.fields.webkit_box_display || self.fields.legacy_webkit_box;
        match (self.fields.display, legacy) {
            (Display::FlowRoot, true) => Display::WebkitBox,
            (Display::InlineBlock, true) => Display::WebkitInlineBox,
            (display, _) => display,
        }
    }

    pub(crate) fn compose_legacy_text_limits(&mut self) {
        let fields = &mut self.fields;
        // Already resolved native snapshots can supply both legacy flags.
        // Recalculate only the fields whose authored forms still need it.
        if fields.webkit_box_display {
            fields.legacy_webkit_box =
                matches!(fields.display, Display::FlowRoot | Display::InlineBlock);
        }
        if matches!(fields.line_clamp, LineClamp::LegacyLines(_)) {
            fields.legacy_webkit_line_clamp =
                fields.legacy_webkit_box && fields.webkit_box_orient == WebkitBoxOrient::Vertical;
        }
    }
}
