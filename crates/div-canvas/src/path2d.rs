//! `Path2D`: `blink::Path2D` (`modules/canvas/canvas2d/path_2d.h` and
//! `path_2d.cc`, Adobe and Chromium BSD licences) over [`CanvasPath`].
//!
//! A `Path2D` has no transform of its own: its coordinates are taken in the
//! context's user space when it is drawn, clipped or hit-tested. The string
//! constructor (SVG path data) is not here yet.

use crate::affine::AffineTransform;
use crate::{CanvasError, CanvasPath};

/// A `Path2D` object.
#[derive(Clone, Default)]
pub struct Path2D {
    path: CanvasPath,
}

impl Path2D {
    /// `new Path2D()`.
    pub fn new() -> Self {
        Self::default()
    }

    /// `new Path2D(path)`: a copy of `path`'s current path. The copy keeps
    /// neither fast form (`CanvasPath(const Path&)`), so a copied single line
    /// is stroked as a path, not with `drawLine`.
    pub fn from_path(path: &Path2D) -> Self {
        let mut source = path.path.clone();
        Self {
            path: CanvasPath::from_sk_path(&source.sk_path()),
        }
    }

    /// The path, for the `CanvasPath` methods (`moveTo`, `arc`, ...).
    pub fn path(&mut self) -> &mut CanvasPath {
        &mut self.path
    }

    pub(crate) fn canvas_path(&self) -> &CanvasPath {
        &self.path
    }

    /// `addPath(path, transform)`. A transform with a non-finite entry adds
    /// nothing; one whose aliases disagree throws a `TypeError`. `path` may
    /// be a copy of this path.
    pub fn add_path(
        &mut self,
        path: &Path2D,
        transform: &DomMatrix2DInit,
    ) -> Result<(), CanvasError> {
        let m = transform.validate_and_fixup()?;
        if m.iter().any(|v| !v.is_finite()) {
            return Ok(());
        }
        let source = path.path.clone().sk_path();
        let t = AffineTransform::new(m[0], m[1], m[2], m[3], m[4], m[5]);
        self.path.add_path(&source, &t);
        Ok(())
    }
}

/// A `DOMMatrix2DInit` dictionary: each member present or absent.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DomMatrix2DInit {
    pub a: Option<f64>,
    pub b: Option<f64>,
    pub c: Option<f64>,
    pub d: Option<f64>,
    pub e: Option<f64>,
    pub f: Option<f64>,
    pub m11: Option<f64>,
    pub m12: Option<f64>,
    pub m21: Option<f64>,
    pub m22: Option<f64>,
    pub m41: Option<f64>,
    pub m42: Option<f64>,
}

impl DomMatrix2DInit {
    /// "Validate and fixup (2D)": `[m11, m12, m21, m22, m41, m42]`, or a
    /// `TypeError` when a member and its alias are both present and differ
    /// (`SameValueZero`). Checked against Chromium by the `path2d-add-path`
    /// trace.
    pub(crate) fn validate_and_fixup(&self) -> Result<[f64; 6], CanvasError> {
        let pairs = [
            (self.a, self.m11, 1.0),
            (self.b, self.m12, 0.0),
            (self.c, self.m21, 0.0),
            (self.d, self.m22, 1.0),
            (self.e, self.m41, 0.0),
            (self.f, self.m42, 0.0),
        ];
        let mut out = [0.0; 6];
        for (slot, (short, long, default)) in out.iter_mut().zip(pairs) {
            if let (Some(x), Some(y)) = (short, long) {
                if !same_value_zero(x, y) {
                    return Err(CanvasError::Type);
                }
            }
            *slot = long.or(short).unwrap_or(default);
        }
        Ok(out)
    }
}

/// ECMAScript `SameValueZero` on numbers: `NaN` equals `NaN`, and `0` equals
/// `-0`.
fn same_value_zero(x: f64, y: f64) -> bool {
    (x.is_nan() && y.is_nan()) || x == y
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixup_fills_absent_members_and_rejects_disagreeing_aliases() {
        let identity = DomMatrix2DInit::default().validate_and_fixup().unwrap();
        assert_eq!(identity, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let init = DomMatrix2DInit {
            a: Some(2.0),
            m42: Some(5.0),
            ..Default::default()
        };
        assert_eq!(
            init.validate_and_fixup().unwrap(),
            [2.0, 0.0, 0.0, 1.0, 0.0, 5.0]
        );
        let disagree = DomMatrix2DInit {
            e: Some(1.0),
            m41: Some(2.0),
            ..Default::default()
        };
        assert_eq!(disagree.validate_and_fixup(), Err(CanvasError::Type));
        let same = DomMatrix2DInit {
            a: Some(f64::NAN),
            m11: Some(f64::NAN),
            b: Some(0.0),
            m12: Some(-0.0),
            ..Default::default()
        };
        assert!(same.validate_and_fixup().is_ok());
    }
}
