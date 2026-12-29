//! Item contributions to the sizes of fixed tracks (CSS Grid 2, section 12).

use super::{subgridded_axes, Contribution, Grid, Measure, SizedAxis};
use div_geometry::LengthType;
use div_style::{GridTrackBreadth, GridTrackSize};

impl Grid<'_> {
    /// Only for sizing our own tracks. A parent requesting contributions
    /// through a subgrid may have intrinsic tracks of its own.
    pub(super) fn sizing_contributions(
        &self,
        columns: bool,
        other: Option<SizedAxis<'_>>,
        measure: &mut Measure<'_>,
    ) -> Vec<Contribution> {
        // A fixed breadth sets both the base size and the growth limit.
        // No item can raise either, even if it spans several such tracks.
        // Keep the ordinary sizing steps for alignment and fragmentation.
        let fixed = self.axis(columns).0.tracks.iter().all(|track| {
            matches!(track.sizing,
                GridTrackSize::Breadth(GridTrackBreadth::Length(length))
                    if length.length_type() == LengthType::Fixed)
        });
        // Measurements can also supply baseline groups, including groups
        // shared with descendants through a subgrid.
        if fixed
            && self.items.iter().all(|item| {
                subgridded_axes(self.doc, item.node_id) == (false, false)
                    && self.item_baseline(item, columns).is_none()
            })
        {
            Vec::new()
        } else {
            self.contributions(columns, other, measure)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{retained_check, ConstraintSpace, LayoutCache};
    use div_dom::{Document, ElementTag, NodeId};
    use div_geometry::{LayoutUnit, Length};
    use div_style::{
        Display, GridTrackBreadth, GridTrackComponent, GridTrackList, GridTrackSize, ItemAlignment,
        ItemPosition,
    };

    fn tracks(doc: &mut Document, grid: NodeId, minmax: bool) {
        let track = |px| {
            let size = GridTrackBreadth::Length(Length::px(px));
            GridTrackComponent::Track(if minmax {
                GridTrackSize::MinMax {
                    min: size,
                    max: size,
                }
            } else {
                GridTrackSize::Breadth(size)
            })
        };
        doc.update_resolved_style(grid, |style| {
            style.display = Display::Grid;
            style.grid_template_columns = GridTrackList::Tracks(vec![track(52.5), track(61.0)]);
            style.grid_template_rows = GridTrackList::Tracks(vec![track(23.0)]);
        });
    }

    #[test]
    fn fixed_tracks_match_equal_min_and_max_after_text_changes() {
        let mut doc =
            Document::new_with_font_collection(div_text::FontCollection::deterministic_test());
        let grid = doc.create_node(ElementTag::Div);
        doc.append_child(doc.root(), grid);
        tracks(&mut doc, grid, false);
        let mut cell = |font_size| {
            let item = doc.create_node(ElementTag::Div);
            doc.append_child(grid, item);
            doc.update_resolved_style(item, |style| {
                style.display = Display::Flex;
                style.font_size = font_size;
            });
            let text = doc.create_node(ElementTag::Text);
            doc.append_child(item, text);
            doc.node_mut(text).text = Some("grid".into());
            text
        };
        let text = cell(12.0);
        cell(18.0);

        let space = ConstraintSpace::for_root(LayoutUnit::from_i32(300), LayoutUnit::from_i32(240));
        let mut cache = LayoutCache::default();
        cache.layout(&mut doc, &space);
        doc.node_mut(text).text = Some("several words that wrap".into());
        let fixed = cache.layout(&mut doc, &space);
        let stats = cache.stats();
        assert_eq!(stats.laid_out, stats.boxes);
        assert_eq!(stats.reused, 1);

        // Equal min and max take the full measurement path. Compare every
        // fragment field, including baselines and overflow outside the row.
        tracks(&mut doc, grid, true);
        retained_check::assert_same_as_full_layout(&doc, &space, &fixed);
        cache.layout(&mut doc, &space);
        assert!(cache.stats().laid_out > cache.stats().boxes);

        tracks(&mut doc, grid, false);
        doc.update_resolved_style(grid, |style| {
            style.align_items = ItemAlignment::new(ItemPosition::Baseline);
        });
        let aligned = cache.layout(&mut doc, &space);
        assert!(cache.stats().laid_out > cache.stats().boxes);
        tracks(&mut doc, grid, true);
        retained_check::assert_same_as_full_layout(&doc, &space, &aligned);
    }
}
