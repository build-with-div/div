//! Whether the box decorations of a drawn `<canvas>` keep its background
//! colour out of the canvas's own layer.
//!
//! A canvas element shows its bitmap as replaced content (HTML, "The canvas
//! element"). Its background colour can go under the bitmap in the bitmap's
//! own layer only when nothing else is drawn with that background: a
//! decoration that shapes the background or paints around it keeps the
//! background with the box's decorations instead. The decorations are those
//! of CSS Backgrounds 3: background images (§2.3), borders (§3), rounded
//! corners (§4), border images (§5) and box shadows (§6.1).
//!
//! The Chrome 147 recording `tests/fidelity/fixtures/canvas-decoration-layer-v1/`
//! draws one canvas per decoration. Each of these changes the canvas's
//! pixels, at rest or under a sub-pixel translate: a radius, a solid border,
//! a border image, a box shadow, a gradient background and an image
//! background. A 4 px border whose style is `none` or `hidden` changes
//! nothing.

use div_style::ComputedStyle;

/// Whether the canvas has a decoration that keeps its background colour from
/// being drawn into the canvas's own layer, under the bitmap.
///
/// Returns `false` for a box with none of them; the caller then decides from
/// the background colour and the background-clip area.
pub(super) fn decoration_blocks_layer_background(style: &ComputedStyle) -> bool {
    has_rounded_corners(style)
        || has_border_image(style)
        || has_box_shadow(style)
        || has_drawn_border(style)
        || has_background_image(style)
}

/// CSS Backgrounds 3, §4 "Rounded Corners": a radius clips the background
/// to a curve. Every radius that may be positive counts, percentages
/// included, since they resolve against the box.
fn has_rounded_corners(style: &ComputedStyle) -> bool {
    style.has_border_radius()
}

/// CSS Backgrounds 3, §5 "Border Images": a border image replaces the border
/// styles and is drawn over the background.
fn has_border_image(style: &ComputedStyle) -> bool {
    style.border_image.is_some()
}

/// CSS Backgrounds 3, §6.1 "Drop Shadows: the `box-shadow` property": any
/// shadow in the list, outer or inset, is drawn with the background.
fn has_box_shadow(style: &ComputedStyle) -> bool {
    !style.box_shadow.is_empty()
}

/// CSS Backgrounds 3, §3 "Borders": a side is drawn when its computed width
/// is above zero. A style of `none` or `hidden` makes the computed width zero
/// (§3.3 "Line Thickness"), which the effective widths already apply.
fn has_drawn_border(style: &ComputedStyle) -> bool {
    [
        style.effective_border_top(),
        style.effective_border_right(),
        style.effective_border_bottom(),
        style.effective_border_left(),
    ]
    .into_iter()
    .any(|width| width > 0)
}

/// CSS Backgrounds 3, §2.3 "Image Sources: the `background-image`
/// property": any image layer, gradients included. A `none` layer draws
/// nothing and has no layer here; the legacy single linear gradient counts
/// as an image too.
fn has_background_image(style: &ComputedStyle) -> bool {
    !style.background_layers.is_empty() || style.background_linear_gradient.is_some()
}

/// Reading the Chrome recordings in `tests/fidelity/fixtures`, for the unit
/// tests of this file and of `textarea_resize.rs`.
#[cfg(test)]
pub(super) mod oracle_fixture {
    use div_style::ComputedStyle;

    /// The viewport lengths resolve against; the recorded declarations use
    /// no viewport units.
    const VIEWPORT: (f32, f32) = (1024.0, 960.0);

    /// A JSON value (RFC 8259).
    #[derive(Debug, Clone, PartialEq)]
    pub enum Json {
        Null,
        Bool(bool),
        Number(f64),
        String(String),
        Array(Vec<Json>),
        Object(Vec<(String, Json)>),
    }

    impl Json {
        /// The member `key` of an object.
        pub fn get(&self, key: &str) -> Option<&Json> {
            self.as_object()?
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value)
        }

        pub fn as_str(&self) -> Option<&str> {
            match self {
                Self::String(text) => Some(text),
                _ => None,
            }
        }

        pub fn as_f64(&self) -> Option<f64> {
            match self {
                Self::Number(number) => Some(*number),
                _ => None,
            }
        }

        pub fn as_array(&self) -> Option<&[Json]> {
            match self {
                Self::Array(items) => Some(items),
                _ => None,
            }
        }

