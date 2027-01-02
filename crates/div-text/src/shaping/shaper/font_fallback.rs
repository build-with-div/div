//! Font fallback for characters that the first shaping has no glyph for (CSS
//! Fonts 4, section 5.3 "Cluster matching").
//!
//! The face is chosen for each grapheme cluster: the first face of the font's
//! list that supports it, else an installed font. Neighbours with the same face
//! are shaped together, so that they join and kern.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use unicode_segmentation::UnicodeSegmentation;

use super::{glyph_required_for_fallback, TextShaper};
use crate::emoji::{is_emoji, is_emoji_presentation_selector};
use crate::font::{Font, FontPlatformData};
use crate::shaping::clusters::part_of_run;
use crate::shaping::shape_result::{ShapeResult, ShapeResultRun, TextDirection};
use crate::shaping::steps;

type Face = Arc<FontPlatformData>;

/// The runs that take the place of what a result has for some characters.
pub(super) struct Replacement {
    /// The characters of the whole text.
    pub(super) characters: Range<usize>,
    /// Their runs, which count characters from the start of `characters`.
    pub(super) runs: Vec<ShapeResultRun>,
    pub(super) face: Face,
}

/// A grapheme cluster without a glyph for one of its characters.
struct Missing {
    characters: Range<usize>,
    bytes: Range<usize>,
    /// Whether a character of it needs a glyph; a line feed doesn't.
    painted: bool,
    /// Whether it is an emoji or a symbol like one.
    pictographic: bool,
}

/// The face for a cluster.
#[derive(Clone)]
enum Choice {
    /// A face of the font's list.
    Listed(Face),
    /// An installed font.
    Installed(Face),
}

impl Choice {
    fn face(&self) -> &Face {
        match self {
            Self::Listed(face) | Self::Installed(face) => face,
        }
    }

    fn is_same(&self, other: &Self) -> bool {
        matches!(self, Self::Listed(_)) == matches!(other, Self::Listed(_))
            && Arc::ptr_eq(self.face(), other.face())
    }
}

/// The text of adjacent clusters.
fn text_of<'a>(text: &'a str, clusters: &[Missing]) -> &'a str {
    match (clusters.first(), clusters.last()) {
        (Some(first), Some(last)) => &text[first.bytes.start..last.bytes.end],
        _ => "",
    }
}

/// For each character of the runs' text, whether a glyph is missing that
/// belongs to it.
fn characters_without_glyph(runs: &[ShapeResultRun], num_characters: usize) -> Vec<bool> {
    let mut missing = vec![false; num_characters];
    for run in runs {
        steps::add(1 + run.num_glyphs);
        for (glyph, &id) in run.glyphs.iter().enumerate() {
            if id != 0 {
                continue;
            }
            let character = match run.clusters.get(glyph) {
                Some(&cluster) => cluster,
                None if run.num_glyphs == run.num_characters => glyph,
                None => continue,
            };
            if character < run.num_characters {
                if let Some(missing) = missing.get_mut(run.start_index + character) {
                    *missing = true;
                }
            }
        }
    }
    missing
}

/// The grapheme clusters with a missing glyph, adjacent ones together.
fn missing_clusters(text: &str, missing: &[bool]) -> Vec<Vec<Missing>> {
    let mut groups: Vec<Vec<Missing>> = Vec::new();
    let mut start = 0;
    for (byte, cluster) in text.grapheme_indices(true) {
        let end = start + cluster.chars().count();
        steps::add(end - start);
        if missing[start..end].contains(&true) {
            let cluster = Missing {
                characters: start..end,
                bytes: byte..byte + cluster.len(),
                painted: cluster.chars().any(glyph_required_for_fallback),
                pictographic: cluster.chars().any(|character| {
                    is_emoji_presentation_selector(character)
                        || is_emoji(character)
                            && !matches!(character, '\u{200d}' | '\u{fe00}'..='\u{fe0f}')
                }),
            };
            match groups.last_mut() {
                Some(group)
                    if group
                        .last()
                        .is_some_and(|last| last.characters.end == start) =>
                {
                    group.push(cluster)
                }
                _ => groups.push(vec![cluster]),
            }
        }
        start = end;
    }
    groups
}

