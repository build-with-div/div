//! The 2D canvas surfaces of the generated canvas tests (RFC 0005, step 5),
//! on `divui`'s canvas API.
//!
//! Arguments go through WebIDL's conversions as Chromium's bindings apply
//! them: a missing required argument and a non-finite `double` throw a
//! `TypeError`, `unrestricted double` is `ToNumber`, `long` wraps modulo
//! 2^32, and an enum attribute ignores an unknown value (`divui` does). A
//! member Div has no exact call for stops the subtest with its name;
//! something Div leaves out on purpose (other colour spaces, workers) is
//! reported as `left-out:<what>`.

use super::{Host, Res, Rt, Status, Throw, Value};
use div::canvas::{
    CanvasFillRule, CanvasGradient, CanvasPattern, CanvasRenderingContext2d,
    CanvasRenderingContext2dSettings, CanvasStyleValue, HtmlCanvasElement, ImageData, Path2D,
    RoundRectRadius, TextMetrics,
};
use div::{DomException, Element};
use std::cell::RefCell;
use std::rc::Rc;

/// The checked-in results of the canvas pages without WPT's resource files.
const EXPECTED: &str = include_str!("../../expected/canvas.tsv");
/// The same with the files, when `WPT_RESOURCE_ROOT` names them.
const EXPECTED_WITH_RESOURCES: &str = include_str!("../../expected/canvas-with-resources.tsv");

/// The results this run is checked against: which depends on whether the
/// resource files are there, so each count says which kind of run it was.
fn expected() -> &'static str {
    if std::env::var_os(super::resources::ROOT_VARIABLE).is_some() {
        EXPECTED_WITH_RESOURCES
    } else {
        EXPECTED
    }
}

/// The interfaces whose members the canvas pages reach.
const CONTEXT: &str = "CanvasRenderingContext2D";

fn dom_exception(error: DomException, interface: &str, method: &str) -> Throw {
    Throw::error(format!(
        "{}: Failed to execute '{method}' on '{interface}'",
        error.name()
    ))
}

fn type_error(interface: &str, method: &str, message: &str) -> Throw {
    Throw::error(format!(
        "TypeError: Failed to execute '{method}' on '{interface}': {message}"
    ))
}

/// The arguments of one call, with WebIDL's conversions.
struct Args<'a> {
    rt: &'a Rt,
    args: Vec<Value>,
    interface: &'static str,
    method: &'static str,
}

impl<'a> Args<'a> {
    fn new(rt: &'a Rt, args: Vec<Value>, interface: &'static str, method: &'static str) -> Self {
        Args {
            rt,
            args,
            interface,
            method,
        }
    }

    fn len(&self) -> usize {
        self.args.len()
    }

    fn require(&self, count: usize) -> Result<(), Throw> {
        if self.args.len() < count {
            return Err(type_error(
                self.interface,
                self.method,
                &format!(
                    "{count} argument{} required, but only {} present.",
                    if count == 1 { "" } else { "s" },
                    self.args.len()
                ),
            ));
        }
        Ok(())
    }

    fn value(&self, index: usize) -> Value {
        self.args.get(index).cloned().unwrap_or_default()
    }

    fn present(&self, index: usize) -> bool {
        !matches!(self.args.get(index), None | Some(Value::Undefined))
    }

    /// `unrestricted double`.
    fn number(&self, index: usize) -> Result<f64, Throw> {
        self.rt.to_number(&self.value(index))
    }

    /// `double`: a non-finite value throws.
    fn finite(&self, index: usize) -> Result<f64, Throw> {
        let value = self.number(index)?;
        if !value.is_finite() {
            return Err(type_error(
                self.interface,
                self.method,
                "The provided double value is non-finite.",
            ));
        }
        Ok(value)
    }

    /// `[EnforceRange] long`: a non-finite or out-of-range value throws.
    fn long(&self, index: usize) -> Result<i32, Throw> {
        let value = self.number(index)?;
        if !value.is_finite() {
            return Err(type_error(
                self.interface,
                self.method,
                "Value is not of type 'long'.",
            ));
        }
        let value = value.trunc();
        if !(-2_147_483_648.0..=2_147_483_647.0).contains(&value) {
            return Err(type_error(
                self.interface,
                self.method,
                "Value is outside the 'long' value range.",
            ));
        }
        Ok(value as i32)
    }

    fn string(&self, index: usize) -> Result<String, Throw> {
        self.rt.to_string(&self.value(index))
    }

    fn fill_rule(&self, index: usize) -> Result<CanvasFillRule, Throw> {
        if !self.present(index) {
            return Ok(CanvasFillRule::NonZero);
        }
        match self.string(index)?.as_str() {
            "nonzero" => Ok(CanvasFillRule::NonZero),
            "evenodd" => Ok(CanvasFillRule::EvenOdd),
            other => Err(type_error(
                self.interface,
                self.method,
                &format!(
                    "The provided value '{other}' is not a valid enum value of type CanvasFillRule."
                ),
            )),
        }
    }

    fn path(&self, index: usize) -> Option<Rc<RefCell<Path2D>>> {
        match self.args.get(index) {
            Some(Value::Host(Host::Path(path))) => Some(path.clone()),
            _ => None,
        }
    }
}

/// WebIDL's `unsigned long`.
fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    (value.trunc().rem_euclid(4_294_967_296.0)) as u32
}

/// A `Uint8ClampedArray` element store: ToNumber, then round half to even
/// and clamp, NaN to 0.
fn clamp_u8(value: f64) -> u8 {
    if value.is_nan() || value <= 0.0 {
        return 0;
    }
    if value >= 255.0 {
        return 255;
    }
    let floor = value.floor();
    let fraction = value - floor;
    let rounded = if fraction > 0.5 || (fraction == 0.5 && floor % 2.0 != 0.0) {
        floor + 1.0
    } else {
        floor
    };
    rounded as u8
}

impl Rt {
    // ----- the canvas element -----

    /// A member of a `<canvas>` element, or None for another element.
    pub(super) fn canvas_element_member(&self, element: &Element, key: &str) -> Option<Res> {
        let canvas = HtmlCanvasElement::from_element(element)?;
        Some(match key {
            "width" => canvas
                .width()
                .map(|width| Value::Number(width as f64))
                .map_err(|error| Throw::unsupported(format!("canvas.width ({error:?})"))),
            "height" => canvas
                .height()
                .map(|height| Value::Number(height as f64))
                .map_err(|error| Throw::unsupported(format!("canvas.height ({error:?})"))),
            "getContext" => Ok(Value::function("getContext", move |rt, _, args| {
                rt.get_context(
                    &canvas,
                    Args::new(rt, args, "HTMLCanvasElement", "getContext"),
                )
            })),
            "toDataURL" => Ok(Value::function("toDataURL", move |rt, _, args| {
                let args = Args::new(rt, args, "HTMLCanvasElement", "toDataURL");
                let kind = if args.present(0) {
                    args.string(0)?.to_ascii_lowercase()
                } else {
                    "image/png".to_owned()
                };
                if kind != "image/png" {
                    return Err(Throw::unsupported(format!("surface:toDataURL({kind})")));
                }
                canvas
                    .to_data_url(&kind, None)
                    .map(|url| Value::str(&url))
                    .map_err(|error| Throw::unsupported(format!("toDataURL ({error:?})")))
            })),
            "toString" => Ok(Value::function("toString", |_, _, _| {
                Ok(Value::str("[object HTMLCanvasElement]"))
            })),
            other => Err(Throw::unsupported(format!("surface:canvas.{other}"))),
        })
    }

