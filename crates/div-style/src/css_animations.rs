//! The CSS Transitions and CSS Animations properties: their values, their
//! grammar and `@keyframes` rules.
//!
//! Every longhand holds a comma-separated list whose items repeat to match
//! the coordinating list (`transition-property` or `animation-name`). The
//! initial value is kept as "no list", so a style without transitions and
//! animations owns no allocation for them.

use crate::shorthand::{parts, Longhands, Part, Shorthand};
use crate::{
    CompositeOperation, Easing, FillMode, IterationCount, PercentageLinearStop, PlayState,
    PlaybackDirection, RendererStyleValue as R, StepPosition, Style, StyleProperty as P,
    StyleValue,
};
use std::sync::Arc;

/// A value list of one of the `transition-*` or `animation-*` longhands.
#[derive(Debug, Clone)]
pub struct AnimationList<T>(Option<Arc<[T]>>);

/// One item of an [`AnimationList`], with the property's initial value.
pub trait AnimationListItem: Clone + PartialEq {
    /// The initial value of the longhand that holds this item.
    fn initial() -> Self;
}

impl<T> Default for AnimationList<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: AnimationListItem> PartialEq for AnimationList<T> {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
            _ => false,
        }
    }
}

impl<T: AnimationListItem> AnimationList<T> {
    /// The list of `values`; an empty one is the initial value.
    pub fn new(values: Vec<T>) -> Self {
        if values.is_empty() || (values.len() == 1 && values[0] == T::initial()) {
            Self(None)
        } else {
            Self(Some(values.into()))
        }
    }

    /// Whether the list is the longhand's initial value.
    pub fn is_initial(&self) -> bool {
        self.0.is_none()
    }

    /// The items without a copy; none when the list is the initial value.
    pub fn declared(&self) -> &[T] {
        self.0.as_deref().unwrap_or_default()
    }

    /// The number of items, at least one.
    pub fn count(&self) -> usize {
        self.0.as_ref().map_or(1, |values| values.len())
    }

    /// The item for position `index` of the coordinating list: the list
    /// repeats when it is shorter.
    pub fn at(&self, index: usize) -> T {
        match &self.0 {
            Some(values) => values[index % values.len()].clone(),
            None => T::initial(),
        }
    }

    /// The items, in order.
    pub fn values(&self) -> Vec<T> {
        (0..self.count()).map(|index| self.at(index)).collect()
    }
}

/// A CSS `<time>`, in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AnimationTime(pub f64);

impl AnimationListItem for AnimationTime {
    fn initial() -> Self {
        Self(0.0)
    }
}

/// One item of `animation-duration`.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum AnimationDuration {
    /// `auto`: no time, or the whole range of a scroll timeline (CSS
    /// Animations 2, section 3.1).
    Auto,
    Time(AnimationTime),
}

impl AnimationListItem for AnimationDuration {
    fn initial() -> Self {
        Self::Auto
    }
}

impl AnimationDuration {
    /// The time in milliseconds; `auto` is none.
    pub fn milliseconds(self) -> f64 {
        match self {
            Self::Auto => 0.0,
            Self::Time(time) => time.0,
        }
    }
}

/// One item of `transition-property`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TransitionTarget {
    All,
    None,
    /// A property, shorthand or custom property name. A name no property has
    /// is kept, and still takes its place in the coordinated lists.
    Property(String),
}

impl AnimationListItem for TransitionTarget {
    fn initial() -> Self {
        Self::All
    }
}

/// One item of `transition-behavior`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub enum TransitionBehavior {
    Normal,
    AllowDiscrete,
}

impl AnimationListItem for TransitionBehavior {
    fn initial() -> Self {
        Self::Normal
    }
}

/// One item of `animation-name`: a `@keyframes` name, or `none`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(
    feature = "constructor-tokens",
    derive(crate::constructor_tokens::ConstructorTokens)
)]
pub struct AnimationName(pub Option<String>);

impl AnimationListItem for AnimationName {
    fn initial() -> Self {
        Self(None)
    }
}

/// CSS `ease`, the initial timing function of both modules.
pub fn css_ease() -> Easing {
    Easing::CubicBezier {
        x1: 0.25,
        y1: 0.1,
        x2: 0.25,
        y2: 1.0,
    }
}

impl AnimationListItem for Easing {
    fn initial() -> Self {
        css_ease()
    }
}

impl AnimationListItem for IterationCount {
    fn initial() -> Self {
        Self::Number(1.0)
    }
}

