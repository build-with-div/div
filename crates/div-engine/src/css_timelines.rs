//! The timelines of CSS animations: `animation-timeline` with `scroll()`,
//! `view()` and the names that `scroll-timeline`, `view-timeline` and
//! `timeline-scope` declare (CSS Scroll-driven Animations 1).
//!
//! What a timeline follows is found again whenever its animation is sampled:
//! a scroll container, a name or an element's place can change without a
//! change of the animated element's own style.

use std::collections::HashMap;
use std::sync::Arc;

use div_dom::NodeId;
use div_style::{
    AnimationList, AnimationName, AnimationRangeEdge, AnimationTimelineValue, ComputedStyle,
    TimelineAxis, TimelineScope, TimelineScroller, ViewTimelineInset,
};

use crate::animation::RetainedAnimationTimeline;
use crate::animation_timeline::LayoutBoxes;
use crate::{AnimationTimeline, AnimationTimelineSource, Engine, NodeHandle};

/// What an `animation-timeline` item asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum CssTimeline {
    Scroll(TimelineScroller, TimelineAxis),
    View(TimelineAxis, ViewTimelineInset),
    /// A name, by its place in [`TimelineNames`].
    Named(u32),
}

/// The timeline names that animations have used, each kept once.
#[derive(Default)]
pub(crate) struct TimelineNames {
    names: Vec<Arc<str>>,
    places: HashMap<Arc<str>, u32>,
}

impl TimelineNames {
    fn index(&mut self, name: &str) -> u32 {
        if let Some(place) = self.places.get(name) {
            return *place;
        }
        let place = self.names.len() as u32;
        let name: Arc<str> = name.into();
        self.names.push(name.clone());
        self.places.insert(name, place);
        place
    }
}

/// What each scope and name mean, while the animations of a frame are sampled.
pub(crate) type ScopedTimelines =
    std::cell::RefCell<Option<HashMap<(NodeId, u32), Option<AnimationTimelineSource>>>>;

/// The timeline `style`'s element declares under `name`: the last one in its
/// list, and a scroll timeline before a view timeline.
fn declared(
    style: &ComputedStyle,
    owner: NodeHandle,
    name: &str,
) -> Option<AnimationTimelineSource> {
    let last = |names: &AnimationList<AnimationName>| {
        names
            .declared()
            .iter()
            .rposition(|item| item.0.as_deref() == Some(name))
    };
    if let Some(index) = last(&style.scroll_timeline_name) {
        return Some(AnimationTimelineSource::Scroll {
            source: owner,
            axis: style.scroll_timeline_axis.at(index),
        });
    }
    last(&style.view_timeline_name).map(|index| AnimationTimelineSource::ViewWithInset {
        subject: owner,
        axis: style.view_timeline_axis.at(index),
        inset: style.view_timeline_inset.at(index),
    })
}

impl Engine {
    /// The timeline of the animation at `index` of `target`'s
    /// `animation-name`.
    pub(crate) fn css_animation_timeline(
        &mut self,
        target: NodeHandle,
        style: &ComputedStyle,
        index: usize,
    ) -> RetainedAnimationTimeline {
        let timeline = match style.animation_timeline.at(index) {
            // An animation without a timeline is held at a time, which is a
            // paused one on the document timeline (`settle_css_animations`).
            AnimationTimelineValue::Auto | AnimationTimelineValue::None => {
                return RetainedAnimationTimeline::Legacy(AnimationTimeline::Document)
            }
            AnimationTimelineValue::Scroll { scroller, axis } => {
                CssTimeline::Scroll(scroller, axis)
            }
            AnimationTimelineValue::View { axis, inset } => CssTimeline::View(axis, inset),
            AnimationTimelineValue::Named(name) => {
                CssTimeline::Named(self.css_animations.timeline_names.index(&name))
            }
        };
        RetainedAnimationTimeline::Css {
            timeline,
            range: AnimationRangeEdge::range(
                style.animation_range_start.at(index),
                style.animation_range_end.at(index),
            ),
            target,
        }
    }

    /// `timeline` with what it follows now in the layout with `boxes`. `None`
    /// while it follows nothing.
    pub(crate) fn followed_timeline(
        &self,
        timeline: RetainedAnimationTimeline,
        boxes: &LayoutBoxes,
    ) -> Option<RetainedAnimationTimeline> {
        let RetainedAnimationTimeline::Css {
            timeline,
            range,
            target,
        } = timeline
        else {
            return Some(timeline);
        };
        let node = self.resolve(target).ok()?;
        let source = match timeline {
            CssTimeline::Scroll(scroller, axis) => AnimationTimelineSource::Scroll {
                source: match scroller {
                    TimelineScroller::Own => target,
                    TimelineScroller::Root => self.node_handle(self.document.root())?,
                    TimelineScroller::Nearest => self.node_handle(
                        boxes
                            .scroller(self.boxed_origin(node))
                            .unwrap_or(self.document.root()),
                    )?,
                },
                axis,
            },
            CssTimeline::View(axis, inset) => AnimationTimelineSource::ViewWithInset {
                subject: target,
                axis,
                inset,
            },
            CssTimeline::Named(index) => {
                let name = &self.css_animations.timeline_names.names[index as usize];
                self.named_timeline(node, index, name)?
            }
        };
        Some(RetainedAnimationTimeline::Attachment {
            source,
            range,
            offset_reference: target,
        })
    }

    /// A backdrop has no box in the fragment tree; its element stands for it.
    fn boxed_origin(&self, node: NodeId) -> NodeId {
        self.backdrop_origin(node).unwrap_or(node)
    }

    /// The timeline that `name` means for an animation of `node`: the one
    /// the nearest element declares, among `node` and its ancestors. An
    /// ancestor with the name in its `timeline-scope` stands for the one
    /// descendant that declares it.
    fn named_timeline(
        &self,
        node: NodeId,
        index: u32,
        name: &str,
    ) -> Option<AnimationTimelineSource> {
        let mut current = node;
        while !current.is_none() {
            let style = self.document.node(current).computed_style();
            if let Some(owner) = self.node_handle(current) {
                if let Some(source) = declared(style, owner, name) {
                    return Some(source);
                }
            }
            if style.timeline_scope.contains(name) {
                let mut scoped = self.css_animations.scoped_timelines.borrow_mut();
                let Some(scoped) = scoped.as_mut() else {
                    return self.scoped_timeline(current, name);
                };
                return *scoped
                    .entry((current, index))
                    .or_insert_with(|| self.scoped_timeline(current, name));
            }
            current = self.style_parent(current);
        }
        None
    }

    /// The timeline called `name` in the subtree of `scope`; `None` when no
    /// descendant or more than one declares it. A descendant with a scope of
    /// its own for the name keeps those inside it to itself.
    fn scoped_timeline(&self, scope: NodeId, name: &str) -> Option<AnimationTimelineSource> {
        let mut found = None;
        let mut stack: Vec<_> = self.document.children(scope).collect();
        while let Some(node) = stack.pop() {
            let style = self.document.node(node).computed_style();
            let declared = self
                .node_handle(node)
                .and_then(|owner| declared(style, owner, name));
            if declared.is_some() {
                if found.is_some() {
                    return None;
                }
                found = declared;
            }
            if style.timeline_scope == TimelineScope::None || !style.timeline_scope.contains(name) {
                stack.extend(self.document.children(node));
            }
        }
        found
    }
}
