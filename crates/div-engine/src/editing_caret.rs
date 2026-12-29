//! Paint and reveal a collapsed selection in the focused editing host using
//! the same shaped edges that page selection uses.

use super::*;
use crate::{hit_geometry::WorldTransform, SceneRect};
use div_dom::{ElementTag, PageCaret, PageCaretOwner};
use div_style::{Direction, Visibility};

struct CaretGeometry {
    paint: PageCaret,
    viewport: SceneRect,
}

impl Engine {
    pub(crate) fn editing_caret_point(&self) -> Option<(NodeHandle, PagePoint)> {
        let host = self
            .editing_host_for_typing(self.focused_in_window()?)
            .ok()??;
        let selection = self.page_selection()?;
        if !selection.is_collapsed() || !self.point_is_in_editing_host(host, selection.focus) {
            return None;
        }
        Some((host, selection.focus))
    }

    fn page_caret_geometry(&self, host: NodeHandle, point: PagePoint) -> Option<CaretGeometry> {
        let id = self.resolve(point.node).ok()?;
        let width = self.document.zoom().floor().max(1.0) as f32;
        let shown = |node| self.document.node(node).style.visibility == Visibility::Visible;
        let color = |node| {
            let style = &self.document.node(node).style;
            style
                .caret_color
                .as_ref()
                .map_or(style.color, |value| value.resolve(&style.color))
        };
        let metrics = |node| {
            let style = &self.document.node(node).style;
            let font = self
                .document
                .resolve_font(div_layout::inline::items_builder::style_to_font_description(style));
            let metrics = font.font_metrics().copied().unwrap_or_default();
            let line =
                div_text::used_line_height_metrics(&metrics, &style.line_height, style.font_size);
            (
                metrics.int_ascent(),
                metrics.int_descent(),
                line.ascent,
                line.ascent + line.descent,
            )
        };
        let projected = |owner, node, rect: [f32; 4], world: WorldTransform| {
            let [left, top, right, bottom] = rect;
            let viewport = world
                .then(WorldTransform::translate(left.into(), top.into()))
                .map_rect(right - left, bottom - top);
            CaretGeometry {
                paint: PageCaret {
                    owner,
                    rect,
                    color: color(node),
                },
                viewport,
            }
        };
        let is_text = self.document.node(id).tag == ElementTag::Text;
        if let Some(page) = PageText::build(self) {
            if let Some(gap) = self.page_gap(&page, point) {
                // At the end of a line that wraps, beside its last character.
                let above = (self.page_selection.upstream == Some(point))
                    .then(|| {
                        (0..gap)
                            .rev()
                            .find(|index| page.items[*index].run != usize::MAX)
                    })
                    .flatten();
                for (index, trailing) in [
                    (above, true),
                    (Some(gap), false),
                    (gap.checked_sub(1), true),
                ] {
                    let Some((index, item)) =
                        index.and_then(|index| Some((index, page.items.get(index)?)))
                    else {
                        continue;
                    };
                    if item.node.is_none() || !shown(item.node) {
                        continue;
                    }
                    if is_text && item.node != id {
                        continue;
                    }
                    if !is_text
                        && !std::iter::successors(Some(item.node), |&node| {
                            let parent = self.document.node(node).parent;
                            (!parent.is_none()).then_some(parent)
                        })
                        .any(|node| node == id)
                    {
                        continue;
                    }
                    if item.kind == crate::page_text::ItemKind::LineBreak {
                        let Some(br) = authored_children(&self.document, item.node).nth(item.start)
                        else {
                            continue;
                        };
                        let Some(bounds) = self
                            .hit_map()
                            .rects
                            .get(&br)
                            .and_then(|rects| rects.first())
                            .copied()
                        else {
                            continue;
                        };
                        let (ascent, descent, _, line_height) = metrics(br);
                        // After a terminal break without another text fragment,
                        // use the next line's start, not the preceding line's end.
                        let (x, y, shift) = if trailing {
                            let block = self.editing_caret_block(id, host);
                            let origin = self.editing_content_origin(block)?.1;
                            (origin.x, bounds.y + line_height, origin.x - bounds.x)
                        } else {
                            (bounds.x, bounds.y, 0.0)
                        };
                        let top = if trailing { line_height } else { 0.0 };
                        return Some(CaretGeometry {
                            paint: PageCaret {
                                owner: PageCaretOwner::Break(br),
                                rect: [shift, top, shift + width, top + ascent + descent],
                                color: color(br),
                            },
                            viewport: SceneRect {
                                x,
                                y,
                                width,
                                height: ascent + descent,
                            },
                        });
                    }
                    let Some(run) = page.runs.get(item.run) else {
                        continue;
                    };
                    let Some(piece) = &run.piece else { continue };
                    let glyph = if trailing {
                        page.items
                            .get(index + 1)
                            .filter(|next| next.run == item.run)
                            .map_or(piece.characters, |next| next.glyph)
                    } else {
                        item.glyph
                    };
                    let (ascent, descent, _, _) = metrics(run.node);
                    let (rect, world) = piece.caret(glyph, width, ascent, descent);
                    return Some(projected(
                        PageCaretOwner::Text(run.node, run.text_start),
                        run.node,
                        rect,
                        world,
                    ));
                }
            }
        }
        let node = self.editing_caret_block(id, host);
        if !shown(node) {
            return None;
        }
        let (rect, _, world) = self.editing_content_origin(node)?;
        let (ascent, descent, baseline, _) = metrics(node);
        let [left, top] = rect;
        let y = top + baseline - ascent;
        Some(projected(
            PageCaretOwner::Box(node),
            node,
            [left, y, left + width, y + ascent + descent],
            world,
        ))
    }

