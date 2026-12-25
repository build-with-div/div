//! The board's model: shapes in world coordinates, a camera, the gesture in
//! progress and the undo history. It knows nothing of Div; `main.rs` feeds it
//! pointer, wheel and key input and draws it on a 2D context.

/// The tool the toolbar has chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Rectangle,
    Ellipse,
    Line,
    Pen,
    Text,
}

impl Tool {
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => "Select (V)",
            Tool::Rectangle => "Rectangle (R)",
            Tool::Ellipse => "Ellipse (O)",
            Tool::Line => "Line (L)",
            Tool::Pen => "Pen (P)",
            Tool::Text => "Text (T)",
        }
    }

    /// The toolbar button's id.
    pub fn id(self) -> &'static str {
        match self {
            Tool::Select => "tool-select",
            Tool::Rectangle => "tool-rectangle",
            Tool::Ellipse => "tool-ellipse",
            Tool::Line => "tool-line",
            Tool::Pen => "tool-pen",
            Tool::Text => "tool-text",
        }
    }

    pub fn from_key(key: char) -> Option<Tool> {
        Some(match key.to_ascii_lowercase() {
            'v' => Tool::Select,
            'r' => Tool::Rectangle,
            'o' => Tool::Ellipse,
            'l' => Tool::Line,
            'p' => Tool::Pen,
            't' => Tool::Text,
            _ => return None,
        })
    }
}

/// What a shape is. Rectangles, ellipses and lines keep two points (start
/// and end); a pen stroke keeps every point; a text keeps its top left
/// corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rectangle,
    Ellipse,
    Line,
    Pen,
    Text,
}

/// A text's font size in world units.
pub const TEXT_SIZE: f64 = 20.0;
/// A text line's height in world units.
pub const TEXT_LINE: f64 = TEXT_SIZE * 1.25;

#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub kind: Kind,
    pub points: Vec<(f64, f64)>,
    pub color: &'static str,
    /// A text's characters.
    pub text: String,
    /// A text's advance width in world units, measured by the canvas.
    pub width: f64,
}

impl Shape {
    /// The bounding box: left, top, right, bottom.
    pub fn bounds(&self) -> (f64, f64, f64, f64) {
        if self.kind == Kind::Text {
            let (x, y) = self.points[0];
            return (x, y, x + self.width.max(2.0), y + TEXT_LINE);
        }
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for &(x, y) in &self.points {
            b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
        }
        b
    }

    /// Whether the world point is on the shape, within `tolerance`.
    /// Rectangles and ellipses count their inside; lines and strokes only
    /// their path.
    pub fn hit(&self, x: f64, y: f64, tolerance: f64) -> bool {
        match self.kind {
            Kind::Rectangle | Kind::Text => {
                let (l, t, r, b) = self.bounds();
                x >= l - tolerance && x <= r + tolerance && y >= t - tolerance && y <= b + tolerance
            }
            Kind::Ellipse => {
                let (l, t, r, b) = self.bounds();
                let (cx, cy) = ((l + r) / 2.0, (t + b) / 2.0);
                let rx = (r - l) / 2.0 + tolerance;
                let ry = (b - t) / 2.0 + tolerance;
                let (dx, dy) = ((x - cx) / rx, (y - cy) / ry);
                dx * dx + dy * dy <= 1.0
            }
            Kind::Line | Kind::Pen => {
                if self.points.len() == 1 {
                    let (px, py) = self.points[0];
                    return (x - px).hypot(y - py) <= tolerance;
                }
                self.points
                    .windows(2)
                    .any(|w| segment_distance((x, y), w[0], w[1]) <= tolerance)
            }
        }
    }

    fn translate(&mut self, dx: f64, dy: f64) {
        for point in &mut self.points {
            point.0 += dx;
            point.1 += dy;
        }
    }

    /// Too small to keep: a click without a drag, or an empty text.
    fn is_degenerate(&self) -> bool {
        if self.kind == Kind::Text {
            return self.text.is_empty();
        }
        let (l, t, r, b) = self.bounds();
        (r - l) < 2.0 && (b - t) < 2.0
    }
}

fn segment_distance(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / length).clamp(0.0, 1.0)
    };
    (p.0 - (a.0 + t * dx)).hypot(p.1 - (a.1 + t * dy))
}

/// The gesture between a button press and its release.
#[derive(Debug, Clone, PartialEq)]
enum Drag {
    /// Drawing the last shape.
    Creating,
    /// Moving the selected shape; `moved` once the history has a snapshot.
    Moving { last: (f64, f64), moved: bool },
    /// Panning the view; `last` is in screen coordinates.
    Panning { last: (f64, f64) },
}