    /// `canvas.width = value` and `canvas.height = value`, or None for
    /// another element.
    pub(super) fn set_canvas_member(
        &self,
        element: &Element,
        key: &str,
        value: &Value,
    ) -> Option<Result<(), Throw>> {
        let canvas = HtmlCanvasElement::from_element(element)?;
        Some((|| {
            let size = to_uint32(self.to_number(value)?);
            let result = match key {
                "width" => canvas.set_width(size),
                "height" => canvas.set_height(size),
                other => return Err(Throw::unsupported(format!("surface:canvas.{other}="))),
            };
            result.map_err(|error| Throw::unsupported(format!("canvas.{key}= ({error:?})")))
        })())
    }

    fn get_context(&self, canvas: &HtmlCanvasElement, args: Args) -> Res {
        args.require(1)?;
        let id = args.string(0)?;
        match id.as_str() {
            "2d" => {}
            "webgl" | "experimental-webgl" | "webgl2" | "bitmaprenderer" | "webgpu" => {
                return Err(Throw::unsupported(format!("surface:getContext({id})")))
            }
            // An unknown context type: null, as the web returns.
            _ => return Ok(Value::Null),
        }
        let mut settings = CanvasRenderingContext2dSettings::default();
        let options = args.value(1);
        match &options {
            Value::Undefined | Value::Null => {}
            Value::Object(_) => {
                let read = |name: &str| self.get(&options, name);
                let alpha = read("alpha")?;
                if !matches!(alpha, Value::Undefined) {
                    settings.alpha = self.truthy(&alpha);
                }
                let frequent = read("willReadFrequently")?;
                if !matches!(frequent, Value::Undefined) {
                    settings.will_read_frequently = self.truthy(&frequent);
                }
                let desynchronized = read("desynchronized")?;
                if !matches!(desynchronized, Value::Undefined) {
                    settings.desynchronized = self.truthy(&desynchronized);
                }
                let space = read("colorSpace")?;
                if !matches!(space, Value::Undefined) && self.to_string(&space)? != "srgb" {
                    return Err(Throw::unsupported("left-out:color-space"));
                }
                let color_type = read("colorType")?;
                if !matches!(color_type, Value::Undefined)
                    && self.to_string(&color_type)? != "unorm8"
                {
                    return Err(Throw::unsupported("left-out:color-type"));
                }
            }
            // The pinned Chrome 147 gives the default settings for a
            // boolean, number or string (probed 25 December 2026).
            Value::Bool(_) | Value::Number(_) | Value::Str(_) => {}
            other => {
                return Err(Throw::unsupported(format!(
                    "surface:getContext(2d, {})",
                    other.kind()
                )))
            }
        }
        match canvas.get_context_2d(settings) {
            Ok(Some(context)) => Ok(Value::Host(Host::Context2d(context))),
            Ok(None) => Ok(Value::Null),
            Err(error) => Err(Throw::unsupported(format!("getContext ({error:?})"))),
        }
    }

    // ----- CanvasRenderingContext2D -----

    pub(super) fn context_member(&self, context: &CanvasRenderingContext2d, key: &str) -> Res {
        let c = context.clone();
        let number = |value: f64| Ok(Value::Number(value));
        let text = |value: &str| Ok(Value::str(value));
        match key {
            "canvas" => Ok(Value::Host(Host::Element(c.canvas().element().clone()))),
            "globalAlpha" => number(c.global_alpha()),
            "globalCompositeOperation" => text(c.global_composite_operation()),
            "fillStyle" => style_value(c.fill_style()),
            "strokeStyle" => style_value(c.stroke_style()),
            "lineWidth" => number(c.line_width()),
            "lineCap" => text(c.line_cap()),
            "lineJoin" => text(c.line_join()),
            "miterLimit" => number(c.miter_limit()),
            "lineDashOffset" => number(c.line_dash_offset()),
            "font" => text(&c.font()),
            "textAlign" => text(c.text_align()),
            "textBaseline" => text(c.text_baseline()),
            "direction" => text(c.direction()),
            "letterSpacing" => text(&c.letter_spacing()),
            "wordSpacing" => text(&c.word_spacing()),
            "fontKerning" => text(c.font_kerning()),
            "fontStretch" => text(c.font_stretch()),
            "fontVariantCaps" => text(c.font_variant_caps()),
            "textRendering" => text(c.text_rendering()),
            "lang" => text(&c.lang()),
            "shadowColor" => text(&c.shadow_color()),
            "shadowBlur" => number(c.shadow_blur()),
            "shadowOffsetX" => number(c.shadow_offset_x()),
            "shadowOffsetY" => number(c.shadow_offset_y()),
            "imageSmoothingEnabled" => Ok(Value::Bool(c.image_smoothing_enabled())),
            "imageSmoothingQuality" => text(c.image_smoothing_quality()),
            _ => Ok(context_method(c, key)?),
        }
    }

    pub(super) fn set_context_member(
        &self,
        context: &CanvasRenderingContext2d,
        key: &str,
        value: &Value,
    ) -> Result<(), Throw> {
        let c = context;
        let number = || self.to_number(value);
        let string = || self.to_string(value);
        match key {
            "globalAlpha" => c.set_global_alpha(number()?),
            "globalCompositeOperation" => c.set_global_composite_operation(&string()?),
            "fillStyle" | "strokeStyle" => {
                let fill = key == "fillStyle";
                match value {
                    Value::Host(Host::Gradient(gradient)) if fill => c.set_fill_gradient(gradient),
                    Value::Host(Host::Gradient(gradient)) => c.set_stroke_gradient(gradient),
                    Value::Host(Host::Pattern(pattern)) if fill => c.set_fill_pattern(pattern),
                    Value::Host(Host::Pattern(pattern)) => c.set_stroke_pattern(pattern),
                    _ if fill => c.set_fill_style(&string()?),
                    _ => c.set_stroke_style(&string()?),
                }
            }
            "lineWidth" => c.set_line_width(number()?),
            "lineCap" => c.set_line_cap(&string()?),
            "lineJoin" => c.set_line_join(&string()?),
            "miterLimit" => c.set_miter_limit(number()?),
            "lineDashOffset" => c.set_line_dash_offset(number()?),
            "font" => c.set_font(&string()?),
            "textAlign" => c.set_text_align(&string()?),
            "textBaseline" => c.set_text_baseline(&string()?),
            "direction" => c.set_direction(&string()?),
            "letterSpacing" => c.set_letter_spacing(&string()?),
            "wordSpacing" => c.set_word_spacing(&string()?),
            "fontKerning" => c.set_font_kerning(&string()?),
            "fontStretch" => c.set_font_stretch(&string()?),
            "fontVariantCaps" => c.set_font_variant_caps(&string()?),
            "textRendering" => c.set_text_rendering(&string()?),
            "lang" => c.set_lang(&string()?),
            "shadowColor" => c.set_shadow_color(&string()?),
            "shadowBlur" => c.set_shadow_blur(number()?),
            "shadowOffsetX" => c.set_shadow_offset_x(number()?),
            "shadowOffsetY" => c.set_shadow_offset_y(number()?),
            "imageSmoothingEnabled" => c.set_image_smoothing_enabled(self.truthy(value)),
            "imageSmoothingQuality" => c.set_image_smoothing_quality(&string()?),
            other => return Err(Throw::unsupported(format!("surface:{CONTEXT}.{other}="))),
        }
        Ok(())
    }

