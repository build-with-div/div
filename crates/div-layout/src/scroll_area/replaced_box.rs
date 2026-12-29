//! Whether an element is a replaced element in layout's terms.
//!
//! HTML ("Rendering", section 15.4 Replaced elements) names the elements
//! that can be replaced elements: `audio`, `canvas`, `embed`, `iframe`,
//! `img`, `input`, `object` and `video`. Some of them are replaced whatever
//! they show. An `img` is replaced unless it shows fallback content. The
//! others are replaced only while they show replaced content, which the
//! document records for the element; without such a record they are
//! ordinary boxes that hold their children or fallback content.
//!
//! The answer classes the box for scrolling, clipping, hit testing,
//! painting and atomic inline placement. It does not choose the layout
//! algorithm: Div's block layout sizes a box from its replaced-content
//! record, so a `video`, `audio`, `iframe` or `embed` without a record is
//! classed here as replaced, yet still lays out its children as an
//! ordinary box would.

use div_dom::{ElementTag, ReplacedContent};

/// Whether the element with this `tag` is a replaced element, given the
/// replaced-content record the document holds for it (`replaced`) and
/// whether it is an `img` that shows no fallback content (`image_box`, the
/// node's `is_image_box()`).
pub(super) fn has_replaced_box(
    tag: ElementTag,
    replaced: Option<&ReplacedContent>,
    image_box: bool,
) -> bool {
    replaced.is_some()
        || is_image_without_fallback(tag, image_box)
        || is_replaced_without_content(tag)
}

/// An `img` is a replaced element unless it shows fallback content (HTML,
/// section 15.4.2 Images, and "The img element" for what it represents).
///
/// - One that represents an image is replaced, and so is one whose image is
///   still expected, or that represents nothing for good, with natural
///   dimensions of 0.
/// - One that represents text for good is a non-replaced phrasing element
///   holding that text. `div-engine` then generates the alternative text or
///   the broken-image icon inside the element and marks it as showing
///   fallback content (`image_fallback.rs`), so `image_box` is false. That
///   includes a broken image without an `alt` attribute, which the pinned
///   Chrome lays out as a non-replaced box (`img-replaced-v1`).
///
/// `div-engine` usually keeps a record for an `img` that shows no fallback:
/// the decoded picture, a transparent canvas while the image loads, or an
/// outline for an image with neither a source nor alternative text
/// (`image.rs`, `image_fallback.rs`). An `img` can also have neither a
/// record nor fallback content, for example one created without a source
/// state or one whose picture was taken away; it is still an image box,
/// and the rest of layout sizes it as a missing image.
fn is_image_without_fallback(tag: ElementTag, image_box: bool) -> bool {
    tag == ElementTag::Image && image_box
}

/// The elements that are replaced elements before they have content to
/// show, so before the document holds a record for them:
///
/// - `canvas`: a canvas that represents embedded content is a replaced
///   element, showing its bitmap or else transparent black (HTML, section
///   15.4.1 Embedded content). Div runs scripts, so its canvases represent
///   embedded content and never render their fallback content.
/// - `video`, `iframe` and `embed` "are expected to be treated as replaced
///   elements" (HTML, section 15.4.1).
/// - `audio`: replaced while it exposes a user interface; otherwise its
///   `display` computes to `none` and it has no box (HTML, section 15.4.1).
///
/// Every other element is replaced only through its record:
///
/// - `object` is replaced while it represents an image, a plugin or its
///   content navigable, and otherwise shows its fallback content.
/// - `input`, `svg` and any other element take a record when they show
///   replaced content (an image button, an outer `svg` painted from its
///   subtree, a captured native frame), and are ordinary boxes without one.
fn is_replaced_without_content(tag: ElementTag) -> bool {
    matches!(
        tag,
        ElementTag::Canvas
            | ElementTag::Video
            | ElementTag::Audio
            | ElementTag::IFrame
            | ElementTag::Embed
    )
}

#[cfg(test)]
mod tests {
    use super::has_replaced_box;
    use div_dom::{CanvasSlotId, ElementTag, ReplacedContent, ReplacedResourceKind};
    use div_style::ImageResourceId;

    fn record(resource: ReplacedResourceKind) -> ReplacedContent {
        ReplacedContent {
            resource,
            intrinsic_width: None,
            intrinsic_height: None,
            intrinsic_ratio: None,
        }
    }

    fn every_resource() -> [ReplacedResourceKind; 9] {
        let image = ImageResourceId::new(0);
        [
            ReplacedResourceKind::Image(image),
            ReplacedResourceKind::StaticSvg(image),
            ReplacedResourceKind::TransparentCanvas,
            ReplacedResourceKind::MediaPoster(image),
            ReplacedResourceKind::PackagedDocument(image),
            ReplacedResourceKind::Canvas(CanvasSlotId::new(0)),
            ReplacedResourceKind::InlineSvg,
            ReplacedResourceKind::MissingImage,
            ReplacedResourceKind::BrokenImageIcon,
        ]
    }

