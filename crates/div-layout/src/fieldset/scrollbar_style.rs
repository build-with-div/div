//! The scrollbar style of a fieldset's anonymous content box.
//!
//! HTML §15.3.12 "The fieldset and legend elements" puts everything of a
//! fieldset except its rendered legend into an anonymous fieldset content
//! box, and gives that box the fieldset's `overflow`. That box is therefore
//! the scroll container, and its scrollbars are the ones a reader sees on the
//! fieldset. CSS Scrollbars 1 §2 and §3 define `scrollbar-color` and
//! `scrollbar-width` as applying to scroll containers, so the values the
//! author set on the fieldset have to reach the box that actually scrolls.
//!
//! The Chrome 147 recording `tests/fidelity/fixtures/fieldset-scrollbar-v1`
//! shows that they do: the content box's scrollbar takes the fieldset's
//! thickness (`auto`, `thin` or none at all) and its thumb and track colours,
//! while the fieldset's own `clientWidth` keeps the full inner width.

/// Give the anonymous content box the fieldset's scrollbar style.
///
/// - `scrollbar-width` (CSS Scrollbars 1 §3) is not inherited, so an
///   anonymous box that only inherits from the fieldset would keep the
///   initial `auto`. The recording shows the content box's scrollbar
///   15 px wide for `auto`, 10 px for `thin` and absent for `none`, as
///   the fieldset was styled.
/// - `scrollbar-color` (CSS Scrollbars 1 §2) sets the thumb colour (first)
///   and the track colour (second); `auto` is `None` for both. The
///   recording paints the content box's thumb and track in the fieldset's
///   colours. The property is listed as inherited in CSS Scrollbars 1, so
///   the anonymous box would usually hold these values already; taking
///   them here keeps the content box equal to the fieldset even when the
///   style it starts from did not inherit them.
///
/// No other field of `content` changes.
pub(super) fn take_scrollbar_style(
    content: &mut div_style::ComputedStyleFields,
    fieldset: &div_style::ComputedStyle,
) {
    content.scrollbar_width = fieldset.scrollbar_width;
    content.scrollbar_thumb_color = fieldset.scrollbar_thumb_color;
    content.scrollbar_track_color = fieldset.scrollbar_track_color;
}

#[cfg(test)]
mod tests {
    use super::take_scrollbar_style;
    use div_style::{Color, ComputedStyle, Overflow, ScrollbarWidth};

    const FIXTURE: &str = "../../tests/fidelity/fixtures/fieldset-scrollbar-v1";
    const PLATFORMS: [&str; 2] = ["chromium-linux.json", "chromium-windows.json"];

    /// Read one platform's recording, given relative to this crate, at run
    /// time.
    fn recording(file: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(FIXTURE)
            .join(file);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        serde_json::from_str(&json).expect("the recording is JSON")
    }

    fn cases(file: &str) -> Vec<serde_json::Value> {
        let document = recording(file);
        let results = document["results"]
            .as_array()
            .expect("the recording has a results list")
            .clone();
        assert_eq!(results.len(), 12, "{file}: twelve recorded fieldsets");
        results
    }

    /// The `scrollbar-width` keyword a case was captured with.
    fn width_of(case: &serde_json::Value) -> ScrollbarWidth {
        match case["scrollbar_width"].as_str() {
            Some("auto") => ScrollbarWidth::Auto,
            Some("thin") => ScrollbarWidth::Thin,
            Some("none") => ScrollbarWidth::None,
            other => panic!("unknown scrollbar-width {other:?}"),
        }
    }

    /// The thumb and track colours a case was captured with: CSS Scrollbars 1
    /// §2 gives the thumb first and the track second; `null` is `auto`.
    fn colors_of(case: &serde_json::Value) -> Option<(Color, Color)> {
        let value = case["scrollbar_color"].as_str()?;
        let mut names = value.split_whitespace();
        let thumb = names.next().and_then(Color::from_named);
        let track = names.next().and_then(Color::from_named);
        assert!(names.next().is_none(), "two colours in {value:?}");
        Some((
            thumb.expect("a named thumb colour"),
            track.expect("a named track colour"),
        ))
    }

    /// A recorded pixel, `rrggbb`, for an opaque colour.
    fn hex(color: Color) -> String {
        let channel = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!(
            "{:02x}{:02x}{:02x}",
            channel(color.r),
            channel(color.g),
            channel(color.b)
        )
    }

