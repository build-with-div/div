//! The overflow clip that replaced elements start with.
//!
//! CSS Overflow 4, section 3.1, lets `overflow` apply to replaced elements,
//! resolves every value other than `visible` on them to a used `clip`, and
//! asks the host language's default style sheet to give them `clip` with an
//! `overflow-clip-margin` of `content-box`, so that by default they paint
//! nothing outside their content box. Section 3.2 of the same draft makes
//! `content-box` the reference box a replaced element's clip margin is
//! measured from when no box is named.
//!
//! The pinned Chrome 147 gives an `img`, `canvas`, `video`, `iframe`, `embed`
//! and `object` those values before any author style applies: `overflow-x`
//! and `overflow-y` compute to `clip` and `overflow-clip-margin` to a bare
//! `content-box`, under every recorded `display` value
//! (`tests/fidelity/fixtures/replaced-and-textarea-computed-v1`, Linux and
//! Windows; the `img`, `canvas`, `video` and `iframe` of case `misc` of
//! `tests/fidelity/fixtures/ua-defaults-v1` agree). Content that overflows
//! the box is painted only inside it, except in one recorded case: an
//! `object` showing its fallback content as an inline box (`display: inline`,
//! or no `display` authored) paints its overflowing child unclipped, and
//! clips it only as `block`, `inline-block` or `flex`.
//!
//! Known gap: in the same recording an `iframe`, an `embed` and an `object`
//! (with `data`, and with fallback content only) keep `clip`, `clip` and
//! `content-box` whatever `overflow` or `overflow-clip-margin` an author
//! sets, in every case on both platforms, while an `img`, a `canvas` and a
//! `video` take the author's values. A starting value cannot give the first
//! behaviour, because the cascade replaces it; that belongs after the
//! cascade and is not done here.

use div_style::ComputedStyle;
use div_style::{Overflow, OverflowClipBox};

use super::ElementTag;

/// Give a new element of `tag` the clip it starts with.
///
/// For an `img`, `canvas`, `video`, `iframe`, `embed` or `object` element,
/// `style` gets `overflow: clip` on both physical axes and an
/// `overflow-clip-margin` of `content-box` with a zero offset. Every other
/// tag, and every other field, keeps the value it had. Neither axis depends
/// on the writing mode: both physical axes get the same value.
///
/// Which tags start clipped comes from `replaced-and-textarea-computed-v1`:
///
/// - `img`, `canvas`, `video`, `iframe` and `embed` are recorded with the
///   clip. HTML, sections 15.4.1 and 15.4.2, lists them as replaced
///   elements, and CSS Overflow 4, section 3.1, recommends the clip for
///   those. The recorded `img` and `canvas` start clipped whatever they show.
/// - `object` is recorded with the clip both with an image to show and with
///   only fallback content. HTML, section 15.4.1, makes an `object` replaced
///   only in the first case; the recording decides, and the clip is there
///   from the start. An `object` showing fallback content as an inline box
///   still paints its overflowing child unclipped; it clips only as a
///   `block`, `inline-block` or `flex` box.
/// - `audio`, with and without controls, and `select`, `button`, `meter`,
///   `progress`, `textarea`, `div` and `span` are recorded without it, and
///   start unclipped here.
/// - The recorded starting values of `input` (by its type), `textarea` and
///   an outer `svg` element come from other rules: HTML, section 15.3.10,
///   for `input`; the native text area adjustment; the SVG element set-up,
///   since every SVG element shares one element kind. None of them is
///   applied here.
pub(super) fn apply_initial_clip(tag: ElementTag, style: &mut ComputedStyle) {
    if !starts_clipped(tag) {
        return;
    }
    style.update_derived(|fields| {
        fields.overflow_x = Overflow::Clip;
        fields.overflow_y = Overflow::Clip;
        // A bare `content-box` keyword: the edge itself, with no offset
        // (CSS Overflow 3 and 4, section 3.2).
        fields.overflow_clip_margin = 0.0;
        fields.overflow_clip_box = OverflowClipBox::ContentBox;
    });
}

/// Whether a new element of `tag` starts with the replaced-element clip.
fn starts_clipped(tag: ElementTag) -> bool {
    matches!(
        tag,
        ElementTag::Image
            | ElementTag::Canvas
            | ElementTag::Video
            | ElementTag::IFrame
            | ElementTag::Embed
            | ElementTag::Object
    )
}

#[cfg(test)]
mod tests {
    use super::super::Document;
    use super::*;
    use std::path::Path;