    // ----- ImageData -----

    pub(super) fn image_data_member(&self, data: &Rc<RefCell<ImageData>>, key: &str) -> Res {
        Ok(match key {
            "width" => Value::Number(data.borrow().width() as f64),
            "height" => Value::Number(data.borrow().height() as f64),
            "data" => Value::Host(Host::Pixels(data.clone())),
            "colorSpace" => Value::str("srgb"),
            "toString" => {
                Value::function("toString", |_, _, _| Ok(Value::str("[object ImageData]")))
            }
            other => return Err(Throw::unsupported(format!("surface:ImageData.{other}"))),
        })
    }

    /// An index of an `ImageData`'s `Uint8ClampedArray`, or None for a key
    /// that is not a canonical numeric string.
    fn pixel_index(key: &str) -> Option<Option<usize>> {
        let number: f64 = key.parse().ok()?;
        if super::number_to_string(number) != key && key != "-0" {
            return None;
        }
        if number.fract() != 0.0 || number < 0.0 || key == "-0" {
            return Some(None);
        }
        Some(Some(number as usize))
    }

    pub(super) fn pixels_member(&self, data: &Rc<RefCell<ImageData>>, key: &str) -> Res {
        if key == "length" {
            return Ok(Value::Number(data.borrow().data().len() as f64));
        }
        match Self::pixel_index(key) {
            Some(Some(index)) => Ok(data
                .borrow()
                .data()
                .get(index)
                .map_or(Value::Undefined, |byte| Value::Number(*byte as f64))),
            Some(None) => Ok(Value::Undefined),
            None => Err(Throw::unsupported(format!(
                "surface:Uint8ClampedArray.{key}"
            ))),
        }
    }

    pub(super) fn set_pixel(
        &self,
        data: &Rc<RefCell<ImageData>>,
        key: &str,
        value: &Value,
    ) -> Result<(), Throw> {
        let byte = clamp_u8(self.to_number(value)?);
        match Self::pixel_index(key) {
            Some(Some(index)) => {
                if let Some(slot) = data.borrow_mut().data_mut().get_mut(index) {
                    *slot = byte;
                }
                Ok(())
            }
            Some(None) => Ok(()),
            None => Err(Throw::unsupported(format!(
                "surface:Uint8ClampedArray.{key}="
            ))),
        }
    }

    /// `new ImageData(sw, sh)` and `new ImageData(data, sw, sh)`.
    pub(super) fn construct_image_data(&self, args: Vec<Value>) -> Res {
        let args = Args::new(self, args, "ImageData", "constructor");
        args.require(2)?;
        let settings = if let Value::Host(Host::Pixels(pixels)) = args.value(0) {
            let width = to_uint32(args.number(1)?);
            let height = if args.present(2) {
                Some(to_uint32(args.number(2)?))
            } else {
                None
            };
            let data = pixels.borrow().data().to_vec();
            let image = ImageData::from_data(data, width, height)
                .map_err(|error| dom_exception(error.into(), "ImageData", "constructor"))?;
            return self
                .image_data_settings(args.value(3))
                .map(|()| image_data(image));
        } else {
            args.value(2)
        };
        if matches!(args.value(0), Value::Object(_) | Value::Host(_)) {
            return Err(Throw::unsupported("surface:new ImageData(array)"));
        }
        self.image_data_settings(settings)?;
        let width = to_uint32(args.number(0)?);
        let height = to_uint32(args.number(1)?);
        ImageData::new(width, height)
            .map(image_data)
            .map_err(|error| dom_exception(error.into(), "ImageData", "constructor"))
    }

    fn image_data_settings(&self, settings: Value) -> Result<(), Throw> {
        match &settings {
            Value::Undefined | Value::Null => Ok(()),
            Value::Object(_) => {
                for name in ["colorSpace", "pixelFormat", "storageFormat"] {
                    let value = self.get(&settings, name)?;
                    if matches!(value, Value::Undefined) {
                        continue;
                    }
                    let text = self.to_string(&value)?;
                    if !matches!(text.as_str(), "srgb" | "rgba-unorm8" | "uint8") {
                        return Err(Throw::unsupported(format!("left-out:{name}:{text}")));
                    }
                }
                Ok(())
            }
            other => Err(Throw::unsupported(format!(
                "surface:ImageDataSettings({})",
                other.kind()
            ))),
        }
    }

    // ----- CanvasGradient, CanvasPattern -----

    pub(super) fn gradient_member(&self, gradient: &CanvasGradient, key: &str) -> Res {
        let gradient = gradient.clone();
        match key {
            "addColorStop" => Ok(Value::function("addColorStop", move |rt, _, args| {
                let args = Args::new(rt, args, "CanvasGradient", "addColorStop");
                args.require(2)?;
                let offset = args.finite(0)?;
                let color = args.string(1)?;
                gradient.add_color_stop(offset, &color).map_err(|error| {
                    dom_exception(error.into(), "CanvasGradient", "addColorStop")
                })?;
                Ok(Value::Undefined)
            })),
            "toString" => Ok(Value::function("toString", |_, _, _| {
                Ok(Value::str("[object CanvasGradient]"))
            })),
            other => Err(Throw::unsupported(format!(
                "surface:CanvasGradient.{other}"
            ))),
        }
    }

    pub(super) fn pattern_member(&self, _pattern: &CanvasPattern, key: &str) -> Res {
        match key {
            "toString" => Ok(Value::function("toString", |_, _, _| {
                Ok(Value::str("[object CanvasPattern]"))
            })),
            other => Err(Throw::unsupported(format!("surface:CanvasPattern.{other}"))),
        }
    }

    /// `new DOMPoint(x, y, z, w)`: a point whose members only read.
    pub(super) fn construct_point(&self, args: Vec<Value>) -> Res {
        let defaults = [0.0, 0.0, 0.0, 1.0];
        let mut members = Vec::new();
        for (index, name) in ["x", "y", "z", "w"].into_iter().enumerate() {
            let value = match args.get(index) {
                None | Some(Value::Undefined) => defaults[index],
                Some(value) => self.to_number(value)?,
            };
            members.push((name, Value::Number(value)));
        }
        Ok(Value::record("DOMPoint", members))
    }