impl AnimationListItem for PlaybackDirection {
    fn initial() -> Self {
        Self::Normal
    }
}

impl AnimationListItem for FillMode {
    fn initial() -> Self {
        Self::None
    }
}

impl AnimationListItem for PlayState {
    fn initial() -> Self {
        Self::Running
    }
}

impl AnimationListItem for CompositeOperation {
    fn initial() -> Self {
        Self::Replace
    }
}

#[cfg(feature = "constructor-tokens")]
impl<T: AnimationListItem + crate::constructor_tokens::ConstructorTokens>
    crate::constructor_tokens::ConstructorTokens for AnimationList<T>
{
    fn constructor_tokens(
        &self,
        root: &proc_macro2::TokenStream,
    ) -> Result<proc_macro2::TokenStream, crate::constructor_tokens::Unsupported> {
        let values = if self.is_initial() {
            Vec::new()
        } else {
            self.values()
        };
        let values = values.constructor_tokens(root)?;
        Ok(quote::quote!(#root::AnimationList::new(#values)))
    }
}

/// An `@keyframes` rule.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframesRule {
    name: String,
    frames: Vec<KeyframeRule>,
}

/// One keyframe block: its selectors as offsets from 0 to 1, and its
/// declarations. `animation-timing-function` among them eases the interval
/// that starts at the keyframe, and `animation-composition` composes it.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeRule {
    pub offsets: Vec<f64>,
    pub style: Style,
}

impl KeyframesRule {
    /// A rule without keyframes.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            frames: Vec::new(),
        }
    }

    /// Append a keyframe block. Offsets outside 0 to 1 are left out, as CSS
    /// Animations ignores such keyframes.
    pub fn with_keyframe(
        mut self,
        offsets: impl IntoIterator<Item = f64>,
        style: impl Into<Style>,
    ) -> Self {
        let offsets: Vec<f64> = offsets
            .into_iter()
            .filter(|offset| (0.0..=1.0).contains(offset))
            .collect();
        if !offsets.is_empty() {
            self.frames.push(KeyframeRule {
                offsets,
                style: style.into(),
            });
        }
        self
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn frames(&self) -> &[KeyframeRule] {
        &self.frames
    }
}

/// The offsets of a keyframe selector list: `from`, `to` and percentages.
pub fn parse_keyframe_selectors(text: &str) -> Result<Vec<f64>, String> {
    text.split(',')
        .map(|item| {
            let item = item.trim();
            if item.eq_ignore_ascii_case("from") {
                return Ok(0.0);
            }
            if item.eq_ignore_ascii_case("to") {
                return Ok(1.0);
            }
            item.strip_suffix('%')
                .and_then(number)
                .map(|percent| percent / 100.0)
                .ok_or_else(|| {
                    format!("`{item}` is no keyframe selector: write `from`, `to` or a percentage")
                })
        })
        .collect()
}

/// The name of an `@keyframes` rule: a custom identifier or a string.
pub fn parse_keyframes_name(text: &str) -> Result<String, String> {
    let parts = parts(text);
    match parts.as_slice() {
        [part] => keyframes_name(part)
            .and_then(|name| name.0)
            .ok_or_else(|| format!("`{text}` is no `@keyframes` name")),
        _ => Err(format!("`{text}` is no `@keyframes` name")),
    }
}

/// Whether `property` configures transitions or animations. Such a property
/// is not animatable, and a keyframe that declares one ignores it, apart
/// from `animation-timing-function` and `animation-composition`.
pub fn is_animation_control(property: P) -> bool {
    matches!(
        property,
        P::TransitionProperty
            | P::TransitionDuration
            | P::TransitionDelay
            | P::TransitionTimingFunction
            | P::TransitionBehavior
            | P::AnimationName
            | P::AnimationDuration
            | P::AnimationTimingFunction
            | P::AnimationDelay
            | P::AnimationIterationCount
            | P::AnimationDirection
            | P::AnimationFillMode
            | P::AnimationPlayState
            | P::AnimationComposition
            | P::AnimationTimeline
            | P::AnimationRangeStart
            | P::AnimationRangeEnd
            | P::ScrollTimelineName
            | P::ScrollTimelineAxis
            | P::ViewTimelineName
            | P::ViewTimelineAxis
            | P::ViewTimelineInset
            | P::TimelineScope
    )
}