impl TextShaper {
    /// Shape again, in other faces, the grapheme clusters that have a missing
    /// glyph.
    pub(super) fn apply_font_fallback(
        &self,
        result: &mut ShapeResult,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) {
        let missing = characters_without_glyph(&result.runs, text.chars().count());
        if !missing.contains(&true) {
            return;
        }

        // The shaped segments, and the faces in the order they are tried: the
        // result's width depends on the order the runs are inserted.
        let mut segments: Vec<(usize, usize)> = result
            .runs
            .iter()
            .map(|run| (run.start_index, run.start_index + run.num_characters))
            .collect();
        segments.sort_unstable();
        let mut tried: Vec<Face> = result
            .runs
            .first()
            .map(|run| &run.font_data)
            .into_iter()
            .chain(font.fallback_list().iter().skip(1))
            .cloned()
            .collect();

        let mut replacements = Vec::new();
        // Texts without a painted character that no face has a glyph for.
        let mut hopeless = HashSet::new();
        for group in missing_clusters(text, &missing) {
            let group_text = text_of(text, &group);
            if !group.iter().any(|cluster| cluster.painted) {
                if hopeless.contains(group_text) {
                    continue;
                }
                match self.shape_unpainted(group_text, font, direction) {
                    Some((face, runs)) => replacements.push(Replacement {
                        characters: group[0].characters.start
                            ..group[group.len() - 1].characters.end,
                        runs,
                        face,
                    }),
                    None => {
                        hopeless.insert(group_text);
                    }
                }
                continue;
            }

            let choices = choose_faces(text, &group, font);
            let mut start = 0;
            while start < group.len() {
                let Some(choice) = &choices[start] else {
                    start += 1;
                    continue;
                };
                let same = choices[start..]
                    .iter()
                    .take_while(|other| other.as_ref().is_some_and(|other| other.is_same(choice)))
                    .count();
                let clusters = &group[start..start + same];
                start += same;
                if !tried.iter().any(|face| Arc::ptr_eq(face, choice.face())) {
                    tried.push(Arc::clone(choice.face()));
                }
                let shaped = self.shape_with_font_data(
                    text_of(text, clusters),
                    Arc::clone(choice.face()),
                    font.description(),
                    direction,
                );
                add_replacements(&mut replacements, clusters, choice, shaped);
            }
        }

        Self::replace_runs(result, replacements);
        Self::rebuild_character_data(result, text);
        result.width = width_after_fallback(result, &segments, &tried);
    }

    /// Shape text that paints nothing, such as a line feed, in the first face
    /// that has a glyph for it.
    fn shape_unpainted(
        &self,
        text: &str,
        font: &Font,
        direction: TextDirection,
    ) -> Option<(Face, Vec<ShapeResultRun>)> {
        let shape = |face: &Face| {
            let shaped =
                self.shape_with_font_data(text, Arc::clone(face), font.description(), direction);
            shaped
                .runs
                .iter()
                .any(|run| run.glyphs.iter().any(|&glyph| glyph != 0))
                .then(|| (Arc::clone(face), shaped.runs))
        };
        font.fallback_list()
            .iter()
            .skip(1)
            .find_map(shape)
            .or_else(|| {
                font.collection()
                    .fallback_for_text(text, font.description())
                    .and_then(|face| shape(&face))
            })
    }

    /// Put replacements, which are in the order of their characters and don't
    /// overlap, in the place of what `result` has for their characters.
    pub(super) fn replace_runs(result: &mut ShapeResult, replacements: Vec<Replacement>) {
        if replacements.is_empty() {
            return;
        }
        // Reuse the run buffer. Consume each input once and append its
        // surviving pieces behind the unprocessed runs, in the same order.
        let mut runs = std::collections::VecDeque::from(std::mem::take(&mut result.runs));
        for _ in 0..runs.len() {
            let run = runs.pop_front().expect("an original run remains");
            let end = run.start_index + run.num_characters;
            let first = replacements
                .partition_point(|replacement| replacement.characters.end <= run.start_index);
            let replaced = replacements[first..]
                .iter()
                .map(|replacement| &replacement.characters)
                .take_while(|characters| characters.start < end);
            let mut kept = run.start_index;
            let mut is_whole = true;
            for characters in replaced {
                steps::add(1);
                is_whole = false;
                if kept < characters.start {
                    let part = kept - run.start_index..characters.start - run.start_index;
                    runs.extend(part_of_run(&run, part, kept));
                }
                kept = characters.end;
            }
            if is_whole {
                runs.push_back(run);
            } else if kept < end {
                let part = kept - run.start_index..run.num_characters;
                runs.extend(part_of_run(&run, part, kept));
            }
        }
        // A replacement may cover several runs or produce several.
        // Size the result once the exact counts are known.
        let mut runs = Vec::from(runs);
        let additional: usize = replacements.iter().map(|r| r.runs.len()).sum();
        runs.shrink_to(runs.len() + additional);
        runs.reserve_exact(additional);
        for Replacement {
            characters,
            runs: new,
            face,
        } in replacements
        {
            runs.extend(new.into_iter().map(|run| ShapeResultRun {
                font_data: Arc::clone(&face),
                start_index: characters.start + run.start_index,
                ..run
            }));
        }
        Self::sort_runs(&mut runs, result.direction);
        result.runs = runs;
    }