    // ----- Path2D -----

    /// `new Path2D()` and `new Path2D(path)`.
    pub(super) fn construct_path(&self, args: Vec<Value>) -> Res {
        let path = match args.first() {
            None | Some(Value::Undefined) => Path2D::new(),
            Some(Value::Host(Host::Path(other))) => Path2D::from_path(&other.borrow()),
            Some(_) => return Err(Throw::unsupported("surface:new Path2D(string)")),
        };
        Ok(Value::Host(Host::Path(Rc::new(RefCell::new(path)))))
    }

    pub(super) fn path_member(&self, path: &Rc<RefCell<Path2D>>, key: &str) -> Res {
        let target = PathTarget::Path(path.clone());
        if key == "addPath" {
            let path = path.clone();
            return Ok(Value::function("addPath", move |rt, _, args| {
                let args = Args::new(rt, args, "Path2D", "addPath");
                args.require(1)?;
                let Some(other) = args.path(0) else {
                    return Err(type_error(
                        "Path2D",
                        "addPath",
                        "parameter 1 is not of type 'Path2D'.",
                    ));
                };
                if args.present(1) {
                    return Err(Throw::unsupported(
                        "surface:Path2D.addPath(path, transform)",
                    ));
                }
                let copy = other.borrow().clone();
                path.borrow_mut()
                    .add_path(&copy, &Default::default())
                    .map_err(|error| dom_exception(error.into(), "Path2D", "addPath"))?;
                Ok(Value::Undefined)
            }));
        }
        path_method(target, "Path2D", key)
            .unwrap_or_else(|| Err(Throw::unsupported(format!("surface:Path2D.{key}"))))
    }
}

fn image_data(image: ImageData) -> Value {
    Value::Host(Host::ImageData(Rc::new(RefCell::new(image))))
}

fn style_value(value: CanvasStyleValue) -> Res {
    Ok(match value {
        CanvasStyleValue::Color(color) => Value::str(&color),
        CanvasStyleValue::Gradient(gradient) => Value::Host(Host::Gradient(gradient)),
        CanvasStyleValue::Pattern(pattern) => Value::Host(Host::Pattern(pattern)),
        other => return Err(Throw::unsupported(format!("surface:style value {other:?}"))),
    })
}

/// TextMetrics members the WPT pages call that the pinned Chrome 147 does
/// not expose with default flags: probed in that browser on 25 December 2026
/// (`'getIndexFromOffset' in ctx.measureText('abc')` and the like are all
/// false, as are `'beginLayer' in ctx`, `'endLayer' in ctx` and
/// `typeof CanvasFilter != 'undefined'`). Their tests are reported as needing
/// something Chrome leaves out rather than as Div failures.
pub(super) const NOT_IN_CHROME_TEXT_METRICS: [&str; 3] = [
    "getIndexFromOffset",
    "getSelectionRects",
    "getActualBoundingBox",
];

fn text_metrics(metrics: TextMetrics) -> Value {
    Value::record(
        "TextMetrics",
        vec![
            ("width", Value::Number(metrics.width)),
            (
                "actualBoundingBoxLeft",
                Value::Number(metrics.actual_bounding_box_left),
            ),
            (
                "actualBoundingBoxRight",
                Value::Number(metrics.actual_bounding_box_right),
            ),
            (
                "fontBoundingBoxAscent",
                Value::Number(metrics.font_bounding_box_ascent),
            ),
            (
                "fontBoundingBoxDescent",
                Value::Number(metrics.font_bounding_box_descent),
            ),
            (
                "actualBoundingBoxAscent",
                Value::Number(metrics.actual_bounding_box_ascent),
            ),
            (
                "actualBoundingBoxDescent",
                Value::Number(metrics.actual_bounding_box_descent),
            ),
            ("hangingBaseline", Value::Number(metrics.hanging_baseline)),
            (
                "alphabeticBaseline",
                Value::Number(metrics.alphabetic_baseline),
            ),
            (
                "ideographicBaseline",
                Value::Number(metrics.ideographic_baseline),
            ),
        ],
    )
}

/// Where a path method draws: the context's current path or a `Path2D`.
#[derive(Clone)]
enum PathTarget {
    Context(CanvasRenderingContext2d),
    Path(Rc<RefCell<Path2D>>),
}

/// `CanvasPath`'s methods, shared by the context and `Path2D`.
fn path_method(target: PathTarget, interface: &'static str, key: &str) -> Option<Res> {
    let name: &'static str = match key {
        "closePath" => "closePath",
        "moveTo" => "moveTo",
        "lineTo" => "lineTo",
        "quadraticCurveTo" => "quadraticCurveTo",
        "bezierCurveTo" => "bezierCurveTo",
        "arcTo" => "arcTo",
        "arc" => "arc",
        "ellipse" => "ellipse",
        "rect" => "rect",
        "roundRect" => "roundRect",
        _ => return None,
    };
    Some(Ok(Value::function(name, move |rt, _, args| {
        let a = Args::new(rt, args, interface, name);
        let required = match name {
            "closePath" => 0,
            "moveTo" | "lineTo" => 2,
            "quadraticCurveTo" | "rect" | "roundRect" => 4,
            "arcTo" | "arc" => 5,
            "bezierCurveTo" => 6,
            _ => 7,
        };
        a.require(required)?;
        let n: Vec<f64> = (0..required.min(7))
            .map(|index| a.number(index))
            .collect::<Result<_, _>>()?;
        let dom = |error: DomException| dom_exception(error, interface, name);
        match (&target, name) {
            (PathTarget::Context(c), "closePath") => c.close_path(),
            (PathTarget::Context(c), "moveTo") => c.move_to(n[0], n[1]),
            (PathTarget::Context(c), "lineTo") => c.line_to(n[0], n[1]),
            (PathTarget::Context(c), "quadraticCurveTo") => {
                c.quadratic_curve_to(n[0], n[1], n[2], n[3])
            }
            (PathTarget::Context(c), "bezierCurveTo") => {
                c.bezier_curve_to(n[0], n[1], n[2], n[3], n[4], n[5])
            }
            (PathTarget::Context(c), "rect") => c.rect(n[0], n[1], n[2], n[3]),
            (PathTarget::Context(c), "arcTo") => {
                c.arc_to(n[0], n[1], n[2], n[3], n[4]).map_err(dom)?
            }
            (PathTarget::Context(c), "arc") => c
                .arc(n[0], n[1], n[2], n[3], n[4], rt.truthy(&a.value(5)))
                .map_err(dom)?,
            (PathTarget::Context(c), "ellipse") => c
                .ellipse(
                    n[0],
                    n[1],
                    n[2],
                    n[3],
                    n[4],
                    n[5],
                    n[6],
                    rt.truthy(&a.value(7)),
                )
                .map_err(dom)?,
            (PathTarget::Context(c), "roundRect") => {
                let radii = radii(rt, &a)?;
                c.round_rect(n[0], n[1], n[2], n[3], &radii).map_err(dom)?
            }
            (PathTarget::Path(p), _) => {
                let mut p = p.borrow_mut();
                let path = p.path();
                match name {
                    "closePath" => path.close_path(),
                    "moveTo" => path.move_to(n[0], n[1]),
                    "lineTo" => path.line_to(n[0], n[1]),
                    "quadraticCurveTo" => path.quadratic_curve_to(n[0], n[1], n[2], n[3]),
                    "bezierCurveTo" => path.bezier_curve_to(n[0], n[1], n[2], n[3], n[4], n[5]),
                    "rect" => path.rect(n[0], n[1], n[2], n[3]),
                    "arcTo" => path
                        .arc_to(n[0], n[1], n[2], n[3], n[4])
                        .map_err(|error| dom_exception(error.into(), interface, name))?,
                    "arc" => path
                        .arc(n[0], n[1], n[2], n[3], n[4], rt.truthy(&a.value(5)))
                        .map_err(|error| dom_exception(error.into(), interface, name))?,
                    "ellipse" => path
                        .ellipse(
                            n[0],
                            n[1],
                            n[2],
                            n[3],
                            n[4],
                            n[5],
                            n[6],
                            rt.truthy(&a.value(7)),
                        )
                        .map_err(|error| dom_exception(error.into(), interface, name))?,
                    _ => {
                        let radii = radii(rt, &a)?;
                        path.round_rect(n[0], n[1], n[2], n[3], &radii)
                            .map_err(|error| dom_exception(error.into(), interface, name))?
                    }
                }
            }
            _ => unreachable!(),
        }
        Ok(Value::Undefined)
    })))
}

