//! The `overflow-x`/`overflow-y` pair that layout uses for one box.
//!
//! Two rules make the pair, in this order:
//!
//! 1. A table box (`display: table` or `inline-table`, which generates a
//!    table wrapper box) keeps only the pairs that `overflow` can mean for
//!    it, and is visible otherwise (CSS Tables 3, section 3.6, and the
//!    `table-overflow-v1` oracle).
//! 2. Next to a scrollable value on the other axis, `visible` and `clip`
//!    become `auto` and `hidden` (CSS Overflow 3, section 3.1, "Computed
//!    value").
//!
//! The result never changes when it is passed in again, so the cascade can
//! store it as the computed pair and layout can derive it once more from
//! that pair.

use div_style::Overflow;

/// The `overflow-x` and `overflow-y` values layout uses for a box whose
/// specified values are `overflow_x` and `overflow_y`. `is_table_box` says
/// that the box's `display` is `table` or `inline-table`; table-internal
/// boxes and captions are not table boxes. The result is `(x, y)`.
pub(super) fn overflow_pair_for_box(
    overflow_x: Overflow,
    overflow_y: Overflow,
    is_table_box: bool,
) -> (Overflow, Overflow) {
    let (x, y) = if is_table_box {
        table_box_pair(overflow_x, overflow_y)
    } else {
        (overflow_x, overflow_y)
    };
    computed_pair(x, y)
}

/// Whether a value is one of the scrollable values `hidden`, `scroll` and
/// `auto`; `visible` and `clip` are the non-scrollable ones (CSS Overflow 3,
/// section 3.1).
fn is_scrollable_value(value: Overflow) -> bool {
    !matches!(value, Overflow::Visible | Overflow::Clip)
}

/// CSS Overflow 3, section 3.1: "The visible/clip values of overflow compute
/// to auto/hidden (respectively) if one of overflow-x or overflow-y is
/// neither visible nor clip." A pair whose axes are both scrollable, or both
/// non-scrollable, stays as it is.
fn computed_pair(x: Overflow, y: Overflow) -> (Overflow, Overflow) {
    if is_scrollable_value(x) == is_scrollable_value(y) {
        return (x, y);
    }
    (scrollable_counterpart(x), scrollable_counterpart(y))
}

/// The value an axis takes beside a scrollable value on the other axis:
/// `visible` becomes `auto` and `clip` becomes `hidden`; the scrollable
/// values stay.
fn scrollable_counterpart(value: Overflow) -> Overflow {
    match value {
        Overflow::Visible => Overflow::Auto,
        Overflow::Clip => Overflow::Hidden,
        scrollable => scrollable,
    }
}

/// The pair a table box keeps from its specified pair.
///
/// CSS Overflow 3 (section 3.1, "Applies to") gives `overflow` to block,
/// flex and grid containers, not to table wrapper boxes; CSS Tables 3
/// (section 3.6) has the table-root and table-wrapper boxes treat a value
/// other than `visible`, `clip` or `hidden` as `visible`. The pinned Chrome
/// applies that to the pair as a whole (`table-overflow-v1`, the `table`,
/// `inline-table` and `<table>` cases):
///
/// - a pair of `visible` and `clip` values stays, and clips each `clip`
///   axis without making a scroll container;
/// - `hidden hidden` stays, and makes a scroll container that scripts can
///   scroll;
/// - every other pair has a scrollable value that would make the table a
///   scroll container on terms it does not support (`scroll`, `auto`, or
///   `hidden` beside another value, which would compute to `auto` or
///   `hidden`), and the whole pair is `visible`: the table neither scrolls
///   nor clips. This includes `hidden clip`, which a block computes to
///   `hidden hidden`.
fn table_box_pair(x: Overflow, y: Overflow) -> (Overflow, Overflow) {
    let kept = (x == Overflow::Hidden && y == Overflow::Hidden)
        || (!is_scrollable_value(x) && !is_scrollable_value(y));
    if kept {
        (x, y)
    } else {
        (Overflow::Visible, Overflow::Visible)
    }
}

#[cfg(test)]
mod tests {
    use super::overflow_pair_for_box;
    use div_style::Overflow;

    const ALL: [Overflow; 5] = [
        Overflow::Visible,
        Overflow::Hidden,
        Overflow::Scroll,
        Overflow::Auto,
        Overflow::Clip,
    ];

    fn scrollable(value: Overflow) -> bool {
        matches!(value, Overflow::Hidden | Overflow::Scroll | Overflow::Auto)
    }