    const TAGS: &[ElementTag] = &[
        ElementTag::Div,
        ElementTag::Span,
        ElementTag::Text,
        ElementTag::Break,
        ElementTag::WordBreak,
        ElementTag::Ruby,
        ElementTag::RubyText,
        ElementTag::Table,
        ElementTag::TableCaption,
        ElementTag::TableColumnGroup,
        ElementTag::TableColumn,
        ElementTag::TableHead,
        ElementTag::TableBody,
        ElementTag::TableFoot,
        ElementTag::TableRow,
        ElementTag::TableCell,
        ElementTag::TableHeaderCell,
        ElementTag::Image,
        ElementTag::Canvas,
        ElementTag::Svg,
        ElementTag::IFrame,
        ElementTag::Object,
        ElementTag::Audio,
        ElementTag::Video,
        ElementTag::Input,
        ElementTag::Button,
        ElementTag::Meter,
        ElementTag::Progress,
        ElementTag::Fieldset,
        ElementTag::Legend,
        ElementTag::Details,
        ElementTag::Summary,
        ElementTag::TextArea,
        ElementTag::Select,
        ElementTag::Option,
        ElementTag::OptGroup,
        ElementTag::Form,
        ElementTag::Embed,
        ElementTag::Html,
        ElementTag::Body,
        ElementTag::Style,
        ElementTag::Viewport,
    ];

    /// A record of replaced content makes any element a replaced box: the
    /// document holds one only while the element shows such content. An
    /// `img` with a record shows no fallback content.
    #[test]
    fn an_element_with_replaced_content_is_a_replaced_box() {
        for &tag in TAGS {
            let image_box = tag == ElementTag::Image;
            for resource in every_resource() {
                assert!(
                    has_replaced_box(tag, Some(&record(resource)), image_box),
                    "{tag:?} {resource:?}"
                );
            }
        }
    }

    /// HTML, section 15.4.1: canvas, media elements, `iframe` and `embed`
    /// are replaced elements before they have anything to show; every other
    /// element without a record, and not an `img` without fallback content,
    /// is an ordinary box.
    #[test]
    fn without_a_record_only_embedded_content_elements_are_replaced() {
        for &tag in TAGS {
            let expected = matches!(
                tag,
                ElementTag::Canvas
                    | ElementTag::Video
                    | ElementTag::Audio
                    | ElementTag::IFrame
                    | ElementTag::Embed
            );
            assert_eq!(has_replaced_box(tag, None, false), expected, "{tag:?}");
        }
    }

    /// HTML, section 15.4.2: an `img` that does not show its fallback is a
    /// replaced element even before `div-engine` gives it a record, as
    /// after `create_element` or after its picture is taken away.
    #[test]
    fn an_image_without_a_record_or_fallback_content_is_replaced() {
        assert!(has_replaced_box(ElementTag::Image, None, true));
        assert!(!has_replaced_box(ElementTag::Image, None, false));
    }

    /// `image_box` describes an `img` only; it makes no other element
    /// replaced.
    #[test]
    fn the_image_box_flag_applies_to_images_only() {
        for &tag in TAGS {
            assert_eq!(
                has_replaced_box(tag, None, true),
                has_replaced_box(tag, None, false) || tag == ElementTag::Image,
                "{tag:?}"
            );
        }
    }

    /// HTML, section 15.4.2: an `img` that represents text is the box of
    /// that text (no record, showing fallback content), and the icon beside
    /// the text (an `img` generated with the broken-image icon) is a
    /// replaced box of its own.
    #[test]
    fn an_image_showing_its_alternative_text_is_not_replaced_but_its_icon_is() {
        assert!(!has_replaced_box(ElementTag::Image, None, false));
        for resource in [
            ReplacedResourceKind::BrokenImageIcon,
            ReplacedResourceKind::MissingImage,
            ReplacedResourceKind::TransparentCanvas,
        ] {
            assert!(
                has_replaced_box(ElementTag::Image, Some(&record(resource)), true),
                "{resource:?}"
            );
        }
    }

