//! The boxes of a line that `vertical-align: top` and `bottom` align.
//!
//! What is in such a box moves with it (CSS 2.2, section 10.8.1, "aligned
//! subtree"): it makes the box taller, and the line only where the box does
//! not fit in it. A box with `top` or `bottom` in another one goes to the edge
//! of that one, as in Chromium 147 (the group `boxes` of
//! `tests/fidelity/fixtures/text-details-v1`).

use div_geometry::LayoutUnit;
use div_style::VerticalAlign;

/// How far something reaches over and under a baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Reach {
    pub(super) ascent: f32,
    pub(super) descent: f32,
}

impl Reach {
    /// Make room for `other`, whose baseline is `shift` under this one.
    fn take(&mut self, other: Reach, shift: f32) {
        self.ascent = self.ascent.max(other.ascent - shift);
        self.descent = self.descent.max(other.descent + shift);
    }

    /// Make room for a box that is aligned to the top or to the bottom.
    fn fit(&mut self, other: &AlignedBox) {
        let missing = other.reach.ascent + other.reach.descent - (self.ascent + self.descent);
        if missing > 0.0 {
            match other.is_top {
                true => self.descent += missing,
                false => self.ascent += missing,
            }
        }
    }
}

struct AlignedBox {
    reach: Reach,
    is_top: bool,
    /// The aligned box around it.
    around: Option<usize>,
}

#[derive(Default)]
pub(super) struct AlignedBoxes {
    all: Vec<AlignedBox>,
    /// For each open inline box, the aligned box that it is or is in, and how
    /// far that lowers its content.
    open: Vec<Option<(usize, f32)>>,
    /// For each inline box in the order they open, the aligned box it is.
    own: Vec<Option<usize>>,
}

impl AlignedBoxes {
    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The aligned box around what comes next on the line.
    fn around(&self) -> Option<(usize, f32)> {
        self.open.last().copied().flatten()
    }

    /// Whether what comes next is in an aligned box.
    pub(super) fn is_inside(&self) -> bool {
        self.around().is_some()
    }

    /// Something that `align` puts at the top or the bottom. Anything else is
    /// not taken.
    pub(super) fn add(&mut self, align: &VerticalAlign, reach: Reach) -> Option<usize> {
        let is_top = match align {
            VerticalAlign::Top => true,
            VerticalAlign::Bottom => false,
            _ => return None,
        };
        self.all.push(AlignedBox {
            reach,
            is_top,
            around: self.around().map(|(index, _)| index),
        });
        Some(self.all.len() - 1)
    }

    /// An inline box opens, whose content is `shift` under the baseline of
    /// `line`. Without `line` nothing is on the line.
    pub(super) fn open(
        &mut self,
        align: &VerticalAlign,
        reach: Reach,
        shift: f32,
        line: Option<&mut Reach>,
    ) {
        let is_aligned = matches!(align, VerticalAlign::Top | VerticalAlign::Bottom);
        let has_content = line.is_some();
        if let Some(line) = line.filter(|_| !is_aligned) {
            self.grow(line, reach, shift);
        }
        self.reopen(align, reach, shift, has_content);
    }

    /// An inline box goes on from the line before.
    pub(super) fn reopen(
        &mut self,
        align: &VerticalAlign,
        reach: Reach,
        shift: f32,
        has_content: bool,
    ) {
        let own = has_content.then(|| self.add(align, reach)).flatten();
        self.own.push(own);
        self.open
            .push(own.map(|own| (own, shift)).or(self.around()));
    }

    pub(super) fn close(&mut self) {
        self.open.pop();
    }

    /// Make the aligned box around it taller for something whose baseline is
    /// `shift` under the line's, or `line` if there is no such box.
    pub(super) fn grow(&mut self, line: &mut Reach, reach: Reach, shift: f32) {
        match self.around() {
            Some((index, base)) => self.all[index].reach.take(reach, shift - base),
            None => line.take(reach, shift),
        }
    }