/// `roundRect`'s `radii`: a number, a `DOMPointInit`, or a sequence of them.
fn radii(rt: &Rt, a: &Args) -> Result<Vec<RoundRectRadius>, Throw> {
    let one = |value: &Value| -> Result<RoundRectRadius, Throw> {
        match value {
            Value::Object(_) => {
                let x = rt.get(value, "x")?;
                let y = rt.get(value, "y")?;
                let number = |v: &Value| -> Result<f64, Throw> {
                    if matches!(v, Value::Undefined) {
                        Ok(0.0)
                    } else {
                        rt.to_number(v)
                    }
                };
                Ok(RoundRectRadius::Point {
                    x: number(&x)?,
                    y: number(&y)?,
                })
            }
            other => Ok(RoundRectRadius::Uniform(rt.to_number(other)?)),
        }
    };
    let value = a.value(4);
    match &value {
        Value::Undefined => Ok(vec![RoundRectRadius::Uniform(0.0)]),
        Value::Object(object) if object_is_array(&value) => {
            let _ = object;
            rt.iterate(&value)?.iter().map(one).collect()
        }
        other => Ok(vec![one(other)?]),
    }
}

fn object_is_array(value: &Value) -> bool {
    matches!(value, Value::Object(object) if object.array)
}

/// A method of `CanvasRenderingContext2D`.
fn context_method(c: CanvasRenderingContext2d, key: &str) -> Res {
    if let Some(method) = path_method(PathTarget::Context(c.clone()), CONTEXT, key) {
        return method;
    }
    let name: &'static str = match key {
        "save" => "save",
        "reset" => "reset",
        "restore" => "restore",
        "scale" => "scale",
        "rotate" => "rotate",
        "translate" => "translate",
        "transform" => "transform",
        "setTransform" => "setTransform",
        "resetTransform" => "resetTransform",
        "getTransform" => "getTransform",
        "createLinearGradient" => "createLinearGradient",
        "createRadialGradient" => "createRadialGradient",
        "createConicGradient" => "createConicGradient",
        "createPattern" => "createPattern",
        "beginPath" => "beginPath",
        "fill" => "fill",
        "stroke" => "stroke",
        "clip" => "clip",
        "isPointInPath" => "isPointInPath",
        "isPointInStroke" => "isPointInStroke",
        "fillRect" => "fillRect",
        "strokeRect" => "strokeRect",
        "clearRect" => "clearRect",
        "fillText" => "fillText",
        "strokeText" => "strokeText",
        "measureText" => "measureText",
        "drawImage" => "drawImage",
        "createImageData" => "createImageData",
        "getImageData" => "getImageData",
        "putImageData" => "putImageData",
        "setLineDash" => "setLineDash",
        "getLineDash" => "getLineDash",
        "getContextAttributes" => "getContextAttributes",
        "isContextLost" => "isContextLost",
        "toString" => {
            return Ok(Value::function("toString", |_, _, _| {
                Ok(Value::str("[object CanvasRenderingContext2D]"))
            }))
        }
        // Members the pinned Chrome 147 does not expose with default flags
        // (see `NOT_IN_CHROME_TEXT_METRICS`).
        "beginLayer" | "endLayer" => {
            return Err(Throw::unsupported(format!("not-in-chrome:{CONTEXT}.{key}")))
        }
        other => return Err(Throw::unsupported(format!("surface:{CONTEXT}.{other}"))),
    };
    Ok(Value::function(name, move |rt, _, args| {
        let a = Args::new(rt, args, CONTEXT, name);
        let dom = |error: DomException| dom_exception(error, CONTEXT, name);
        let undefined = Ok(Value::Undefined);
        match name {
            "save" => c.save(),
            "reset" => c.reset(),
            "restore" => c.restore(),
            "scale" | "translate" => {
                a.require(2)?;
                let (x, y) = (a.number(0)?, a.number(1)?);
                if name == "scale" {
                    c.scale(x, y)
                } else {
                    c.translate(x, y)
                }
            }
            "rotate" => {
                a.require(1)?;
                c.rotate(a.number(0)?)
            }
            "transform" => {
                a.require(6)?;
                let n = numbers(&a, 6)?;
                c.transform(n[0], n[1], n[2], n[3], n[4], n[5])
            }
            "setTransform" => match a.len() {
                0 => c.reset_transform(),
                1 => return Err(Throw::unsupported("surface:setTransform(DOMMatrix2DInit)")),
                n if n < 6 => {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        &format!("Valid arities are: [0, 1, 6], but {n} arguments provided."),
                    ))
                }
                _ => {
                    let n = numbers(&a, 6)?;
                    c.set_transform(n[0], n[1], n[2], n[3], n[4], n[5])
                }
            },
            "resetTransform" => c.reset_transform(),
            "getTransform" => {
                let [m11, m12, m21, m22, m41, m42] = c.get_transform();
                return Ok(Value::record(
                    "DOMMatrix",
                    vec![
                        ("a", Value::Number(m11)),
                        ("b", Value::Number(m12)),
                        ("c", Value::Number(m21)),
                        ("d", Value::Number(m22)),
                        ("e", Value::Number(m41)),
                        ("f", Value::Number(m42)),
                        ("m11", Value::Number(m11)),
                        ("m12", Value::Number(m12)),
                        ("m21", Value::Number(m21)),
                        ("m22", Value::Number(m22)),
                        ("m41", Value::Number(m41)),
                        ("m42", Value::Number(m42)),
                        ("is2D", Value::Bool(true)),
                    ],
                ));
            }
            "createLinearGradient" => {
                a.require(4)?;
                let n = (0..4).map(|i| a.finite(i)).collect::<Result<Vec<_>, _>>()?;
                return Ok(gradient(c.create_linear_gradient(n[0], n[1], n[2], n[3])));
            }
            "createRadialGradient" => {
                a.require(6)?;
                let n = (0..6).map(|i| a.finite(i)).collect::<Result<Vec<_>, _>>()?;
                return Ok(gradient(
                    c.create_radial_gradient(n[0], n[1], n[2], n[3], n[4], n[5])
                        .map_err(dom)?,
                ));
            }
            "createConicGradient" => {
                a.require(3)?;
                let n = (0..3).map(|i| a.finite(i)).collect::<Result<Vec<_>, _>>()?;
                return Ok(gradient(c.create_conic_gradient(n[0], n[1], n[2])));
            }
            "createPattern" => {
                a.require(2)?;
                let source = a.value(0);
                let repetition = match a.value(1) {
                    Value::Null => String::new(),
                    _ => a.string(1)?,
                };
                let element = image_source(rt, &source, name)?;
                return Ok(
                    match c
                        .create_pattern(element.source(), &repetition)
                        .map_err(dom)?
                    {
                        Some(pattern) => Value::Host(Host::Pattern(pattern)),
                        None => Value::Null,
                    },
                );
            }
            "beginPath" => c.begin_path(),
            "fill" | "clip" => {
                if let Some(path) = a.path(0) {
                    let rule = a.fill_rule(1)?;
                    let path = path.borrow();
                    if name == "fill" {
                        c.fill_path2d(&path, rule)
                    } else {
                        c.clip_path2d(&path, rule)
                    }
                } else {
                    if matches!(a.value(0), Value::Object(_) | Value::Host(_)) {
                        return Err(type_error(
                            CONTEXT,
                            name,
                            "parameter 1 is not of type 'Path2D'.",
                        ));
                    }
                    let rule = a.fill_rule(0)?;
                    if name == "fill" {
                        c.fill(rule)
                    } else {
                        c.clip(rule)
                    }
                }
            }
            "stroke" => match a.path(0) {
                Some(path) => c.stroke_path2d(&path.borrow()),
                None if a.present(0) => {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        "parameter 1 is not of type 'Path2D'.",
                    ))
                }
                None => c.stroke(),
            },
            "isPointInPath" => {
                let result = if let Some(path) = a.path(0) {
                    a.require(3)?;
                    let (x, y) = (a.number(1)?, a.number(2)?);
                    let rule = a.fill_rule(3)?;
                    c.is_point_in_path_path2d(&path.borrow(), x, y, rule)
                } else {
                    a.require(2)?;
                    let (x, y) = (a.number(0)?, a.number(1)?);
                    c.is_point_in_path(x, y, a.fill_rule(2)?)
                };
                return Ok(Value::Bool(result));
            }
            "isPointInStroke" => {
                let result = if let Some(path) = a.path(0) {
                    a.require(3)?;
                    c.is_point_in_stroke_path2d(&path.borrow(), a.number(1)?, a.number(2)?)
                } else {
                    a.require(2)?;
                    c.is_point_in_stroke(a.number(0)?, a.number(1)?)
                };
                return Ok(Value::Bool(result));
            }
            "fillRect" | "strokeRect" | "clearRect" => {
                a.require(4)?;
                let n = numbers(&a, 4)?;
                match name {
                    "fillRect" => c.fill_rect(n[0], n[1], n[2], n[3]),
                    "strokeRect" => c.stroke_rect(n[0], n[1], n[2], n[3]),
                    _ => c.clear_rect(n[0], n[1], n[2], n[3]),
                }
            }
            "fillText" | "strokeText" => {
                a.require(3)?;
                let text = a.string(0)?;
                let (x, y) = (a.number(1)?, a.number(2)?);
                let max_width = if a.present(3) {
                    Some(a.number(3)?)
                } else {
                    None
                };
                if name == "fillText" {
                    c.fill_text(&text, x, y, max_width)
                } else {
                    c.stroke_text(&text, x, y, max_width)
                }
            }
            "measureText" => {
                a.require(1)?;
                return Ok(text_metrics(c.measure_text(&a.string(0)?)));
            }
            "drawImage" => {
                let count = a.len();
                if count < 3 {
                    a.require(3)?;
                }
                if !matches!(count, 3 | 5) && count < 9 {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        &format!("Valid arities are: [3, 5, 9], but {count} arguments provided."),
                    ));
                }
                let element = image_source(rt, &a.value(0), name)?;
                match count {
                    3 => c.draw_image(element.source(), a.number(1)?, a.number(2)?),
                    5 => {
                        let n = numbers_from(&a, 1, 4)?;
                        c.draw_image_scaled(element.source(), n[0], n[1], n[2], n[3])
                    }
                    _ => {
                        let n = numbers_from(&a, 1, 8)?;
                        c.draw_image_sub(
                            element.source(),
                            n[0],
                            n[1],
                            n[2],
                            n[3],
                            n[4],
                            n[5],
                            n[6],
                            n[7],
                        )
                    }
                }
                .map_err(dom)?
            }
            "createImageData" => {
                a.require(1)?;
                if let Value::Host(Host::ImageData(data)) = a.value(0) {
                    return c
                        .create_image_data_from(&data.borrow())
                        .map(image_data)
                        .map_err(dom);
                }
                a.require(2)?;
                rt.image_data_settings(a.value(2))?;
                return c
                    .create_image_data(a.long(0)?, a.long(1)?)
                    .map(image_data)
                    .map_err(dom);
            }
            "getImageData" => {
                a.require(4)?;
                rt.image_data_settings(a.value(4))?;
                return c
                    .get_image_data(a.long(0)?, a.long(1)?, a.long(2)?, a.long(3)?)
                    .map(image_data)
                    .map_err(dom);
            }
            "putImageData" => {
                let count = a.len();
                a.require(3)?;
                if count != 3 && count < 7 {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        &format!("Valid arities are: [3, 7], but {count} arguments provided."),
                    ));
                }
                let Value::Host(Host::ImageData(data)) = a.value(0) else {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        "parameter 1 is not of type 'ImageData'.",
                    ));
                };
                let data = data.borrow();
                if count == 3 {
                    c.put_image_data(&data, a.long(1)?, a.long(2)?)
                } else {
                    c.put_image_data_dirty(
                        &data,
                        a.long(1)?,
                        a.long(2)?,
                        a.long(3)?,
                        a.long(4)?,
                        a.long(5)?,
                        a.long(6)?,
                    )
                }
            }
            "setLineDash" => {
                a.require(1)?;
                let segments = a.value(0);
                if !matches!(segments, Value::Object(_)) {
                    return Err(type_error(
                        CONTEXT,
                        name,
                        "The provided value cannot be converted to a sequence.",
                    ));
                }
                let values = rt
                    .iterate(&segments)?
                    .iter()
                    .map(|value| rt.to_number(value))
                    .collect::<Result<Vec<_>, _>>()?;
                c.set_line_dash(&values)
            }
            "getLineDash" => {
                return Ok(Value::array(
                    c.get_line_dash().into_iter().map(Value::Number).collect(),
                ))
            }
            "getContextAttributes" => {
                let settings = c.get_context_attributes();
                return Ok(Value::record(
                    "CanvasRenderingContext2DSettings",
                    vec![
                        ("alpha", Value::Bool(settings.alpha)),
                        ("colorSpace", Value::str("srgb")),
                        ("desynchronized", Value::Bool(settings.desynchronized)),
                        (
                            "willReadFrequently",
                            Value::Bool(settings.will_read_frequently),
                        ),
                    ],
                ));
            }
            "isContextLost" => return Ok(Value::Bool(c.is_context_lost())),
            _ => unreachable!(),
        }
        undefined
    }))
}