    fn fixture(relative: &str) -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
        let json = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()));
        serde_json::from_str(&json).expect("the fixture is JSON")
    }

    /// The record `div-engine` holds for an `img` in a state of the oracles,
    /// and whether the element shows no fallback content (`image_box`),
    /// following `image.rs` and `image_fallback.rs`: the picture once it
    /// loaded; a transparent canvas while it loads; an outline without a
    /// source and without alternative text; and no record, with fallback
    /// content, when the element shows alternative text or the
    /// broken-image icon as generated content (a broken image, an empty
    /// source, or no source with alternative text).
    fn engine_state(state: &str, has_alt_text: bool) -> (Option<ReplacedContent>, bool) {
        let resource = match state {
            "loaded" => ReplacedResourceKind::Image(ImageResourceId::new(0)),
            "loading" => ReplacedResourceKind::TransparentCanvas,
            "absent" if !has_alt_text => ReplacedResourceKind::MissingImage,
            "absent" | "broken" | "empty" => return (None, false),
            other => panic!("unknown image state {other}"),
        };
        (Some(record(resource)), true)
    }

    /// `tests/fidelity/fixtures/img-replaced-v1`, made by
    /// `tools/qualification/capture_img_replaced_oracle.py` in Chrome 147.
    ///
    /// Generated content renders only in a non-replaced box. A case shows
    /// it when `::before` or `::after` text, or an inline-block `::before`,
    /// changes the image's box; then the image must not be a replaced box.
    /// A case whose box keeps its size is a replaced box, except where a
    /// width and a height attribute fix the box's size, so that generated
    /// content inside it cannot change it: those cases decide nothing and
    /// are skipped.
    ///
    /// Mapping to the inputs: the tag is `img`; the record and `image_box`
    /// follow [`engine_state`] with the case's state (`load` is "loaded", a
    /// missing `src` is "absent", bytes that are not an image are
    /// "broken", and an empty `src` is "empty") and whether `alt` holds
    /// text.
    #[test]
    fn chrome_generated_content_shows_which_images_are_replaced() {
        let oracle = fixture("../../tests/fidelity/fixtures/img-replaced-v1/chromium-linux.json");
        let cases = oracle["results"].as_array().expect("results");
        assert_eq!(cases.len(), 72);
        let mut decided = 0;
        for case in cases {
            let source = case["source"].as_str().expect("source");
            let alt = case["alt"].as_str().expect("alt");
            let size = case["size"].as_str().expect("size");
            let style = case["style"].as_str().expect("style");
            let label = format!("{style} {source} {alt} {size}");
            let state = match (source, case["event"].as_str()) {
                ("none", None) => "absent",
                ("valid", Some("load")) => "loaded",
                ("broken", Some("error")) => "broken",
                ("empty", Some("error")) => "empty",
                other => panic!("{label}: unexpected source and event {other:?}"),
            };
            let rect = &case["rect"];
            let generated_content = ["before_xx", "after_xx", "before_block"]
                .iter()
                .any(|probe| &case[*probe] != rect);
            if !generated_content && size == "attrs" {
                continue;
            }
            decided += 1;
            let (record, image_box) = engine_state(state, alt == "text");
            assert_eq!(
                has_replaced_box(ElementTag::Image, record.as_ref(), image_box),
                !generated_content,
                "{label}"
            );
        }
        assert_eq!(decided, 51);
    }

    /// `tests/fidelity/fixtures/image-element-v1/layout-linux.json`, made by
    /// `tools/qualification/capture_image_element_oracle.py` in Chrome 147.
    ///
    /// Each pair below is the same image without and with alternative
    /// text. The text can change the box only if the element lays it out,
    /// that is, only if the element is not a replaced box. So where the two
    /// boxes differ, the image with text must not be replaced; and while
    /// the image loads or once it has loaded, the text never shows and
    /// the element is a replaced box.
    ///
    /// Mapping to the inputs: the tag is `img`; the record and `image_box`
    /// follow [`engine_state`] for the state ("loaded", "loading", "broken",
    /// "empty" for an empty source, "absent" for none), with alternative
    /// text.
    #[test]
    fn chrome_alternative_text_shows_only_in_images_that_are_not_replaced() {
        let oracle = fixture("../../tests/fidelity/fixtures/image-element-v1/layout-linux.json");
        let pairs = [
            ("plain", "alt"),
            ("width_attribute", "width_attribute_alt"),
            ("css_width", "css_width_alt"),
            ("block", "block_alt"),
            ("flex", "flex_alt"),
            ("attributes", "attributes_alt"),
            ("css_size", "css_size_alt"),
        ];
        let states = oracle["states"].as_object().expect("states");
        assert_eq!(states.len(), 5);
        let mut decided = 0;
        for (state, boxes) in states {
            for (without, with) in pairs {
                let image = |name: &str| boxes[name]["image"].clone();
                assert!(image(without).is_array(), "{state} {without}");
                let text_shows = image(without) != image(with);
                let (record, image_box) = engine_state(state, true);
                let replaced = has_replaced_box(ElementTag::Image, record.as_ref(), image_box);
                if matches!(state.as_str(), "loaded" | "loading") {
                    assert!(!text_shows, "{state} {with}");
                    assert!(replaced, "{state} {with}");
                    decided += 1;
                } else if text_shows {
                    assert!(!replaced, "{state} {with}");
                    decided += 1;
                }
            }
        }
        assert_eq!(decided, 34);
    }
}
