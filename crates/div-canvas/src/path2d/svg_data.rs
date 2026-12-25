use div_svg::{geometry::path_from_data, PathData};

use super::{CanvasPath, Path2D};

impl Path2D {
    /// Creates a path from SVG path data, like `new Path2D(d)`.
    /// If the data contains an error, the complete segments before it are kept.
    pub fn from_svg_path_data(d: &str) -> Self {
        let path = path_from_data(&PathData::parse(d));
        Self {
            path: CanvasPath::from_sk_path(&path),
        }
    }
}
