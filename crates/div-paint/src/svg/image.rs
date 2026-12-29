//! An SVG file as an image: a document of its own, painted into whatever
//! rectangle the page gives it.
//!
//! The file runs no script and loads nothing, as SVG Integration requires of
//! an image ("secure static mode").

use div_dom::{AttributeNamespace, Document, ElementTag, LocalName, Namespace, NodeId};
use div_style::{Display, SvgPaintValue, SvgReference, Visibility};
use div_svg::length::{Axis, Unit};
use div_svg::transform::Matrix;
use div_svg::viewport::view_box_transform;
use div_svg::Rect;
use skia_safe::{ClipOp, Color, FilterMode, Paint, PictureRecorder, Rect as SkRect, TileMode};

use super::sheet::{style_tree, Sheet};
use super::style::{color4f, Props, Source, Viewport};
use super::xml::{self, Event};
use super::{Element, Painter, Space};

/// A file that has been read and styled.
pub(crate) struct SvgImage {
    document: Document,
    root: NodeId,
    /// The `width` and `height` of the root that are lengths.
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub view_box: Option<Rect>,
}

impl SvgImage {
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let text = std::str::from_utf8(bytes).map_err(|_| "the file is not UTF-8 text")?;
        let (mut document, root, sheet) = build(xml::parse(text)?)?;
        style_tree(&mut document, root, &sheet);
        super::embedded::load_pictures(&mut document);
        // `rem` is the root element's font size.
        let font_size = document.node(root).style.font_size;
        let host = document.node(document.root()).style.derive(|host| {
            host.font_size = font_size;
        });
        document.install_computed_style(document.root(), host);
        let source = Source { doc: &document };
        let nothing = Viewport {
            width: 0.0,
            height: 0.0,
        };
        let view_box = source.viewport_attributes(root, nothing).view_box;
        // Only the attributes give the image a size; what the root's `style`
        // says of it does not count (the svg-image-v1 capture, `css-size`).
        let context = source.context(root, nothing);
        let size = |name, axis| {
            source
                .length(root, name)
                .filter(|length| length.unit != Unit::Percent)
                .map(|length| length.resolve(axis, &context).max(0.0))
        };
        Ok(Self {
            width: size("width", Axis::Horizontal),
            height: size("height", Axis::Vertical),
            view_box: view_box.filter(|view_box| view_box.width > 0.0 && view_box.height > 0.0),
            root,
            document,
        })
    }

    #[cfg(test)]
    pub(super) fn document(&self) -> &Document {
        &self.document
    }

    /// About how many bytes the document takes, for the cache.
    pub fn byte_size(&self) -> usize {
        self.document.node_count() * std::mem::size_of::<div_dom::NodeData>()
    }

    /// The size the image has by itself (CSS Images 3, section 4.3), where
    /// the default object size is 300 by 150.
    pub fn default_size(&self) -> (f32, f32) {
        let ratio = self
            .view_box
            .map(|view_box| view_box.width / view_box.height);
        match (self.width, self.height, ratio) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, Some(ratio)) => (width, width / ratio),
            (None, Some(height), Some(ratio)) => (height * ratio, height),
            (None, None, Some(ratio)) if ratio > 2.0 => (300.0, 300.0 / ratio),
            (None, None, Some(ratio)) => (150.0 * ratio, 150.0),
            (width, height, None) => (width.unwrap_or(300.0), height.unwrap_or(150.0)),
        }
    }

    /// Whether the file says how large it is, or its ratio.
    pub fn has_a_size(&self) -> bool {
        self.view_box.is_some() || self.width.is_some() || self.height.is_some()
    }

    /// The transform from user space to an image of this size, and the
    /// viewport percentages are of. `unit` is what a CSS pixel of the page
    /// is in `width` and `height`.
    fn fit(&self, width: f32, height: f32, unit: f32) -> (Matrix, Viewport) {
        let source = Source {
            doc: &self.document,
        };
        match self.view_box {
            Some(view_box) => (
                view_box_transform(
                    view_box,
                    source.preserve_aspect_ratio(self.root).unwrap_or_default(),
                    width,
                    height,
                ),
                Viewport::of(view_box),
            ),
            // A file with no size at all is drawn as it is, however large
            // the image (`image-svg-file-fit-size` in `svg-embedded-v1`).
            None if !self.has_a_size() => (
                Matrix::scale(f64::from(unit), f64::from(unit)),
                Viewport {
                    width: width / unit,
                    height: height / unit,
                },
            ),
            // Without a `viewBox` the file's own size is what the image
            // scales, each axis for itself.
            None => {
                let (own_width, own_height) = self.default_size();
                let scale = |size: f32, own: f32| {
                    if own > 0.0 {
                        f64::from(size) / f64::from(own)
                    } else {
                        1.0
                    }
                };
                (
                    Matrix::scale(scale(width, own_width), scale(height, own_height)),
                    Viewport {
                        width: own_width,
                        height: own_height,
                    },
                )
            }
        }
    }

    /// Paint the whole image, `width` by `height`, at the canvas's origin.
    /// `unit` is what a CSS pixel is on the canvas.
    pub fn paint(&self, canvas: &super::Canvas, width: f32, height: f32, unit: f32) {
        let source = Source {
            doc: &self.document,
        };
        let style = source.style(self.root);
        if style.display == Display::None || width <= 0.0 || height <= 0.0 {
            return;
        }
        let (transform, viewport) = self.fit(width, height, unit);
        canvas.save();
        if style.opacity < 1.0 {
            canvas.save_layer_alpha_f(None, style.opacity);
            canvas.legacy_helper_boundary();
        }
        let background = color4f(style.background_color);
        if background.a > 0.0 && style.visibility == Visibility::Visible {
            let mut paint = Paint::default();
            paint.set_color4f(background, None);
            canvas.draw_rect(SkRect::from_wh(width, height), &paint);
        }
        let space = Space {
            base: canvas.local_to_device_as_3x3(),
            to_host: Matrix::IDENTITY,
            viewport,
        };
        let root = Element {
            node: self.root,
            props: Props::own(style),
            instance: false,
        };
        crate::image_decoding::in_a_file(|| {
            Painter::new(source).children(canvas, &root, &transform, space);
        });
        if style.opacity < 1.0 {
            canvas.restore();
        }
        canvas.restore();
    }

    /// Fill `bounds` with images of the size `tile`, one every `period` from
    /// `phase`. The images are one pattern, so they meet without seams.
    pub fn paint_tiles(
        &self,
        canvas: &super::Canvas,
        tile: (f32, f32),
        period: (f32, f32),
        phase: (f32, f32),
        bounds: SkRect,
        opacity: f32,
        unit: f32,
    ) {
        if bounds.is_empty() || period.0 <= 0.0 || period.1 <= 0.0 {
            return;
        }
        canvas.legacy_helper_boundary();
        let mut recorder = PictureRecorder::new();
        let recording = recorder.begin_recording(SkRect::from_wh(period.0, period.1), false);
        recording.clip_rect(SkRect::from_wh(tile.0, tile.1), ClipOp::Intersect, true);
        self.paint(recording, tile.0, tile.1, unit);
        let Some(picture) = recorder.finish_recording_as_picture(None) else {
            return;
        };
        let mut paint = Paint::default();
        paint.set_anti_alias(true);
        paint.set_alpha_f(opacity);
        paint.set_shader(picture.to_shader(
            (TileMode::Repeat, TileMode::Repeat),
            FilterMode::Linear,
            &skia_safe::Matrix::translate(phase),
            None,
        ));
        canvas.draw_rect(bounds, &paint);
    }

    /// The colour of a file that is nothing but one opaque rectangle over
    /// its whole user viewport.
    pub fn solid_color(&self) -> Option<Color> {
        let source = Source {
            doc: &self.document,
        };
        let root = source.style(self.root);
        if root.background_color.a > 0.0 || root.opacity < 1.0 {
            return None;
        }
        // Without a size the viewport is as large as the image, so only
        // percentages cover it.
        let (_, viewport) = self.fit(1e6, 1e6, 1.0);
        let mut children = source.children(self.root);
        let shape = children.next()?;
        let style = source.style(shape);
        if children.next().is_some()
            || !source.is_shape(shape)
            || !source.rendered(shape)
            || style.visibility != Visibility::Visible
            || style.stroke != SvgPaintValue::None
            || style.opacity < 1.0
            || style.fill_opacity < 1.0
            || style.clip_path != SvgReference::None
            || style.mask_image != SvgReference::None
            || source.transform(shape, viewport) != Matrix::IDENTITY
        {
            return None;
        }
        let SvgPaintValue::Color(color) = &style.fill else {
            return None;
        };
        let color = color4f(color.resolve(&style.color)).to_color();
        let whole = self
            .view_box
            .unwrap_or(Rect::new(0.0, 0.0, viewport.width, viewport.height));
        let (drawn, _, _) = source.shape(shape, viewport).path.is_rect()?;
        let close = |left: f32, right: f32| (left - right).abs() <= 1.0 / 1024.0;
        (color.a() == 255
            && close(drawn.left, whole.x)
            && close(drawn.top, whole.y)
            && close(drawn.width(), whole.width)
            && close(drawn.height(), whole.height))
        .then_some(color)
    }
}

