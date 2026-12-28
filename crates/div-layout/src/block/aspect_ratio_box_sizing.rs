//! Which box a preferred aspect ratio relates.
//!
//! A preferred aspect ratio ties a width to a height, but a box has several
//! widths and heights: those of its content box and those of its border box,
//! which differ by its padding and borders. CSS Box Sizing 4, §4.1
//! "Preferred Aspect Ratios: the `aspect-ratio` property", decides which of
//! the two the ratio applies to, from the form in which `aspect-ratio` was
//! given and from the box's `box-sizing` (CSS Box Sizing 3, §3.3).
//!
//! The block layout algorithm asks this when it transfers a box's inline size
//! through its ratio to find an `auto` block size.

use div_style::{AspectRatio, BoxSizing};

/// Returns the box (content box or border box) whose dimensions `ratio`
/// relates for a box whose computed `box-sizing` is `box_sizing`.
///
/// The rules come from the value definitions of `aspect-ratio` in CSS Box
/// Sizing 4, §4.1:
///
/// - A `<ratio>` on its own relates whichever box `box-sizing` selects, so
///   the answer is `box_sizing` unchanged: the border box under `border-box`
///   and the content box under `content-box`.
/// - A `<ratio>` given together with `auto` (as `auto <ratio>` or
///   `<ratio> auto`, recorded in [`AspectRatio::auto_flag`]) relates the
///   content box, and `box-sizing` has no say.
/// - A degenerate `<ratio>` makes the property act as plain `auto`, which also
///   relates the content box in every case; see [`is_degenerate`].
///
/// The answer never depends on whether the box is replaced: for a replaced
/// element, `auto` may swap in its natural ratio, but that changes which
/// ratio is used, not which box it relates.
pub(super) fn box_sizing_for_ratio(ratio: &AspectRatio, box_sizing: BoxSizing) -> BoxSizing {
    if ratio.auto_flag || is_degenerate(ratio.ratio) {
        BoxSizing::ContentBox
    } else {
        box_sizing
    }
}