pub const COLORS: [&str; 5] = ["#1e1e1e", "#e03131", "#2f9e44", "#1971c2", "#f08c00"];

pub struct Board {
    pub shapes: Vec<Shape>,
    pub tool: Tool,
    pub color: &'static str,
    pub selected: Option<usize>,
    /// The text being typed.
    pub editing: Option<usize>,
    /// screen = world * zoom + offset.
    pub zoom: f64,
    pub offset: (f64, f64),
    drag: Option<Drag>,
    undo: Vec<Vec<Shape>>,
    redo: Vec<Vec<Shape>>,
    /// What `redo` held before the last snapshot, for a gesture that turns
    /// out to change nothing.
    cleared_redo: Vec<Vec<Shape>>,
    /// Something changed since the last draw.
    pub dirty: bool,
    /// The board's size in CSS pixels and its device pixel ratio.
    pub view: (f64, f64, f64),
}

impl Default for Board {
    fn default() -> Self {
        Board {
            shapes: Vec::new(),
            tool: Tool::Rectangle,
            color: COLORS[0],
            selected: None,
            editing: None,
            zoom: 1.0,
            offset: (0.0, 0.0),
            drag: None,
            undo: Vec::new(),
            redo: Vec::new(),
            cleared_redo: Vec::new(),
            dirty: true,
            view: (1200.0, 748.0, 1.0),
        }
    }
}

pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 10.0;

impl Board {
    pub fn to_world(&self, (x, y): (f64, f64)) -> (f64, f64) {
        (
            (x - self.offset.0) / self.zoom,
            (y - self.offset.1) / self.zoom,
        )
    }

    #[cfg(test)]
    fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    fn snapshot(&mut self) {
        self.undo.push(self.shapes.clone());
        self.cleared_redo = std::mem::take(&mut self.redo);
    }

    /// Takes the last snapshot back: nothing changed since.
    fn cancel_snapshot(&mut self) {
        self.undo.pop();
        self.redo = std::mem::take(&mut self.cleared_redo);
    }

    /// Selects nothing, which ends a move of the selected shape.
    pub fn deselect(&mut self) {
        self.selected = None;
        if matches!(self.drag, Some(Drag::Moving { .. })) {
            self.drag = None;
        }
        self.dirty = true;
    }

    pub fn set_tool(&mut self, tool: Tool) {
        self.commit_text();
        self.tool = tool;
        if tool != Tool::Select {
            self.deselect();
        }
        self.dirty = true;
    }

    pub fn set_color(&mut self, color: &'static str) {
        self.color = color;
        if let Some(index) = self.selected {
            if self.shapes[index].color != color {
                self.snapshot();
                self.shapes[index].color = color;
            }
        }
        self.dirty = true;
    }

    /// A button press at a screen point. `button` is the DOM's
    /// `MouseEvent.button`: 0 main, 1 middle.
    pub fn pointer_down(&mut self, screen: (f64, f64), button: i32) {
        self.commit_text();
        let world = self.to_world(screen);
        if button == 1 {
            self.drag = Some(Drag::Panning { last: screen });
            return;
        }
        if button != 0 {
            return;
        }
        let kind = match self.tool {
            Tool::Select => {
                let tolerance = 6.0 / self.zoom;
                let hit = (0..self.shapes.len())
                    .rev()
                    .find(|&i| self.shapes[i].hit(world.0, world.1, tolerance));
                self.selected = hit;
                self.drag = Some(match hit {
                    Some(_) => Drag::Moving {
                        last: world,
                        moved: false,
                    },
                    None => Drag::Panning { last: screen },
                });
                self.dirty = true;
                return;
            }
            Tool::Rectangle => Kind::Rectangle,
            Tool::Ellipse => Kind::Ellipse,
            Tool::Line => Kind::Line,
            Tool::Pen => Kind::Pen,
            Tool::Text => {
                self.snapshot();
                self.shapes.push(Shape {
                    kind: Kind::Text,
                    points: vec![(world.0, world.1 - TEXT_LINE / 2.0)],
                    color: self.color,
                    text: String::new(),
                    width: 0.0,
                });
                self.editing = Some(self.shapes.len() - 1);
                self.dirty = true;
                return;
            }
        };
        self.snapshot();
        let points = if kind == Kind::Pen {
            vec![world]
        } else {
            vec![world, world]
        };
        self.shapes.push(Shape {
            kind,
            points,
            color: self.color,
            text: String::new(),
            width: 0.0,
        });
        self.drag = Some(Drag::Creating);
        self.dirty = true;
    }

