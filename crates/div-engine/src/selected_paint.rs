//! What painting shows of the page's selection: the highlighted part of each
//! piece of text and its colours. `paint` in the `text-selection-v1` captures
//! records both.

use crate::page_text::{ItemKind, PageText};
use crate::{Engine, EngineError, InvalidationClass};
use div_dom::{NodeId, SelectedText};
use div_style::selector::PseudoElement;
use div_style::{AuthoredStyleDeclarations, Color, ComputedStyle, StyleProperty};
use std::collections::HashMap;

/// The highlight, and the colour of the text in it unless it keeps its own.
type Colors = (Color, Option<Color>);

/// Chromium's highlight: opaque over white, it lets other backgrounds show.
const DEFAULT_HIGHLIGHT: (u8, u8, u8, u8) = (0, 65, 198, 204);
const DEFAULT_TEXT: (u8, u8, u8, u8) = (255, 255, 255, 255);

impl Engine {
    /// Give painting the selected part of every piece of text, and name the
    /// text nodes whose part changed.
    pub(crate) fn sync_selected_text(&mut self) -> Result<(), EngineError> {
        let range = self
            .page_selection()
            .is_some_and(|selection| !selection.is_collapsed());
        if !range && self.document.selected_pieces().is_empty() {
            return Ok(());
        }
        let pieces = if range {
            self.selected_pieces()?
        } else {
            HashMap::new()
        };
        let shown = self.document.selected_pieces();
        let changed: Vec<NodeId> = pieces
            .iter()
            .filter(|(key, piece)| shown.get(key) != Some(piece))
            .chain(shown.iter().filter(|(key, _)| !pieces.contains_key(key)))
            .map(|((node, _), _)| *node)
            .filter(|node| self.node_slots.contains_key(node))
            .collect();
        for node in changed {
            self.paint_changes
                .note(InvalidationClass::Paint, Some(node));
        }
        self.document.set_selected_pieces(pieces);
        Ok(())
    }

    fn selected_pieces(&self) -> Result<HashMap<(NodeId, usize), SelectedText>, EngineError> {
        let mut pieces = HashMap::new();
        let Some(page) = PageText::build(self) else {
            return Ok(pieces);
        };
        let Some((from, to)) = self.selected_gaps(&page) else {
            return Ok(pieces);
        };
        let mut colors: HashMap<NodeId, Colors> = HashMap::new();
        for run in &page.runs {
            let Some(piece) = &run.piece else {
                continue;
            };
            let empty = run.first >= run.last;
            if empty || run.last < from || run.first >= to || !page.items[run.first].selectable {
                continue;
            }
            let glyph = |gap: usize| {
                if gap >= run.last {
                    piece.characters
                } else {
                    page.items[gap.max(run.first)].glyph
                }
            };
            // The break at the end of a line shows as a space.
            let end = page.line_edges(run.line).map(|(_, end)| end);
            let breaks = end == Some(run.last)
                && (from..to).contains(&run.last)
                && page
                    .items
                    .get(run.last)
                    .is_some_and(|item| !matches!(item.kind, ItemKind::Char | ItemKind::Empty));
            let (first, last) = (glyph(from), glyph(to));
            if first == last && !breaks {
                continue;
            }
            let parent = self.document.node(run.node).parent;
            let (background, color) = match colors.get(&parent) {
                Some(colors) => *colors,
                None => {
                    let found = self.selection_colors(parent)?;
                    colors.insert(parent, found);
                    found
                }
            };
            let extra = if breaks {
                self.space_width(parent)
            } else {
                0.0
            };
            let selected = SelectedText {
                rect: piece.highlight(first, last, extra),
                vertical: piece.is_vertical(),
                background,
                color,
            };
            pieces.insert((run.node, run.text_start), selected);
        }
        Ok(pieces)
    }

    fn space_width(&self, element: NodeId) -> f32 {
        let style = &self.document.node(element).style;
        div_layout::text_control::space_width(&self.document, style)
    }

    /// `::selection` rules of the element and its ancestors, which inherit
    /// from each other, or else the default colours.
    fn selection_colors(&self, element: NodeId) -> Result<Colors, EngineError> {
        let mut path = Vec::new();
        let mut current = element;
        while !current.is_none() {
            path.push(current);
            current = self.document.node(current).parent;
        }
        let root_font = self.root_font_size();
        let viewport = (
            self.viewport.logical_width() as f32,
            self.viewport.logical_height() as f32,
        );
        let mut found: Option<Colors> = None;
        for node in path.into_iter().rev() {
            let Some(index) = self.node_slots.get(&node) else {
                continue;
            };
            let handle = self.handle_for_slot(*index);
            let Some(declarations) = self.pseudo_element_declarations(
                handle,
                PseudoElement::Selection,
                AuthoredStyleDeclarations::default(),
                None,
            )?
            else {
                continue;
            };
            let origin = self.document.node(node).computed_style().clone();
            let mut style = ComputedStyle::for_pseudo(&origin);
            style.inherit_properties_from(&origin);
            let (outer_background, mut color) = found.unwrap_or((Color::TRANSPARENT, None));
            style = style.derive(|style| {
                style.background_color = outer_background;
                if let Some(color) = color {
                    style.color = color;
                }
            });
            style = self.resolve_native_declarations(
                style,
                &declarations,
                &origin,
                root_font,
                viewport,
                false,
            )?;
            let mut own = declarations.contributions().iter();
            if color.is_some() || own.any(|own| own.property() == StyleProperty::Color) {
                color = Some(style.color);
            }
            found = Some((style.background_color, color));
        }
        let color = |(r, g, b, a)| Color::from_rgba8(r, g, b, a);
        Ok(found.unwrap_or((color(DEFAULT_HIGHLIGHT), Some(color(DEFAULT_TEXT)))))
    }
}