/// The properties a `transition-property` name covers: the property, or a
/// shorthand's longhands. Empty for a name no Div property has.
pub fn transition_properties(name: &str) -> Vec<P> {
    let lowercase = name.to_ascii_lowercase();
    if let Some(shorthand) = Shorthand::from_css_name(&lowercase) {
        return shorthand.longhands().to_vec();
    }
    crate::shorthand::longhand(&lowercase).into_iter().collect()
}

fn number(text: &str) -> Option<f64> {
    crate::inline_style::is_css_number(text)
        .then(|| text.parse::<f64>().ok())?
        .filter(|value| value.is_finite())
}

fn time(text: &str) -> Option<AnimationTime> {
    let lowercase = text.to_ascii_lowercase();
    if let Some(value) = lowercase.strip_suffix("ms").and_then(number) {
        return Some(AnimationTime(value));
    }
    lowercase
        .strip_suffix('s')
        .and_then(number)
        .map(|seconds| AnimationTime(seconds * 1000.0))
}

fn duration(text: &str) -> Option<AnimationTime> {
    time(text).filter(|time| time.0 >= 0.0)
}

/// `name(arguments)`, with the name in lowercase.
fn function(text: &str) -> Option<(String, &str)> {
    let open = text.find('(')?;
    let arguments = text[open + 1..].strip_suffix(')')?;
    Some((text[..open].to_ascii_lowercase(), arguments))
}

/// Parse an `<easing-function>` (CSS Easing Functions 2).
pub fn parse_easing(text: &str) -> Option<Easing> {
    let lowercase = text.trim().to_ascii_lowercase();
    let curve = |x1, y1, x2, y2| Some(Easing::CubicBezier { x1, y1, x2, y2 });
    match lowercase.as_str() {
        "linear" => return Some(Easing::Linear),
        "ease" => return Some(css_ease()),
        "ease-in" => return curve(0.42, 0.0, 1.0, 1.0),
        "ease-out" => return curve(0.0, 0.0, 0.58, 1.0),
        "ease-in-out" => return curve(0.42, 0.0, 0.58, 1.0),
        "step-start" => return Easing::steps(1, StepPosition::JumpStart).ok(),
        "step-end" => return Easing::steps(1, StepPosition::JumpEnd).ok(),
        _ => {}
    }
    let (name, arguments) = function(&lowercase)?;
    let arguments: Vec<&str> = arguments.split(',').map(str::trim).collect();
    match name.as_str() {
        "cubic-bezier" => match arguments.as_slice() {
            [x1, y1, x2, y2] => {
                Easing::cubic_bezier(number(x1)?, number(y1)?, number(x2)?, number(y2)?).ok()
            }
            _ => None,
        },
        "steps" => {
            let (count, position) = match arguments.as_slice() {
                [count] => (count, StepPosition::JumpEnd),
                [count, position] => (
                    count,
                    match *position {
                        "jump-start" | "start" => StepPosition::JumpStart,
                        "jump-end" | "end" => StepPosition::JumpEnd,
                        "jump-none" => StepPosition::JumpNone,
                        "jump-both" => StepPosition::JumpBoth,
                        _ => return None,
                    },
                ),
                _ => return None,
            };
            Easing::steps(count.parse().ok()?, position).ok()
        }
        "linear" => linear_function(&arguments),
        _ => None,
    }
}

/// `linear()`: one output with up to two input percentages per stop. Missing
/// inputs are the ends of the range or spread evenly between their
/// neighbours, and an input never runs backwards (CSS Easing 2, 2.1).
fn linear_function(arguments: &[&str]) -> Option<Easing> {
    let mut stops: Vec<(Option<f64>, f64)> = Vec::new();
    for argument in arguments {
        let words: Vec<&str> = argument.split_whitespace().collect();
        let (output, inputs) = match words.as_slice() {
            [output, inputs @ ..] if !output.ends_with('%') => (output, inputs),
            [inputs @ .., output] => (output, inputs),
            [] => return None,
        };
        let output = number(output)?;
        let inputs = inputs
            .iter()
            .map(|input| input.strip_suffix('%').and_then(number))
            .collect::<Option<Vec<f64>>>()?;
        match inputs.as_slice() {
            [] => stops.push((None, output)),
            [input] => stops.push((Some(*input), output)),
            [first, second] => stops.extend([(Some(*first), output), (Some(*second), output)]),
            _ => return None,
        }
    }
    if stops.len() < 2 {
        return None;
    }
    stops.first_mut()?.0.get_or_insert(0.0);
    let mut largest = f64::NEG_INFINITY;
    for (input, _) in &mut stops {
        if let Some(input) = input {
            *input = input.max(largest);
            largest = *input;
        }
    }
    stops.last_mut()?.0.get_or_insert(largest.max(100.0));
    let mut index = 0;
    while index < stops.len() {
        if stops[index].0.is_none() {
            let start = stops[index - 1].0?;
            let end_index = (index..stops.len()).find(|next| stops[*next].0.is_some())?;
            let step = (stops[end_index].0? - start) / (end_index - index + 1) as f64;
            for (position, stop) in stops[index..end_index].iter_mut().enumerate() {
                stop.0 = Some(start + step * (position + 1) as f64);
            }
            index = end_index;
        }
        index += 1;
    }
    Easing::linear_stops_percent(
        stops
            .into_iter()
            .map(|(input, output)| {
                Some(PercentageLinearStop {
                    input_percent: input?,
                    output,
                })
            })
            .collect::<Option<Vec<_>>>()?,
    )
    .ok()
}

