//! Grid track lists with `repeat()` and line names, and the shorthands
//! `grid-template` and `grid` (CSS Grid 2, sections 7 and 7.8).

use crate::shorthand::{initial, parts, Longhands, Part, Shorthand};
use crate::value_parts::{comma_list, function, non_negative};
use crate::{
    parse_value, GridRepetition, GridTemplateAreas, GridTrackBreadth, GridTrackComponent,
    GridTrackList, GridTrackSize, RendererStyleValue, StyleProperty, StyleValue,
};

/// `none | subgrid <line-names>* | <track-list>`
pub(crate) fn track_list(input: &str) -> Option<GridTrackList> {
    if input.eq_ignore_ascii_case("none") {
        return Some(GridTrackList::None);
    }
    let parts = parts(input);
    if parts.first()?.is("subgrid") {
        return subgrid(&parts[1..]);
    }
    components(&parts, true).map(GridTrackList::Tracks)
}

/// `[ <line-names> | repeat( [ <integer [1,∞]> | auto-fill ], <line-names>+ ) ]*`,
/// with one `auto-fill` at most.
fn subgrid(parts: &[Part]) -> Option<GridTrackList> {
    let mut before = Vec::new();
    let mut automatic: Option<(Vec<Vec<String>>, Vec<Vec<String>>)> = None;
    for part in parts {
        let mut names = Vec::new();
        if part.text.starts_with('[') {
            names.push(line_names(part)?);
        } else {
            let (name, body) = function(part.text)?;
            if name != "repeat" {
                return None;
            }
            let (count, repeated) = body.split_once(',')?;
            let count = count.trim();
            let repeated = crate::shorthand::parts(repeated)
                .iter()
                .map(line_names)
                .collect::<Option<Vec<_>>>()?;
            if repeated.is_empty() {
                return None;
            }
            if count.eq_ignore_ascii_case("auto-fill") {
                if automatic.replace((repeated, Vec::new())).is_some() {
                    return None;
                }
                continue;
            }
            let count = crate::literals_misc::integer(count).filter(|count| *count > 0)?;
            for _ in 0..count.min(4096) {
                names.extend(repeated.iter().cloned());
            }
        }
        match &mut automatic {
            Some((_, after)) => after.extend(names),
            None => before.extend(names),
        }
    }
    Some(match automatic {
        Some((repeated, after)) => GridTrackList::RepeatedSubgrid {
            before,
            repeated,
            after,
        },
        None => GridTrackList::Subgrid(before),
    })
}

/// `<track-size>+`, for the automatic tracks.
pub(crate) fn track_sizes(input: &str) -> Option<Vec<GridTrackSize>> {
    let parts = parts(input);
    if parts.is_empty() {
        return None;
    }
    parts.iter().map(|part| track(part)).collect()
}

/// `[a b]`
fn line_names(part: &Part) -> Option<Vec<String>> {
    let inner = part.text.strip_prefix('[')?.strip_suffix(']')?;
    parts(inner)
        .iter()
        .map(|name| {
            (name.is_ident() && !name.is("span") && !name.is("auto")).then(|| name.decoded())
        })
        .collect()
}

fn components(parts: &[Part], outer: bool) -> Option<Vec<GridTrackComponent>> {
    let mut result = Vec::new();
    let mut tracks = 0;
    let mut automatic = 0;
    let mut after_names = false;
    for part in parts {
        if part.text.starts_with('[') {
            if std::mem::replace(&mut after_names, true) {
                return None;
            }
            result.push(GridTrackComponent::LineNames(line_names(part)?));
            continue;
        }
        after_names = false;
        tracks += 1;
        if let Some((name, body)) = function(part.text) {
            if name == "repeat" {
                if !outer {
                    return None;
                }
                let (count, repeated) = body.split_once(',')?;
                let count = count.trim();
                let repetition = if count.eq_ignore_ascii_case("auto-fill") {
                    GridRepetition::AutoFill
                } else if count.eq_ignore_ascii_case("auto-fit") {
                    GridRepetition::AutoFit
                } else {
                    let count = crate::literals_misc::integer(count).filter(|count| *count > 0)?;
                    // Chromium's grid has at most ten million tracks; Div
                    // keeps the bound its other track reader has.
                    GridRepetition::Count(u32::try_from(count).ok()?.min(4096))
                };
                let inner = components(&crate::shorthand::parts(repeated), false)?;
                if !matches!(repetition, GridRepetition::Count(_)) {
                    automatic += 1;
                    if automatic > 1 || !inner.iter().all(fixed) {
                        return None;
                    }
                }
                result.push(GridTrackComponent::Repeat {
                    repetition,
                    tracks: inner,
                });
                continue;
            }
        }
        result.push(GridTrackComponent::Track(track(part)?));
    }
    // An automatic repetition stands beside fixed sizes only.
    let valid = automatic == 0
        || result.iter().all(|component| match component {
            GridTrackComponent::Repeat { tracks, .. } => tracks.iter().all(fixed),
            other => fixed(other),
        });
    (tracks > 0 && valid).then_some(result)
}