/// Build the document, and collect its style sheets. Only elements in the
/// SVG namespace are kept: nothing else in the file is ever drawn.
fn build(events: Vec<Event>) -> Result<(Document, NodeId, Sheet), String> {
    let mut document = Document::new();
    let mut sheet = Sheet::default();
    let mut root = None;
    let mut parents = vec![document.root()];
    // The text of the `style` element that is open.
    let mut css: Option<String> = None;
    // How many open elements are inside one that is left out.
    let mut skipped = 0_usize;
    for event in events {
        match event {
            Event::Start { .. } if skipped > 0 => skipped += 1,
            Event::Start {
                namespace,
                name,
                attributes,
            } => {
                if &*namespace != xml::SVG {
                    if root.is_none() {
                        return Err("the root element is not an `svg` of SVG's namespace".into());
                    }
                    skipped = 1;
                    continue;
                }
                if root.is_none() && name != "svg" {
                    return Err("the root element is not `svg`".to_owned());
                }
                let node = document.create_node(ElementTag::Svg);
                if name == "style" {
                    let is_css = attributes
                        .iter()
                        .find(|attribute| {
                            attribute.namespace.is_empty() && attribute.name == "type"
                        })
                        .map_or(true, |attribute| {
                            attribute.value.is_empty()
                                || attribute.value.eq_ignore_ascii_case("text/css")
                        });
                    css = is_css.then(String::new);
                }
                let data = document.node_mut(node);
                data.namespace = Namespace::Svg;
                if data.tag.default_local_name() != Some(name.as_str()) {
                    data.created_name = Some(LocalName::new(&name));
                }
                for attribute in attributes {
                    let namespace = match &*attribute.namespace {
                        "" => AttributeNamespace::None,
                        xml::XLINK => AttributeNamespace::XLink,
                        xml::XML => AttributeNamespace::Xml,
                        _ => continue,
                    };
                    data.attributes.insert_ns(
                        namespace,
                        attribute.prefix.as_deref(),
                        &attribute.name,
                        attribute.value,
                    );
                }
                document.append_child(*parents.last().unwrap_or(&document.root()), node);
                root.get_or_insert(node);
                parents.push(node);
            }
            Event::Text(text) => {
                if let Some(css) = css.as_mut().filter(|_| skipped == 0) {
                    css.push_str(&text);
                } else if skipped == 0 {
                    if let Some(&parent) = parents.last().filter(|&&parent| {
                        matches!(
                            document.node(parent).local_name(),
                            Some("text" | "tspan" | "textPath" | "a")
                        )
                    }) {
                        let node = document.create_node(ElementTag::Text);
                        document.node_mut(node).text = Some(text);
                        document.append_child(parent, node);
                    }
                }
            }
            Event::End if skipped > 0 => skipped -= 1,
            Event::End => {
                parents.pop();
                if let Some(css) = css.take() {
                    sheet.add(&css);
                }
            }
        }
    }
    let root = root.ok_or("there is no root element")?;
    Ok((document, root, sheet))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(content: &str) -> SvgImage {
        let text = format!("<svg xmlns='http://www.w3.org/2000/svg' {content}</svg>");
        SvgImage::read(text.as_bytes()).unwrap()
    }

    /// The fill of the element with `id='t'`.
    fn fill(image: &SvgImage) -> Option<Color> {
        let source = Source {
            doc: &image.document,
        };
        let style = source.style(Painter::new(source).by_id("t").unwrap());
        match &style.fill {
            SvgPaintValue::Color(color) => Some(color4f(color.resolve(&style.color)).to_color()),
            _ => None,
        }
    }

    #[test]
    fn fills_keep_every_channel_byte() {
        for value in 0_u8..=255 {
            let image = read(&format!(
                "><path id='t' fill='#{value:02x}{value:02x}{value:02x}{value:02x}'/>"
            ));
            assert_eq!(
                fill(&image),
                Some(Color::from_argb(value, value, value, value))
            );
        }
        for (literal, argb) in [
            ("#088", 0xff008888),
            ("#0888", 0x88008888),
            ("teal", 0xff008080),
            ("RebeccaPurple", 0xff663399),
            ("rgb(0,128,128)", 0xff008080),
            ("rgba(0 128 128 / .5)", 0x80008080),
            // Out of sRGB, so clipped to it (CSS Color 4, 10.2 and 13).
            ("color(display-p3 1 0 0)", 0xffff0000),
            ("rgb(from teal r g b)", 0xff008080),
        ] {
            let image = read(&format!("><path id='t' fill='{literal}'/>"));
            assert_eq!(fill(&image), Some(Color::from(argb)), "{literal}");
        }
    }

    /// CSS Cascade 4, section 6: importance, then the `style` attribute, then
    /// specificity, then order; SVG 2, section 6.6: presentation attributes
    /// come below every rule.
    #[test]
    fn the_cascade_orders_attributes_rules_and_styles() {
        let sheet = "<style>/* } */ path { fill: green } .a.b { fill: blue }\
                     .a { fill: red; enable-background: new; stroke: lime }\
                     @media print { path { fill: black } } @import url(a.css);\
                     #i > path:nth-child(2) { fill: navy } ?? { fill: tan }\
                     g:not(.x) [d^='M9'] { fill: teal !important }</style>";
        for (element, expected) in [
            ("<path id='t' fill='red'/>", Color::from_rgb(0, 128, 0)),
            ("<path id='t' class='a'/>", Color::RED),
            ("<path id='t' class='b a'/>", Color::BLUE),
            (
                "<path id='t' class='a b' style='fill:#123'/>",
                Color::from_rgb(17, 34, 51),
            ),
            (
                "<g id='i'><g/><path id='t' class='a b'/></g>",
                Color::from_rgb(0, 0, 128),
            ),
            (
                "<g><path id='t' d='M9 9' style='fill:red'/></g>",
                Color::from_rgb(0, 128, 128),
            ),
            (
                "<g color='#123' fill='currentColor'><circle id='t'/></g>",
                Color::from_rgb(17, 34, 51),
            ),
            ("<circle id='t' fill='nonsense'/>", Color::BLACK),
        ] {
            assert_eq!(
                fill(&read(&format!(">{sheet}{element}"))),
                Some(expected),
                "{element}"
            );
        }
        assert_eq!(fill(&read("fill='none'><path id='t'/>")), None);
        // Selectors 4, section 6.4: `:scope` is the root element here.
        let scoped = "><style>:scope > path { fill: blue }</style><path id='t'/>";
        assert_eq!(fill(&read(scoped)), Some(Color::BLUE));
    }

    /// CSS Images 3, section 5.2, with the default object size.
    #[test]
    fn a_file_has_the_size_its_root_gives() {
        for (root, size) in [
            ("width='24' height='12'>", (24.0, 12.0)),
            ("width='1in' viewBox='0 0 4 2'>", (96.0, 48.0)),
            ("height='20px' viewBox='0 0 4 2'>", (40.0, 20.0)),
            ("viewBox='0 0 1 1'>", (150.0, 150.0)),
            ("viewBox='0 0 6 1' width='100%'>", (300.0, 50.0)),
            ("viewBox='0 0 6 1' style='width: 6px'>", (300.0, 50.0)),
            ("font-size='10' width='2em' height='30%'>", (20.0, 150.0)),
            (">", (300.0, 150.0)),
        ] {
            assert_eq!(read(root).default_size(), size, "{root}");
        }
        for text in [
            "<svg/>",
            "<g xmlns='http://www.w3.org/2000/svg'/>",
            "<svg xmlns='http://www.w3.org/2000/svg'>",
        ] {
            assert!(SvgImage::read(text.as_bytes()).is_err(), "{text}");
        }
    }

    #[test]
    fn one_rectangle_over_the_viewport_is_a_solid_color() {
        let solid = |content| read(content).solid_color();
        assert_eq!(
            solid("viewBox='0 0 4 2'><path d='M0 0h4v2H0z' fill='lime'/>"),
            Some(Color::GREEN)
        );
        assert_eq!(
            solid("width='4' height='2'><rect width='100%' height='100%'/>"),
            Some(Color::BLACK)
        );
        for content in [
            "width='4' height='2'><rect width='4' height='1'/>",
            "width='4' height='2'><rect width='4' height='2' fill='#0008'/>",
            "width='4' height='2'><rect width='4' height='2'/><g/>",
        ] {
            assert_eq!(solid(content), None, "{content}");
        }
    }
}