fn numbers(a: &Args, count: usize) -> Result<Vec<f64>, Throw> {
    numbers_from(a, 0, count)
}

fn numbers_from(a: &Args, start: usize, count: usize) -> Result<Vec<f64>, Throw> {
    (start..start + count)
        .map(|index| a.number(index))
        .collect()
}

fn gradient(gradient: Option<CanvasGradient>) -> Value {
    gradient.map_or(Value::Null, |gradient| {
        Value::Host(Host::Gradient(gradient))
    })
}

/// A `CanvasImageSource` argument the runtime holds.
enum Source {
    Element(Element),
    Bitmap(div::canvas::CanvasImage),
}

impl Source {
    fn source(&self) -> div::canvas::CanvasImageSource<'_> {
        match self {
            Source::Element(element) => element.into(),
            Source::Bitmap(image) => image.into(),
        }
    }
}

/// A `CanvasImageSource` argument: a `<canvas>`, an `<img>` (loaded by Div
/// from a checked WPT file) or an `ImageBitmap`. Other image elements
/// (SVG `<image>`, `<video>`) are unsupported.
fn image_source(rt: &Rt, value: &Value, method: &str) -> Result<Source, Throw> {
    match value {
        Value::Host(Host::Bitmap(image)) => Ok(Source::Bitmap(image.clone())),
        Value::Host(Host::Element(element)) => {
            if HtmlCanvasElement::from_element(element).is_some() {
                return Ok(Source::Element(element.clone()));
            }
            let tag = element
                .local_name()
                .map_err(|error| Throw::unsupported(format!("{method} ({error:?})")))?
                .unwrap_or_default();
            if tag == "img" {
                if let Some(problem) = rt.image_resource_problem(element) {
                    return Err(problem);
                }
                return Ok(Source::Element(element.clone()));
            }
            Err(Throw::unsupported(format!("resource:<{tag}>")))
        }
        Value::Host(Host::ImageData(_)) | Value::Host(Host::Context2d(_)) => Err(type_error(
            CONTEXT,
            Box::leak(method.to_owned().into_boxed_str()),
            "The provided value is not of type '(CSSImageValue or HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'.",
        )),
        Value::Undefined | Value::Null | Value::Number(_) | Value::Str(_) | Value::Bool(_) => {
            Err(type_error(
                CONTEXT,
                Box::leak(method.to_owned().into_boxed_str()),
                "The provided value is not of type '(CSSImageValue or HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'.",
            ))
        }
        other => Err(Throw::unsupported(format!(
            "surface:{method}({})",
            other.kind()
        ))),
    }
}