    fn pixels(case: &serde_json::Value, key: &str) -> Vec<String> {
        case["pixels"][key]
            .as_array()
            .unwrap_or_else(|| panic!("pixels.{key} is a list"))
            .iter()
            .map(|p| p.as_str().expect("a hex pixel").to_string())
            .collect()
    }

    fn number(case: &serde_json::Value, key: &str, index: usize) -> f64 {
        case[key][index]
            .as_f64()
            .unwrap_or_else(|| panic!("{key}[{index}] is a number"))
    }

    /// The fieldset of a recorded case: `overflow: auto` with its scrollbar
    /// width and colours.
    fn fieldset_of(case: &serde_json::Value) -> ComputedStyle {
        let width = width_of(case);
        let colors = colors_of(case);
        ComputedStyle::initial().derive(|style| {
            style.overflow_x = Overflow::Auto;
            style.overflow_y = Overflow::Auto;
            style.scrollbar_width = width;
            style.scrollbar_thumb_color = colors.map(|(thumb, _)| thumb);
            style.scrollbar_track_color = colors.map(|(_, track)| track);
        })
    }

    /// The content box style as the caller builds it: the anonymous box,
    /// then this module.
    fn content_of(fieldset: &ComputedStyle) -> ComputedStyle {
        ComputedStyle::for_anonymous_box(fieldset)
            .derive(|content| take_scrollbar_style(content, fieldset))
    }

    /// The oracle: the content box's scrollbar is as thick as the fieldset's
    /// `scrollbar-width` asks (scroll width = client width - thickness), and
    /// the fieldset's own client width does not lose it.
    #[test]
    fn recorded_thickness_follows_the_fieldsets_scrollbar_width() {
        for file in PLATFORMS {
            let mut auto = None;
            let mut thin = None;
            for case in cases(file) {
                let client_width = number(&case, "client", 2);
                let thickness = client_width - number(&case, "scroll_size", 0);
                // The fieldset's left and right borders are equal here, so
                // its inner width is the offset width less two left borders.
                let inner_width = number(&case, "offset", 0) - 2.0 * number(&case, "client", 0);
                assert_eq!(client_width, inner_width, "{file}: full inner width");
                match width_of(&case) {
                    ScrollbarWidth::None => assert_eq!(thickness, 0.0, "{file}: none"),
                    ScrollbarWidth::Auto => {
                        assert!(thickness > 0.0, "{file}: auto draws a scrollbar");
                        assert_eq!(*auto.get_or_insert(thickness), thickness, "{file}");
                    }
                    ScrollbarWidth::Thin => {
                        assert!(thickness > 0.0, "{file}: thin draws a scrollbar");
                        assert_eq!(*thin.get_or_insert(thickness), thickness, "{file}");
                    }
                }
                let fieldset = fieldset_of(&case);
                let content = content_of(&fieldset);
                assert_eq!(content.scrollbar_width, width_of(&case), "{file}");
            }
            let (auto, thin) = (auto.expect("an auto case"), thin.expect("a thin case"));
            assert!(
                thin < auto,
                "{file}: thin {thin} is thinner than auto {auto}"
            );
        }
    }

    /// The oracle: with `scrollbar-color: red blue` the track along the
    /// bottom row is blue and the thumb in the scrollbar's columns is red,
    /// and the content box carries those colours; with `auto` it carries
    /// none. With `scrollbar-width: none` nothing is drawn at all.
    #[test]
    fn recorded_colours_follow_the_fieldsets_scrollbar_color() {
        for file in PLATFORMS {
            for case in cases(file) {
                let fieldset = fieldset_of(&case);
                let content = content_of(&fieldset);
                let width = width_of(&case);
                match colors_of(&case) {
                    None => {
                        assert_eq!(content.scrollbar_thumb_color, None, "{file}");
                        assert_eq!(content.scrollbar_track_color, None, "{file}");
                    }
                    Some((thumb, track)) => {
                        assert_eq!(content.scrollbar_thumb_color, Some(thumb), "{file}");
                        assert_eq!(content.scrollbar_track_color, Some(track), "{file}");
                        if width != ScrollbarWidth::None {
                            let bottom = pixels(&case, "row_bottom");
                            assert_eq!(bottom.last(), Some(&hex(track)), "{file}: track");
                            let thumb_drawn = ["column_3", "column_6", "column_9"]
                                .iter()
                                .flat_map(|key| pixels(&case, key))
                                .any(|p| p == hex(thumb));
                            assert!(thumb_drawn, "{file}: the thumb is drawn in red");
                        }
                    }
                }
                if width == ScrollbarWidth::None {
                    for key in ["row_top", "row_bottom"] {
                        assert!(
                            pixels(&case, key).iter().all(|p| p == "ffffff"),
                            "{file}: no scrollbar is drawn for none"
                        );
                    }
                }
            }
        }
    }

