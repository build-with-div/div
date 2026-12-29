//! The properties that tie an animation to scrolling (CSS Scroll-driven
//! Animations 1): `animation-timeline`, `animation-range`,
//! `scroll-timeline`, `view-timeline` and `timeline-scope`.

use crate::css_animations::{list, renderer, AnimationListItem, AnimationName};
use crate::shorthand::{Longhands, Part, Shorthand};
use crate::value_parts::{comma_list, function, keyword, length_percentage};
use crate::{
    AnimationAttachmentRange, AnimationList, LengthValue, RendererStyleValue as R,
    StyleProperty as P, StyleValue, TimelineAxis, TimelineNamedRange, TimelineRangeOffset,
    ViewTimelineInset,
};

/// The scroll container a `scroll()` timeline follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TimelineScroller {
    /// The nearest ancestor that is a scroll container.
    Nearest,
    /// The document's viewport.
    Root,
    /// The element itself.
    Own,
}

/// One item of `animation-timeline`.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum AnimationTimelineValue {
    /// `auto`: time.
    Auto,
    /// `none`: no timeline, so the animation has no effect.
    None,
    /// A `scroll-timeline` or `view-timeline` with this name.
    Named(String),
    /// `scroll()`.
    Scroll {
        scroller: TimelineScroller,
        axis: TimelineAxis,
    },
    /// `view()`.
    View {
        axis: TimelineAxis,
        inset: ViewTimelineInset,
    },
}

impl AnimationListItem for AnimationTimelineValue {
    fn initial() -> Self {
        Self::Auto
    }
}

/// One item of `animation-range-start` or `animation-range-end`; `None` is
/// `normal`. An offset without a range name counts from the start of the
/// whole timeline, which is its `cover` range.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AnimationRangeEdge(pub Option<TimelineRangeOffset>);

impl AnimationListItem for AnimationRangeEdge {
    fn initial() -> Self {
        Self(None)
    }
}

impl AnimationRangeEdge {
    /// The range from `start` to `end`.
    pub fn range(start: Self, end: Self) -> AnimationAttachmentRange {
        AnimationAttachmentRange {
            start: start.0,
            end: end.0,
        }
    }
}

impl AnimationListItem for TimelineAxis {
    fn initial() -> Self {
        Self::Block
    }
}

impl AnimationListItem for ViewTimelineInset {
    fn initial() -> Self {
        Self::default()
    }
}

/// `timeline-scope`: the timeline names of descendants that the element's
/// whole subtree can use.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TimelineScope {
    #[default]
    None,
    Names(Vec<String>),
}

impl TimelineScope {
    /// Whether the scope holds `name`.
    pub fn contains(&self, name: &str) -> bool {
        match self {
            Self::None => false,
            Self::Names(names) => names.iter().any(|other| other == name),
        }
    }
}

#[cfg(feature = "constructor-tokens")]
mod tokens {
    use super::*;
    use crate::constructor_tokens::{ConstructorTokens, Unsupported};
    use proc_macro2::TokenStream;
    use quote::quote;