/// Whether a computed `<ratio>` cannot relate a width to a height.
///
/// CSS Values 4, §5.7 "Ratios: the `<ratio>` type": a ratio is degenerate when
/// either number is 0 or infinite. The grammar, `<number [0,∞]>` for each
/// side, admits no negative numbers and no NaN; a pair holding one did not
/// come from a valid `<ratio>`, relates no width to any height, and is treated
/// the same as a degenerate one.
fn is_degenerate((width, height): (f32, f32)) -> bool {
    let usable = |side: f32| side.is_finite() && side > 0.0;
    !(usable(width) && usable(height))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ratio(width: f32, height: f32, auto_flag: bool) -> AspectRatio {
        AspectRatio {
            ratio: (width, height),
            auto_flag,
        }
    }

    // ── Specification: CSS Box Sizing 4, §4.1 ──────────────────────────

    /// A bare `<ratio>` works with the box `box-sizing` names.
    #[test]
    fn bare_ratio_follows_box_sizing() {
        let two_by_one = ratio(2.0, 1.0, false);
        assert_eq!(
            box_sizing_for_ratio(&two_by_one, BoxSizing::ContentBox),
            BoxSizing::ContentBox
        );
        assert_eq!(
            box_sizing_for_ratio(&two_by_one, BoxSizing::BorderBox),
            BoxSizing::BorderBox
        );
    }

    /// `auto && <ratio>` works with the content box, even under `border-box`.
    #[test]
    fn auto_with_ratio_always_uses_content_box() {
        let auto_two_by_one = ratio(2.0, 1.0, true);
        assert_eq!(
            box_sizing_for_ratio(&auto_two_by_one, BoxSizing::BorderBox),
            BoxSizing::ContentBox
        );
        assert_eq!(
            box_sizing_for_ratio(&auto_two_by_one, BoxSizing::ContentBox),
            BoxSizing::ContentBox
        );
    }

    /// CSS Values 4, §5.7: a ratio with a 0 or infinite side is degenerate,
    /// and CSS Box Sizing 4, §4.1, makes the property behave as `auto`, which
    /// works with the content box.
    #[test]
    fn degenerate_ratio_behaves_as_auto() {
        for (width, height) in [
            (0.0, 1.0),
            (1.0, 0.0),
            (0.0, 0.0),
            (f32::INFINITY, 1.0),
            (1.0, f32::INFINITY),
        ] {
            for auto_flag in [false, true] {
                assert_eq!(
                    box_sizing_for_ratio(&ratio(width, height, auto_flag), BoxSizing::BorderBox),
                    BoxSizing::ContentBox,
                    "{width}/{height}, auto {auto_flag}"
                );
            }
        }
    }

    /// Pairs no `<ratio>` can compute to are answered without panicking, as
    /// degenerate ones.
    #[test]
    fn invalid_pairs_are_treated_as_degenerate() {
        for (width, height) in [
            (f32::NAN, 1.0),
            (1.0, f32::NAN),
            (-2.0, 1.0),
            (2.0, -1.0),
            (f32::NEG_INFINITY, 1.0),
        ] {
            assert_eq!(
                box_sizing_for_ratio(&ratio(width, height, false), BoxSizing::BorderBox),
                BoxSizing::ContentBox,
                "{width}/{height}"
            );
        }
    }

    /// Very small and very large finite sides still make a usable ratio.
    #[test]
    fn extreme_finite_ratios_are_not_degenerate() {
        for (width, height) in [
            (f32::MIN_POSITIVE, 1.0),
            (1.0, f32::MAX),
            (f32::MAX, f32::MIN_POSITIVE),
        ] {
            assert_eq!(
                box_sizing_for_ratio(&ratio(width, height, false), BoxSizing::BorderBox),
                BoxSizing::BorderBox,
                "{width}/{height}"
            );
        }
    }

    // ── Oracle: aspect-ratio-box-sizing-v1 (Chrome 147, Linux) ─────────

    /// Path of the recording, relative to this crate.
    const BOX_SIZING_ORACLE: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fidelity/fixtures/aspect-ratio-box-sizing-v1/chromium-linux.json"
    );

    /// Every block in the recording has `padding: 10px` and
    /// `border: 5px solid`, so border and padding add 30 px to each axis.
    const BORDER_PADDING: f64 = 30.0;

    /// One recorded block whose `height` is automatic and whose block size
    /// therefore comes from transferring its used width through the ratio:
    /// the cases that reach the caller of [`box_sizing_for_ratio`].
    struct RatioSizedBlock {
        id: String,
        ratio: AspectRatio,
        box_sizing: BoxSizing,
        sizing: RatioSizing,
        chrome_width: f64,
        chrome_height: f64,
    }

    /// The recording's sizings in which only the inline size is constrained
    /// and the block has no content.
    #[derive(Clone, Copy, Debug)]
    enum RatioSizing {
        /// `width: 200px; height: auto`.
        Width,
        /// No sizing: the block fills its 400 px container.
        Stretch,
        /// `width: 50%` of the 400 px container.
        WidthPercent,
        /// `width: 200px; min-height: 0`.
        WidthMinHeightZero,
        /// `width: 200px; max-width: 150px`.
        WidthMaxWidth,
        /// `width: 200px; min-width: 250px`.
        WidthMinWidth,
    }

    impl RatioSizing {
        /// The sizing for a recorded `sizing` name and the declarations the
        /// capture script appends for it, or `None` for a sizing whose block
        /// size is set by other declarations or by content.
        fn from_record(name: &str) -> Option<(Self, &'static str)> {
            Some(match name {
                "width" => (Self::Width, "width:200px;height:auto"),
                "height-auto-width-auto" => (Self::Stretch, "border:5px solid black;"),
                "width-percent" => (Self::WidthPercent, "width:50%"),
                "width-min-height-0" => (Self::WidthMinHeightZero, "width:200px;min-height:0"),
                "width-max-width" => (Self::WidthMaxWidth, "width:200px;max-width:150px"),
                "width-min-width" => (Self::WidthMinWidth, "width:200px;min-width:250px"),
                _ => return None,
            })
        }

        /// The used value of the `width` property, in the box `box-sizing`
        /// names, or `None` when the block stretches to its container.
        fn used_width(self) -> Option<f64> {
            match self {
                Self::Width | Self::WidthPercent | Self::WidthMinHeightZero => Some(200.0),
                Self::WidthMaxWidth => Some(150.0),
                Self::WidthMinWidth => Some(250.0),
                Self::Stretch => None,
            }
        }
    }

    /// Parses a recorded `aspect-ratio` value (`auto || <ratio>`), or `None`
    /// for `auto` alone, which gives a non-replaced block no ratio.
    fn parse_aspect_ratio(value: &str) -> Option<AspectRatio> {
        let mut auto_flag = false;
        let mut sides = None;
        for token in value.split(' ') {
            if token == "auto" {
                auto_flag = true;
            } else {
                let (width, height) = token.split_once('/').unwrap_or((token, "1"));
                sides = Some((width.parse().ok()?, height.parse().ok()?));
            }
        }
        Some(AspectRatio {
            ratio: sides?,
            auto_flag,
        })
    }

    fn ratio_sized_blocks() -> Vec<RatioSizedBlock> {
        let text = std::fs::read_to_string(BOX_SIZING_ORACLE)
            .expect("read aspect-ratio-box-sizing-v1 oracle");
        let oracle: serde_json::Value = serde_json::from_str(&text).expect("parse oracle");
        let results = oracle["results"].as_array().expect("results array");
        assert_eq!(results.len(), 240, "recorded cases");
        let mut blocks = Vec::new();
        for record in results {
            let field = |name: &str| record[name].as_str().expect("string field");
            let Some((sizing, declarations)) = RatioSizing::from_record(field("sizing")) else {
                continue;
            };
            let Some(ratio) = parse_aspect_ratio(field("aspect_ratio")) else {
                continue;
            };
            assert!(
                field("style").ends_with(declarations),
                "{}: unexpected declarations",
                field("style")
            );
            let box_sizing = match field("box_sizing") {
                "border-box" => BoxSizing::BorderBox,
                "content-box" => BoxSizing::ContentBox,
                other => panic!("unexpected box-sizing {other}"),
            };
            let rect = |index: usize| record["rect"][index].as_f64().expect("rect number");
            blocks.push(RatioSizedBlock {
                id: format!(
                    "{} / {} / {}",
                    field("box_sizing"),
                    field("aspect_ratio"),
                    field("sizing")
                ),
                ratio,
                box_sizing,
                sizing,
                chrome_width: rect(2),
                chrome_height: rect(3),
            });
        }
        blocks
    }

    /// The border-box height that transferring the block's used border-box
    /// width through `ratio` in the `relating` box gives, in exact
    /// arithmetic.
    fn transferred_height(block: &RatioSizedBlock, relating: BoxSizing) -> f64 {
        let (ratio_width, ratio_height) = block.ratio.ratio;
        let transfer = |width: f64| width * f64::from(ratio_height) / f64::from(ratio_width);
        match relating {
            BoxSizing::BorderBox => transfer(block.chrome_width).max(BORDER_PADDING),
            BoxSizing::ContentBox => {
                transfer((block.chrome_width - BORDER_PADDING).max(0.0)) + BORDER_PADDING
            }
        }
    }

    /// Chrome's height for each ratio-sized block is the transfer through the
    /// box this module names, for `2/1`, `auto 2/1` and `2/1 auto` under both
    /// `box-sizing` values. Only cases whose transferred heights are exact in
    /// the recording's 1/64 px steps are compared here; the layout test below
    /// covers the rest end to end.
    #[test]
    fn box_sizing_oracle_heights_use_the_named_box() {
        let mut checked = 0;
        let mut decided_by_border_box = 0;
        let mut decided_by_content_box = 0;
        for block in ratio_sized_blocks() {
            let named = box_sizing_for_ratio(&block.ratio, block.box_sizing);
            let other = match named {
                BoxSizing::ContentBox => BoxSizing::BorderBox,
                BoxSizing::BorderBox => BoxSizing::ContentBox,
            };
            let expected = transferred_height(&block, named);
            if (expected * 64.0).fract() != 0.0 {
                continue;
            }
            assert_eq!(expected, block.chrome_height, "{}", block.id);
            assert_ne!(
                transferred_height(&block, other),
                block.chrome_height,
                "{}",
                block.id
            );
            match named {
                BoxSizing::BorderBox => decided_by_border_box += 1,
                BoxSizing::ContentBox => decided_by_content_box += 1,
            }
            checked += 1;
        }
        assert_eq!(checked, 38, "exactly transferable ratio-sized blocks");
        // `border-box` with a bare ratio: six `2/1` blocks and one `1.5`.
        assert_eq!(decided_by_border_box, 7);
        // Every `content-box` block, and `border-box` with `auto`.
        assert_eq!(decided_by_content_box, 31);
    }

    /// The `auto` keyword is what moves a `border-box` block's ratio to its
    /// content box: the recording has the same blocks with `2/1`,
    /// `auto 2/1` and `2/1 auto`, and the two `auto` forms measure alike.
    #[test]
    fn box_sizing_oracle_auto_forms_agree_and_differ_from_bare_ratio() {
        let blocks = ratio_sized_blocks();
        let height = |box_sizing: &str, ratio: &str, sizing: &str| {
            let id = format!("{box_sizing} / {ratio} / {sizing}");
            blocks
                .iter()
                .find(|block| block.id == id)
                .unwrap_or_else(|| panic!("{id} recorded"))
                .chrome_height
        };
        for sizing in [
            "width",
            "height-auto-width-auto",
            "width-percent",
            "width-min-height-0",
            "width-max-width",
            "width-min-width",
        ] {
            let auto_first = height("border-box", "auto 2/1", sizing);
            assert_eq!(auto_first, height("border-box", "2/1 auto", sizing));
            assert_ne!(auto_first, height("border-box", "2/1", sizing));
            assert_eq!(
                height("content-box", "auto 2/1", sizing),
                height("content-box", "2/1", sizing)
            );
        }
    }

    /// Lays out each ratio-sized block of the recording with this crate's
    /// block layout and requires Chrome's border-box size exactly.
    fn lay_out_recorded_blocks(ratio_value: &str) {
        use crate::fragment::Fragment;
        use div_dom::{Document, ElementTag, NodeId};
        use div_geometry::{LayoutUnit, Length, PhysicalSize};
        use div_style::{BorderStyle, Display};

        fn find(fragment: &Fragment, node: NodeId) -> Option<PhysicalSize> {
            if fragment.node_id == node {
                return Some(fragment.size);
            }
            fragment.children.iter().find_map(|child| find(child, node))
        }

        let blocks: Vec<_> = ratio_sized_blocks()
            .into_iter()
            .filter(|block| {
                block
                    .id
                    .split(" / ")
                    .nth(1)
                    .is_some_and(|ratio| ratio == ratio_value)
            })
            .collect();
        assert_eq!(blocks.len(), 12, "{ratio_value}: ratio-sized blocks");
        for block in blocks {
            let mut doc = Document::new();
            let container = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(container, |style| {
                style.display = Display::Block;
                style.width = Length::px(400.0);
                style.height = Length::px(500.0);
            });
            doc.append_child(doc.root(), container);
            let target = doc.create_node(ElementTag::Div);
            doc.update_resolved_style(target, |style| {
                style.display = Display::Block;
                style.box_sizing = block.box_sizing;
                style.aspect_ratio = Some(block.ratio);
                style.padding_top = Length::px(10.0);
                style.padding_right = Length::px(10.0);
                style.padding_bottom = Length::px(10.0);
                style.padding_left = Length::px(10.0);
                style.border_top_width = 5;
                style.border_right_width = 5;
                style.border_bottom_width = 5;
                style.border_left_width = 5;
                style.border_top_style = BorderStyle::Solid;
                style.border_right_style = BorderStyle::Solid;
                style.border_bottom_style = BorderStyle::Solid;
                style.border_left_style = BorderStyle::Solid;
                match block.sizing {
                    RatioSizing::Stretch => {}
                    RatioSizing::WidthPercent => style.width = Length::percent(50.0),
                    sizing => {
                        style.width = Length::px(200.0);
                        match sizing {
                            RatioSizing::WidthMinHeightZero => style.min_height = Length::px(0.0),
                            RatioSizing::WidthMaxWidth => style.max_width = Length::px(150.0),
                            RatioSizing::WidthMinWidth => style.min_width = Length::px(250.0),
                            _ => {}
                        }
                    }
                }
            });
            doc.append_child(container, target);

            let fragment = super::super::block_layout_with_layout(
                &doc,
                doc.root(),
                &crate::constraint_space::ConstraintSpace::for_root(
                    LayoutUnit::from_i32(800),
                    LayoutUnit::from_i32(600),
                ),
            );
            let size = find(&fragment, target).expect("target fragment");
            let border_box_width = match (block.sizing.used_width(), block.box_sizing) {
                (None, _) => 400.0,
                (Some(width), BoxSizing::BorderBox) => width,
                (Some(width), BoxSizing::ContentBox) => width + BORDER_PADDING,
            };
            assert_eq!(block.chrome_width, border_box_width, "{}", block.id);
            assert_eq!(
                (
                    f64::from(size.width.to_f32()),
                    f64::from(size.height.to_f32())
                ),
                (block.chrome_width, block.chrome_height),
                "{}",
                block.id
            );
        }
    }

    #[test]
    fn box_sizing_oracle_layout_ratio_2_1() {
        lay_out_recorded_blocks("2/1");
    }

    #[test]
    fn box_sizing_oracle_layout_auto_ratio_2_1() {
        lay_out_recorded_blocks("auto 2/1");
    }

    #[test]
    fn box_sizing_oracle_layout_ratio_2_1_auto() {
        lay_out_recorded_blocks("2/1 auto");
    }

    #[test]
    fn box_sizing_oracle_layout_ratio_1_5() {
        lay_out_recorded_blocks("1.5");
    }

    #[test]
    fn box_sizing_oracle_layout_ratio_0_3333() {
        lay_out_recorded_blocks("0.3333/1");
    }

    // ── Oracle: grid-ratio-v1 (Chrome 147, Linux) ──────────────────────

    /// Grid items whose only size is a `width`, with a bare `<ratio>`, some
    /// with `box-sizing: border-box`, padding and borders. Their `auto`
    /// height comes from transferring the width through the ratio in the box
    /// this module names, so Chrome's measured height tells which box it used.
    #[test]
    fn grid_ratio_oracle_heights_use_the_named_box() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fidelity/fixtures/grid-ratio-v1/chromium-linux.json"
        );
        let text = std::fs::read_to_string(path).expect("read grid-ratio-v1 oracle");
        let oracle: serde_json::Value = serde_json::from_str(&text).expect("parse oracle");
        let cases = oracle["cases"].as_object().expect("cases object");

        let mut checked = 0;
        let mut decided_by_border_box = 0;
        let mut decided_by_content_box = 0;
        for (id, case) in cases {
            let Some(item) = WidthOnlyItem::from_case(case) else {
                continue;
            };
            let chrome_height = case["rects"][1][3].as_f64().expect("item height");
            let named = box_sizing_for_ratio(&item.ratio, item.box_sizing);
            let other = match named {
                BoxSizing::ContentBox => BoxSizing::BorderBox,
                BoxSizing::BorderBox => BoxSizing::ContentBox,
            };
            assert_eq!(
                item.border_box_height(named),
                chrome_height,
                "{id}: height through the {named:?}"
            );
            if item.border_box_height(other) != chrome_height {
                match named {
                    BoxSizing::BorderBox => decided_by_border_box += 1,
                    BoxSizing::ContentBox => decided_by_content_box += 1,
                }
            }
            checked += 1;
        }
        assert_eq!(checked, 18, "width-only items in the oracle");
        // The other box would give a different height in these cases, so they
        // show which box Chrome uses under each `box-sizing`.
        assert_eq!(decided_by_border_box, 6);
        assert_eq!(decided_by_content_box, 6);
    }

    /// One grid item of `grid-ratio-v1` in a fixed `R / C` grid, whose sizing
    /// declarations are a `width` and its edges.
    struct WidthOnlyItem {
        ratio: AspectRatio,
        box_sizing: BoxSizing,
        /// The used `width` value, in the box `box-sizing` names.
        width: f64,
        border_padding_inline: f64,
        border_padding_block: f64,
    }

    impl WidthOnlyItem {
        /// Reads a case whose parent is `display: grid; float: left;
        /// grid-template: Rpx / Cpx` and whose single child declares only
        /// `aspect-ratio`, `width`, and optionally `box-sizing`, `padding`,
        /// `border`, `margin`, any `justify-self` (the definite `width` keeps
        /// `stretch` from changing the inline size) and `place-self` or
        /// `align-self` other than `stretch`.
        fn from_case(case: &serde_json::Value) -> Option<Self> {
            let tree = case["tree"].as_array()?;
            let [parent, child] = tree.as_slice() else {
                return None;
            };
            let (row, column) = parent
                .as_str()?
                .strip_prefix("display: grid; float: left; grid-template: ")?
                .split_once(" / ")?;
            px(row)?;
            let column = px(column)?;
            let [child] = child.as_array()?.as_slice() else {
                return None;
            };

            let mut ratio = None;
            let mut box_sizing = BoxSizing::ContentBox;
            let mut width = None;
            let (mut padding_block, mut padding_inline, mut border) = (0.0, 0.0, 0.0);
            for declaration in child.as_str()?.split("; ") {
                let (name, value) = declaration.split_once(": ")?;
                match name {
                    "aspect-ratio" => ratio = Some(value.parse::<f32>().ok()?),
                    "box-sizing" => {
                        box_sizing = match value {
                            "border-box" => BoxSizing::BorderBox,
                            "content-box" => BoxSizing::ContentBox,
                            _ => return None,
                        }
                    }
                    "width" => {
                        width = Some(match value.strip_suffix('%') {
                            Some(percent) => column * percent.parse::<f64>().ok()? / 100.0,
                            None => px(value)?,
                        })
                    }
                    "padding" => {
                        let mut sides = value.split(' ');
                        padding_block = px(sides.next()?)?;
                        padding_inline = match sides.next() {
                            Some(side) => px(side)?,
                            None => padding_block,
                        };
                    }
                    "border" => border = px(value.split(' ').next()?)?,
                    "margin" => {}
                    // A definite `width` overrides inline-axis stretching,
                    // so `justify-self` of any value keeps the width.
                    "justify-self" => {}
                    // Block-axis stretching sets the height instead of the
                    // ratio, so those items are left out.
                    "place-self" | "align-self" if value != "stretch" => {}
                    _ => return None,
                }
            }
            Some(Self {
                ratio: AspectRatio {
                    ratio: (ratio?, 1.0),
                    auto_flag: false,
                },
                box_sizing,
                width: width?,
                border_padding_inline: 2.0 * (padding_inline + border),
                border_padding_block: 2.0 * (padding_block + border),
            })
        }

        /// The border-box height that transferring the width through the
        /// ratio in the `relating` box gives.
        fn border_box_height(&self, relating: BoxSizing) -> f64 {
            let border_box_width = match self.box_sizing {
                BoxSizing::ContentBox => self.width + self.border_padding_inline,
                BoxSizing::BorderBox => self.width.max(self.border_padding_inline),
            };
            let (ratio_width, ratio_height) = self.ratio.ratio;
            let transfer = |width: f64| width * f64::from(ratio_height) / f64::from(ratio_width);
            match relating {
                BoxSizing::BorderBox => transfer(border_box_width).max(self.border_padding_block),
                BoxSizing::ContentBox => {
                    transfer((border_box_width - self.border_padding_inline).max(0.0))
                        + self.border_padding_block
                }
            }
        }
    }

    fn px(value: &str) -> Option<f64> {
        value.strip_suffix("px")?.parse().ok()
    }
}
