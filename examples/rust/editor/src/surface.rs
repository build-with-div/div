//! The lines on the screen. Only the lines in view have elements, so the cost
//! of a key or a scroll doesn't grow with the text.

use crate::buffer::{Buffer, Position};
use crate::history::Selection;
use div::prelude::*;

/// A line's height, as in the style sheet, and the space before its text.
pub const LINE: f64 = 20.0;
const PADDING: f64 = 8.0;
/// Lines kept above and below the ones in view.
const OVERSCAN: usize = 8;

/// The elements the lines are drawn in.
#[derive(Clone)]
pub struct Parts {
    pub app: Element,
    pub gutter: Element,
    pub numbers: Element,
    pub scroller: Element,
    pub content: Element,
    pub back: Element,
    pub lines: Element,
    pub caret: Element,
    pub keys: Element,
}

struct Row {
    line: usize,
    element: Element,
    text: TextNode,
    shown: String,
    number: Element,
}

/// What is behind the text: a class, then left, top, width and height.
type Mark = (&'static str, [f64; 4]);

/// What a drawing shows besides the text.
pub struct Scene<'a> {
    pub buffer: &'a Buffer,
    pub selection: Selection,
    pub composed: Option<(Position, Position)>,
    pub found: &'a [(Position, Position)],
}

pub struct Surface {
    pub parts: Parts,
    pub document: Document,
    rows: Vec<Row>,
    marks: Vec<(Element, Mark)>,
    /// The widest line drawn so far, its padding included.
    width: f64,
    size: (f64, f64),
    digits: usize,
    blink: bool,
}

fn px(value: f64) -> String {
    format!("{value:.3}px")
}

fn child(document: &Document, parent: &Element, class: &str) -> Result<Element, Error> {
    let element = Element::create(document, "div")?;
    element.set_class(class)?;
    parent.append_child(&element)?;
    Ok(element)
}

impl Surface {
    pub fn new(document: Document, parts: Parts) -> Self {
        Self {
            parts,
            document,
            rows: Vec::new(),
            marks: Vec::new(),
            width: 0.0,
            size: (-1.0, -1.0),
            digits: 0,
            blink: false,
        }
    }

    /// Forget the widest line, for another text.
    pub fn reset(&mut self) {
        self.width = 0.0;
    }

    /// The number of lines that have an element.
    #[cfg(test)]
    pub fn drawn_lines(&self) -> usize {
        self.rows.len()
    }

    /// The size of the part of the text in view.
    pub fn view(&self) -> Result<(f64, f64), Error> {
        let metrics = self.parts.scroller.scroll_metrics()?;
        Ok(metrics.map_or((0.0, 0.0), |it| (it.client_width, it.client_height)))
    }

    /// Bring the elements in step with the text, and with `reveal` scroll the
    /// caret into view.
    pub fn draw(&mut self, scene: &Scene, reveal: bool) -> Result<(), Error> {
        self.resize(scene.buffer)?;
        let (view_width, view_height) = self.view()?;
        let mut left = self.parts.scroller.scroll_left()?;
        let mut top = self.parts.scroller.scroll_top()?;
        if reveal {
            let caret = scene.selection.head.line as f64 * LINE;
            let wanted = top.min(caret).max(caret + LINE - view_height).max(0.0);
            if wanted != top {
                self.parts.scroller.scroll_to(left, wanted)?;
                top = self.parts.scroller.scroll_top()?;
            }
        }
        self.draw_lines(scene.buffer, top, view_height)?;

        let origin = self.origin()?;
        let mut widest = self.width;
        for row in &self.rows {
            if !row.shown.is_empty() {
                let end = row.shown.len();
                for rect in row.text.range_client_rects(end..end)? {
                    widest = widest.max(f64::from(rect.x) - origin.0 + 2.0 * PADDING);
                }
            }
        }
        if widest > self.width {
            self.width = widest;
            self.resize(scene.buffer)?;
        }

        let head = scene.selection.head;
        let caret = self.x_of(head)?;
        if let Some(caret) = caret.filter(|_| reveal) {
            let wanted = if caret < left + PADDING {
                (caret - 4.0 * PADDING).max(0.0)
            } else if caret > left + view_width - 2.0 * PADDING {
                caret - view_width + 6.0 * PADDING
            } else {
                left
            };
            if wanted != left {
                self.parts.scroller.scroll_to(wanted, top)?;
                left = self.parts.scroller.scroll_left()?;
            }
        }
        // The caret's place is where the input method shows its candidates.
        let (x, y) = (caret.unwrap_or(left), head.line as f64 * LINE);
        for element in [&self.parts.caret, &self.parts.keys] {
            element.set_style("left", &px(x))?;
            element.set_style("top", &px(y))?;
        }
        if reveal {
            // Another animation of the same kind starts at its beginning, so
            // the caret doesn't blink while it moves.
            self.blink = !self.blink;
            let class = if self.blink { "blink-a" } else { "blink-b" };
            self.parts.caret.set_class(&format!("caret {class}"))?;
        }
        self.parts.numbers.set_style("top", &px(-top))?;
        self.draw_marks(scene)
    }