fn iteration_count(text: &str) -> Option<IterationCount> {
    if text.eq_ignore_ascii_case("infinite") {
        return Some(IterationCount::Infinite);
    }
    number(text)
        .filter(|count| *count >= 0.0)
        .map(IterationCount::Number)
}

fn keyword<T: Copy>(text: &str, keywords: &[(&str, T)]) -> Option<T> {
    keywords
        .iter()
        .find(|(name, _)| text.eq_ignore_ascii_case(name))
        .map(|(_, value)| *value)
}

fn direction(text: &str) -> Option<PlaybackDirection> {
    keyword(
        text,
        &[
            ("normal", PlaybackDirection::Normal),
            ("reverse", PlaybackDirection::Reverse),
            ("alternate", PlaybackDirection::Alternate),
            ("alternate-reverse", PlaybackDirection::AlternateReverse),
        ],
    )
}

fn fill_mode(text: &str) -> Option<FillMode> {
    keyword(
        text,
        &[
            ("none", FillMode::None),
            ("forwards", FillMode::Forwards),
            ("backwards", FillMode::Backwards),
            ("both", FillMode::Both),
        ],
    )
}

fn play_state(text: &str) -> Option<PlayState> {
    keyword(
        text,
        &[
            ("running", PlayState::Running),
            ("paused", PlayState::Paused),
        ],
    )
}

fn composition(text: &str) -> Option<CompositeOperation> {
    keyword(
        text,
        &[
            ("replace", CompositeOperation::Replace),
            ("add", CompositeOperation::Add),
            ("accumulate", CompositeOperation::Accumulate),
        ],
    )
}

fn behavior(text: &str) -> Option<TransitionBehavior> {
    keyword(
        text,
        &[
            ("normal", TransitionBehavior::Normal),
            ("allow-discrete", TransitionBehavior::AllowDiscrete),
        ],
    )
}

fn is_reserved(name: &str) -> bool {
    crate::CssWideKeyword::from_css(name).is_some() || name.eq_ignore_ascii_case("default")
}

fn keyframes_name(part: &Part) -> Option<AnimationName> {
    if part.is_string() {
        return Some(AnimationName(Some(part.decoded())));
    }
    if !part.is_ident() || is_reserved(part.text) {
        return None;
    }
    if part.is("none") {
        return Some(AnimationName(None));
    }
    Some(AnimationName(Some(part.decoded())))
}

fn transition_target(part: &Part) -> Option<TransitionTarget> {
    if !part.is_ident() || is_reserved(part.text) {
        return None;
    }
    Some(if part.is("all") {
        TransitionTarget::All
    } else if part.is("none") {
        TransitionTarget::None
    } else {
        TransitionTarget::Property(part.decoded())
    })
}