    /// Every element kind, so that a tag name from a recording can be matched
    /// through [`ElementTag::default_local_name`].
    const ALL_TAGS: &[ElementTag] = &[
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

    fn started(tag: ElementTag) -> ComputedStyle {
        let mut style = ComputedStyle::initial();
        apply_initial_clip(tag, &mut style);
        style
    }

    fn tag_named(name: &str) -> Option<ElementTag> {
        ALL_TAGS
            .iter()
            .copied()
            .find(|tag| tag.default_local_name() == Some(name))
    }

    /// A JSON value, read by the small parser below (this crate has no JSON
    /// dependency). The tests read strings, lists and objects only, so
    /// numbers, booleans and `null` are kept without their values.
    #[derive(Debug)]
    enum Json {
        Scalar,
        Text(String),
        List(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        fn get(&self, key: &str) -> Option<&Json> {
            match self {
                Json::Object(entries) => entries
                    .iter()
                    .find(|(name, _)| name == key)
                    .map(|(_, value)| value),
                _ => None,
            }
        }

        fn text(&self) -> Option<&str> {
            match self {
                Json::Text(text) => Some(text),
                _ => None,
            }
        }
    }

    struct Parser<'a> {
        text: &'a str,
        at: usize,
    }

    impl<'a> Parser<'a> {
        fn parse(text: &str) -> Json {
            let mut parser = Parser { text, at: 0 };
            let value = parser.value();
            parser.space();
            assert_eq!(parser.at, text.len(), "trailing text after the JSON value");
            value
        }

        fn rest(&self) -> &'a str {
            &self.text[self.at..]
        }

        fn space(&mut self) {
            let rest = self.rest();
            self.at += rest.len() - rest.trim_start_matches([' ', '\t', '\n', '\r']).len();
        }

        fn eat(&mut self, token: &str) -> bool {
            self.space();
            let found = self.rest().starts_with(token);
            if found {
                self.at += token.len();
            }
            found
        }

        fn value(&mut self) -> Json {
            self.space();
            if self.eat("{") {
                let mut entries = Vec::new();
                if !self.eat("}") {
                    loop {
                        self.space();
                        let key = self.string();
                        assert!(self.eat(":"), "expected ':' at {}", self.at);
                        entries.push((key, self.value()));
                        if self.eat("}") {
                            break;
                        }
                        assert!(self.eat(","), "expected ',' at {}", self.at);
                    }
                }
                Json::Object(entries)
            } else if self.eat("[") {
                let mut items = Vec::new();
                if !self.eat("]") {
                    loop {
                        items.push(self.value());
                        if self.eat("]") {
                            break;
                        }
                        assert!(self.eat(","), "expected ',' at {}", self.at);
                    }
                }
                Json::List(items)
            } else if self.rest().starts_with('"') {
                Json::Text(self.string())
            } else if self.eat("null") || self.eat("true") || self.eat("false") {
                Json::Scalar
            } else {
                let length = self
                    .rest()
                    .find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E'))
                    .unwrap_or(self.rest().len());
                self.rest()[..length]
                    .parse::<f64>()
                    .unwrap_or_else(|_| panic!("expected a JSON value at {}", self.at));
                self.at += length;
                Json::Scalar
            }
        }

        fn string(&mut self) -> String {
            assert!(
                self.rest().starts_with('"'),
                "expected a string at {}",
                self.at
            );
            self.at += 1;
            let mut out = String::new();
            loop {
                let c = self.rest().chars().next().expect("an unterminated string");
                self.at += c.len_utf8();
                match c {
                    '"' => return out,
                    '\\' => {
                        let escape = self.rest().chars().next().expect("an escape");
                        self.at += escape.len_utf8();
                        match escape {
                            'n' => out.push('\n'),
                            't' => out.push('\t'),
                            'r' => out.push('\r'),
                            'b' => out.push('\u{8}'),
                            'f' => out.push('\u{c}'),
                            'u' => {
                                let mut unit = self.hex4();
                                if (0xD800..0xDC00).contains(&unit) {
                                    // Only a following low surrogate is
                                    // consumed; otherwise the high one alone
                                    // becomes U+FFFD below.
                                    let low = self
                                        .rest()
                                        .strip_prefix("\\u")
                                        .and_then(|rest| rest.get(..4))
                                        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
                                        .filter(|low| (0xDC00..0xE000).contains(low));
                                    if let Some(low) = low {
                                        self.at += 6;
                                        unit = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                                    }
                                }
                                out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                            }
                            other => out.push(other),
                        }
                    }
                    other => out.push(other),
                }
            }
        }

        fn hex4(&mut self) -> u32 {
            let digits = self.rest().get(..4).expect("four hex digits");
            self.at += 4;
            u32::from_str_radix(digits, 16).expect("four hex digits")
        }
    }