    pub fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    pub fn pointer_move(&mut self, screen: (f64, f64)) {
        let world = self.to_world(screen);
        match self.drag.clone() {
            None => return,
            Some(Drag::Creating) => {
                let shape = self.shapes.last_mut().expect("the shape being drawn");
                if shape.kind == Kind::Pen {
                    shape.points.push(world);
                } else {
                    shape.points[1] = world;
                }
            }
            Some(Drag::Moving { last, moved }) => {
                let Some(index) = self.selected else {
                    self.drag = None;
                    return;
                };
                if !moved {
                    self.snapshot();
                }
                self.shapes[index].translate(world.0 - last.0, world.1 - last.1);
                self.drag = Some(Drag::Moving {
                    last: world,
                    moved: true,
                });
            }
            Some(Drag::Panning { last }) => {
                self.offset.0 += screen.0 - last.0;
                self.offset.1 += screen.1 - last.1;
                self.drag = Some(Drag::Panning { last: screen });
            }
        }
        self.dirty = true;
    }

    pub fn pointer_up(&mut self) {
        if self.drag.take() == Some(Drag::Creating)
            && self.shapes.last().is_some_and(Shape::is_degenerate)
        {
            self.shapes.pop();
            self.cancel_snapshot();
        }
        self.dirty = true;
    }

    /// A wheel turn at a screen point: zooms about that point.
    pub fn wheel(&mut self, screen: (f64, f64), delta_y: f64) {
        let world = self.to_world(screen);
        let zoom = (self.zoom * (-delta_y * 0.0015).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
        self.zoom = zoom;
        self.offset = (screen.0 - world.0 * zoom, screen.1 - world.1 * zoom);
        self.dirty = true;
    }

    /// The board's new size in CSS pixels and device pixel ratio.
    pub fn resize(&mut self, width: f64, height: f64, scale: f64) {
        if self.view != (width, height, scale) {
            self.view = (width, height, scale);
            self.dirty = true;
        }
    }

    pub fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.offset = (0.0, 0.0);
        self.dirty = true;
    }

    /// Adds a typed character to the text being edited.
    pub fn type_char(&mut self, c: char) {
        if let Some(index) = self.editing {
            self.shapes[index].text.push(c);
            self.dirty = true;
        }
    }

    pub fn backspace(&mut self) {
        if let Some(index) = self.editing {
            self.shapes[index].text.pop();
            self.dirty = true;
        }
    }

    /// The text being edited, to measure.
    pub fn editing_text(&self) -> Option<&str> {
        self.editing.map(|index| self.shapes[index].text.as_str())
    }

    pub fn set_editing_width(&mut self, width: f64) {
        if let Some(index) = self.editing {
            self.shapes[index].width = width;
        }
    }

    /// Ends typing; an empty text is dropped with its history entry.
    pub fn commit_text(&mut self) {
        if let Some(index) = self.editing.take() {
            if self.shapes[index].is_degenerate() {
                self.shapes.remove(index);
                self.cancel_snapshot();
            }
            self.dirty = true;
        }
    }