/// The comma-separated groups of a value; `None` when one is empty.
fn layers<'a>(parts: &'a [Part<'a>]) -> Option<Vec<&'a [Part<'a>]>> {
    let layers: Vec<&[Part]> = parts.split(|part| part.is(",")).collect();
    layers
        .iter()
        .all(|layer| !layer.is_empty())
        .then_some(layers)
}

pub(crate) fn list<T: AnimationListItem>(
    input: &str,
    item: impl Fn(&Part) -> Option<T>,
) -> Option<AnimationList<T>> {
    let parts = parts(input);
    let values = layers(&parts)?
        .into_iter()
        .map(|layer| match layer {
            [part] => item(part),
            _ => None,
        })
        .collect::<Option<Vec<T>>>()?;
    Some(AnimationList::new(values))
}

/// A longhand of this module: `None` for another property, `Some(None)` for
/// an invalid value.
pub(crate) fn literal(property: P, input: &str) -> Option<Option<StyleValue>> {
    let value = match property {
        P::TransitionProperty => list(input, transition_target)
            .filter(|list| list.count() == 1 || !list.values().contains(&TransitionTarget::None))
            .map(R::TransitionProperty),
        P::TransitionDuration => list(input, |part| duration(part.text)).map(R::TransitionDuration),
        P::TransitionDelay => list(input, |part| time(part.text)).map(R::TransitionDelay),
        P::TransitionTimingFunction => {
            list(input, |part| parse_easing(part.text)).map(R::TransitionTimingFunction)
        }
        P::TransitionBehavior => list(input, |part| behavior(part.text)).map(R::TransitionBehavior),
        P::AnimationName => list(input, keyframes_name).map(R::AnimationName),
        P::AnimationDuration => list(input, |part| {
            if part.is("auto") {
                return Some(AnimationDuration::Auto);
            }
            duration(part.text).map(AnimationDuration::Time)
        })
        .map(R::AnimationDuration),
        P::AnimationTimingFunction => {
            list(input, |part| parse_easing(part.text)).map(R::AnimationTimingFunction)
        }
        P::AnimationDelay => list(input, |part| time(part.text)).map(R::AnimationDelay),
        P::AnimationIterationCount => {
            list(input, |part| iteration_count(part.text)).map(R::AnimationIterationCount)
        }
        P::AnimationDirection => {
            list(input, |part| direction(part.text)).map(R::AnimationDirection)
        }
        P::AnimationFillMode => list(input, |part| fill_mode(part.text)).map(R::AnimationFillMode),
        P::AnimationPlayState => {
            list(input, |part| play_state(part.text)).map(R::AnimationPlayState)
        }
        P::AnimationComposition => {
            list(input, |part| composition(part.text)).map(R::AnimationComposition)
        }
        _ => return None,
    };
    Some(value.map(StyleValue::Renderer))
}

/// Store `value` in `slot` when it holds a value and `slot` is free.
fn take<T>(slot: &mut Option<T>, value: Option<T>) -> bool {
    if slot.is_some() || value.is_none() {
        return false;
    }
    *slot = value;
    true
}

/// The first time a duration can hold is the duration, any other the delay:
/// `-1s` alone is a delay.
fn take_time(
    length: &mut Option<AnimationTime>,
    delay: &mut Option<AnimationTime>,
    part: &Part,
) -> bool {
    take(length, duration(part.text)) || take(delay, time(part.text))
}

pub(crate) fn renderer(property: P, value: R) -> (P, StyleValue) {
    (property, StyleValue::Renderer(value))
}

/// `transition` (CSS Transitions 2, section 2.6).
pub(crate) fn transition(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let invalid = |text: &str| format!("`{text}` is not valid in `{}`", shorthand.css_name());
    let layers = layers(parts).ok_or_else(|| invalid(","))?;
    let mut targets = Vec::new();
    let mut durations = Vec::new();
    let mut delays = Vec::new();
    let mut easings = Vec::new();
    let mut behaviors = Vec::new();
    let single = layers.len() == 1;
    for layer in layers {
        let (mut target, mut length, mut delay, mut easing, mut behaves) =
            (None, None, None, None, None);
        for part in layer {
            let known = match time(part.text) {
                Some(_) => take_time(&mut length, &mut delay, part),
                None => {
                    take(&mut easing, parse_easing(part.text))
                        || take(&mut behaves, behavior(part.text))
                        || take(&mut target, transition_target(part))
                }
            };
            if !known || (!single && target == Some(TransitionTarget::None)) {
                return Err(invalid(part.text));
            }
        }
        targets.push(target.unwrap_or(TransitionTarget::All));
        durations.push(length.unwrap_or(AnimationTime(0.0)));
        delays.push(delay.unwrap_or(AnimationTime(0.0)));
        easings.push(easing.unwrap_or_else(css_ease));
        behaviors.push(behaves.unwrap_or(TransitionBehavior::Normal));
    }
    Ok(vec![
        renderer(
            P::TransitionProperty,
            R::TransitionProperty(AnimationList::new(targets)),
        ),
        renderer(
            P::TransitionDuration,
            R::TransitionDuration(collapsed(durations)),
        ),
        renderer(
            P::TransitionTimingFunction,
            R::TransitionTimingFunction(collapsed(easings)),
        ),
        renderer(P::TransitionDelay, R::TransitionDelay(collapsed(delays))),
        renderer(
            P::TransitionBehavior,
            R::TransitionBehavior(collapsed(behaviors)),
        ),
    ])
}

/// A list whose items are all equal says the same with one item.
fn collapsed<T: AnimationListItem>(mut values: Vec<T>) -> AnimationList<T> {
    if values.iter().all(|value| *value == T::initial()) {
        values.clear();
    }
    AnimationList::new(values)
}

/// `animation` (CSS Animations 1, section 3.10). A keyword valid for another
/// longhand is read as that one before it can be the animation's name.
/// `animation-composition` keeps its value, as in Chromium 147. The timeline
/// and its range cannot be written in the shorthand, which resets them (CSS
/// Scroll-driven Animations 1, sections 4.1 and 4.3).
pub(crate) fn animation(shorthand: Shorthand, parts: &[Part]) -> Result<Longhands, String> {
    let invalid = |text: &str| format!("`{text}` is not valid in `{}`", shorthand.css_name());
    let layers = layers(parts).ok_or_else(|| invalid(","))?;
    let mut names = Vec::new();
    let mut durations = Vec::new();
    let mut delays = Vec::new();
    let mut easings = Vec::new();
    let mut counts = Vec::new();
    let mut directions = Vec::new();
    let mut fills = Vec::new();
    let mut states = Vec::new();
    for layer in layers {
        let (mut length, mut delay, mut easing, mut count) = (None, None, None, None);
        let (mut way, mut fill, mut state, mut name) = (None, None, None, None);
        // `auto` is a duration, so the first time after it is the delay.
        let mut auto = false;
        for part in layer {
            let known = match time(part.text) {
                Some(_) if auto => take(&mut delay, time(part.text)),
                Some(_) => take_time(&mut length, &mut delay, part),
                None if part.is("auto") && length.is_none() && !auto => {
                    auto = true;
                    true
                }
                None if part.is_string() => take(&mut name, keyframes_name(part)),
                None => {
                    take(&mut easing, parse_easing(part.text))
                        || take(&mut count, iteration_count(part.text))
                        || take(&mut way, direction(part.text))
                        || take(&mut fill, fill_mode(part.text))
                        || take(&mut state, play_state(part.text))
                        || take(&mut name, keyframes_name(part))
                }
            };
            if !known {
                return Err(invalid(part.text));
            }
        }
        names.push(name.unwrap_or(AnimationName(None)));
        durations.push(length.map_or(AnimationDuration::Auto, AnimationDuration::Time));
        delays.push(delay.unwrap_or(AnimationTime(0.0)));
        easings.push(easing.unwrap_or_else(css_ease));
        counts.push(count.unwrap_or(IterationCount::Number(1.0)));
        directions.push(way.unwrap_or(PlaybackDirection::Normal));
        fills.push(fill.unwrap_or(FillMode::None));
        states.push(state.unwrap_or(PlayState::Running));
    }
    Ok(vec![
        renderer(
            P::AnimationName,
            R::AnimationName(AnimationList::new(names)),
        ),
        renderer(
            P::AnimationDuration,
            R::AnimationDuration(collapsed(durations)),
        ),
        renderer(
            P::AnimationTimingFunction,
            R::AnimationTimingFunction(collapsed(easings)),
        ),
        renderer(P::AnimationDelay, R::AnimationDelay(collapsed(delays))),
        renderer(
            P::AnimationIterationCount,
            R::AnimationIterationCount(collapsed(counts)),
        ),
        renderer(
            P::AnimationDirection,
            R::AnimationDirection(collapsed(directions)),
        ),
        renderer(P::AnimationFillMode, R::AnimationFillMode(collapsed(fills))),
        renderer(
            P::AnimationPlayState,
            R::AnimationPlayState(collapsed(states)),
        ),
        renderer(
            P::AnimationTimeline,
            R::AnimationTimeline(AnimationList::default()),
        ),
        renderer(
            P::AnimationRangeStart,
            R::AnimationRangeStart(AnimationList::default()),
        ),
        renderer(
            P::AnimationRangeEnd,
            R::AnimationRangeEnd(AnimationList::default()),
        ),
    ])
}
