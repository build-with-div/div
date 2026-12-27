//! Chromium's values at real zoom.
//!
//! Above scale 1 the pinned Chromium oracle runs at real zoom
//! (`--force-device-scale-factor`, RFC 0010). It lays out in device pixels,
//! so font-relative lengths and text positions move by fractions of a CSS
//! pixel with the scale. Div does the same (RFC 0011).
//!
//! A test names its scale-1 value and a table of the values that differ from
//! it at other scales: (scale, case, phase, Chromium's value). The values are
//! in the text-oracle v2 receipts in build-with-div/div-fidelity-data
//! (`archive/docs/progress/evidence/{windows,linux}-text-oracle-v2.json`).

pub type Value = (f64, usize, &'static str, f64);

/// A value Div does not match yet: (scale, case, phase, Div's value). Div's
/// value is no evidence of what Chromium does. It is here so that a change of
/// the difference shows.
pub type Gap = (f64, usize, &'static str, f64);

pub struct RealZoom {
    values: &'static [Value],
    used: Vec<bool>,
    gaps: &'static [Gap],
    gaps_used: Vec<bool>,
    differences: Vec<String>,
}

impl RealZoom {
    pub fn new(values: &'static [Value], gaps: &'static [Gap]) -> Self {
        assert!(values.iter().all(|value| value.0 != 1.0));
        Self {
            values,
            used: vec![false; values.len()],
            gaps,
            gaps_used: vec![false; gaps.len()],
            differences: Vec::new(),
        }
    }

    /// Compare Div's value for `case` and `phase` at `scale` with Chromium's.
    pub fn check(&mut self, scale: f64, case: usize, phase: &str, scale_one: f32, div: f32) {
        let mut expected = f64::from(scale_one);
        for (value, used) in self.values.iter().zip(&mut self.used) {
            if value.0 == scale && value.1 == case && value.2 == phase {
                expected = value.3;
                *used = true;
            }
        }
        let div = f64::from(div);
        let mut gap = None;
        for (row, used) in self.gaps.iter().zip(&mut self.gaps_used) {
            if row.0 == scale && row.1 == case && row.2 == phase {
                gap = Some(row.3);
                *used = true;
            }
        }
        if div != gap.unwrap_or(expected) || gap == Some(expected) {
            self.differences.push(format!(
                "case {case} {phase} at {scale}: Div {div}, Chromium {expected}, gap {gap:?}"
            ));
        }
    }

    pub fn finish(self) {
        assert!(
            self.differences.is_empty(),
            "{}",
            self.differences.join("\n")
        );
        assert!(
            self.used.iter().chain(&self.gaps_used).all(|used| *used),
            "a listed value was not checked"
        );
    }
}