    /// CSS Overflow 3, section 3.1: a block container's pair computes as
    /// specified, except that `visible`/`clip` beside a scrollable value
    /// becomes `auto`/`hidden`.
    #[test]
    fn a_block_box_raises_visible_and_clip_beside_a_scrollable_value() {
        for x in ALL {
            for y in ALL {
                let used = overflow_pair_for_box(x, y, false);
                if scrollable(x) == scrollable(y) {
                    assert_eq!(used, (x, y), "{x:?} {y:?}");
                    continue;
                }
                let raised = |value| match value {
                    Overflow::Visible => Overflow::Auto,
                    Overflow::Clip => Overflow::Hidden,
                    other => other,
                };
                assert_eq!(used, (raised(x), raised(y)), "{x:?} {y:?}");
            }
        }
        assert_eq!(
            overflow_pair_for_box(Overflow::Clip, Overflow::Scroll, false),
            (Overflow::Hidden, Overflow::Scroll)
        );
        assert_eq!(
            overflow_pair_for_box(Overflow::Visible, Overflow::Hidden, false),
            (Overflow::Auto, Overflow::Hidden)
        );
        assert_eq!(
            overflow_pair_for_box(Overflow::Clip, Overflow::Visible, false),
            (Overflow::Clip, Overflow::Visible)
        );
    }

    /// CSS Tables 3, section 3.6: `scroll` and `auto` never apply to a table
    /// box, and only `hidden hidden` keeps `hidden` (`table-overflow-v1`).
    #[test]
    fn a_table_box_keeps_only_non_scrolling_pairs_and_hidden_on_both_axes() {
        for x in ALL {
            for y in ALL {
                let used = overflow_pair_for_box(x, y, true);
                let kept = (x == Overflow::Hidden && y == Overflow::Hidden)
                    || (!scrollable(x) && !scrollable(y));
                let expected = if kept {
                    (x, y)
                } else {
                    (Overflow::Visible, Overflow::Visible)
                };
                assert_eq!(used, expected, "{x:?} {y:?}");
                assert!(
                    !matches!(used.0, Overflow::Scroll | Overflow::Auto)
                        && !matches!(used.1, Overflow::Scroll | Overflow::Auto),
                    "{x:?} {y:?} -> {used:?}"
                );
            }
        }
    }

    /// The cascade stores the pair as the computed value and layout derives
    /// it again from that, so a second pass must not change it.
    #[test]
    fn the_pair_is_stable_when_derived_again() {
        for table in [false, true] {
            for x in ALL {
                for y in ALL {
                    let once = overflow_pair_for_box(x, y, table);
                    let twice = overflow_pair_for_box(once.0, once.1, table);
                    assert_eq!(once, twice, "{x:?} {y:?} table={table}");
                }
            }
        }
    }

    fn keyword(value: &str) -> Overflow {
        match value {
            "visible" => Overflow::Visible,
            "hidden" => Overflow::Hidden,
            "scroll" => Overflow::Scroll,
            "auto" => Overflow::Auto,
            "clip" => Overflow::Clip,
            other => panic!("not an overflow keyword: {other}"),
        }
    }

    fn fixture(relative: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        serde_json::from_str(&json).expect("the fixture is JSON")
    }

    /// Every case of `tests/fidelity/fixtures/table-overflow-v1`, made by
    /// `tools/qualification/capture_table_overflow_oracle.py` in Chrome 147.
    ///
    /// Mapping: the case's `overflow` is the specified pair; `is_table_box`
    /// is true for `display: table`, `display: inline-table` and the
    /// `<table>` element, and false for the block control, table rows, row
    /// groups and cells (`display: table-cell` and `<td>`).
    ///
    /// - `computed` (getComputedStyle) must equal the result for every case:
    ///   the pinned Chrome reports the normalized pair, and Div's cascade
    ///   stores this function's result as its computed pair.
    /// - Whether the box clips (the centre of `#tail`, outside the box, does
    ///   not hit `#tail`) and whether it is a scroll container (`scrollTop`
    ///   and `scrollLeft` take the value 20) must follow from the result,
    ///   except for rows and row groups: `overflow` does not apply to those
    ///   table-track boxes (CSS Tables 3, section 3.6), which
    ///   `scroll_area::used_overflow_pair_with_layout` handles by display,
    ///   outside this function.
    #[test]
    fn chrome_table_overflow_cases() {
        let oracle = fixture("../../tests/fidelity/fixtures/table-overflow-v1/chromium-linux.json");
        let cases = oracle["results"].as_array().expect("results");
        assert_eq!(cases.len(), 96);
        for case in cases {
            let display = case["display"].as_str().expect("display");
            let specified = case["overflow"].as_str().expect("overflow");
            let mut words = specified.split(' ').map(keyword);
            let (x, y) = (
                words.next().expect("overflow-x"),
                words.next().expect("overflow-y"),
            );
            let table = matches!(display, "table" | "inline-table" | "table-element");
            let used = overflow_pair_for_box(x, y, table);
            let label = format!("{display} {specified}");

            let computed = case["computed"].as_array().expect("computed");
            let computed = (
                keyword(computed[0].as_str().expect("overflowX")),
                keyword(computed[1].as_str().expect("overflowY")),
            );
            assert_eq!(used, computed, "{label}");

            if matches!(display, "table-row" | "table-row-group") {
                continue;
            }
            let clips = case["hit"].as_str() != Some("tail");
            assert_eq!(
                used != (Overflow::Visible, Overflow::Visible),
                clips,
                "{label}: clipping"
            );
            let scrolled = case["scroll_set"] == serde_json::json!([20, 20]);
            assert_eq!(
                scrollable(used.0) || scrollable(used.1),
                scrolled,
                "{label}: scroll container"
            );
        }
    }
}