// ----- results -----

/// Check a canvas page's results against `expected/canvas.tsv`: every
/// subtest's status and message must be what was recorded, and nothing
/// else may run. With `DIV_WPT_SCRIPT_RECORD` set, record them instead.
pub fn expect_canvas(page: &str, result: &super::PageResult) {
    if let Some(directory) = std::env::var_os("DIV_WPT_SCRIPT_RECORD") {
        super::record(std::path::Path::new(&directory), page, result);
        return;
    }
    let expected: Vec<&str> = expected()
        .lines()
        .filter(|line| line.split('\t').next() == Some(page))
        .collect();
    let observed = rows(page, result);
    let observed: Vec<&str> = observed.iter().map(String::as_str).collect();
    if expected != observed {
        panic!(
            "{page}: results differ from expected/{}\nexpected:\n  {}\nobserved:\n  {}",
            if std::env::var_os(super::resources::ROOT_VARIABLE).is_some() {
                "canvas-with-resources.tsv"
            } else {
                "canvas.tsv"
            },
            expected.join("\n  "),
            observed.join("\n  ")
        );
    }
}

/// The page's rows in `canvas.tsv`'s format, as `canvas.py` writes them.
fn rows(page: &str, result: &super::PageResult) -> Vec<String> {
    let clean = |text: &str| {
        let mut out = String::new();
        let mut gap = false;
        for c in text.chars() {
            if matches!(c, '\t' | '\r' | '\n') {
                if !gap {
                    out.push(' ');
                }
                gap = true;
            } else {
                out.push(c);
                gap = false;
            }
        }
        out
    };
    if result.subtests.is_empty() {
        let (status, reason) = match (&result.unsupported, &result.harness_error) {
            (Some(reason), _) if reason.starts_with("not-run:") => ("NOTRUN", reason.as_str()),
            (Some(reason), _) => ("UNSUPPORTED", reason.as_str()),
            (None, Some(error)) => ("NOSUBTEST", error.as_str()),
            (None, None) => ("NOSUBTEST", ""),
        };
        return vec![format!("{page}\t\t{status}\t{}", clean(reason))];
    }
    result
        .subtests
        .iter()
        .map(|(name, status)| {
            let (status, message) = match status {
                Status::NotRun => ("NOTRUN", ""),
                Status::Pass => ("PASS", ""),
                Status::Fail(message) => ("FAIL", message.as_str()),
                Status::Timeout => ("TIMEOUT", ""),
                // A resource file that was not there: not run, never passed.
                Status::Unsupported(reason) if reason.starts_with("not-run:") => {
                    ("NOTRUN", reason.as_str())
                }
                Status::Unsupported(reason) => ("UNSUPPORTED", reason.as_str()),
            };
            format!("{page}\t{}\t{status}\t{}", clean(name), clean(message))
        })
        .collect()
}