/// `<fixed-size>`: a definite length on at least one side.
fn fixed(component: &GridTrackComponent) -> bool {
    let definite = |breadth: &GridTrackBreadth| matches!(breadth, GridTrackBreadth::Length(_));
    match component {
        GridTrackComponent::LineNames(_) => true,
        GridTrackComponent::Track(GridTrackSize::Breadth(breadth)) => definite(breadth),
        GridTrackComponent::Track(GridTrackSize::MinMax { min, max }) => {
            definite(min) || definite(max)
        }
        GridTrackComponent::Repeat { .. } => false,
    }
}

fn breadth(text: &str) -> Option<GridTrackBreadth> {
    let text = text.to_ascii_lowercase();
    match text.as_str() {
        "auto" => Some(GridTrackBreadth::Auto),
        "min-content" => Some(GridTrackBreadth::MinContent),
        "max-content" => Some(GridTrackBreadth::MaxContent),
        _ => match text
            .strip_suffix("fr")
            .and_then(crate::literals_box::number)
        {
            Some(factor) => (factor >= 0.0).then_some(GridTrackBreadth::Flex(factor)),
            None => non_negative(&text).map(GridTrackBreadth::Length),
        },
    }
}

fn track(part: &Part) -> Option<GridTrackSize> {
    if part.text.starts_with('[') {
        return None;
    }
    let Some((name, body)) = function(part.text) else {
        return breadth(part.text).map(GridTrackSize::Breadth);
    };
    let arguments = parts(body);
    let arguments = comma_list(&arguments)?;
    match (name.as_str(), arguments.as_slice()) {
        ("minmax", [[min], [max]]) => {
            let min = breadth(min.text)?;
            if matches!(min, GridTrackBreadth::Flex(_)) {
                return None;
            }
            Some(GridTrackSize::MinMax {
                min,
                max: breadth(max.text)?,
            })
        }
        ("fit-content", [[limit]]) => Some(GridTrackSize::Breadth(GridTrackBreadth::FitContent(
            non_negative(limit.text)?,
        ))),
        // A calculation.
        _ => breadth(part.text).map(GridTrackSize::Breadth),
    }
}

fn text(parts: &[Part]) -> String {
    let words: Vec<_> = parts.iter().map(|part| part.text).collect();
    words.join(" ")
}