    fn editing_caret_block(&self, mut node: NodeId, host: NodeHandle) -> NodeId {
        let root = self.resolve(host).unwrap_or(node);
        let has_own_lines =
            |node| super::editing_host::has_own_lines(self.document.node(node).style.display);
        while node != root && !has_own_lines(node) {
            node = self.document.node(node).parent;
        }
        node
    }

    fn editing_content_origin(
        &self,
        node: NodeId,
    ) -> Option<([f32; 2], SceneRect, WorldTransform)> {
        let fragment = self.reveal_fragment(node)?;
        let world = *self.hit_map().worlds.get(&node)?;
        let padding = fragment.padding + fragment.border;
        let x = if self.document.node(node).style.direction == Direction::Rtl {
            (fragment.size.width - padding.right).to_f32()
        } else {
            padding.left.to_f32()
        };
        let y = padding.top.to_f32();
        let (vx, vy) = world.project_point(x, y);
        Some((
            [x, y],
            SceneRect {
                x: vx,
                y: vy,
                width: 0.0,
                height: 0.0,
            },
            world,
        ))
    }

    pub(crate) fn sync_editing_caret(&mut self) {
        let active = self.editing_caret_point();
        if self.page_selection.caret_position != active {
            self.page_selection.caret_position = active;
            self.restart_editing_caret_blink();
        }
        let current = active
            .filter(|_| !self.page_selection.caret_hidden)
            .and_then(|(host, point)| self.page_caret_geometry(host, point))
            .map(|value| value.paint);
        let before = self.document.page_caret();
        if before != current {
            for value in before.into_iter().chain(current) {
                let node = match value.owner {
                    PageCaretOwner::Text(node, _) | PageCaretOwner::Box(node) => node,
                    PageCaretOwner::Break(_) => {
                        self.paint_changes.unattributed = true;
                        continue;
                    }
                };
                if self.node_slots.contains_key(&node) {
                    self.paint_changes
                        .note(InvalidationClass::Paint, Some(node));
                }
            }
            self.document.set_page_caret(current);
        }
    }

    /// The editing selection's caret rectangle in viewport CSS pixels, for IME UI.
    pub fn editing_caret_client_rect(
        &mut self,
        host: NodeHandle,
    ) -> Result<Option<SceneRect>, EngineError> {
        self.update()?;
        Ok(self
            .page_selection()
            .filter(|selection| self.point_is_in_editing_host(host, selection.focus))
            .and_then(|selection| self.page_caret_geometry(host, selection.focus))
            .map(|value| self.css_rect(value.viewport)))
    }

    /// The caret at a point of a host, in the viewport's device pixels.
    pub(super) fn host_caret_bounds(
        &self,
        host: NodeHandle,
        point: PagePoint,
    ) -> Option<SceneRect> {
        let geometry = self.page_caret_geometry(host, point)?;
        Some(geometry.viewport)
    }

    pub(super) fn editing_caret_line(&self, point: PagePoint) -> Option<(NodeId, SceneRect)> {
        let host = self.editing_host_for_typing(self.focused()?).ok()??;
        let geometry = self.page_caret_geometry(host, point)?;
        let node = match geometry.paint.owner {
            PageCaretOwner::Text(node, _)
            | PageCaretOwner::Break(node)
            | PageCaretOwner::Box(node) => node,
        };
        Some((node, self.css_rect(geometry.viewport)))
    }
}
