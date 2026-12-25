//! Resolve SVG 2 text positions in SVG user units. Only glyphs and their
//! advances are expressed in the scaled font's units.

use std::rc::Rc;

use div_dom::{AttributeNamespace, NodeId};
use div_style::{Direction, SvgDominantBaseline as Baseline, SvgTextAnchor, WhiteSpaceCollapse};
use div_svg::geometry::path_from_data;
use div_svg::length::{Axis, Length, LengthContext, Unit};
use div_svg::{Matrix, PathData, Rect};
use div_text::{FontDescription, ShapeResult, TextDirection, TextShaper};
use skia_safe::{ContourMeasure, ContourMeasureIter};

use super::super::{style::Viewport, Element, Painter};

#[derive(Clone, Copy, Default)]
struct Position {
    x: Option<f32>,
    y: Option<f32>,
    dx: Option<f32>,
    dy: Option<f32>,
    rotate: Option<f32>,
}

impl Position {
    fn absolute(self) -> bool {
        self.x.is_some() || self.y.is_some()
    }

    fn moves(self) -> bool {
        self.absolute() || self.dx.is_some() || self.dy.is_some()
    }
}

#[derive(Default)]
struct Lists {
    x: Vec<f32>,
    y: Vec<f32>,
    dx: Vec<f32>,
    dy: Vec<f32>,
    rotate: Vec<f32>,
    offset: usize,
}

impl Lists {
    fn apply(&mut self, pos: &mut Position) {
        let i = self.offset;
        pos.x = self.x.get(i).copied().or(pos.x);
        pos.y = self.y.get(i).copied().or(pos.y);
        pos.dx = self.dx.get(i).copied().or(pos.dx);
        pos.dy = self.dy.get(i).copied().or(pos.dy);
        pos.rotate = self
            .rotate
            .get(i)
            .or_else(|| self.rotate.last())
            .copied()
            .or(pos.rotate);
        self.offset += 1;
    }
}

struct Guide {
    contours: Vec<ContourMeasure>,
    length: f32,
    offset: f32,
}

impl Guide {
    fn at(&self, distance: f32) -> Option<(skia_safe::Point, skia_safe::Vector)> {
        let mut remaining = distance;
        if !(0.0..=self.length).contains(&remaining) {
            return None;
        }
        for contour in &self.contours {
            if remaining <= contour.length() {
                return contour.pos_tan(remaining);
            }
            remaining -= contour.length();
        }
        None
    }
}

type PathGuide = Option<Rc<Guide>>;

#[derive(Clone)]
struct Character<'a> {
    ch: char,
    owner: Element<'a>,
    path: PathGuide,
    position: Position,
    collapsible: bool,
}

struct Collect<'a> {
    chars: Vec<Character<'a>>,
    lists: Vec<Lists>,
}

impl<'a> Collect<'a> {
    fn add(&mut self, owner: Element<'a>, path: &PathGuide, text: &str, preserve: bool) {
        for ch in text.chars() {
            let white = matches!(ch, ' ' | '\t' | '\n' | '\r');
            let collapsible = white && !preserve;
            if collapsible && self.chars.last().is_none_or(|c| c.collapsible) {
                continue;
            }
            let mut position = Position::default();
            for list in &mut self.lists {
                list.apply(&mut position);
            }
            self.chars.push(Character {
                ch: if white { ' ' } else { ch },
                owner,
                path: path.clone(),
                position,
                collapsible,
            });
        }
    }
}

pub(super) struct Piece<'a> {
    pub owner: Element<'a>,
    pub shape: ShapeResult,
    pub transform: Matrix,
    pub cell: Rect,
}

struct Run<'a> {
    owner: Element<'a>,
    shape: ShapeResult,
    position: Position,
    path: PathGuide,
    ascent: f32,
    descent: f32,
    baseline: f32,
    anchor: f32,
}

fn same_path(a: &PathGuide, b: &PathGuide) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    }
}

fn length_list(text: Option<&str>, axis: Axis, context: &LengthContext) -> Vec<f32> {
    list(text, |item| {
        Length::parse(item).map(|length| length.resolve(axis, context))
    })
}

