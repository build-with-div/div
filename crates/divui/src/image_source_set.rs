//! Which file an `img` shows when `srcset`, `sizes` or a `picture` gives it
//! several (HTML Standard, "Images", from "Parsing a srcset attribute" to
//! "Selecting an image source").
//!
//! The standard leaves the last step to the browser. Div takes the file with
//! the lowest density that is at least the display's, and the one with the
//! highest density when none is. When the window has changed, a file that is
//! shown already and dense enough stays. Both are what pinned Chromium 147 does
//! (`tests/fidelity/fixtures/details-and-sources-v1`).

use div_style::media_query::{parse_media_query_list, MediaValues};
use div_style::{ContextualValue, LengthContext, StyleProperty, StyleValue};

/// One entry of a `srcset`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Candidate {
    pub url: String,
    descriptor: Descriptor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Descriptor {
    None,
    /// `480w`: how many pixels wide the file is.
    Width(u32),
    /// `2x`: how many of the file's pixels fill a CSS pixel.
    Density(f64),
}

/// A file and how many of its pixels fill a CSS pixel.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ChosenSource {
    pub url: String,
    pub density: f64,
}

fn is_space(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\x0c' | '\r')
}

/// "Parse a srcset attribute". An entry with an error is left out.
pub(crate) fn parse_srcset(input: &str) -> Vec<Candidate> {
    let mut candidates = Vec::new();
    let mut rest = input;
    loop {
        rest = rest.trim_start_matches(|c| is_space(c) || c == ',');
        if rest.is_empty() {
            return candidates;
        }
        let end = rest.find(is_space).unwrap_or(rest.len());
        let (url, after) = rest.split_at(end);
        rest = after;
        let descriptors = if url.ends_with(',') {
            Vec::new()
        } else {
            let (descriptors, after) = split_descriptors(rest);
            rest = after;
            descriptors
        };
        if let Some(descriptor) = read_descriptors(&descriptors) {
            candidates.push(Candidate {
                url: url.trim_end_matches(',').to_owned(),
                descriptor,
            });
        }
    }
}

/// The descriptors up to the comma that ends an entry, and what follows it.
/// Spaces and commas in parentheses belong to a descriptor.
fn split_descriptors(input: &str) -> (Vec<&str>, &str) {
    let mut descriptors = Vec::new();
    let mut start = None;
    let mut in_parentheses = false;
    for (at, character) in input.char_indices() {
        let ends = !in_parentheses && (is_space(character) || character == ',');
        if ends {
            descriptors.extend(start.take().map(|start| &input[start..at]));
            if character == ',' {
                return (descriptors, &input[at + 1..]);
            }
            continue;
        }
        start.get_or_insert(at);
        match character {
            '(' => in_parentheses = true,
            ')' => in_parentheses = false,
            _ => {}
        }
    }
    descriptors.extend(start.map(|start| &input[start..]));
    (descriptors, "")
}

/// The one descriptor an entry has, or `None` when they are an error. An `h`
/// is allowed beside a `w` and means nothing.
fn read_descriptors(descriptors: &[&str]) -> Option<Descriptor> {
    let (mut width, mut density, mut height) = (None, None, None);
    for descriptor in descriptors {
        let unit = descriptor.chars().next_back()?;
        let number = &descriptor[..descriptor.len() - unit.len_utf8()];
        match unit {
            'w' if width.is_none() && density.is_none() => width = Some(positive_integer(number)?),
            'x' if width.is_none() && density.is_none() && height.is_none() => {
                density = Some(float(number).filter(|density| *density >= 0.0)?);
            }
            'h' if height.is_none() && density.is_none() => {
                height = Some(positive_integer(number)?)
            }
            _ => return None,
        }
    }
    match (width, density, height) {
        (Some(width), _, _) => Some(Descriptor::Width(width)),
        (None, _, Some(_)) => None,
        (None, Some(density), None) => Some(Descriptor::Density(density)),
        (None, None, None) => Some(Descriptor::None),
    }
}

