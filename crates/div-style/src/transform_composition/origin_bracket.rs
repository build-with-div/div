//! The used transform of a box: its transform operations applied about the
//! transform origin.
//!
//! CSS Transforms 1, section 3 (The Transform Rendering Model), builds the
//! transformation matrix in three steps: move to the origin, multiply by each
//! transform function from left to right, and move back by the negated
//! origin. CSS Transforms 2, section 6 (Current Transformation Matrix), keeps
//! those steps, gives the origin a z component, and places the individual
//! `translate`, `rotate` and `scale` properties before the `transform` list;
//! by the time a list reaches this module those properties are already its
//! leading operations (CSS Transforms 2, section 5).
//!
//! The operations themselves are applied by the parent module's operation
//! loop, so the origin steps use exactly the same single-precision axis form
//! and double-precision full-matrix form as every operation in the list.

use super::{apply_remaining_into, Applied, AppliedTransform, ResolvedTransformOperation};
use crate::{TransformList, TransformOperation};

/// Apply `list` to a reference box of `size` about `origin`.
///
/// - `list`: the box's operations in CSS order, with font- and
///   viewport-relative lengths already mapped to computed lengths.
/// - `size`: the reference box's width and height in CSS pixels
///   (CSS Transforms 1, section 6); percentages in translations resolve
///   against it.
/// - `origin`: the used transform origin (x, y, z) in CSS pixels, measured
///   from the same top left corner as the coordinates the result maps
///   (CSS Transforms 1, section 5). `None` applies the list alone.
///
/// The result is the transformation matrix of CSS Transforms 1, section 3,
/// amended by CSS Transforms 2, section 6: a translation by the origin, each
/// operation in turn, then a translation by the negated origin. The origin
/// steps run through the same operation loop as the list, so when the
/// origin's z is 0, a list that keeps the axis-aligned form keeps it here
/// too. A non-zero z moves the result to the full matrix form.
///
/// When every operation is a translation (including an empty list), the two
/// origin steps are left out. They cancel mathematically, since translations
/// commute; leaving them out also avoids the rounding that the single
/// precision axis form would add around a large origin. A box whose only
/// transform is the `translate` property is such a list.
///
/// # Panics
///
/// Only through the operation loop, when `list` still holds a length that
/// depends on a font or viewport (callers map those lengths first), or a
/// malformed resolved translation, such as one whose x or y is a scalar
/// expression meant only for z.
pub fn transform_list_applied(
    list: &TransformList,
    size: (f64, f64),
    origin: Option<(f64, f64, f64)>,
) -> AppliedTransform {
    let origin = origin.filter(|_| !list.0.iter().all(is_translation));
    let mut start = Applied::identity();
    if let Some((x, y, z)) = origin {
        start.translate(x, y, z);
    }
    let mut applied = apply_remaining_into(list, size, 0, start);
    if let Some((x, y, z)) = origin {
        applied.translate(-x, -y, -z);
    }
    AppliedTransform::from_internal(applied)
}