    impl ConstructorTokens for TimelineAxis {
        fn constructor_tokens(&self, root: &TokenStream) -> Result<TokenStream, Unsupported> {
            Ok(match self {
                Self::Block => quote!(#root::TimelineAxis::Block),
                Self::Inline => quote!(#root::TimelineAxis::Inline),
                Self::X => quote!(#root::TimelineAxis::X),
                Self::Y => quote!(#root::TimelineAxis::Y),
            })
        }
    }

    impl ConstructorTokens for TimelineRangeOffset {
        fn constructor_tokens(&self, root: &TokenStream) -> Result<TokenStream, Unsupported> {
            let name = match self.name {
                TimelineNamedRange::Cover => quote!(Cover),
                TimelineNamedRange::Contain => quote!(Contain),
                TimelineNamedRange::Entry => quote!(Entry),
                TimelineNamedRange::EntryCrossing => quote!(EntryCrossing),
                TimelineNamedRange::Exit => quote!(Exit),
                TimelineNamedRange::ExitCrossing => quote!(ExitCrossing),
                TimelineNamedRange::Scroll => quote!(Scroll),
            };
            let offset = self.offset.constructor_tokens(root)?;
            Ok(quote!(#root::TimelineRangeOffset {
                name: #root::TimelineNamedRange::#name,
                offset: #offset,
            }))
        }
    }

    impl ConstructorTokens for ViewTimelineInset {
        fn constructor_tokens(&self, root: &TokenStream) -> Result<TokenStream, Unsupported> {
            let start = self.start.constructor_tokens(root)?;
            let end = self.end.constructor_tokens(root)?;
            Ok(quote!(#root::ViewTimelineInset { start: #start, end: #end }))
        }
    }
}

/// A name of author's making: an identifier that starts with two dashes.
fn dashed(part: &Part) -> Option<String> {
    let name = part.is_ident().then(|| part.decoded())?;
    name.starts_with("--").then_some(name)
}

fn axis(part: &Part) -> Option<TimelineAxis> {
    keyword(
        part.text,
        &[
            ("block", TimelineAxis::Block),
            ("inline", TimelineAxis::Inline),
            ("x", TimelineAxis::X),
            ("y", TimelineAxis::Y),
        ],
    )
}

fn offset(part: &Part) -> Option<LengthValue> {
    length_percentage(part.text).map(LengthValue::Computed)
}

/// `[ auto | <length-percentage> ]{1,2}`; one value is for both sides.
fn inset(parts: &[Part]) -> Option<ViewTimelineInset> {
    let side = |part: &Part| {
        if part.is("auto") {
            Some(None)
        } else {
            offset(part).map(Some)
        }
    };
    let (start, end) = match parts {
        [both] => (side(both)?, side(both)?),
        [start, end] => (side(start)?, side(end)?),
        _ => return None,
    };
    Some(ViewTimelineInset { start, end })
}

/// `[ <axis> || <inset> ]?`: an axis before or after the inset's values.
fn axis_and_inset(parts: &[Part]) -> Option<(TimelineAxis, ViewTimelineInset)> {
    let (named, rest) = match parts {
        [first, rest @ ..] if axis(first).is_some() => (axis(first), rest),
        [rest @ .., last] if axis(last).is_some() => (axis(last), rest),
        rest => (None, rest),
    };
    let inset = if rest.is_empty() {
        ViewTimelineInset::default()
    } else {
        inset(rest)?
    };
    Some((named.unwrap_or(TimelineAxis::Block), inset))
}

fn timeline(part: &Part) -> Option<AnimationTimelineValue> {
    if part.is("auto") {
        return Some(AnimationTimelineValue::Auto);
    }
    if part.is("none") {
        return Some(AnimationTimelineValue::None);
    }
    if let Some(name) = dashed(part) {
        return Some(AnimationTimelineValue::Named(name));
    }
    let (name, body) = function(part.text)?;
    let arguments = crate::shorthand::parts(body);
    match name.as_str() {
        "scroll" => {
            let (mut scroller, mut along) = (None, None);
            for argument in &arguments {
                let named = keyword(
                    argument.text,
                    &[
                        ("nearest", TimelineScroller::Nearest),
                        ("root", TimelineScroller::Root),
                        ("self", TimelineScroller::Own),
                    ],
                );
                if named.is_some() && scroller.is_none() {
                    scroller = named;
                } else if along.is_none() {
                    along = Some(axis(argument)?);
                } else {
                    return None;
                }
            }
            Some(AnimationTimelineValue::Scroll {
                scroller: scroller.unwrap_or(TimelineScroller::Nearest),
                axis: along.unwrap_or(TimelineAxis::Block),
            })
        }
        "view" => {
            let (axis, inset) = axis_and_inset(&arguments)?;
            Some(AnimationTimelineValue::View { axis, inset })
        }
        _ => None,
    }
}

fn range_name(part: &Part) -> Option<TimelineNamedRange> {
    keyword(
        part.text,
        &[
            ("cover", TimelineNamedRange::Cover),
            ("contain", TimelineNamedRange::Contain),
            ("entry", TimelineNamedRange::Entry),
            ("entry-crossing", TimelineNamedRange::EntryCrossing),
            ("exit", TimelineNamedRange::Exit),
            ("exit-crossing", TimelineNamedRange::ExitCrossing),
            ("scroll", TimelineNamedRange::Scroll),
        ],
    )
}

/// `normal | <length-percentage> | <timeline-range-name> <length-percentage>?`,
/// and how many parts it took. A name alone is at `missing` percent.
fn range_edge(parts: &[Part], missing: f32) -> Option<(AnimationRangeEdge, usize)> {
    let first = parts.first()?;
    if first.is("normal") {
        return Some((AnimationRangeEdge(None), 1));
    }
    let edge = |name, offset| AnimationRangeEdge(Some(TimelineRangeOffset { name, offset }));
    if let Some(name) = range_name(first) {
        return Some(match parts.get(1).and_then(offset) {
            Some(offset) => (edge(name, offset), 2),
            None => (edge(name, LengthValue::percent(missing)), 1),
        });
    }
    offset(first).map(|offset| (edge(TimelineNamedRange::Cover, offset), 1))
}

/// A list whose items may have several parts.
fn groups<T: AnimationListItem>(
    input: &str,
    item: impl Fn(&[Part]) -> Option<T>,
) -> Option<AnimationList<T>> {
    let parts = crate::shorthand::parts(input);
    comma_list(&parts)?
        .into_iter()
        .map(item)
        .collect::<Option<Vec<T>>>()
        .map(AnimationList::new)
}

fn timeline_name(part: &Part) -> Option<AnimationName> {
    if part.is("none") {
        return Some(AnimationName(None));
    }
    dashed(part).map(|name| AnimationName(Some(name)))
}

fn scope(input: &str) -> Option<TimelineScope> {
    let parts = crate::shorthand::parts(input);
    match parts.as_slice() {
        [part] if part.is("none") => return Some(TimelineScope::None),
        _ => {}
    }
    comma_list(&parts)?
        .into_iter()
        .map(|group| match group {
            [part] => dashed(part),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()
        .map(TimelineScope::Names)
}

/// A longhand of this module: `None` for another property, `Some(None)` for
/// an invalid value.
pub(crate) fn literal(property: P, input: &str) -> Option<Option<StyleValue>> {
    let edge = |missing: f32| {
        groups(input, |parts| {
            let (edge, used) = range_edge(parts, missing)?;
            (used == parts.len()).then_some(edge)
        })
    };
    let value = match property {
        P::AnimationTimeline => list(input, timeline).map(R::AnimationTimeline),
        P::AnimationRangeStart => edge(0.0).map(R::AnimationRangeStart),
        P::AnimationRangeEnd => edge(100.0).map(R::AnimationRangeEnd),
        P::ScrollTimelineName => list(input, timeline_name).map(R::ScrollTimelineName),
        P::ScrollTimelineAxis => list(input, axis).map(R::ScrollTimelineAxis),
        P::ViewTimelineName => list(input, timeline_name).map(R::ViewTimelineName),
        P::ViewTimelineAxis => list(input, axis).map(R::ViewTimelineAxis),
        P::ViewTimelineInset => groups(input, inset).map(R::ViewTimelineInset),
        P::TimelineScope => scope(input).map(R::TimelineScope),
        _ => return None,
    };
    Some(value.map(StyleValue::Renderer))
}

fn invalid(shorthand: Shorthand) -> String {
    format!("invalid value for `{}`", shorthand.css_name())
}

/// `animation-range`: the start, then the end. An end that is left out is
/// the end of the range the start names, or else `normal`.
pub(crate) fn animation_range(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let read = || {
        let (mut starts, mut ends) = (Vec::new(), Vec::new());
        for group in comma_list(parts)? {
            let (start, used) = range_edge(group, 0.0)?;
            let rest = &group[used..];
            let end = if rest.is_empty() {
                AnimationRangeEdge(match range_name(&group[0]) {
                    Some(name) => Some(TimelineRangeOffset {
                        name,
                        offset: LengthValue::percent(100.0),
                    }),
                    None => None,
                })
            } else {
                let (end, used) = range_edge(rest, 100.0)?;
                if used != rest.len() {
                    return None;
                }
                end
            };
            starts.push(start);
            ends.push(end);
        }
        Some(vec![
            renderer(
                P::AnimationRangeStart,
                R::AnimationRangeStart(AnimationList::new(starts)),
            ),
            renderer(
                P::AnimationRangeEnd,
                R::AnimationRangeEnd(AnimationList::new(ends)),
            ),
        ])
    };
    read().ok_or_else(|| invalid(shorthand))
}

/// `scroll-timeline`: `[ <name> <axis>? ]#`.
pub(crate) fn scroll_timeline(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let read = || {
        let (mut names, mut axes) = (Vec::new(), Vec::new());
        for group in comma_list(parts)? {
            let (name, along) = match group {
                [name] => (name, TimelineAxis::Block),
                [name, along] => (name, axis(along)?),
                _ => return None,
            };
            names.push(timeline_name(name)?);
            axes.push(along);
        }
        Some(vec![
            renderer(
                P::ScrollTimelineName,
                R::ScrollTimelineName(AnimationList::new(names)),
            ),
            renderer(
                P::ScrollTimelineAxis,
                R::ScrollTimelineAxis(AnimationList::new(axes)),
            ),
        ])
    };
    read().ok_or_else(|| invalid(shorthand))
}

/// `view-timeline`: `[ <name> [ <axis> || <inset> ]? ]#`.
pub(crate) fn view_timeline(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let read = || {
        let (mut names, mut axes, mut insets) = (Vec::new(), Vec::new(), Vec::new());
        for group in comma_list(parts)? {
            let (name, rest) = group.split_first()?;
            let (along, inset) = axis_and_inset(rest)?;
            names.push(timeline_name(name)?);
            axes.push(along);
            insets.push(inset);
        }
        Some(vec![
            renderer(
                P::ViewTimelineName,
                R::ViewTimelineName(AnimationList::new(names)),
            ),
            renderer(
                P::ViewTimelineAxis,
                R::ViewTimelineAxis(AnimationList::new(axes)),
            ),
            renderer(
                P::ViewTimelineInset,
                R::ViewTimelineInset(AnimationList::new(insets)),
            ),
        ])
    };
    read().ok_or_else(|| invalid(shorthand))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(property: P, input: &str) -> Option<R> {
        match literal(property, input)?? {
            StyleValue::Renderer(value) => Some(value),
            _ => None,
        }
    }

    fn timelines(input: &str) -> Option<Vec<AnimationTimelineValue>> {
        match read(P::AnimationTimeline, input)? {
            R::AnimationTimeline(list) => Some(list.values()),
            _ => None,
        }
    }

    #[test]
    fn timelines_take_a_scroller_and_an_axis_in_either_order() {
        let scroll = |scroller, axis| AnimationTimelineValue::Scroll { scroller, axis };
        let nearest = scroll(TimelineScroller::Nearest, TimelineAxis::Block);
        assert_eq!(timelines("scroll()"), Some(vec![nearest.clone()]));
        assert_eq!(timelines("scroll(nearest block)"), Some(vec![nearest]));
        let root = scroll(TimelineScroller::Root, TimelineAxis::Inline);
        assert_eq!(timelines("scroll(root inline)"), Some(vec![root.clone()]));
        assert_eq!(timelines("scroll(inline root)"), Some(vec![root]));
        assert_eq!(
            timelines("none, auto, --a, scroll(self y)"),
            Some(vec![
                AnimationTimelineValue::None,
                AnimationTimelineValue::Auto,
                AnimationTimelineValue::Named("--a".into()),
                scroll(TimelineScroller::Own, TimelineAxis::Y),
            ])
        );
        for wrong in [
            "a",
            "-a",
            "scroll(root, x)",
            "scroll(x y)",
            "scroll(root self)",
            "scroll(1px)",
            "view(root)",
            "view(1px 2px 3px)",
            "view(1px x 2px)",
        ] {
            assert_eq!(timelines(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_view_takes_its_inset_on_either_side_of_the_axis() {
        let px = |value| Some(LengthValue::px(value));
        let view = |axis, start, end| {
            Some(vec![AnimationTimelineValue::View {
                axis,
                inset: ViewTimelineInset { start, end },
            }])
        };
        assert_eq!(timelines("view()"), view(TimelineAxis::Block, None, None));
        assert_eq!(
            timelines("view(x 10px)"),
            view(TimelineAxis::X, px(10.0), px(10.0))
        );
        assert_eq!(
            timelines("view(auto 20px inline)"),
            view(TimelineAxis::Inline, None, px(20.0))
        );
    }

    #[test]
    fn a_range_without_an_end_takes_the_named_range() {
        let range = |input: &str| {
            let longhands = Shorthand::AnimationRange.expand(input).ok()?;
            match (&longhands[0].1, &longhands[1].1) {
                (
                    StyleValue::Renderer(R::AnimationRangeStart(start)),
                    StyleValue::Renderer(R::AnimationRangeEnd(end)),
                ) => Some((start.values(), end.values())),
                _ => None,
            }
        };
        let edge = |name, percent| {
            AnimationRangeEdge(Some(TimelineRangeOffset {
                name,
                offset: LengthValue::percent(percent),
            }))
        };
        use TimelineNamedRange::*;
        let pair = |start, end| Some((vec![start], vec![end]));
        assert_eq!(range("entry"), pair(edge(Entry, 0.0), edge(Entry, 100.0)));
        assert_eq!(
            range("entry 25%"),
            pair(edge(Entry, 25.0), edge(Entry, 100.0))
        );
        assert_eq!(range("cover 0% contain 50%"), {
            pair(edge(Cover, 0.0), edge(Contain, 50.0))
        });
        assert_eq!(
            range("20%"),
            pair(edge(Cover, 20.0), AnimationRangeEdge(None))
        );
        assert_eq!(
            range("normal exit"),
            pair(AnimationRangeEdge(None), edge(Exit, 100.0))
        );
        assert_eq!(range("entry exit cover"), None);
        assert_eq!(
            range("scroll 10%"),
            pair(edge(Scroll, 10.0), edge(Scroll, 100.0))
        );
        assert_eq!(range("25% entry 5% 5%"), None);
    }

    #[test]
    fn named_timelines_need_two_dashes() {
        assert!(Shorthand::ScrollTimeline.expand("--a x, --b").is_ok());
        assert!(Shorthand::ScrollTimeline.expand("none").is_ok());
        assert!(Shorthand::ScrollTimeline.expand("a").is_err());
        assert!(Shorthand::ScrollTimeline.expand("x --a").is_err());
        assert!(Shorthand::ViewTimeline.expand("--a 10px x").is_ok());
        assert!(Shorthand::ViewTimeline.expand("--a x 10px 20%").is_ok());
        assert!(Shorthand::ViewTimeline.expand("--a 1px 2px 3px").is_err());
        let scoped = |input| match read(P::TimelineScope, input) {
            Some(R::TimelineScope(scope)) => Some(scope),
            _ => None,
        };
        assert_eq!(scoped("none"), Some(TimelineScope::None));
        // Chromium 147 has no `all` (`visual-effects-v1`, `syntax`).
        assert_eq!(scoped("all"), None);
        assert_eq!(
            scoped("--a, --b"),
            Some(TimelineScope::Names(vec!["--a".into(), "--b".into()]))
        );
        assert_eq!(scoped("--a, all"), None);
    }
}