    /// `scrollbar-width` is not inherited (CSS Scrollbars 1 §3): the
    /// anonymous box alone would keep `auto`; this module gives it `thin`
    /// and `none`.
    #[test]
    fn takes_the_non_inherited_scrollbar_width() {
        for width in [
            ScrollbarWidth::Auto,
            ScrollbarWidth::Thin,
            ScrollbarWidth::None,
        ] {
            let fieldset = ComputedStyle::initial().derive(|s| s.scrollbar_width = width);
            assert_eq!(
                ComputedStyle::for_anonymous_box(&fieldset).scrollbar_width,
                ScrollbarWidth::INITIAL
            );
            assert_eq!(content_of(&fieldset).scrollbar_width, width);
        }
    }

    /// Colours come from the fieldset even when the style being filled
    /// holds other ones, and `auto` (`None`) replaces earlier colours.
    #[test]
    fn takes_the_colours_over_what_the_content_held() {
        let stale = ComputedStyle::initial().derive(|s| {
            s.scrollbar_thumb_color = Some(Color::GREEN);
            s.scrollbar_track_color = Some(Color::WHITE);
        });
        let coloured = ComputedStyle::initial().derive(|s| {
            s.scrollbar_thumb_color = Some(Color::RED);
            s.scrollbar_track_color = Some(Color::BLUE);
        });
        let taken = stale.derive(|c| take_scrollbar_style(c, &coloured));
        assert_eq!(taken.scrollbar_thumb_color, Some(Color::RED));
        assert_eq!(taken.scrollbar_track_color, Some(Color::BLUE));

        let auto = ComputedStyle::initial();
        let taken = stale.derive(|c| take_scrollbar_style(c, &auto));
        assert_eq!(taken.scrollbar_thumb_color, None);
        assert_eq!(taken.scrollbar_track_color, None);
    }

    /// Only the scrollbar properties change; the fieldset's other
    /// non-inherited values stay with the fieldset.
    #[test]
    fn changes_only_the_scrollbar_properties() {
        let fieldset = ComputedStyle::initial().derive(|s| {
            s.overflow_x = Overflow::Scroll;
            s.overflow_y = Overflow::Hidden;
            s.scrollbar_width = ScrollbarWidth::Thin;
            s.scrollbar_thumb_color = Some(Color::RED);
            s.scrollbar_track_color = Some(Color::BLUE);
        });
        let start = ComputedStyle::initial();
        let taken = start.derive(|c| take_scrollbar_style(c, &fieldset));
        let expected = start.derive(|c| {
            c.scrollbar_width = ScrollbarWidth::Thin;
            c.scrollbar_thumb_color = Some(Color::RED);
            c.scrollbar_track_color = Some(Color::BLUE);
        });
        assert_eq!(taken, expected);
        assert_eq!(taken.overflow_x, Overflow::Visible);
        assert_eq!(taken.overflow_y, Overflow::Visible);
    }

    /// The caller, `content_style`, ends with the fieldset's scrollbar
    /// style on the box it builds.
    #[test]
    fn the_fieldset_content_style_carries_the_scrollbar_style() {
        let fieldset = ComputedStyle::initial().derive(|s| {
            s.overflow_y = Overflow::Auto;
            s.scrollbar_width = ScrollbarWidth::None;
            s.scrollbar_thumb_color = Some(Color::RED);
            s.scrollbar_track_color = Some(Color::BLUE);
        });
        let content = super::super::content_style(&fieldset);
        assert_eq!(content.scrollbar_width, ScrollbarWidth::None);
        assert_eq!(content.scrollbar_thumb_color, Some(Color::RED));
        assert_eq!(content.scrollbar_track_color, Some(Color::BLUE));
        assert_eq!(content.overflow_y, Overflow::Auto);
    }
}
