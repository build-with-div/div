//! Which side of a turned element shows (CSS Transforms 2, section 5.2).

use crate::TransformMatrix;

impl TransformMatrix {
    /// Whether the viewer sees the back of a plane this matrix turns: its
    /// outline keeps its sense on the screen while space changes its own, or
    /// the other way round.
    pub fn shows_back(&self) -> bool {
        let at = |row: usize, column: usize| self.0[column * 4 + row];
        let minor = |rows: [usize; 3], columns: [usize; 3]| {
            let m = |row: usize, column: usize| at(rows[row], columns[column]);
            m(0, 0) * (m(1, 1) * m(2, 2) - m(1, 2) * m(2, 1))
                - m(0, 1) * (m(1, 0) * m(2, 2) - m(1, 2) * m(2, 0))
                + m(0, 2) * (m(1, 0) * m(2, 1) - m(1, 1) * m(2, 0))
        };
        let outline = minor([0, 1, 3], [0, 1, 3]);
        let space = at(2, 0) * minor([0, 1, 3], [1, 2, 3]) - at(2, 1) * minor([0, 1, 3], [0, 2, 3])
            + at(2, 2) * outline
            - at(2, 3) * minor([0, 1, 3], [0, 1, 2]);
        outline * space < 0.0
    }
}

#[cfg(test)]
mod tests {
    use crate::{transform_list_matrix, LengthValue, TransformList, TransformOperation as T};

    fn about(x: f32, y: f32, degrees: f32) -> T {
        T::Rotate3d {
            x,
            y,
            z: 0.0,
            degrees,
        }
    }

    #[test]
    fn half_a_turn_shows_the_back() {
        let back =
            |list: Vec<T>| transform_list_matrix(&TransformList(list), (100.0, 50.0)).shows_back();
        assert!(!back(vec![]));
        assert!(back(vec![about(0.0, 1.0, 180.0)]));
        assert!(back(vec![about(1.0, 0.0, 120.0)]));
        assert!(!back(vec![about(0.0, 1.0, 80.0)]));
        assert!(!back(vec![about(0.0, 1.0, 180.0), about(1.0, 0.0, 180.0)]));
        // A mirror image is still the front.
        assert!(!back(vec![T::Scale(-1.0, 1.0)]));
        assert!(back(vec![T::Scale3d(1.0, 1.0, -1.0)]));
        // Seen from close by, the edge shows before a quarter turn.
        assert!(!back(vec![
            T::Perspective(LengthValue::px(200.0)),
            about(0.0, 1.0, 60.0)
        ]));
        assert!(back(vec![
            T::Perspective(LengthValue::px(200.0)),
            about(0.0, 1.0, 100.0)
        ]));
    }
}