fn list(text: Option<&str>, parse: impl Fn(&str) -> Option<f32>) -> Vec<f32> {
    text.unwrap_or_default()
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|item| !item.is_empty())
        .map(|item| parse(item).filter(|n| n.is_finite()))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

impl<'a> Painter<'a> {
    fn text_guide(&self, node: NodeId, viewport: Viewport) -> PathGuide {
        let source = self.source;
        let (path, path_length) = if let Some(d) = source.attribute(node, "path") {
            (path_from_data(&PathData::parse(d)), None)
        } else {
            let target = source.by_id(source.href(node)?)?;
            if !source.is_shape(target) {
                return None;
            }
            let path = source.shape(target, viewport).path;
            let transform = super::super::to_sk_matrix(&source.transform(target, viewport));
            let path_length = source
                .attribute(target, "pathLength")
                .and_then(|n| n.parse::<f32>().ok());
            (path.with_transform(&transform), path_length)
        };
        let contours: Vec<_> = ContourMeasureIter::new(&path, false, None).collect();
        let length: f32 = contours.iter().map(ContourMeasure::length).sum();
        if length <= 0.0 || !length.is_finite() {
            return None;
        }
        let offset = source.length(node, "startOffset").map_or(0.0, |offset| {
            if offset.unit == Unit::Percent {
                offset.value * length / 100.0
            } else {
                let distance = offset.resolve(Axis::Horizontal, &source.context(node, viewport));
                distance * path_length.filter(|n| *n > 0.0).map_or(1.0, |n| length / n)
            }
        });
        Some(Rc::new(Guide {
            contours,
            length,
            offset,
        }))
    }

    fn text_characters(
        &self,
        result: &mut Collect<'a>,
        owner: &Element<'a>,
        viewport: Viewport,
        path: PathGuide,
        xml_preserve: bool,
    ) {
        let source = self.source;
        let node = owner.node;
        let context = source.context(node, viewport);
        let attr = |name| source.attribute(node, name);
        let xml_preserve = match source
            .doc
            .node(node)
            .attributes
            .get_ns(AttributeNamespace::Xml, "space")
            .map(String::as_str)
        {
            Some("preserve") => true,
            Some("default") => false,
            _ => xml_preserve,
        };
        let preserve = xml_preserve
            || matches!(
                source.style(node).white_space_collapse,
                WhiteSpaceCollapse::Preserve | WhiteSpaceCollapse::BreakSpaces
            );
        result.lists.push(Lists {
            x: length_list(attr("x"), Axis::Horizontal, &context),
            y: length_list(attr("y"), Axis::Vertical, &context),
            dx: length_list(attr("dx"), Axis::Horizontal, &context),
            dy: length_list(attr("dy"), Axis::Vertical, &context),
            rotate: list(attr("rotate"), |item| item.parse().ok()),
            offset: 0,
        });
        for child in source.doc.children(node) {
            if let Some(text) = &source.doc.node(child).text {
                result.add(*owner, &path, text, preserve);
                continue;
            }
            let name = source.name(child);
            if !matches!(name, "tspan" | "a" | "textPath") || !source.rendered(child) {
                continue;
            }
            let child = self.child(owner, child, owner.instance);
            let guide = if name == "textPath" {
                let Some(guide) = self.text_guide(child.node, viewport) else {
                    continue;
                };
                Some(guide)
            } else {
                path.clone()
            };
            self.text_characters(result, &child, viewport, guide, xml_preserve);
        }
        result.lists.pop();
    }