        pub fn as_object(&self) -> Option<&[(String, Json)]> {
            match self {
                Self::Object(members) => Some(members),
                _ => None,
            }
        }
    }

    /// Parse a whole JSON text.
    pub fn parse_json(text: &str) -> Result<Json, String> {
        let mut parser = Parser { text, at: 0 };
        let value = parser.value()?;
        parser.skip_space();
        if parser.at != text.len() {
            return Err(format!("text after the value at byte {}", parser.at));
        }
        Ok(value)
    }

    struct Parser<'a> {
        text: &'a str,
        at: usize,
    }

    impl Parser<'_> {
        fn peek(&self) -> Option<u8> {
            self.text.as_bytes().get(self.at).copied()
        }

        fn skip_space(&mut self) {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
                self.at += 1;
            }
        }

        fn expect(&mut self, byte: u8) -> Result<(), String> {
            if self.peek() == Some(byte) {
                self.at += 1;
                Ok(())
            } else {
                Err(format!("expected `{}` at byte {}", byte as char, self.at))
            }
        }

        fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
            if self.text[self.at..].starts_with(word) {
                self.at += word.len();
                Ok(value)
            } else {
                Err(format!("unknown literal at byte {}", self.at))
            }
        }

        fn value(&mut self) -> Result<Json, String> {
            self.skip_space();
            match self.peek() {
                Some(b'{') => self.object(),
                Some(b'[') => self.array(),
                Some(b'"') => self.string().map(Json::String),
                Some(b't') => self.literal("true", Json::Bool(true)),
                Some(b'f') => self.literal("false", Json::Bool(false)),
                Some(b'n') => self.literal("null", Json::Null),
                Some(b'-' | b'0'..=b'9') => self.number(),
                _ => Err(format!("no value at byte {}", self.at)),
            }
        }

        fn object(&mut self) -> Result<Json, String> {
            self.expect(b'{')?;
            let mut members = Vec::new();
            self.skip_space();
            if self.peek() == Some(b'}') {
                self.at += 1;
                return Ok(Json::Object(members));
            }
            loop {
                self.skip_space();
                let name = self.string()?;
                self.skip_space();
                self.expect(b':')?;
                members.push((name, self.value()?));
                self.skip_space();
                match self.peek() {
                    Some(b',') => self.at += 1,
                    Some(b'}') => {
                        self.at += 1;
                        return Ok(Json::Object(members));
                    }
                    _ => return Err(format!("expected `,` or `}}` at byte {}", self.at)),
                }
            }
        }

        fn array(&mut self) -> Result<Json, String> {
            self.expect(b'[')?;
            let mut items = Vec::new();
            self.skip_space();
            if self.peek() == Some(b']') {
                self.at += 1;
                return Ok(Json::Array(items));
            }
            loop {
                items.push(self.value()?);
                self.skip_space();
                match self.peek() {
                    Some(b',') => self.at += 1,
                    Some(b']') => {
                        self.at += 1;
                        return Ok(Json::Array(items));
                    }
                    _ => return Err(format!("expected `,` or `]` at byte {}", self.at)),
                }
            }
        }

        fn number(&mut self) -> Result<Json, String> {
            let start = self.at;
            while matches!(
                self.peek(),
                Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
            ) {
                self.at += 1;
            }
            self.text[start..self.at]
                .parse()
                .map(Json::Number)
                .map_err(|_| format!("bad number at byte {start}"))
        }

        fn hex4(&mut self) -> Result<u32, String> {
            let digits = self
                .text
                .get(self.at..self.at + 4)
                .filter(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
                .ok_or_else(|| format!("bad `\\u` escape at byte {}", self.at))?;
            let code = u32::from_str_radix(digits, 16)
                .map_err(|_| format!("bad `\\u` escape at byte {}", self.at))?;
            self.at += 4;
            Ok(code)
        }

        fn string(&mut self) -> Result<String, String> {
            self.expect(b'"')?;
            let mut out = String::new();
            loop {
                let rest = &self.text[self.at..];
                let stop = rest
                    .find(['"', '\\'])
                    .ok_or_else(|| "unterminated string".to_owned())?;
                out.push_str(&rest[..stop]);
                self.at += stop;
                if self.peek() == Some(b'"') {
                    self.at += 1;
                    return Ok(out);
                }
                self.at += 1;
                let escape = self
                    .peek()
                    .ok_or_else(|| "unterminated escape".to_owned())?;
                self.at += 1;
                match escape {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let mut code = self.hex4()?;
                        if (0xD800..0xDC00).contains(&code)
                            && self.text[self.at..].starts_with("\\u")
                        {
                            self.at += 2;
                            let low = self.hex4()?;
                            if !(0xDC00..0xE000).contains(&low) {
                                return Err(format!("unpaired surrogate before byte {}", self.at));
                            }
                            code = 0x10000 + ((code - 0xD800) << 10) + (low - 0xDC00);
                        }
                        out.push(
                            char::from_u32(code)
                                .ok_or_else(|| format!("bad code point before byte {}", self.at))?,
                        );
                    }
                    _ => return Err(format!("bad escape before byte {}", self.at)),
                }
            }
        }
    }

    /// The oracle at `relative` under `tests/fidelity/fixtures`, read at run
    /// time.
    pub fn read_fixture(relative: &str) -> Json {
        let path = format!(
            "{}/../../tests/fidelity/fixtures/{relative}",
            env!("CARGO_MANIFEST_DIR")
        );
        let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path}: {error}"));
        parse_json(&text).unwrap_or_else(|error| panic!("{path}: {error}"))
    }

    /// The computed style of an element whose only declarations are the
    /// `style` attribute `text`, over the initial style. A declaration that
    /// Div drops or cannot apply is an error.
    pub fn style_from_declarations(text: &str) -> Result<ComputedStyle, String> {
        let parsed = div_style::parse_style_attribute(text);
        if !parsed.dropped.is_empty() {
            return Err(format!("`{text}` dropped {:?}", parsed.dropped));
        }
        let mut style = ComputedStyle::initial();
        for declaration in &parsed.declarations {
            div_style::apply_to_computed(
                &mut style,
                declaration.property,
                &declaration.value,
                VIEWPORT,
            )
            .map_err(|error| format!("`{text}`: {error:?}"))?;
        }
        style.compose_authored_boxes();
        style.resolve_current_color_dependencies();
        Ok(style)
    }

    #[test]
    fn json_reads_nesting_escapes_and_numbers() {
        let value = parse_json(
            r#" {"a": [1, -2.5e1, true, false, null], "b\"\u00e9\ud83d\ude00": {"c": "x\ny"}, "d": {}} "#,
        )
        .unwrap();
        assert_eq!(
            value.get("a").unwrap().as_array().unwrap(),
            &[
                Json::Number(1.0),
                Json::Number(-25.0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null
            ]
        );
        let key = "b\"\u{e9}\u{1F600}";
        assert_eq!(
            value
                .get(key)
                .and_then(|b| b.get("c"))
                .and_then(Json::as_str),
            Some("x\ny")
        );
        assert_eq!(value.get("d").and_then(Json::as_object), Some(&[][..]));
        for bad in [
            "",
            "{",
            "[1,]",
            "\"open",
            "{\"a\" 1}",
            "1 2",
            "\"\\x\"",
            "\"\\u12\"",
            "\"\\u+123\"",
        ] {
            assert!(parse_json(bad).is_err(), "{bad:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::decoration_blocks_layer_background;
    use super::oracle_fixture::{read_fixture, style_from_declarations, Json};
    use div_style::{
        BorderStyle, ComputedStyle, CssImage, ImageResourceId, LinearGradient, LinearGradientStop,
    };

    fn blocks(declarations: &str) -> bool {
        let style = style_from_declarations(declarations).unwrap_or_else(|error| panic!("{error}"));
        decoration_blocks_layer_background(&style)
    }

    #[test]
    fn an_undecorated_canvas_keeps_its_background_on_its_layer() {
        assert!(!decoration_blocks_layer_background(
            &ComputedStyle::initial()
        ));
        assert!(!blocks(""));
        // A background colour, an outline and a background-clip are not
        // decorations of the box itself.
        assert!(!blocks("background-color: #08f"));
        assert!(!blocks("outline: 3px solid red; outline-offset: 2px"));
        assert!(!blocks("background-clip: content-box; padding: 4px"));
        assert!(!blocks("background-image: none"));
    }

    /// CSS Backgrounds 3, §4: a radius on any one corner rounds the box.
    #[test]
    fn a_radius_on_any_corner_blocks() {
        for declarations in [
            "border-radius: 8px",
            "border-top-left-radius: 1px",
            "border-top-right-radius: 50%",
            "border-bottom-right-radius: 4px 2px",
            "border-bottom-left-radius: 3px",
        ] {
            assert!(blocks(declarations), "{declarations}");
        }
        assert!(!blocks("border-radius: 0"));
    }

    /// CSS Backgrounds 3, §3 and §3.3: a side is drawn when its width is
    /// above zero and its style is neither `none` nor `hidden`.
    #[test]
    fn only_a_drawn_border_side_blocks() {
        for side in ["top", "right", "bottom", "left"] {
            for style in [
                "solid", "dotted", "dashed", "double", "groove", "ridge", "inset", "outset",
            ] {
                let declarations = format!("border-{side}: 1px {style} #c30");
                assert!(blocks(&declarations), "{declarations}");
            }
            for style in ["none", "hidden"] {
                let declarations = format!("border-{side}: 4px {style} #c30");
                assert!(!blocks(&declarations), "{declarations}");
            }
            let declarations = format!("border-{side}: 0 solid #c30");
            assert!(!blocks(&declarations), "{declarations}");
        }
        // A fraction of a pixel is still a drawn line.
        assert!(blocks("border-top: 0.25px solid black"));
        let style = ComputedStyle::initial().derive(|fields| {
            fields.border_left_style = BorderStyle::Solid;
            fields.border_left_width = 0;
            fields.border_right_style = BorderStyle::None;
            fields.border_right_width = 7;
        });
        assert!(!decoration_blocks_layer_background(&style));
    }

    /// CSS Backgrounds 3, §5 and §6.1.
    #[test]
    fn border_images_and_shadows_block() {
        assert!(blocks(
            "border: 6px solid; border-image: linear-gradient(#f80, #084) 1"
        ));
        assert!(blocks("box-shadow: 3px 4px 6px rgba(0, 0, 0, 0.5)"));
        assert!(blocks("box-shadow: inset 0 0 2px red"));
        assert!(blocks("box-shadow: 0 0 0 1px transparent"));
        assert!(!blocks("box-shadow: none"));
    }

    /// CSS Backgrounds 3, §2.3: an image of any kind, gradients included,
    /// in any layer.
    #[test]
    fn every_kind_of_background_image_blocks() {
        for declarations in [
            "background-image: linear-gradient(red, blue)",
            "background-image: radial-gradient(red, blue)",
            "background-image: conic-gradient(red, blue)",
            "background-image: repeating-linear-gradient(red, blue 4px)",
            "background-image: none, linear-gradient(red, blue)",
            "background: url(\"data:image/png;base64,AA==\") no-repeat",
        ] {
            assert!(blocks(declarations), "{declarations}");
        }
        let raster = ComputedStyle::initial().derive(|fields| {
            fields
                .background_layers
                .push(div_style::BackgroundLayer::new(CssImage::Raster(
                    ImageResourceId::new(0),
                )));
        });
        assert!(decoration_blocks_layer_background(&raster));
        let legacy = ComputedStyle::initial().derive(|fields| {
            fields.background_linear_gradient = Some(LinearGradient {
                angle_degrees: 90.0,
                repeating: false,
                stops: vec![
                    LinearGradientStop {
                        color: div_style::Color::BLACK,
                        position: div_style::GradientStopPosition::Percent(0.0),
                    },
                    LinearGradientStop {
                        color: div_style::Color::WHITE,
                        position: div_style::GradientStopPosition::Percent(100.0),
                    },
                ],
            });
        });
        assert!(decoration_blocks_layer_background(&legacy));
    }

    fn text<'a>(case: &'a Json, key: &str) -> &'a str {
        case.get(key)
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("a case has no `{key}`"))
    }

    /// `canvas-decoration-layer-v1`: a decoration blocks exactly when Chrome
    /// draws it, that is when any of its recordings, at device scale 1 or 1.5,
    /// at rest or under the sub-pixel translate, differs from the undecorated
    /// canvas under the same transform and scale. The answer is pooled per
    /// decoration over both transforms and both scales: at rest the opaque
    /// bitmap covers a background image, which shows only at the antialiased
    /// edge of the translated canvas. Every recorded case is then checked
    /// against its decoration's answer.
    #[test]
    fn recorded_decorations_block_exactly_when_chrome_draws_them() {
        let oracle = read_fixture("canvas-decoration-layer-v1/chromium-linux.json");
        let cases = oracle
            .get("cases")
            .and_then(Json::as_array)
            .expect("the oracle lists its cases");
        let pixels = |case: &Json, scale: &str| -> String {
            case.get("frames")
                .and_then(|frames| frames.get(scale))
                .and_then(|frame| frame.get("pixels_sha256"))
                .and_then(Json::as_str)
                .unwrap_or_else(|| panic!("{} has no frame at {scale}", text(case, "name")))
                .to_owned()
        };
        let scales: Vec<&str> = oracle
            .get("scales")
            .and_then(Json::as_array)
            .expect("scales")
            .iter()
            .map(|scale| scale.as_str().expect("a scale"))
            .collect();
        let mut drawn = std::collections::BTreeMap::<&str, bool>::new();
        for case in cases {
            let transform = case.get("transform");
            let undecorated = cases
                .iter()
                .find(|other| {
                    text(other, "decoration") == "none" && other.get("transform") == transform
                })
                .expect("an undecorated twin");
            let differs = scales
                .iter()
                .any(|&scale| pixels(case, scale) != pixels(undecorated, scale));
            *drawn.entry(text(case, "decoration")).or_default() |= differs;
        }
        let mut answers = [0usize; 2];
        for case in cases {
            let expected = drawn[text(case, "decoration")];
            assert_eq!(
                blocks(text(case, "declarations")),
                expected,
                "{}",
                text(case, "name")
            );
            answers[usize::from(expected)] += 1;
        }
        // Both answers are recorded, the undecorated canvases among the
        // ones that do not block.
        assert!(answers[0] >= 2 && answers[1] >= 2, "{answers:?}");
    }
}