/// Whether one operation is a translation function: `translate()` and its
/// one-axis and 3D forms (CSS Transforms 1, section 9.1; CSS Transforms 2,
/// section 12.2), or a translation produced by interpolation or accumulation
/// (CSS Transforms 2, sections 14 and 15). The kind decides, not the value:
/// `rotate(0deg)` or an identity `matrix()` is not a translation. Deferred
/// interpolations are matrix interpolations, so they are not translations
/// either.
fn is_translation(operation: &TransformOperation) -> bool {
    match operation {
        TransformOperation::Translate(..) | TransformOperation::Translate3d(..) => true,
        TransformOperation::Resolved(resolved) => {
            matches!(&**resolved, ResolvedTransformOperation::Translate { .. })
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::transform_list_applied;
    use crate::{
        transform_list_matrix, AppliedTransform, AxisTransform2d, LengthValue,
        ResolvedTransformOperation, TransformLengthExpression, TransformList, TransformOperation,
    };
    use std::path::{Path, PathBuf};

    const BOXES: &str = "../../tests/fidelity/fixtures/everyday-css-boxes-v1";

    fn translate(x: f32, y: f32) -> TransformOperation {
        TransformOperation::Translate(LengthValue::px(x), LengthValue::px(y))
    }

    fn rotate_y(degrees: f32) -> TransformOperation {
        TransformOperation::Rotate3d {
            x: 0.0,
            y: 1.0,
            z: 0.0,
            degrees,
        }
    }

    fn rotate_x(degrees: f32) -> TransformOperation {
        TransformOperation::Rotate3d {
            x: 1.0,
            y: 0.0,
            z: 0.0,
            degrees,
        }
    }

    fn perspective(depth: f32) -> TransformOperation {
        TransformOperation::Perspective(LengthValue::px(depth))
    }

    fn list(operations: Vec<TransformOperation>) -> TransformList {
        TransformList(operations)
    }

    fn fixture(name: &str) -> String {
        let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(BOXES).join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
    }

    /// The recorded case's line in a fixture file, which holds one case per
    /// line under its quoted name.
    fn case_line(text: &str, case: &str) -> String {
        let key = format!("\"{case}\":");
        text.lines()
            .find(|line| line.trim_start().starts_with(&key))
            .unwrap_or_else(|| panic!("no case {case}"))
            .to_owned()
    }

    /// Check that the recorded input still has the CSS this test models.
    fn assert_recorded_style(case: &str, css: &str) {
        let line = case_line(&fixture("cases.json"), case);
        assert!(line.contains(css), "case {case} no longer has {css}");
    }

    /// The bounding client rectangle (x, y, width, height) that Chrome 147
    /// recorded for element `index`, in document order, of `case`.
    fn recorded_rect(case: &str, index: usize) -> [f64; 4] {
        let line = case_line(&fixture("chromium-linux.json"), case);
        let mut rest = line.as_str();
        let mut found = None;
        for _ in 0..=index {
            let at = rest.find("\"rect\"").expect("a rect for each element");
            rest = &rest[at + "\"rect\"".len()..];
            let open = rest.find('[').expect("rect opens a list");
            let close = rest.find(']').expect("rect closes its list");
            found = Some(&rest[open + 1..close]);
            rest = &rest[close..];
        }
        let numbers: Vec<f64> = found
            .expect("index is in range")
            .split(',')
            .map(|value| value.trim().parse().expect("a number"))
            .collect();
        numbers.try_into().expect("four numbers")
    }

    /// The bounding rectangle of a `width` x `height` box at `offset` in its
    /// parent after `applied`. The recorded rectangles hold single-precision
    /// coordinates, so each mapped corner is rounded to `f32` and the extent
    /// is taken in `f32`, as the recordings show.
    fn mapped_rect(applied: AppliedTransform, offset: (f32, f32), size: (f64, f64)) -> [f64; 4] {
        let corners = [(0.0, 0.0), (size.0, 0.0), (size.0, size.1), (0.0, size.1)];
        let mut low = [f32::INFINITY; 2];
        let mut high = [f32::NEG_INFINITY; 2];
        for (x, y) in corners {
            let point = applied
                .matrix
                .map_point(x, y, 0.0)
                .expect("corner in front of the viewer");
            for axis in 0..2 {
                let value = point[axis] as f32;
                low[axis] = low[axis].min(value);
                high[axis] = high[axis].max(value);
            }
        }
        [
            (low[0] + offset.0) as f64,
            (low[1] + offset.1) as f64,
            (high[0] - low[0]) as f64,
            (high[1] - low[1]) as f64,
        ]
    }

    /// CSS Transforms 1, section 3: the origin is the fixed point, and the
    /// rest of the box turns about it.
    #[test]
    fn the_operations_turn_the_box_about_the_origin() {
        let applied = transform_list_applied(
            &list(vec![TransformOperation::Rotate(90.0)]),
            (100.0, 80.0),
            Some((10.0, 20.0, 0.0)),
        );
        assert_eq!(
            applied.matrix.map_point(10.0, 20.0, 0.0),
            Some([10.0, 20.0, 0.0])
        );
        assert_eq!(
            applied.matrix.map_point(0.0, 0.0, 0.0),
            Some([30.0, 10.0, 0.0])
        );
        assert!(applied.axis_2d.is_none());
        let bare = transform_list_applied(
            &list(vec![TransformOperation::Rotate(90.0)]),
            (100.0, 80.0),
            None,
        );
        assert_eq!(bare.matrix.map_point(0.0, 0.0, 0.0), Some([0.0, 0.0, 0.0]));
    }

    /// CSS Transforms 1, section 3: with the origin at the top left corner
    /// the steps around the list change nothing, as the example there notes.
    #[test]
    fn a_zero_origin_equals_the_bare_list() {
        let operations = list(vec![
            translate(-10.0, -20.0),
            TransformOperation::Scale(2.0, 2.0),
            TransformOperation::Rotate(45.0),
        ]);
        assert_eq!(
            transform_list_applied(&operations, (100.0, 80.0), Some((0.0, 0.0, 0.0))),
            transform_list_applied(&operations, (100.0, 80.0), None),
        );
        assert_eq!(
            transform_list_applied(&operations, (100.0, 80.0), None).matrix,
            transform_list_matrix(&operations, (100.0, 80.0)),
        );
    }

    /// CSS Transforms 1, sections 5 and 6, against the recording
    /// `transform-box-content`: `scale(2)` about the content box's top left
    /// corner, which lies 35px right of and 15px below the border box's.
    #[test]
    fn scale_about_the_content_box_corner_matches_the_recorded_box() {
        assert_recorded_style(
            "transform-box-content",
            "transform-box:content-box;transform-origin:0 0;transform:scale(2)",
        );
        let applied = transform_list_applied(
            &list(vec![TransformOperation::Scale(2.0, 2.0)]),
            (60.0, 40.0),
            Some((35.0, 15.0, 0.0)),
        );
        assert_eq!(
            applied.axis_2d,
            Some(AxisTransform2d {
                scale: [2.0, 2.0],
                translation: [-35.0, -15.0],
            })
        );
        assert_eq!(
            mapped_rect(applied, (0.0, 0.0), (110.0, 70.0)),
            recorded_rect("transform-box-content", 0)
        );
    }

    /// CSS Transforms 1, section 6, against the recording
    /// `transform-box-percent`: a translation-only list resolves its
    /// percentages against the reference box, whatever the origin.
    #[test]
    fn percentages_resolve_against_the_reference_box_as_recorded() {
        let operations = list(vec![TransformOperation::Translate(
            LengthValue::percent(50.0),
            LengthValue::percent(100.0),
        )]);
        assert_recorded_style(
            "transform-box-percent",
            "padding:20px;transform-box:content-box;transform:translate(50%,100%)",
        );
        let content = transform_list_applied(&operations, (60.0, 40.0), Some((50.0, 40.0, 0.0)));
        assert_eq!(
            mapped_rect(content, (0.0, 0.0), (100.0, 80.0)),
            recorded_rect("transform-box-percent", 0)
        );
        let border = transform_list_applied(&operations, (100.0, 80.0), Some((50.0, 40.0, 0.0)));
        assert_eq!(
            mapped_rect(border, (0.0, 80.0), (100.0, 80.0)),
            recorded_rect("transform-box-percent", 1)
        );
    }

    /// CSS Transforms 2, section 4.1, against the recording `flat`:
    /// `rotateY(60deg)` about the centre of a 200x100 box.
    #[test]
    fn rotate_y_about_the_centre_matches_the_recorded_box() {
        assert_recorded_style("flat", "width:200px;height:100px;transform:rotateY(60deg)");
        let applied = transform_list_applied(
            &list(vec![rotate_y(60.0)]),
            (200.0, 100.0),
            Some((100.0, 50.0, 0.0)),
        );
        assert_eq!(
            mapped_rect(applied, (0.0, 0.0), (200.0, 100.0)),
            recorded_rect("flat", 0)
        );
    }

    /// CSS Transforms 2, sections 4.1.1 and 12.2, against the recording
    /// `perspective-function`: `perspective(300px) rotateX(40deg)` about the
    /// centre, for the box and for a child at its top left corner.
    #[test]
    fn perspective_function_about_the_centre_matches_the_recorded_boxes() {
        assert_recorded_style(
            "perspective-function",
            "width:200px;height:100px;transform:perspective(300px) rotateX(40deg)",
        );
        let applied = transform_list_applied(
            &list(vec![perspective(300.0), rotate_x(40.0)]),
            (200.0, 100.0),
            Some((100.0, 50.0, 0.0)),
        );
        assert_eq!(
            mapped_rect(applied, (0.0, 0.0), (200.0, 100.0)),
            recorded_rect("perspective-function", 0)
        );
        assert_eq!(
            mapped_rect(applied, (0.0, 0.0), (50.0, 20.0)),
            recorded_rect("perspective-function", 1)
        );
    }

    /// CSS Transforms 2, sections 4.1.1 and 4.1.4, against the recording
    /// `perspective-turned`: the parent's perspective matrix about its
    /// perspective origin, then the child's `rotateY(60deg)` about the
    /// child's own centre. Both brackets have the same shape.
    #[test]
    fn perspective_and_child_rotation_compose_like_the_recorded_boxes() {
        assert_recorded_style("perspective-turned", "perspective:300px");
        assert_recorded_style("perspective-turned", "transform:rotateY(60deg)");
        let centre = Some((100.0, 50.0, 0.0));
        let eye = transform_list_applied(&list(vec![perspective(300.0)]), (200.0, 100.0), centre);
        let turned = transform_list_applied(&list(vec![rotate_y(60.0)]), (200.0, 100.0), centre);
        let seen = eye.concat(turned);
        assert_eq!(
            mapped_rect(seen, (0.0, 0.0), (200.0, 100.0)),
            recorded_rect("perspective-turned", 1)
        );
        assert_eq!(
            mapped_rect(seen, (0.0, 0.0), (50.0, 20.0)),
            recorded_rect("perspective-turned", 2)
        );
    }

    /// CSS Transforms 2, section 4.1.4, against the recording
    /// `preserve-3d-perspective`: in a 3D rendering context the child's
    /// `rotateY(-60deg) translateZ(40px)` about its own centre follows its
    /// parent's matrix and the perspective without flattening.
    #[test]
    fn nested_three_d_lists_about_their_origins_match_the_recorded_boxes() {
        assert_recorded_style("preserve-3d-perspective", "perspective:400px");
        assert_recorded_style(
            "preserve-3d-perspective",
            "transform:rotateY(-60deg) translateZ(40px)",
        );
        let centre = Some((100.0, 50.0, 0.0));
        let eye = transform_list_applied(&list(vec![perspective(400.0)]), (200.0, 100.0), centre);
        let parent = eye.concat(transform_list_applied(
            &list(vec![rotate_y(60.0)]),
            (200.0, 100.0),
            centre,
        ));
        assert_eq!(
            mapped_rect(parent, (0.0, 0.0), (200.0, 100.0)),
            recorded_rect("preserve-3d-perspective", 1)
        );
        let child = parent.concat(transform_list_applied(
            &list(vec![
                rotate_y(-60.0),
                TransformOperation::Translate3d(
                    LengthValue::px(0.0),
                    LengthValue::px(0.0),
                    LengthValue::px(40.0),
                ),
            ]),
            (100.0, 50.0),
            Some((50.0, 25.0, 0.0)),
        ));
        assert_eq!(
            mapped_rect(child, (0.0, 0.0), (100.0, 50.0)),
            recorded_rect("preserve-3d-perspective", 2)
        );
    }

    /// CSS Transforms 2, section 6: the origin's z component is part of both
    /// translations. `rotateY(90deg)` about (10, 20, 5) sends the corner at
    /// (0, 0, 0) to (5, 0, 15); about (10, 20, 0) it would reach (10, 0, 10).
    #[test]
    fn a_z_origin_takes_part_in_both_translations() {
        let operations = list(vec![rotate_y(90.0)]);
        let deep = transform_list_applied(&operations, (100.0, 80.0), Some((10.0, 20.0, 5.0)));
        assert_eq!(deep.matrix.map_point(0.0, 0.0, 0.0), Some([5.0, 0.0, 15.0]));
        assert_eq!(
            deep.matrix.map_point(10.0, 20.0, 5.0),
            Some([10.0, 20.0, 5.0])
        );
        let flat = transform_list_applied(&operations, (100.0, 80.0), Some((10.0, 20.0, 0.0)));
        assert_eq!(
            flat.matrix.map_point(0.0, 0.0, 0.0),
            Some([10.0, 0.0, 10.0])
        );
    }

    /// Translations commute, so the origin steps around a translation-only
    /// list cancel (CSS Transforms 1, section 3). They are left out, so the
    /// result is the list's own translation even where a single-precision
    /// origin step would round it away.
    #[test]
    fn translation_only_lists_leave_the_origin_out() {
        let far = Some((16_777_216.0, 0.0, 0.0));
        let size = (2.0, 80.0);
        let resolved =
            TransformOperation::Resolved(Box::new(ResolvedTransformOperation::Translate {
                x: TransformLengthExpression::Value(LengthValue::px(1.0)),
                y: TransformLengthExpression::Value(LengthValue::px(0.0)),
                z: TransformLengthExpression::Value(LengthValue::px(0.0)),
                is_3d: false,
            }));
        let lists = [
            list(vec![translate(1.0, 0.0)]),
            list(vec![translate(1.0, 0.0), translate(1.0, 0.0)]),
            list(vec![TransformOperation::Translate(
                LengthValue::percent(50.0),
                LengthValue::px(0.0),
            )]),
            list(vec![resolved]),
            list(vec![]),
        ];
        for operations in &lists {
            let applied = transform_list_applied(operations, size, far);
            assert_eq!(applied, transform_list_applied(operations, size, None));
            assert!(applied.axis_2d.is_some());
        }
        assert_eq!(
            transform_list_applied(&lists[1], size, far).matrix.0[12],
            2.0
        );
        assert_eq!(
            transform_list_applied(&lists[2], size, far).matrix.0[12],
            1.0
        );
        assert_eq!(
            transform_list_applied(&lists[4], size, far),
            AppliedTransform::IDENTITY
        );
    }

    /// A 3D translation is a translation too. Its depth moves the result to
    /// the full matrix form, where an origin of 2^60 would absorb a 1px step.
    #[test]
    fn three_d_translations_leave_the_origin_out() {
        let operations = list(vec![TransformOperation::Translate3d(
            LengthValue::px(1.0),
            LengthValue::px(0.0),
            LengthValue::px(3.0),
        )]);
        let far = Some((2f64.powi(60), 0.0, 7.0));
        let applied = transform_list_applied(&operations, (100.0, 80.0), far);
        assert_eq!(
            applied,
            transform_list_applied(&operations, (100.0, 80.0), None)
        );
        assert!(applied.axis_2d.is_none());
        assert_eq!(
            applied.matrix.map_point(0.0, 0.0, 0.0),
            Some([1.0, 0.0, 3.0])
        );
    }

    /// The kind of each operation decides, not its value: `rotate(0deg)` is
    /// not a translation, so the origin steps run, in the axis form's single
    /// precision, and a 1px step beside a 2^24 origin rounds away.
    #[test]
    fn a_non_translation_keeps_the_origin_steps() {
        let operations = list(vec![TransformOperation::Rotate(0.0), translate(1.0, 0.0)]);
        let applied =
            transform_list_applied(&operations, (100.0, 80.0), Some((16_777_216.0, 0.0, 0.0)));
        assert!(applied.axis_2d.is_some());
        assert_eq!(applied.matrix.0[12], 0.0);
        assert_eq!(
            transform_list_applied(&operations, (100.0, 80.0), None)
                .matrix
                .0[12],
            1.0
        );
    }
}