    pub(super) fn layout_text(
        &self,
        root: &Element<'a>,
        viewport: Viewport,
        scale: f32,
    ) -> Vec<Piece<'a>> {
        let mut collect = Collect {
            chars: Vec::new(),
            lists: Vec::new(),
        };
        self.text_characters(&mut collect, root, viewport, None, false);
        if collect.chars.last().is_some_and(|c| c.collapsible) {
            collect.chars.pop();
        }
        let chars = &collect.chars;
        let mut runs = Vec::new();
        let shaper = TextShaper::new();
        let mut pos = 0;
        while pos < chars.len() {
            let first = &chars[pos];
            let style = self.source.style(first.owner.node);
            let rtl = style.direction == Direction::Rtl;
            let direction = if rtl {
                TextDirection::Rtl
            } else {
                TextDirection::Ltr
            };
            let mut end = pos + 1;
            if first.position.rotate.unwrap_or_default() == 0.0 && first.path.is_none() {
                while let Some(next) = chars.get(end) {
                    if next.owner.node != first.owner.node
                        || next.position.moves()
                        || next.position.rotate.unwrap_or_default() != 0.0
                        || !same_path(&first.path, &next.path)
                    {
                        break;
                    }
                    end += 1;
                }
            }
            let text: String = chars[pos..end].iter().map(|c| c.ch).collect();
            let mut description = FontDescription::from_computed_style(style);
            description.size *= scale;
            description.letter_spacing *= scale;
            description.word_spacing *= scale;
            let font = self.source.doc.resolve_font(description);
            let (ascent, descent, x_height) = font.font_metrics().map_or((0.0, 0.0, 0.0), |m| {
                (m.ascent / scale, m.descent / scale, m.x_height / scale)
            });
            let baseline = match style.dominant_baseline {
                Baseline::Central => (ascent - descent) / 2.0,
                Baseline::Middle => x_height / 2.0,
                Baseline::TextBeforeEdge => ascent,
                Baseline::TextAfterEdge | Baseline::Ideographic => -descent,
                Baseline::Hanging => ascent * 0.8,
                Baseline::Mathematical => ascent * 0.5,
                _ => 0.0,
            };
            let anchor = match (style.text_anchor, rtl) {
                (SvgTextAnchor::Middle, _) => 0.5,
                (SvgTextAnchor::End, false) | (SvgTextAnchor::Start, true) => 1.0,
                _ => 0.0,
            };
            let shape = shaper.shape(&text, &font, direction);
            runs.push(Run {
                owner: first.owner,
                shape,
                position: first.position,
                path: first.path.clone(),
                ascent,
                descent,
                baseline,
                anchor,
            });
            pos = end;
        }
        place(runs, scale)
    }
}

fn place(runs: Vec<Run<'_>>, scale: f32) -> Vec<Piece<'_>> {
    let mut result = Vec::new();
    let (mut x, mut y) = (0.0, 0.0);
    let mut runs = runs.into_iter().peekable();
    let mut last_path = None;
    while let Some(first) = runs.next() {
        let path = first.path.clone();
        if !same_path(&path, &last_path) {
            if path.is_some() {
                x = 0.0;
                y = 0.0;
            } else if let Some(previous) = &last_path {
                if let Some((point, _)) = previous.at(previous.length) {
                    x = point.x;
                    y = point.y;
                }
            }
        }
        last_path = path.clone();
        let mut chunk = vec![first];
        while runs
            .peek()
            .is_some_and(|next| !next.position.absolute() && same_path(&path, &next.path))
        {
            chunk.push(runs.next().unwrap());
        }
        let start = &chunk[0];
        x = start.position.x.unwrap_or(x);
        y = start.position.y.unwrap_or(y);
        let advance = chunk
            .iter()
            .map(|r| r.shape.width() / scale + r.position.dx.unwrap_or_default())
            .sum::<f32>();
        let shift = start.anchor * advance;
        for run in chunk {
            x += run.position.dx.unwrap_or_default();
            y += run.position.dy.unwrap_or_default();
            let width = run.shape.width() / scale;
            let mut angle = run.position.rotate.unwrap_or_default();
            let (px, py) = if let Some(guide) = &path {
                let Some((point, tangent)) = guide.at(guide.offset + x - shift + width / 2.0)
                else {
                    x += width;
                    continue;
                };
                angle += tangent.y.atan2(tangent.x).to_degrees();
                let normal = y + run.baseline;
                (
                    point.x - width / 2.0 * tangent.x - normal * tangent.y,
                    point.y - width / 2.0 * tangent.y + normal * tangent.x,
                )
            } else {
                (x - shift, y + run.baseline)
            };
            x += width;
            let transform =
                Matrix::translate(px.into(), py.into()).then_apply(&Matrix::rotate(angle.into()));
            result.push(Piece {
                owner: run.owner,
                shape: run.shape,
                transform,
                cell: Rect::new(0.0, -run.ascent, width, run.ascent + run.descent),
            });
        }
    }
    result
}