/// A "valid non-negative integer" that is not 0.
fn positive_integer(text: &str) -> Option<u32> {
    let digits = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    // A number too large for the type is as good as the largest.
    let value = digits.then(|| text.parse().unwrap_or(u32::MAX))?;
    (value != 0).then_some(value)
}

/// A "valid floating-point number": no `+`, and digits after a point.
fn float(text: &str) -> Option<f64> {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (number, exponent) = match unsigned.split_once(['e', 'E']) {
        Some((number, exponent)) => (number, Some(exponent)),
        None => (unsigned, None),
    };
    let valid = match number.split_once('.') {
        Some((whole, fraction)) => (whole.is_empty() || digits(whole)) && digits(fraction),
        None => digits(number),
    } && exponent
        .is_none_or(|exponent| digits(exponent.strip_prefix(['-', '+']).unwrap_or(exponent)));
    text.parse()
        .ok()
        .filter(|value: &f64| valid && value.is_finite())
}

/// "Parse a sizes attribute": the width in CSS pixels that the image will
/// have, by the first entry whose condition holds. `auto` is the width of
/// the image's box, which only a lazy image knows before it loads.
pub(crate) fn source_size(sizes: &str, environment: &MediaValues, auto: Option<f64>) -> f64 {
    let mut start = 0;
    let mut depth = 0_usize;
    let mut entries = Vec::new();
    for (at, character) in sizes.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                entries.push(&sizes[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    entries.push(&sizes[start..]);
    for entry in entries {
        let entry = entry.trim_matches(is_space);
        let (condition, size) = entry.split_at(last_value(entry));
        let size = if size.eq_ignore_ascii_case("auto") {
            auto
        } else {
            length(size, environment)
        };
        let Some(size) = size else { continue };
        let condition = condition.trim_matches(is_space);
        if condition.is_empty() || condition_holds(condition, environment) {
            return size;
        }
    }
    // 100vw.
    environment.width
}

/// Where the last value of an entry starts: a word, or a function with its
/// arguments.
fn last_value(entry: &str) -> usize {
    let mut end = entry.len();
    if entry.ends_with(')') {
        let mut depth = 0_usize;
        for (at, character) in entry.char_indices().rev() {
            match character {
                ')' => depth += 1,
                '(' => depth -= 1,
                _ => continue,
            }
            if depth == 0 {
                end = at;
                break;
            }
        }
    }
    entry[..end]
        .rfind(|c| is_space(c) || c == ')')
        .map_or(0, |at| at + 1)
}

/// A length that is not negative. A percentage has nothing to be of.
fn length(text: &str, environment: &MediaValues) -> Option<f64> {
    let font_size = environment.initial_font_size as f32;
    let viewport = (environment.width as f32, environment.height as f32);
    let context = LengthContext::without_font(font_size, font_size, viewport);
    let value = ContextualValue::from_checked(text).resolve(StyleProperty::Width, &context)?;
    let StyleValue::Length(length) = value else {
        return None;
    };
    let length = length.resolve(viewport, font_size, font_size);
    (length.is_fixed() && length.value() >= 0.0).then(|| f64::from(length.value()))
}

/// Whether a `<media-condition>` holds. A media type is not one.
fn condition_holds(condition: &str, environment: &MediaValues) -> bool {
    let lower = condition.to_ascii_lowercase();
    let negated = lower
        .strip_prefix("not")
        .is_some_and(|rest| rest.trim_start_matches(is_space).starts_with('('));
    (lower.starts_with('(') || negated)
        && parse_media_query_list(condition).list.matches(environment)
}

/// Whether a `source` with this `media` attribute can be taken.
pub(crate) fn media_matches(media: &str, environment: &MediaValues) -> bool {
    parse_media_query_list(media).list.matches(environment)
}

/// Whether Div reads the type of file that a `source` names in `type`, also
/// by one of the names that pinned Chromium 147 takes for PNG and JPEG
/// (`tests/fidelity/fixtures/details-and-sources-v1`). Parameters, such as
/// `codecs`, don't count.
pub(crate) fn is_supported_type(mime_type: &str) -> bool {
    let essence = mime_type.split(';').next().unwrap_or_default();
    let essence = essence.trim_matches(is_space).to_ascii_lowercase();
    essence.is_empty()
        || matches!(
            essence.as_str(),
            "image/png"
                | "image/x-png"
                | "image/apng"
                | "image/jpeg"
                | "image/jpg"
                | "image/pjpeg"
                | "image/gif"
                | "image/svg+xml"
        )
}

/// Add the `src` of an `img` to what its `srcset` lists, which it ends as
/// the file for a density of 1.
pub(crate) fn add_default(candidates: &mut Vec<Candidate>, src: &str) {
    let has_one = candidates
        .iter()
        .any(|candidate| match candidate.descriptor {
            Descriptor::Width(_) => true,
            Descriptor::Density(density) => density == 1.0,
            Descriptor::None => false,
        });
    if !src.is_empty() && !has_one {
        candidates.push(Candidate {
            url: src.to_owned(),
            descriptor: Descriptor::None,
        });
    }
}

/// The file for a display with this many device pixels to a CSS pixel, or
/// `shown`, the one that is there already, if that is dense enough.
pub(crate) fn choose(
    candidates: Vec<Candidate>,
    source_size: f64,
    device_pixel_ratio: f64,
    shown: Option<&str>,
) -> Option<ChosenSource> {
    let mut chosen: Option<ChosenSource> = None;
    for candidate in candidates {
        let density = match candidate.descriptor {
            Descriptor::None => 1.0,
            Descriptor::Density(density) => density,
            // For a size of 0, any file is infinitely dense.
            Descriptor::Width(width) => f64::from(width) / source_size,
        };
        if density >= device_pixel_ratio && shown == Some(candidate.url.as_str()) {
            return Some(ChosenSource {
                url: candidate.url,
                density,
            });
        }
        // The first of two files with one density stays.
        let better = chosen.as_ref().is_none_or(|chosen| {
            if chosen.density < device_pixel_ratio {
                density > chosen.density
            } else {
                density >= device_pixel_ratio && density < chosen.density
            }
        });
        if better {
            chosen = Some(ChosenSource {
                url: candidate.url,
                density,
            });
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(input: &str) -> Vec<(String, Descriptor)> {
        parse_srcset(input)
            .into_iter()
            .map(|candidate| (candidate.url, candidate.descriptor))
            .collect()
    }

    fn entry(url: &str, descriptor: Descriptor) -> (String, Descriptor) {
        (url.to_owned(), descriptor)
    }

    /// Worked out from the steps of "Parse a srcset attribute".
    #[test]
    fn a_srcset_parses_as_the_html_standard_says() {
        use Descriptor::{Density, None as Plain, Width};
        assert_eq!(parsed(""), []);
        assert_eq!(parsed(" , ,"), []);
        assert_eq!(parsed("a.png"), [entry("a.png", Plain)]);
        assert_eq!(
            parsed("a.png 1x, b.png 2x"),
            [entry("a.png", Density(1.0)), entry("b.png", Density(2.0))]
        );
        // A comma ends an address only at its end, and `data:` has one.
        assert_eq!(
            parsed("data:,a 1x, b.png, c.png\t480w ,d.png .5x"),
            [
                entry("data:,a", Density(1.0)),
                entry("b.png", Plain),
                entry("c.png", Width(480)),
                entry("d.png", Density(0.5)),
            ]
        );
        assert_eq!(
            parsed("a.png,b.png 2x"),
            [entry("a.png,b.png", Density(2.0))]
        );
        assert_eq!(parsed("a.png 100w 50h"), [entry("a.png", Width(100))]);
        for wrong in [
            "a.png 0w",
            "a.png +1w",
            "a.png 1.5w",
            "a.png 1x 2x",
            "a.png 1x 100w",
            "a.png 50h",
            "a.png -1x",
            "a.png +1x",
            "a.png 1.x",
            "a.png 2",
            "a.png 2X",
            "a.png (1x, 2x)",
            "a.png 100w 1x",
            "a.png 1x 50h",
            "a.png é",
        ] {
            assert_eq!(parsed(wrong), [], "{wrong}");
            assert_eq!(
                parsed(&format!("{wrong}, ok.png")),
                [entry("ok.png", Plain)],
                "{wrong}"
            );
        }
    }

    #[test]
    fn a_source_size_is_the_first_that_applies() {
        let environment = MediaValues::screen(1000.0, 500.0, 1.0);
        for (sizes, size) in [
            ("", 1000.0),
            ("300px", 300.0),
            ("50vw", 500.0),
            ("20em", 320.0),
            ("calc(100vw - 2rem)", 968.0),
            ("min(100vw, 40rem)", 640.0),
            ("(max-width: 600px) 100vw, 50vw", 500.0),
            ("(min-width: 600px) 480px, 100vw", 480.0),
            ("(min-width:600px)480px, 100vw", 480.0),
            (
                "(min-width: 600px) and (max-width: 1200px) calc(50vw - 10px), 9px",
                490.0,
            ),
            ("not (min-width: 600px) 1px, 2px", 2.0),
            // No condition, no length, or a length it cannot be.
            ("screen 1px, 2px", 2.0),
            ("(min-width: 600px), 2px", 2.0),
            ("50%, 2px", 2.0),
            ("-1px, 2px", 2.0),
            ("wide, 2px", 2.0),
            ("0", 0.0),
            ("auto, 40px", 40.0),
        ] {
            assert_eq!(source_size(sizes, &environment, None), size, "{sizes:?}");
        }
        assert_eq!(source_size("auto, 40px", &environment, Some(123.0)), 123.0);
    }

    fn chosen(srcset: &str, src: &str, size: f64, ratio: f64) -> Option<(String, f64)> {
        let mut candidates = parse_srcset(srcset);
        add_default(&mut candidates, src);
        choose(candidates, size, ratio, None).map(|chosen| (chosen.url, chosen.density))
    }

    #[test]
    fn the_display_chooses_the_density() {
        let choose = |srcset, src, ratio| chosen(srcset, src, 100.0, ratio).map(|own| own.0);
        assert_eq!(choose("", "", 1.0), None);
        assert_eq!(choose("", "a", 2.0).as_deref(), Some("a"));
        for (ratio, url) in [(1.0, "a"), (1.25, "b"), (2.0, "b"), (3.0, "b")] {
            assert_eq!(choose("b 2x", "a", ratio).as_deref(), Some(url), "{ratio}");
        }
        // `src` is left out beside a `1x` and beside widths.
        assert_eq!(choose("b 1x", "a", 1.0).as_deref(), Some("b"));
        assert_eq!(choose("b 50w, c 300w", "a", 1.0).as_deref(), Some("c"));
        // The first of two with one density.
        assert_eq!(choose("b 2x, c 2x", "a", 2.0).as_deref(), Some("b"));
        assert_eq!(
            chosen("b 400w, c 200w", "", 100.0, 1.0),
            Some(("c".into(), 2.0))
        );
        assert_eq!(
            chosen("b 400w", "", 0.0, 1.0),
            Some(("b".into(), f64::INFINITY))
        );
    }

    #[test]
    fn a_shown_file_stays_while_it_is_dense_enough() {
        let choose = |size, shown| {
            let candidates = parse_srcset("a 100w, b 400w, c 800w");
            choose(candidates, size, 1.0, Some(shown)).map(|chosen| (chosen.url, chosen.density))
        };
        assert_eq!(choose(400.0, "c"), Some(("c".into(), 2.0)));
        assert_eq!(choose(800.0, "b"), Some(("c".into(), 1.0)));
        assert_eq!(choose(400.0, "gone"), Some(("b".into(), 1.0)));
    }

    #[test]
    fn a_source_needs_a_type_that_div_reads() {
        for supported in [
            "",
            "image/png",
            "IMAGE/JPEG",
            " image/svg+xml ; charset=utf-8",
        ] {
            assert!(is_supported_type(supported), "{supported}");
        }
        for unknown in ["image/avif", "image/webp", "video/mp4", "png"] {
            assert!(!is_supported_type(unknown), "{unknown}");
        }
    }
}
