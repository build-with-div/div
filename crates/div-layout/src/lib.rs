//! Block/Flex/Grid/Inline layout algorithms. Parts are ported from or follow
//! Blink's LayoutNG at Chromium 147.0.7727.50; each such file names its
//! sources, and `THIRD_PARTY.md` lists them with their notices.
//!
//! SP9: block layout. SP10: flexbox layout. SP12: full block layout + floats.

mod abspos_alignment;
mod anonymous_cells;
mod aspect_ratio_limits;
mod authored_projection;
pub mod bfc_resolution;
pub mod block;
mod block_axis;
pub mod browser_control;
mod column_breaks;
#[cfg(test)]
mod column_work_tests;
mod compressible;
mod constraint_space;
mod containing_blocks;
pub use containing_blocks::containing_blocks_in;
mod containment;
pub mod css_sizing;
pub mod date_control;
pub mod exclusions;
pub mod flex;
mod fragment;
mod fragment_changes;
mod fragment_children;
mod fragment_facts;
mod fragment_geometry;
pub use authored_projection::AuthoredProjection;
#[doc(hidden)]
pub mod field_content_size;
pub mod fragmentation;
pub mod grid;
#[cfg(test)]
mod heap_limit;
pub mod inflow_position;
pub mod inline;
pub mod intrinsic_sizing;
pub mod layout_result;
pub(crate) mod length_resolver;
pub mod list_marker;
pub mod logical_geometry;
pub mod margin_collapsing;
pub mod multicol;
mod natural_sizes;
#[cfg(test)]
mod nested_boxes_tests;
pub mod new_formatting_context;
mod opacity_groups;
pub mod out_of_flow;
pub mod pages;
mod pass_cache;
mod perspective;
pub mod relative;
mod resolved_table_borders;
mod retained;
#[cfg(any(test, feature = "check-retained-layout"))]
mod retained_check;
#[cfg(test)]
mod retained_tests;
mod scroll_area;
mod scroll_child_margins;
mod scroll_origin;
mod scrollbars;
pub mod size_constraints;
mod slice_contents;
pub mod spin_button;
pub mod sticky;
mod sticky_layout;
pub mod table;
mod table_columns;
mod table_rows;
pub mod text_control;
mod transform;
mod unused_columns;
mod vertical_out_of_flow;
mod viewport;

pub use crate::inline::algorithm::inline_layout;
pub use crate::inline::algorithm::{apply_inline_fragmentation, resume_inline_from_break_token};
pub use bfc_resolution::{BfcBlockOffsetState, PendingFloats};
pub use block::block_layout;
pub use block::establishes_new_fc;
pub use constraint_space::{ConstraintSpace, ConstraintSpaceBuilder};
pub use css_sizing::{
    apply_aspect_ratio, apply_aspect_ratio_with_auto, compute_automatic_size,
    compute_definite_size, resolve_preferred_size, resolve_sizing_keyword, SizingKeyword,
};
pub use exclusions::ExclusionSpace;
pub use flex::flex_layout;
pub use fragment::{
    resolve_text_run_orientation, AnonymousLayoutBox, DecorationSlice, Fragment,
    FragmentBoxGeometry, FragmentBoxOwnership, FragmentKind, FragmentTablePart,
    FragmentVisualOffsets, PositionedFragmentationData, PromotedTransformAncestor,
    StickyTimelineGeometry, TableColumnBackgroundPositioning, TextRunOrientation,
    ViewportScrollport,
};
pub use fragment_children::FragmentChildren;
pub use fragment_facts::{has_projections, has_source_coordinates};
pub use fragmentation::{
    BlockBreakToken, BreakAppeal, BreakToken, FragmentainerSpace, InlineBreakToken,
};
pub use grid::grid_layout;
pub use inflow_position::{InflowChildData, PreviousInflowPosition};
pub use intrinsic_sizing::{
    compute_block_size_from_content, compute_intrinsic_block_sizes, compute_intrinsic_inline_sizes,
    compute_replaced_intrinsic_sizes, shrink_to_fit_inline_size, IntrinsicSizes,
};
pub use layout_result::{AdjoiningObjectTypes, BreakBetween, LayoutResult, LayoutStatus};
pub use length_resolver::resolve_length;
pub use logical_geometry::{
    block_child_constraint_space, flex_child_constraint_space, LogicalLengthSides,
    LogicalSizeLengths, ResolvedLogicalBox,
};
pub use multicol::{layout_columns, resolve_column_count_and_width};
pub use new_formatting_context::{creates_new_formatting_context, layout_new_formatting_context};
pub use out_of_flow::{layout_out_of_flow_children, OutOfFlowCandidate, StaticPositionEdge};
pub use relative::apply_relative_offset;
pub use resolved_table_borders::{
    CollapsedBorder, CollapsedBorders, CollapsedGrid, ColumnTrack, FragmentRows, GridDimensions,
    GridSegment, PhysicalSide, RowTrack, TableBoxKind,
};
pub use retained::{LayoutCache, LayoutCacheStats, CHECKS_KEPT_RESULTS};
pub use scroll_area::{
    overflow_pair as computed_overflow_pair, refresh_fragment_overflow, used_overflow_pair,
    RetainedOverflowUpdate, ScrollArea,
};
pub use scrollbars::{scrollbar_thickness, ElementScrollbars};
pub use size_constraints::{
    apply_box_sizing_adjustment, constrain_block_size, constrain_inline_size, resolve_block_size,
    resolve_inline_size, resolve_size_constraints, SizeConstraint,
};
pub use sticky::{apply_sticky_offset, compute_sticky_offset, StickyPositionData};
pub use table::table_layout;
pub use transform::{
    finalize_fragment_transforms, promoted_ancestor_applied_transform, resolved_fragment_transform,
    resolved_transform_for_reference_box, used_fragment_transform, ResolvedFragmentTransform,
};

mod fieldset;
mod layout_context;
pub(crate) use block::block_layout_with_layout;