    /// Runs are kept from left to right, the order they are painted in.
    pub(super) fn sort_runs(runs: &mut [ShapeResultRun], direction: TextDirection) {
        // For long paragraphs, sort indices instead of allocating
        // temporary storage for many full runs. Both sorts are stable.
        if runs.len() <= 32 {
            runs.sort_by_key(|run| run.start_index);
        } else if !runs.is_sorted_by_key(|run| run.start_index) {
            runs.sort_by_cached_key(|run| run.start_index);
        }
        if direction == TextDirection::Rtl {
            runs.reverse();
        }
    }
}

/// Take what `shaped` has for `clusters`. An installed font replaces only the
/// clusters it has glyphs for: a line feed between them stays as it was.
fn add_replacements(
    replacements: &mut Vec<Replacement>,
    clusters: &[Missing],
    choice: &Choice,
    mut shaped: ShapeResult,
) {
    let (Some(first), Some(last)) = (clusters.first(), clusters.last()) else {
        return;
    };
    if shaped.runs.is_empty() {
        return;
    }
    let start = first.characters.start;
    let missing = characters_without_glyph(&shaped.runs, last.characters.end - start);
    if matches!(choice, Choice::Listed(_)) || !missing.contains(&true) {
        replacements.push(Replacement {
            characters: start..last.characters.end,
            runs: shaped.runs,
            face: Arc::clone(choice.face()),
        });
        return;
    }
    shaped.runs.sort_by_key(|run| run.start_index);
    let is_drawn = |cluster: &Missing| {
        !missing[cluster.characters.start - start..cluster.characters.end - start].contains(&true)
    };
    for drawn in clusters.chunk_by(|a, b| is_drawn(a) == is_drawn(b)) {
        if !is_drawn(&drawn[0]) {
            continue;
        }
        let characters = drawn[0].characters.start..drawn[drawn.len() - 1].characters.end;
        let (from, to) = (characters.start - start, characters.end - start);
        let first = shaped
            .runs
            .partition_point(|run| run.start_index + run.num_characters <= from);
        let runs = shaped.runs[first..]
            .iter()
            .take_while(|run| run.start_index < to)
            .filter_map(|run| {
                let part_start = from.max(run.start_index);
                let part_end = to.min(run.start_index + run.num_characters);
                let part = part_start - run.start_index..part_end - run.start_index;
                part_of_run(run, part, part_start - from)
            })
            .collect();
        replacements.push(Replacement {
            characters,
            runs,
            face: Arc::clone(choice.face()),
        });
    }
}

/// Whether `face` has a glyph for each painted character of `cluster` and its
/// `unicode-range` leaves none of them out (CSS Fonts 4, section 4.5).
fn draws(face: &FontPlatformData, cluster: &str) -> bool {
    let source = face.source_info();
    let ranges = source
        .application_face()
        .map(|face| face.face_info().descriptor.unicode_ranges.as_slice())
        .unwrap_or_default();
    cluster
        .chars()
        .filter(|&character| glyph_required_for_fallback(character))
        .all(|character| {
            let in_range = ranges.is_empty()
                || ranges
                    .iter()
                    .any(|range| (range.start..=range.end).contains(&u32::from(character)));
            in_range && face.sk_font().unichar_to_glyph(character as i32) != 0
        })
}