    fn oracle(relative: &str) -> Json {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fidelity/fixtures")
            .join(relative);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Parser::parse(&text)
    }

    /// Each element of a recorded tree as its tag name and id, in tree order.
    fn elements<'a>(tree: &'a Json, out: &mut Vec<(&'a str, &'a str)>) {
        let Json::List(items) = tree else { return };
        for item in items {
            let Json::List(parts) = item else { continue };
            let [Json::Text(tag), attributes, children] = parts.as_slice() else {
                panic!("an element is [tag, attributes, children]");
            };
            if let Some(id) = attributes.get("id").and_then(Json::text) {
                out.push((tag.as_str(), id));
            }
            elements(children, out);
        }
    }

    fn overflow_named(value: &str) -> Overflow {
        match value {
            "visible" => Overflow::Visible,
            "hidden" => Overflow::Hidden,
            "scroll" => Overflow::Scroll,
            "auto" => Overflow::Auto,
            "clip" => Overflow::Clip,
            other => panic!("unexpected overflow value {other}"),
        }
    }

    /// `overflow-clip-margin` as Chrome serializes it: an optional box
    /// keyword and an optional length in pixels.
    fn clip_margin_named(value: &str) -> (OverflowClipBox, f32) {
        let mut reference = OverflowClipBox::PaddingBox;
        let mut offset = 0.0;
        for part in value.split_whitespace() {
            match part {
                "content-box" => reference = OverflowClipBox::ContentBox,
                "padding-box" => reference = OverflowClipBox::PaddingBox,
                "border-box" => reference = OverflowClipBox::BorderBox,
                length => {
                    offset = length
                        .strip_suffix("px")
                        .and_then(|number| number.parse().ok())
                        .unwrap_or_else(|| panic!("unexpected clip margin {length}"));
                }
            }
        }
        (reference, offset)
    }

    /// The element kind of each element of `replaced-and-textarea-computed-v1`
    /// whose starting clip is this module's, by its key in the recording.
    /// The keys left out (`input`, `input-image`, `input-range`, `svg`,
    /// `math`, `textarea`) take their recorded values from other rules.
    const RECORDED: &[(&str, ElementTag)] = &[
        ("img", ElementTag::Image),
        ("canvas", ElementTag::Canvas),
        ("video", ElementTag::Video),
        ("audio", ElementTag::Audio),
        ("audio-controls", ElementTag::Audio),
        ("iframe", ElementTag::IFrame),
        ("embed", ElementTag::Embed),
        ("object-data", ElementTag::Object),
        ("object-empty", ElementTag::Object),
        ("select", ElementTag::Select),
        ("button", ElementTag::Button),
        ("meter", ElementTag::Meter),
        ("progress", ElementTag::Progress),
        ("div", ElementTag::Div),
        ("span", ElementTag::Span),
    ];

    /// The keys of `replaced-and-textarea-computed-v1` whose computed values
    /// take an author's `overflow` and `overflow-clip-margin` over the
    /// starting ones.
    const FOLLOW_THE_AUTHOR: &[&str] = &["img", "canvas", "video"];

    /// The keys whose computed values stay `clip clip content-box` whatever
    /// the author sets: the known gap of this module's documentation.
    const KEEP_THE_START: &[&str] = &["iframe", "embed", "object-data", "object-empty"];

    /// The pair CSS Overflow 3, section 3.1, computes: beside a scrollable
    /// value, `visible` is `auto` and `clip` is `hidden`.
    fn paired(x: Overflow, y: Overflow) -> (Overflow, Overflow) {
        let scrollable =
            |value| matches!(value, Overflow::Hidden | Overflow::Scroll | Overflow::Auto);
        if scrollable(x) == scrollable(y) {
            return (x, y);
        }
        let raise = |value| match value {
            Overflow::Visible => Overflow::Auto,
            Overflow::Clip => Overflow::Hidden,
            other => other,
        };
        (raise(x), raise(y))
    }

    /// Every element of `replaced-and-textarea-computed-v1` that this module
    /// owns starts with the `overflow-x`, `overflow-y` and
    /// `overflow-clip-margin` Chrome computes for it where the author sets
    /// neither `overflow` nor `overflow-clip-margin`, under every recorded
    /// `display`, on both platforms. Where the author sets them, an `img`,
    /// `canvas` and `video` compute the author's values (the overflow pair as
    /// CSS Overflow 3, section 3.1, computes it). The authored cases of
    /// `iframe`, `embed` and `object` keep the starting values in the
    /// recording, which a starting value cannot reproduce (the known gap);
    /// they are counted and left out of the comparison with the author.
    ///
    /// The recording is compact: `settings[i]` is the authored
    /// `[overflow, display, overflow-clip-margin]` of case `i` (null where
    /// not authored), and `rows[element][i]` lists that case's values in the
    /// order of `fields`.
    #[test]
    fn starting_clip_matches_the_replaced_element_recording() {
        for platform in ["linux", "windows"] {
            let oracle = oracle(&format!(
                "replaced-and-textarea-computed-v1/chromium-{platform}.json"
            ));
            let Some(Json::List(settings)) = oracle.get("settings") else {
                panic!("{platform}: no settings");
            };
            let Some(Json::List(fields)) = oracle.get("fields") else {
                panic!("{platform}: no fields");
            };
            let field = |name: &str| {
                fields
                    .iter()
                    .position(|field| field.text() == Some(name))
                    .unwrap_or_else(|| panic!("{platform}: no field {name}"))
            };
            let (x_at, y_at, margin_at) = (
                field("overflow_x"),
                field("overflow_y"),
                field("overflow_clip_margin"),
            );
            let rows = oracle.get("rows").expect("rows");
            let mut clipped = Vec::new();
            let mut left_out = 0;
            for &(key, tag) in RECORDED {
                let Some(Json::List(cases)) = rows.get(key) else {
                    panic!("{platform}: no cases for {key}");
                };
                assert_eq!(cases.len(), settings.len(), "{platform} {key}");
                let style = started(tag);
                let start = (
                    style.overflow_x,
                    style.overflow_y,
                    (style.overflow_clip_box, style.overflow_clip_margin),
                );
                let mut checked = 0;
                let mut followed = 0;
                for (setting, case) in settings.iter().zip(cases) {
                    let (Json::List(setting), Json::List(values)) = (setting, case) else {
                        panic!("{platform} {key}: a setting and a case are lists");
                    };
                    let [overflow, display, margin] = setting.as_slice() else {
                        panic!("{platform} {key}: a setting has three values");
                    };
                    let value = |at: usize| {
                        values
                            .get(at)
                            .and_then(Json::text)
                            .expect("a computed value")
                    };
                    let recorded = (
                        overflow_named(value(x_at)),
                        overflow_named(value(y_at)),
                        clip_margin_named(value(margin_at)),
                    );
                    let label = format!("{platform} {key} {overflow:?} {display:?} {margin:?}");
                    if matches!((overflow, margin), (Json::Scalar, Json::Scalar)) {
                        assert_eq!(recorded, start, "{label}");
                        checked += 1;
                    } else if FOLLOW_THE_AUTHOR.contains(&key) {
                        let (x, y) = match overflow {
                            Json::Scalar => (start.0, start.1),
                            Json::Text(both) => (overflow_named(both), overflow_named(both)),
                            Json::List(pair) => match pair.as_slice() {
                                [Json::Text(x), Json::Text(y)] => {
                                    (overflow_named(x), overflow_named(y))
                                }
                                _ => panic!("{label}: an overflow pair"),
                            },
                            Json::Object(_) => panic!("{label}: an overflow value"),
                        };
                        let (x, y) = paired(x, y);
                        let authored_margin = match margin {
                            Json::Text(margin) => clip_margin_named(margin),
                            _ => start.2,
                        };
                        assert_eq!(recorded, (x, y, authored_margin), "{label}");
                        followed += 1;
                    } else if KEEP_THE_START.contains(&key) {
                        assert_eq!(recorded, start, "{label}");
                        left_out += 1;
                    }
                }
                // Not authored, and six authored `display` values.
                assert_eq!(checked, 7, "{platform} {key}");
                if FOLLOW_THE_AUTHOR.contains(&key) {
                    assert_eq!(followed, settings.len() - 7, "{platform} {key}");
                }
                if style.overflow_x == Overflow::Clip {
                    clipped.push(key);
                }
            }
            println!(
                "{platform}: {left_out} authored cases of {KEEP_THE_START:?} left out of the \
                 comparison with the author (known gap)"
            );
            assert_eq!(left_out, KEEP_THE_START.len() * (settings.len() - 7));
            assert_eq!(
                clipped,
                [
                    "img",
                    "canvas",
                    "video",
                    "iframe",
                    "embed",
                    "object-data",
                    "object-empty"
                ],
                "{platform}"
            );
        }
    }

    /// The `img`, `canvas`, `video` and `iframe` of case `misc` of
    /// `ua-defaults-v1`, and the other elements there with a kind of their
    /// own, start with the values recorded for them. That recording lists
    /// only values that differ from the page's reference element, so a
    /// missing value is the reference's.
    #[test]
    fn starting_clip_matches_the_ua_defaults_recording() {
        for platform in ["linux", "windows"] {
            let oracle = oracle(&format!("ua-defaults-v1/chromium-{platform}.json"));
            let reference = oracle.get("reference").expect("a reference style");
            let case = oracle
                .get("cases")
                .and_then(|cases| cases.get("misc"))
                .expect("case misc");
            let mut found = Vec::new();
            elements(case.get("tree").expect("a tree"), &mut found);
            let mut clipped = Vec::new();
            for (name, id) in found {
                let Some(tag) = tag_named(name) else { continue };
                let computed = case
                    .get("elements")
                    .and_then(|elements| elements.get(id))
                    .and_then(|element| element.get("computed"))
                    .expect("a recorded element");
                let value = |property: &str| {
                    computed
                        .get(property)
                        .or_else(|| reference.get(property))
                        .and_then(Json::text)
                        .expect("a recorded value")
                };
                let style = started(tag);
                assert_eq!(
                    (style.overflow_x, style.overflow_y),
                    (
                        overflow_named(value("overflow-x")),
                        overflow_named(value("overflow-y"))
                    ),
                    "{platform} {name}"
                );
                assert_eq!(
                    (style.overflow_clip_box, style.overflow_clip_margin),
                    clip_margin_named(value("overflow-clip-margin")),
                    "{platform} {name}"
                );
                if style.overflow_x == Overflow::Clip {
                    clipped.push(name);
                }
            }
            clipped.sort_unstable();
            assert_eq!(clipped, ["canvas", "iframe", "img", "video"], "{platform}");
        }
    }

    /// Only the overflow pair and the clip margin change; every other tag
    /// keeps the initial style whole.
    #[test]
    fn only_the_six_hosts_change_and_only_their_clip_fields() {
        let clipped = [
            ElementTag::Image,
            ElementTag::Canvas,
            ElementTag::Video,
            ElementTag::IFrame,
            ElementTag::Embed,
            ElementTag::Object,
        ];
        let initial = ComputedStyle::initial();
        for &tag in ALL_TAGS {
            let style = started(tag);
            if clipped.contains(&tag) {
                let expected = initial.derive(|fields| {
                    fields.overflow_x = Overflow::Clip;
                    fields.overflow_y = Overflow::Clip;
                    fields.overflow_clip_box = OverflowClipBox::ContentBox;
                });
                assert_eq!(style, expected, "{tag:?}");
                assert_ne!(style, initial, "{tag:?}");
            } else {
                assert_eq!(style, initial, "{tag:?}");
            }
        }
    }

    /// The clip margin is set whole: a style whose margin was changed before
    /// the call still ends with a bare `content-box`.
    #[test]
    fn the_clip_margin_is_a_bare_content_box() {
        let mut style = ComputedStyle::initial().derive(|fields| {
            fields.overflow_clip_margin = 4.0;
            fields.overflow_clip_box = OverflowClipBox::BorderBox;
        });
        apply_initial_clip(ElementTag::Video, &mut style);
        assert_eq!(style.overflow_clip_margin, 0.0);
        assert_eq!(style.overflow_clip_box, OverflowClipBox::ContentBox);
    }

    /// A node the document creates starts with the clip of its tag, also
    /// when it reuses the slot of a node of another kind.
    #[test]
    fn created_nodes_start_with_their_clip() {
        let mut doc = Document::new();
        let image = doc.create_node(ElementTag::Image);
        assert_eq!(doc.node(image).style.overflow_x, Overflow::Clip);
        assert_eq!(
            doc.node(image).style.overflow_clip_box,
            OverflowClipBox::ContentBox
        );
        let plain = doc.create_node(ElementTag::Div);
        assert_eq!(doc.node(plain).style.overflow_x, Overflow::Visible);
        assert_eq!(
            doc.node(plain).style.overflow_clip_box,
            OverflowClipBox::PaddingBox
        );
    }

    /// A high surrogate escape is joined only with a following low one; a
    /// lone high surrogate becomes U+FFFD and the escape after it is read on
    /// its own.
    #[test]
    fn the_test_reader_replaces_a_lone_high_surrogate() {
        let text = |json: &str| match Parser::parse(json) {
            Json::Text(text) => text,
            other => panic!("{json}: {other:?}"),
        };
        assert_eq!(text(r#""\ud83d\u0041""#), "\u{fffd}A");
        assert_eq!(text(r#""\ud83d\ude00""#), "\u{1f600}");
        assert_eq!(text(r#""\ud83dx""#), "\u{fffd}x");
        assert_eq!(text(r#""\ude00""#), "\u{fffd}");
    }
}