    /// Everything is on the line: make each box as tall as those in it, and
    /// `line` as tall as the boxes.
    pub(super) fn resolve(&mut self, line: &mut Reach) {
        let mut inner: Vec<Vec<usize>> = vec![Vec::new(); self.all.len()];
        for (index, one) in self.all.iter().enumerate() {
            if let Some(around) = one.around {
                inner[around].push(index);
            }
        }
        // A box comes after the one around it.
        for index in (0..self.all.len()).rev() {
            let mut reach = self.all[index].reach;
            for &one in &inner[index] {
                reach.fit(&self.all[one]);
            }
            self.all[index].reach = reach;
        }
        for one in self.all.iter().filter(|one| one.around.is_none()) {
            line.fit(one);
        }
    }

    /// How far the inline box that opened as the `nth` moves down, or `None`
    /// for one that is not aligned to the top or the bottom.
    pub(super) fn shift(
        &self,
        nth: usize,
        baseline: LayoutUnit,
        height: LayoutUnit,
    ) -> Option<f32> {
        let one = &self.all[self.own.get(nth).copied().flatten()?];
        let around = match one.around {
            Some(around) => self.all[around].reach,
            None => Reach {
                ascent: baseline.to_f32(),
                descent: (height - baseline).to_f32(),
            },
        };
        Some(match one.is_top {
            true => one.reach.ascent - around.ascent,
            false => around.descent - one.reach.descent,
        })
    }

    /// The top and the bottom that something with `top` or `bottom` has, which
    /// is in the inline boxes `open`, counted as in [`AlignedBoxes::shift`].
    pub(super) fn edges(
        &self,
        open: &[usize],
        baseline: LayoutUnit,
        height: LayoutUnit,
    ) -> (LayoutUnit, LayoutUnit) {
        let own = |nth: &usize| self.own.get(*nth).copied().flatten();
        match open.iter().rev().find_map(own) {
            // The box moves with what is in it later.
            Some(around) => {
                let reach = self.all[around].reach;
                (
                    baseline - LayoutUnit::from_f32(reach.ascent),
                    baseline + LayoutUnit::from_f32(reach.descent),
                )
            }
            None => (LayoutUnit::zero(), height),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reach(ascent: f32, descent: f32) -> Reach {
        Reach { ascent, descent }
    }

    fn shifts(boxes: &AlignedBoxes, line: Reach) -> Vec<Option<f32>> {
        let unit = LayoutUnit::from_f32;
        (0..boxes.own.len())
            .map(|nth| boxes.shift(nth, unit(line.ascent), unit(line.ascent + line.descent)))
            .collect()
    }

    #[test]
    fn a_tall_child_moves_the_box_and_not_the_line() {
        let mut line = reach(13.0, 7.0);
        let mut boxes = AlignedBoxes::default();
        boxes.open(&VerticalAlign::Top, reach(13.0, 7.0), 0.0, Some(&mut line));
        boxes.open(
            &VerticalAlign::Baseline,
            reach(29.0, 11.0),
            0.0,
            Some(&mut line),
        );
        boxes.close();
        boxes.close();
        assert_eq!(line, reach(13.0, 7.0));
        boxes.resolve(&mut line);
        // The box is 40 high and starts where the line does.
        assert_eq!(line, reach(13.0, 27.0));
        assert_eq!(shifts(&boxes, line), [Some(16.0), None]);
    }

    #[test]
    fn a_box_in_an_aligned_box_goes_to_its_edge() {
        let mut line = reach(13.0, 7.0);
        let mut boxes = AlignedBoxes::default();
        boxes.open(&VerticalAlign::Top, reach(13.0, 7.0), 0.0, Some(&mut line));
        boxes.open(
            &VerticalAlign::Bottom,
            reach(33.0, 27.0),
            0.0,
            Some(&mut line),
        );
        boxes.resolve(&mut line);
        // The inner one makes the outer one 60 high, 53 of it over the baseline.
        assert_eq!(line, reach(13.0, 47.0));
        assert_eq!(shifts(&boxes, line), [Some(40.0), Some(-20.0)]);
    }
}