/// The face for each of the adjacent clusters `group`, `None` where no font
/// has one. At least one of the clusters is painted.
fn choose_faces(text: &str, group: &[Missing], font: &Font) -> Vec<Option<Choice>> {
    let list = font.fallback_list();
    let mut choices: Vec<Option<Choice>> = group
        .iter()
        .map(|cluster| {
            let cluster = cluster.painted.then(|| &text[cluster.bytes.clone()])?;
            steps::add(cluster.len());
            list.iter()
                .skip(1)
                .find(|face| draws(face, cluster))
                .cloned()
                .map(Choice::Listed)
        })
        .collect();
    // What isn't painted stays with its neighbour, the one before it first.
    for index in 1..group.len() {
        if !group[index].painted {
            choices[index] = choices[index - 1].clone();
        }
    }
    for index in (1..group.len()).rev() {
        if !group[index - 1].painted && choices[index - 1].is_none() {
            choices[index - 1] = choices[index].clone();
        }
    }

    let mut start = 0;
    while start < group.len() {
        let unlisted = choices[start..]
            .iter()
            .take_while(|choice| choice.is_none())
            .count();
        if unlisted > 0 {
            let clusters = &group[start..start + unlisted];
            let faces = installed_faces(text, clusters, font);
            for (choice, face) in choices[start..].iter_mut().zip(faces) {
                *choice = face.map(Choice::Installed);
            }
        }
        start += unlisted.max(1);
    }
    choices
}

/// The installed fonts for adjacent clusters that no face of the font's list
/// supports: one font for all of them if there is one, else one for the
/// letters and one for the emoji next to them, else one for each cluster.
fn installed_faces(text: &str, clusters: &[Missing], font: &Font) -> Vec<Option<Face>> {
    let installed = |clusters: &[Missing]| {
        steps::add(clusters.len());
        font.collection()
            .fallback_for_text(text_of(text, clusters), font.description())
    };
    if let Some(face) = installed(clusters) {
        return vec![Some(face); clusters.len()];
    }
    let mut faces = Vec::with_capacity(clusters.len());
    for alike in clusters.chunk_by(|a, b| a.pictographic == b.pictographic || !b.painted) {
        if alike.len() < clusters.len() {
            if let Some(face) = installed(alike) {
                faces.extend(vec![Some(face); alike.len()]);
                continue;
            }
        }
        // A font chosen for a cluster draws all others it supports.
        let mut chosen: Vec<Face> = Vec::new();
        let mut unknown = HashSet::new();
        for cluster in alike {
            let cluster_text = &text[cluster.bytes.clone()];
            if !cluster.painted {
                faces.push(faces.last().cloned().flatten());
                continue;
            }
            let supports = |face: &&Face| {
                steps::add(1);
                cluster_text
                    .chars()
                    .filter(|&character| glyph_required_for_fallback(character))
                    .all(|character| face.sk_font().unichar_to_glyph(character as i32) != 0)
            };
            let mut face = chosen.iter().find(supports).cloned();
            if face.is_none() && !unknown.contains(cluster_text) {
                face = installed(std::slice::from_ref(cluster));
                match &face {
                    Some(face) => chosen.push(Arc::clone(face)),
                    None => {
                        unknown.insert(cluster_text);
                    }
                }
            }
            faces.push(face);
        }
    }
    faces
}

/// A result's width after font fallback. The runs of a shaped segment count
/// face by face, in the order the faces are tried, each face's in visual
/// order, before the runs of the next segment. Every run's width is rounded on
/// its own, so the order shows in the last digits.
fn width_after_fallback(result: &ShapeResult, segments: &[(usize, usize)], tried: &[Face]) -> f32 {
    let mut order: Vec<(usize, usize, i64, usize)> = result
        .runs
        .iter()
        .enumerate()
        .map(|(index, run)| {
            steps::add(1);
            let segment = segments.partition_point(|&(_, end)| end <= run.start_index);
            let face = tried
                .iter()
                .position(|face| Arc::ptr_eq(face, &run.font_data))
                .unwrap_or(tried.len());
            let start = run.start_index as i64;
            let scan = if run.direction == TextDirection::Rtl {
                -start
            } else {
                start
            };
            (segment, face, scan, index)
        })
        .collect();
    order.sort_unstable();
    ShapeResult::width_of_inserted_runs(order.iter().map(|&(.., index)| &result.runs[index]))
}