    pub fn undo(&mut self) {
        self.commit_text();
        if let Some(shapes) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.shapes, shapes));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        self.commit_text();
        if let Some(shapes) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.shapes, shapes));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.drag = None;
        if self.selected.is_some_and(|i| i >= self.shapes.len()) {
            self.selected = None;
        }
        self.dirty = true;
    }

    pub fn delete_selected(&mut self) {
        if self.editing.is_some() {
            return;
        }
        if let Some(index) = self.selected {
            self.deselect();
            self.snapshot();
            self.shapes.remove(index);
        }
    }

    pub fn clear(&mut self) {
        // The shape being typed or drawn is done first.
        self.commit_text();
        self.pointer_up();
        if !self.shapes.is_empty() {
            self.snapshot();
            self.shapes.clear();
            self.deselect();
        }
    }

    /// A one-line status for the toolbar.
    pub fn status(&self) -> String {
        format!(
            "{} shape{} · zoom {:.0}%",
            self.shapes.len(),
            if self.shapes.len() == 1 { "" } else { "s" },
            self.zoom * 100.0
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_moving_and_undo() {
        let mut board = Board::default();
        board.pointer_down((10.0, 10.0), 0);
        board.pointer_move((50.0, 40.0));
        board.pointer_up();
        assert_eq!(board.shapes.len(), 1);
        assert_eq!(board.shapes[0].points, vec![(10.0, 10.0), (50.0, 40.0)]);

        board.set_tool(Tool::Select);
        board.pointer_down((20.0, 20.0), 0);
        board.pointer_move((30.0, 25.0));
        board.pointer_up();
        assert_eq!(board.shapes[0].points, vec![(20.0, 15.0), (60.0, 45.0)]);

        board.undo();
        assert_eq!(board.shapes[0].points, vec![(10.0, 10.0), (50.0, 40.0)]);
        board.undo();
        assert!(board.shapes.is_empty());
        board.redo();
        assert_eq!(board.shapes.len(), 1);
    }

    #[test]
    fn typing_a_text_and_an_empty_one() {
        let mut board = Board::default();
        board.set_tool(Tool::Text);
        board.pointer_down((50.0, 60.0), 0);
        for c in "Hi!".chars() {
            board.type_char(c);
        }
        board.backspace();
        board.set_editing_width(18.0);
        board.commit_text();
        assert_eq!(board.shapes.len(), 1);
        assert_eq!(board.shapes[0].text, "Hi");
        assert!(board.shapes[0].hit(60.0, 60.0, 0.0));

        board.pointer_down((300.0, 300.0), 0);
        board.pointer_down((400.0, 300.0), 0);
        board.commit_text();
        assert_eq!(board.shapes.len(), 1, "empty texts are dropped");
        board.undo();
        assert!(board.shapes.is_empty());
    }

    #[test]
    fn a_click_without_a_drag_draws_nothing() {
        let mut board = Board::default();
        board.pointer_down((10.0, 10.0), 0);
        board.pointer_up();
        assert!(board.shapes.is_empty());
        assert!(!board.can_undo());
    }

    fn draw_rectangle(board: &mut Board, at: f64) {
        board.pointer_down((at, at), 0);
        board.pointer_move((at + 20.0, at + 20.0));
        board.pointer_up();
    }

    #[test]
    fn losing_the_selection_ends_its_move() {
        let lose: [fn(&mut Board); 4] = [
            Board::delete_selected,
            Board::deselect,
            Board::clear,
            |board| board.set_tool(Tool::Rectangle),
        ];
        for lose in lose {
            let mut board = Board::default();
            draw_rectangle(&mut board, 10.0);
            board.set_tool(Tool::Select);
            board.pointer_down((20.0, 20.0), 0);
            lose(&mut board);
            assert!(!board.is_dragging());
            let shapes = board.shapes.clone();
            board.pointer_move((40.0, 40.0));
            assert_eq!(board.shapes, shapes);
        }
    }

    #[test]
    fn clearing_ends_what_is_being_drawn_or_typed() {
        for tool in [Tool::Rectangle, Tool::Text] {
            let mut board = Board::default();
            draw_rectangle(&mut board, 10.0);
            board.set_tool(tool);
            board.pointer_down((100.0, 100.0), 0);
            board.clear();
            board.pointer_move((140.0, 140.0));
            board.type_char('a');
            board.commit_text();
            board.pointer_up();
            assert!(board.shapes.is_empty());
            board.undo();
            assert_eq!(board.shapes.len(), 1);
        }
    }

    #[test]
    fn a_click_that_draws_nothing_keeps_the_redo_history() {
        for tool in [Tool::Rectangle, Tool::Text] {
            let mut board = Board::default();
            draw_rectangle(&mut board, 10.0);
            draw_rectangle(&mut board, 50.0);
            board.undo();
            board.undo();
            board.set_tool(tool);
            board.pointer_down((5.0, 5.0), 0);
            board.pointer_up();
            board.redo();
            board.redo();
            assert_eq!(board.shapes.len(), 2);
        }
        // A click that draws something still ends the redo history.
        let mut board = Board::default();
        draw_rectangle(&mut board, 10.0);
        board.undo();
        draw_rectangle(&mut board, 50.0);
        let shapes = board.shapes.clone();
        board.redo();
        assert_eq!(board.shapes, shapes);
    }

    #[test]
    fn panning_and_zooming_keep_the_point_under_the_cursor() {
        let mut board = Board::default();
        board.set_tool(Tool::Select);
        board.pointer_down((100.0, 100.0), 0);
        board.pointer_move((130.0, 90.0));
        board.pointer_up();
        assert_eq!(board.offset, (30.0, -10.0));
        let before = board.to_world((200.0, 150.0));
        board.wheel((200.0, 150.0), -300.0);
        assert!(board.zoom > 1.0);
        let after = board.to_world((200.0, 150.0));
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
    }
}