/// `none | <rows> / <columns> | [ <names>? <string> <size>? <names>? ]+
/// [ / <columns> ]?`
pub(crate) fn grid_template(_shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let value = text(all);
    if value.eq_ignore_ascii_case("none") {
        return Ok(vec![
            initial(P::GridTemplateAreas),
            initial(P::GridTemplateRows),
            initial(P::GridTemplateColumns),
        ]);
    }
    let slash = all.iter().position(|part| part.is("/"));
    let (rows, columns) = match slash {
        Some(slash) => (&all[..slash], Some(text(&all[slash + 1..]))),
        None => (all, None),
    };
    let columns = match columns {
        Some(columns) => (
            P::GridTemplateColumns,
            parse_value(P::GridTemplateColumns, &columns)?,
        ),
        None => initial(P::GridTemplateColumns),
    };
    if !rows.iter().any(Part::is_string) {
        if slash.is_none() {
            return Err(format!("`{value}` for `grid-template` needs a `/`"));
        }
        return Ok(vec![
            initial(P::GridTemplateAreas),
            (
                P::GridTemplateRows,
                parse_value(P::GridTemplateRows, &text(rows))?,
            ),
            columns,
        ]);
    }
    let invalid = || format!("invalid literal `{value}` for `grid-template`");
    let mut strings = Vec::new();
    let mut tracks: Vec<GridTrackComponent> = Vec::new();
    // Whether the last string still takes a size.
    let mut open = false;
    for part in rows {
        if part.is_string() {
            if std::mem::replace(&mut open, true) {
                tracks.push(GridTrackComponent::Track(GridTrackSize::auto()));
            }
            strings.push(part.decoded());
        } else if let Some(names) = line_names(part) {
            if std::mem::replace(&mut open, false) {
                tracks.push(GridTrackComponent::Track(GridTrackSize::auto()));
            }
            // The names after a row and before the next one are one line's.
            match tracks.last_mut() {
                Some(GridTrackComponent::LineNames(line)) => line.extend(names),
                _ => tracks.push(GridTrackComponent::LineNames(names)),
            }
        } else {
            if !std::mem::replace(&mut open, false) {
                return Err(invalid());
            }
            tracks.push(GridTrackComponent::Track(track(part).ok_or_else(invalid)?));
        }
    }
    if open {
        tracks.push(GridTrackComponent::Track(GridTrackSize::auto()));
    }
    let areas: GridTemplateAreas =
        crate::literals_components::areas(&strings).ok_or_else(invalid)?;
    Ok(vec![
        (
            P::GridTemplateAreas,
            StyleValue::Renderer(RendererStyleValue::GridTemplateAreas(areas)),
        ),
        (
            P::GridTemplateRows,
            StyleValue::Renderer(RendererStyleValue::GridTemplateRows(GridTrackList::Tracks(
                tracks,
            ))),
        ),
        columns,
    ])
}

/// `<grid-template> | <rows> / [ auto-flow && dense? ] <auto-columns>? |
/// [ auto-flow && dense? ] <auto-rows>? / <columns>`
pub(crate) fn grid(_shorthand: Shorthand, all: &[Part]) -> Result<Longhands, String> {
    use StyleProperty as P;
    let slash = all.iter().position(|part| part.is("/"));
    let flows = |parts: &[Part]| parts.iter().any(|part| part.is("auto-flow"));
    let Some((slash, true)) = slash.map(|slash| (slash, flows(all))) else {
        let mut declarations = grid_template(Shorthand::GridTemplate, all)?;
        declarations.extend([
            initial(P::GridAutoFlow),
            initial(P::GridAutoRows),
            initial(P::GridAutoColumns),
        ]);
        return Ok(declarations);
    };
    let (before, after) = (&all[..slash], &all[slash + 1..]);
    let by_row = flows(before);
    let (automatic, explicit) = if by_row {
        (before, after)
    } else {
        (after, before)
    };
    // `auto-flow` and `dense` stand first, in either order.
    let keywords = automatic
        .iter()
        .take_while(|part| part.is("auto-flow") || part.is("dense"))
        .count();
    let dense = automatic[..keywords].iter().any(|part| part.is("dense"));
    if keywords != 1 + usize::from(dense) || flows(explicit) || flows(&automatic[keywords..]) {
        return Err(format!("invalid literal `{}` for `grid`", text(all)));
    }
    let flow = match (by_row, dense) {
        (true, false) => "row",
        (true, true) => "row dense",
        (false, false) => "column",
        (false, true) => "column dense",
    };
    let (rows, columns, auto_sizes, auto_other) = if by_row {
        (
            P::GridTemplateColumns,
            P::GridTemplateRows,
            P::GridAutoRows,
            P::GridAutoColumns,
        )
    } else {
        (
            P::GridTemplateRows,
            P::GridTemplateColumns,
            P::GridAutoColumns,
            P::GridAutoRows,
        )
    };
    let sizes = &automatic[keywords..];
    Ok(vec![
        initial(P::GridTemplateAreas),
        (rows, parse_value(rows, &text(explicit))?),
        initial(columns),
        (P::GridAutoFlow, parse_value(P::GridAutoFlow, flow)?),
        if sizes.is_empty() {
            initial(auto_sizes)
        } else {
            (auto_sizes, parse_value(auto_sizes, &text(sizes))?)
        },
        initial(auto_other),
    ])
}