    /// The content's top left corner in the viewport.
    fn origin(&self) -> Result<(f64, f64), Error> {
        let rect = self.parts.content.bounding_rect()?;
        Ok(rect.map_or((0.0, 0.0), |it| (f64::from(it.x), f64::from(it.y))))
    }

    fn resize(&mut self, buffer: &Buffer) -> Result<(), Error> {
        let size = (self.width, buffer.len() as f64 * LINE);
        if size != self.size {
            self.size = size;
            self.parts.content.set_style("width", &px(size.0))?;
            self.parts.content.set_style("height", &px(size.1))?;
        }
        let digits = buffer.len().to_string().len().max(2);
        if digits != self.digits {
            self.digits = digits;
            let width = format!("calc({digits}ch + 28px)");
            self.parts.gutter.set_style("width", &width)?;
        }
        Ok(())
    }

    fn draw_lines(&mut self, buffer: &Buffer, top: f64, height: f64) -> Result<(), Error> {
        let first = ((top / LINE) as usize).saturating_sub(OVERSCAN);
        let last = (((top + height) / LINE).ceil() as usize + OVERSCAN).min(buffer.len());
        let wanted = first.min(last)..last;
        let (mut kept, mut spare): (Vec<Row>, Vec<Row>) = std::mem::take(&mut self.rows)
            .into_iter()
            .partition(|row| wanted.contains(&row.line));
        let mut has = vec![false; wanted.len()];
        for row in &kept {
            has[row.line - wanted.start] = true;
        }
        for line in wanted.clone().filter(|line| !has[line - wanted.start]) {
            let mut row = match spare.pop() {
                Some(row) => row,
                None => self.new_row()?,
            };
            row.line = line;
            let top = px(line as f64 * LINE);
            row.element.set_style("top", &top)?;
            row.number.set_style("top", &top)?;
            row.number.set_text(&(line + 1).to_string())?;
            kept.push(row);
        }
        for row in &mut kept {
            let text = buffer.line(row.line);
            if row.shown != text {
                row.text.set_data(text)?;
                text.clone_into(&mut row.shown);
            }
        }
        for row in spare {
            row.element.remove()?;
            row.number.remove()?;
        }
        kept.sort_by_key(|row| row.line);
        self.rows = kept;
        Ok(())
    }

    fn new_row(&self) -> Result<Row, Error> {
        let element = child(&self.document, &self.parts.lines, "line")?;
        let text = self.document.create_text_node("")?;
        element.append_node(text.clone())?;
        Ok(Row {
            line: 0,
            element,
            text,
            shown: String::new(),
            number: child(&self.document, &self.parts.numbers, "number")?,
        })
    }

    fn row(&self, line: usize) -> Option<&Row> {
        let first = self.rows.first()?.line;
        self.rows.get(line.checked_sub(first)?)
    }

    /// How far a place is from the content's left edge, if its line is drawn.
    pub fn x_of(&self, at: Position) -> Result<Option<f64>, Error> {
        let Some(row) = self.row(at.line) else {
            return Ok(None);
        };
        let rects = row.text.range_client_rects(at.column..at.column)?;
        let origin = self.origin()?.0;
        Ok(Some(
            rects
                .last()
                .map_or(PADDING, |rect| f64::from(rect.x) - origin),
        ))
    }

    /// The line at a height in the viewport.
    pub fn line_at(&self, buffer: &Buffer, y: f64) -> Result<usize, Error> {
        let line = (y - self.origin()?.1) / LINE;
        Ok((line.max(0.0) as usize).min(buffer.len() - 1))
    }

