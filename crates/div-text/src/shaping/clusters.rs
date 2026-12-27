//! Which characters the glyphs of a run belong to.
//!
//! A glyph's cluster is the first character it draws, counted from the start
//! of its run. The cluster ends where the next one of the run starts, or with
//! the run. HarfBuzz keeps the clusters of a run in order (cluster level
//! "monotone characters"): they ascend in a left-to-right run and descend in
//! a right-to-left run. [`glyph_range`] relies on that to find the glyphs of a
//! line without a walk over the whole run.

use std::ops::Range;
use std::sync::Arc;

use super::shape_result::ShapeResultRun;
use super::steps;

/// The first and the end glyph of the clusters that hold a character of
/// `start..end`, `(0, 0)` if there is none. `clusters` is not empty.
pub(super) fn glyph_range(
    clusters: &[usize],
    num_characters: usize,
    start: usize,
    end: usize,
) -> (usize, usize) {
    let (Some(&first), Some(&last)) = (clusters.first(), clusters.last()) else {
        return (0, 0);
    };
    let ascending = first <= last;
    // The number of glyphs before the clusters at or after `character`, in
    // the order of the characters.
    let glyphs_before = |character: usize| {
        if ascending {
            clusters.partition_point(|&cluster| {
                steps::add(1);
                cluster < character
            })
        } else {
            clusters.len()
                - clusters.partition_point(|&cluster| {
                    steps::add(1);
                    cluster >= character
                })
        }
    };
    let from_start = |glyphs: usize| {
        if ascending {
            clusters[glyphs]
        } else {
            clusters[clusters.len() - 1 - glyphs]
        }
    };
    // The cluster that holds `start` is the last one that begins at or
    // before it.
    let before = glyphs_before(start + 1);
    let from = if before == 0 {
        0
    } else if before == clusters.len() && num_characters <= start {
        return (0, 0);
    } else {
        glyphs_before(from_start(before - 1))
    };
    let to = glyphs_before(end);
    if from >= to {
        (0, 0)
    } else if ascending {
        (from, to)
    } else {
        (clusters.len() - to, clusters.len() - from)
    }
}

/// The part of `run` that draws its characters `characters`, which count from
/// the start of the run, or `None` if no glyph does. The part starts at the
/// character `start_index` of its text.
pub(super) fn part_of_run(
    run: &ShapeResultRun,
    characters: Range<usize>,
    start_index: usize,
) -> Option<ShapeResultRun> {
    let (from, to) =
        super::ShapeResult::glyph_range_for_char_range(run, characters.start, characters.end);
    if from >= to {
        return None;
    }
    steps::add(to - from);
    Some(ShapeResultRun {
        font_data: Arc::clone(&run.font_data),
        glyphs: run.glyphs[from..to].to_vec(),
        advance_units: run.advance_units[from..to].to_vec(),
        advances: run.advances[from..to].to_vec(),
        offsets: run.offsets[from..to].to_vec(),
        clusters: run
            .clusters
            .get(from..to)
            .unwrap_or_default()
            .iter()
            .map(|cluster| cluster.saturating_sub(characters.start))
            .collect(),
        start_index,
        num_characters: characters.len(),
        num_glyphs: to - from,
        direction: run.direction,
    })
}

/// One cluster of a run.
pub(super) struct Cluster {
    /// Its characters, counted from the start of the run.
    pub(super) characters: Range<usize>,
    /// The first of its glyphs.
    pub(super) first_glyph: usize,
    /// The sum of its glyphs' advances in px.
    advance: f32,
}

/// The clusters of a run in the order of their characters.
pub(super) fn clusters(run: &ShapeResultRun) -> Vec<Cluster> {
    let mut glyphs: Vec<(usize, usize)> = run
        .clusters
        .iter()
        .enumerate()
        .map(|(glyph, &cluster)| (cluster, glyph))
        .collect();
    steps::add(glyphs.len());
    glyphs.sort_unstable();
    let mut clusters: Vec<Cluster> = Vec::new();
    for (start, glyph) in glyphs {
        let advance = run.advances[glyph];
        match clusters.last_mut() {
            Some(last) if last.characters.start == start => last.advance += advance,
            last => {
                if let Some(last) = last {
                    last.characters.end = start;
                }
                clusters.push(Cluster {
                    characters: start..run.num_characters,
                    first_glyph: glyph,
                    advance,
                });
            }
        }
    }
    clusters
}

/// The advance in px of each of the first `count` characters of a text. The
/// characters of a cluster share its advance equally.
pub(super) fn character_advances(runs: &[ShapeResultRun], count: usize) -> Vec<f32> {
    let mut advances = vec![0.0; count];
    // Where runs overlap, the first one counts.
    for run in runs.iter().rev() {
        let end = (run.start_index + run.num_characters).min(count);
        let Some(characters) = advances.get_mut(run.start_index..end) else {
            continue;
        };
        steps::add(1 + characters.len());
        if run.num_glyphs == run.num_characters {
            characters.copy_from_slice(&run.advances[..characters.len()]);
            // Glyphs of a right-to-left run are in visual order.
            for (glyph, &cluster) in run.clusters.iter().enumerate().rev() {
                if let Some(advance) = characters.get_mut(cluster) {
                    *advance = run.advances[glyph];
                }
            }
            continue;
        }
        let total: f32 = run.advances.iter().sum();
        characters.fill(total / run.num_characters.max(1) as f32);
        for cluster in clusters(run) {
            let shared = cluster.advance / cluster.characters.len() as f32;
            let end = cluster.characters.end.min(characters.len());
            if let Some(characters) = characters.get_mut(cluster.characters.start..end) {
                characters.fill(shared);
            }
        }
    }
    advances
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`glyph_range`] by its definition: every glyph whose cluster overlaps
    /// the characters.
    fn by_definition(
        clusters: &[usize],
        num_characters: usize,
        start: usize,
        end: usize,
    ) -> (usize, usize) {
        let overlapping: Vec<usize> = (0..clusters.len())
            .filter(|&glyph| {
                let next = clusters
                    .iter()
                    .copied()
                    .filter(|&other| other > clusters[glyph])
                    .min()
                    .unwrap_or(num_characters);
                clusters[glyph] < end && next > start
            })
            .collect();
        match (overlapping.first(), overlapping.last()) {
            (Some(&first), Some(&last)) => (first, last + 1),
            _ => (0, 0),
        }
    }

    #[test]
    fn glyph_ranges_follow_their_definition() {
        let cases: [(&[usize], usize); 9] = [
            (&[0], 1),
            (&[0], 4),
            (&[0, 0, 0], 1),
            (&[0, 1, 2, 3, 4], 5),
            (&[0, 0, 2, 2, 5, 6, 6], 8),
            (&[1, 1, 3], 6),
            (&[4, 3, 2, 1, 0], 5),
            (&[6, 6, 5, 2, 2, 0, 0], 8),
            (&[3, 1, 1], 6),
        ];
        for (clusters, num_characters) in cases {
            for start in 0..=num_characters {
                for end in start..=num_characters {
                    assert_eq!(
                        glyph_range(clusters, num_characters, start, end),
                        by_definition(clusters, num_characters, start, end),
                        "{start}..{end} of {clusters:?}, {num_characters} characters"
                    );
                }
            }
        }
    }
}