/// testharness.js's `assert_throws_dom` and `assert_throws_js`.
pub(super) fn assert_throws(rt: &Rt, name: &str, args: &[Value]) -> Res {
    let arg = |index: usize| args.get(index).cloned().unwrap_or_default();
    let expected = match (name, arg(0)) {
        ("assert_throws_js", Value::Host(Host::Constructor(constructor))) => constructor.to_owned(),
        ("assert_throws_js", other) => {
            return Err(Throw::unsupported(format!(
                "surface:assert_throws_js({})",
                other.kind()
            )))
        }
        (_, Value::Str(text)) => dom_name(&text)
            .ok_or_else(|| Throw::unsupported(format!("surface:assert_throws_dom({text})")))?
            .to_owned(),
        (_, other) => {
            return Err(Throw::unsupported(format!(
                "surface:assert_throws_dom({})",
                other.kind()
            )))
        }
    };
    let description = match args.get(2) {
        Some(Value::Str(text)) => format!("{text} "),
        _ => String::new(),
    };
    match rt.call(&arg(1), Value::Undefined, Vec::new()) {
        Ok(_) => Err(Throw::error(format!(
            "{name}: {description}function \"{}\" did not throw",
            "function"
        ))),
        Err(Throw::Unsupported(reason)) => Err(Throw::Unsupported(reason)),
        Err(Throw::Error(message)) => {
            let thrown = message.split(':').next().unwrap_or_default();
            let js = name == "assert_throws_js";
            let thrown_is_js = JS_ERRORS.contains(&thrown);
            if thrown == expected && js == thrown_is_js {
                Ok(Value::Undefined)
            } else {
                Err(Throw::error(format!(
                    "{name}: {description}function threw {message} but expected {expected}"
                )))
            }
        }
    }
}

const JS_ERRORS: &[&str] = &[
    "TypeError",
    "RangeError",
    "ReferenceError",
    "EvalError",
    "URIError",
];

/// A DOMException name, from its name or legacy code constant's name.
fn dom_name(text: &str) -> Option<&'static str> {
    const NAMES: &[(&str, &str)] = &[
        ("INDEX_SIZE_ERR", "IndexSizeError"),
        ("HIERARCHY_REQUEST_ERR", "HierarchyRequestError"),
        ("WRONG_DOCUMENT_ERR", "WrongDocumentError"),
        ("INVALID_CHARACTER_ERR", "InvalidCharacterError"),
        ("NOT_FOUND_ERR", "NotFoundError"),
        ("NOT_SUPPORTED_ERR", "NotSupportedError"),
        ("INVALID_STATE_ERR", "InvalidStateError"),
        ("SYNTAX_ERR", "SyntaxError"),
        ("INVALID_MODIFICATION_ERR", "InvalidModificationError"),
        ("NAMESPACE_ERR", "NamespaceError"),
        ("INVALID_ACCESS_ERR", "InvalidAccessError"),
        ("TYPE_MISMATCH_ERR", "TypeMismatchError"),
        ("SECURITY_ERR", "SecurityError"),
        ("NETWORK_ERR", "NetworkError"),
        ("ABORT_ERR", "AbortError"),
        ("QUOTA_EXCEEDED_ERR", "QuotaExceededError"),
        ("DATA_CLONE_ERR", "DataCloneError"),
    ];
    NAMES
        .iter()
        .find_map(|(legacy, name)| (text == *legacy || text == *name).then_some(*name))
        .or(match text {
            "EncodingError" => Some("EncodingError"),
            "NotAllowedError" => Some("NotAllowedError"),
            "OperationError" => Some("OperationError"),
            _ => None,
        })
}

/// `Math`.
pub(super) fn math_member(key: &str) -> Res {
    let constant = |value: f64| Ok(Value::Number(value));
    match key {
        "PI" => return constant(std::f64::consts::PI),
        "E" => return constant(std::f64::consts::E),
        "SQRT2" => return constant(std::f64::consts::SQRT_2),
        "SQRT1_2" => return constant(std::f64::consts::FRAC_1_SQRT_2),
        "LN2" => return constant(std::f64::consts::LN_2),
        "LN10" => return constant(std::f64::consts::LN_10),
        _ => {}
    }
    let name: &'static str = match key {
        "abs" => "abs",
        "floor" => "floor",
        "ceil" => "ceil",
        "round" => "round",
        "trunc" => "trunc",
        "sign" => "sign",
        "sqrt" => "sqrt",
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "atan" => "atan",
        "atan2" => "atan2",
        "pow" => "pow",
        "min" => "min",
        "max" => "max",
        "log" => "log",
        "exp" => "exp",
        "hypot" => "hypot",
        other => return Err(Throw::unsupported(format!("builtin:Math.{other}"))),
    };
    Ok(Value::function(name, move |rt, _, args| {
        let numbers = args
            .iter()
            .map(|value| rt.to_number(value))
            .collect::<Result<Vec<_>, _>>()?;
        let x = numbers.first().copied().unwrap_or(f64::NAN);
        let y = numbers.get(1).copied().unwrap_or(f64::NAN);
        Ok(Value::Number(match name {
            "abs" => x.abs(),
            "floor" => x.floor(),
            "ceil" => x.ceil(),
            // ECMAScript: the nearest integer, ties toward +∞; -0 stays.
            "round" => {
                if !x.is_finite() || x == 0.0 {
                    x
                } else if (-0.5..0.0).contains(&x) {
                    -0.0
                } else {
                    (x + 0.5).floor()
                }
            }
            "trunc" => x.trunc(),
            "sign" => {
                if x.is_nan() || x == 0.0 {
                    x
                } else {
                    x.signum()
                }
            }
            "sqrt" => x.sqrt(),
            "sin" => x.sin(),
            "cos" => x.cos(),
            "tan" => x.tan(),
            "atan" => x.atan(),
            "atan2" => x.atan2(y),
            "pow" => {
                // ECMAScript: 1 ** NaN and (±1) ** ±∞ are NaN.
                if y.is_nan() || (x.abs() == 1.0 && y.is_infinite()) {
                    f64::NAN
                } else {
                    x.powf(y)
                }
            }
            "min" | "max" => {
                let mut result = if name == "min" {
                    f64::INFINITY
                } else {
                    f64::NEG_INFINITY
                };
                for &value in &numbers {
                    if value.is_nan() {
                        result = f64::NAN;
                        break;
                    }
                    let better = if name == "min" {
                        value < result
                            || (value == 0.0 && result == 0.0 && value.is_sign_negative())
                    } else {
                        value > result
                            || (value == 0.0 && result == 0.0 && result.is_sign_negative())
                    };
                    if better {
                        result = value;
                    }
                }
                result
            }
            "log" => x.ln(),
            "exp" => x.exp(),
            _ => {
                if numbers.iter().any(|v| v.is_infinite()) {
                    f64::INFINITY
                } else {
                    numbers.iter().map(|v| v * v).sum::<f64>().sqrt()
                }
            }
        }))
    }))
}

/// Identity of the canvas hosts, as `===` compares them.
pub(super) fn same_canvas_host(a: &Host, b: &Host) -> Option<Result<bool, Throw>> {
    Some(Ok(match (a, b) {
        (Host::Context2d(x), Host::Context2d(y)) => {
            return Some(x.canvas().element().is_same_node(y.canvas().element()))
                .map(|result| result.map_err(|error| Throw::unsupported(format!("{error:?}"))))
        }
        (Host::ImageData(x), Host::ImageData(y)) | (Host::Pixels(x), Host::Pixels(y)) => {
            Rc::ptr_eq(x, y)
        }
        (Host::Gradient(x), Host::Gradient(y)) => x == y,
        (Host::Pattern(x), Host::Pattern(y)) => x == y,
        (Host::Path(x), Host::Path(y)) => Rc::ptr_eq(x, y),
        (Host::Math, Host::Math) => true,
        _ => return None,
    }))
}