    /// The place on a drawn line nearest to a distance from the content's
    /// left edge.
    pub fn place_at(&self, buffer: &Buffer, line: usize, x: f64) -> Result<Position, Error> {
        let Some(row) = self.row(line).filter(|row| !row.shown.is_empty()) else {
            return Ok(Position::new(line, 0));
        };
        let origin = self.origin()?;
        let view = self.parts.scroller.bounding_rect()?;
        let point = (origin.0 + x, origin.1 + (line as f64 + 0.5) * LINE);
        let visible = view.is_some_and(|view| {
            let (left, top) = (f64::from(view.x), f64::from(view.y));
            (left..left + f64::from(view.width)).contains(&point.0)
                && (top..top + f64::from(view.height)).contains(&point.1)
        });
        if visible {
            let found = self
                .document
                .caret_position_from_point(point.0 as f32, point.1 as f32)?;
            if let Some(found) = found {
                let parent = found.node.parent()?;
                if parent.is_some_and(|it| matches!(it.is_same_node(&row.element), Ok(true))) {
                    return Ok(buffer.clamp(Position::new(line, found.offset)));
                }
            }
        }
        // Out of view nothing can be pointed at: search the line's edges.
        let stops = buffer.stops(line);
        let (mut low, mut high) = (0, stops.len() - 1);
        while low < high {
            let middle = (low + high) / 2;
            let edge = |stop: usize| self.x_of(Position::new(line, stops[stop]));
            let (here, next) = (edge(middle)?, edge(middle + 1)?);
            if x < (here.unwrap_or(0.0) + next.unwrap_or(0.0)) / 2.0 {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        Ok(Position::new(line, stops[low]))
    }

    /// The boxes behind a range on the drawn lines.
    fn boxes(&self, from: Position, to: Position) -> Result<Vec<[f64; 4]>, Error> {
        let mut boxes = Vec::new();
        let Some(first) = self.rows.first().map(|row| row.line) else {
            return Ok(boxes);
        };
        let origin = self.origin()?.0;
        let skipped = from.line.saturating_sub(first);
        let drawn = self.rows.iter().skip(skipped);
        for row in drawn.take_while(|row| row.line <= to.line) {
            let start = if row.line == from.line {
                from.column
            } else {
                0
            };
            let goes_on = row.line < to.line;
            let end = if goes_on { row.shown.len() } else { to.column };
            let top = row.line as f64 * LINE;
            let mut right = PADDING;
            if start < end {
                for rect in row.text.range_client_rects(start..end)? {
                    let left = f64::from(rect.x) - origin;
                    boxes.push([left, top, f64::from(rect.width), LINE]);
                    right = right.max(left + f64::from(rect.width));
                }
            } else if start > 0 {
                right = self.x_of(Position::new(row.line, start))?.unwrap_or(right);
            }
            if goes_on {
                // The line break is selected too.
                boxes.push([right, top, PADDING, LINE]);
            }
        }
        Ok(boxes)
    }

    fn draw_marks(&mut self, scene: &Scene) -> Result<(), Error> {
        let mut marks: Vec<Mark> = Vec::new();
        let selection = scene.selection;
        if selection.is_empty() {
            let top = selection.head.line as f64 * LINE;
            marks.push(("current", [0.0, top, 0.0, LINE]));
        }
        if let (Some(first), Some(last)) = (self.rows.first(), self.rows.last()) {
            let start = scene.found.partition_point(|it| it.0.line < first.line);
            for &(from, to) in scene.found[start..]
                .iter()
                .take_while(|it| it.0.line <= last.line)
            {
                marks.extend(self.boxes(from, to)?.into_iter().map(|it| ("found", it)));
            }
        }
        if !selection.is_empty() {
            let boxes = self.boxes(selection.from(), selection.to())?;
            marks.extend(boxes.into_iter().map(|it| ("selected", it)));
        }
        if let Some((from, to)) = scene.composed {
            let boxes = self.boxes(from, to)?;
            marks.extend(boxes.into_iter().map(|it| ("composed", it)));
        }

        while self.marks.len() > marks.len() {
            if let Some((element, _)) = self.marks.pop() {
                element.remove()?;
            }
        }
        for (index, mark) in marks.into_iter().enumerate() {
            let old = match self.marks.get(index) {
                Some((_, old)) => Some(*old),
                None => {
                    let element = child(&self.document, &self.parts.back, mark.0)?;
                    self.marks.push((element, mark));
                    None
                }
            };
            let element = &self.marks[index].0;
            if old == Some(mark) {
                continue;
            }
            if old.is_some_and(|old| old.0 != mark.0) {
                element.set_class(mark.0)?;
            }
            let (class, [left, top, width, height]) = mark;
            element.set_style("left", &px(left))?;
            element.set_style("top", &px(top))?;
            element.set_style("height", &px(height))?;
            if class == "current" {
                element.set_style("width", "100%")?;
            } else {
                element.set_style("width", &px(width))?;
            }
            self.marks[index].1 = mark;
        }
        Ok(())
    }
}
