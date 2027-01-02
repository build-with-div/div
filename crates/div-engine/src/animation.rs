use crate::{Engine, EngineError, NodeHandle};
use div_dom::NodeId;
use div_style::{
    apply_to_computed, value_from_computed, AnimationAttachmentRange, AnimationOptions,
    AnimationPhase, AnimationTimingSeconds, CompositedStyleValue, Keyframes, PlayState,
    PropertyKeyframes, StyleProperty, StyleValue, TimelineAxis, TimelineRange, ViewTimelineInset,
};
use std::collections::HashSet;

mod preview;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct AnimationId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd)]
pub struct ScrollAnimationId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationEventKind {
    Start,
    Iteration,
    End,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationEvent {
    pub animation: AnimationId,
    pub target: NodeHandle,
    pub property: StyleProperty,
    pub kind: AnimationEventKind,
    pub elapsed_time_ms: f64,
    pub iteration: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AnimationTimeline {
    #[default]
    Document,
    Scroll {
        source: NodeHandle,
        axis: TimelineAxis,
        range: TimelineRange,
    },
    View {
        subject: NodeHandle,
        axis: TimelineAxis,
        range: TimelineRange,
    },
}

/// An additive timeline source independent of attachment range semantics.
/// This preserves the existing `AnimationTimeline` variants and matches.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum AnimationTimelineSource {
    #[default]
    Document,
    Scroll {
        source: NodeHandle,
        axis: TimelineAxis,
    },
    View {
        subject: NodeHandle,
        axis: TimelineAxis,
    },
    ViewWithInset {
        subject: NodeHandle,
        axis: TimelineAxis,
        inset: ViewTimelineInset,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RetainedAnimationTimeline {
    Legacy(AnimationTimeline),
    Attachment {
        source: AnimationTimelineSource,
        range: AnimationAttachmentRange,
        offset_reference: NodeHandle,
    },
    Rebound {
        source: AnimationTimelineSource,
        range: RetainedTimelineRange,
        offset_reference: NodeHandle,
    },
    /// An `animation-timeline` that is not `auto`. What it follows is found
    /// again at each look (`css_timelines.rs`).
    Css {
        timeline: crate::css_timelines::CssTimeline,
        range: AnimationAttachmentRange,
        target: NodeHandle,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum RetainedTimelineRange {
    Browser(AnimationAttachmentRange),
    LegacyOriented(TimelineRange),
}

impl RetainedAnimationTimeline {
    pub(crate) fn source(self) -> AnimationTimelineSource {
        match self {
            Self::Legacy(AnimationTimeline::Document) => AnimationTimelineSource::Document,
            Self::Legacy(AnimationTimeline::Scroll { source, axis, .. }) => {
                AnimationTimelineSource::Scroll { source, axis }
            }
            Self::Legacy(AnimationTimeline::View { subject, axis, .. }) => {
                AnimationTimelineSource::View { subject, axis }
            }
            Self::Attachment { source, .. } | Self::Rebound { source, .. } => source,
            // The element that everything else is found from.
            Self::Css { target, .. } => AnimationTimelineSource::View {
                subject: target,
                axis: TimelineAxis::Block,
            },
        }
    }

    pub(crate) fn is_document(self) -> bool {
        matches!(self.source(), AnimationTimelineSource::Document)
    }

    pub(crate) fn legacy_range(self) -> Option<TimelineRange> {
        match self {
            Self::Legacy(
                AnimationTimeline::Scroll { range, .. } | AnimationTimeline::View { range, .. },
            ) => Some(range),
            Self::Rebound {
                range: RetainedTimelineRange::LegacyOriented(range),
                ..
            } => Some(range),
            _ => None,
        }
    }

    pub(crate) fn attachment(self) -> Option<(AnimationAttachmentRange, NodeHandle)> {
        match self {
            Self::Attachment {
                range,
                offset_reference,
                ..
            } => Some((range, offset_reference)),
            Self::Rebound {
                range: RetainedTimelineRange::Browser(range),
                offset_reference,
                ..
            } => Some((range, offset_reference)),
            Self::Css { range, target, .. } => Some((range, target)),
            _ => None,
        }
    }

    fn inactive_browser_timing(
        self,
        options: &AnimationOptions,
    ) -> Option<(AnimationOptions, AnimationTimingSeconds)> {
        let (range, _) = self.attachment()?;
        // GetDuration() is100s. Empty TimelineRange resolves every present
        // offset to zero; omitted start/end independently default to0/1.
        Some(crate::animation_timeline::normalize_progress_timing(
            options,
            100.0,
            0.0,
            if range.end.is_none() { 1.0 } else { 0.0 },
            false,
        ))
    }

    fn inactive_browser_start(self, rate: f64) -> Option<f64> {
        let (range, _) = self.attachment()?;
        Some(
            100.0
                * if rate < 0.0 && range.end.is_none() {
                    1.0
                } else {
                    0.0
                },
        )
    }

    fn with_source(self, source: AnimationTimelineSource, target: NodeHandle) -> Self {
        let (range, offset_reference) = match self {
            Self::Legacy(AnimationTimeline::Document) => (
                RetainedTimelineRange::Browser(AnimationAttachmentRange::default()),
                target,
            ),
            Self::Legacy(
                AnimationTimeline::Scroll { range, .. } | AnimationTimeline::View { range, .. },
            ) => (RetainedTimelineRange::LegacyOriented(range), target),
            Self::Attachment {
                range,
                offset_reference,
                ..
            } => (RetainedTimelineRange::Browser(range), offset_reference),
            Self::Rebound {
                range,
                offset_reference,
                ..
            } => (range, offset_reference),
            Self::Css { range, target, .. } => (RetainedTimelineRange::Browser(range), target),
        };
        Self::Rebound {
            source,
            range,
            offset_reference,
        }
    }
}

fn canonical_timeline_source(source: AnimationTimelineSource) -> AnimationTimelineSource {
    match source {
        AnimationTimelineSource::ViewWithInset {
            subject,
            axis,
            inset,
        } if inset == ViewTimelineInset::default() => {
            AnimationTimelineSource::View { subject, axis }
        }
        source => source,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationState {
    pub id: AnimationId,
    pub target: NodeHandle,
    pub property: StyleProperty,
    pub play_state: PlayState,
    pub current_time_ms: f64,
    pub iteration: u64,
    pub phase: AnimationPhase,
    pub finished: bool,
}

#[derive(Clone)]
pub(crate) struct AnimationInstance {
    pub target: NodeHandle,
    pub keyframes: PropertyKeyframes,
    pub options: AnimationOptions,
    pub timing_options: AnimationOptions,
    pub timing_seconds: AnimationTimingSeconds,
    // Boundary alignment belongs to the normalized timing cache, not to each
    // sampled local time. A seek can clear automatic start alignment without
    // invalidating these retained phase operands (pinned .50 animation_effect).
    normalized_boundary_alignment: (bool, bool),
    normalized_timing_dirty: bool,
    pub timeline: RetainedAnimationTimeline,
    pub timeline_snapshot: Option<crate::animation_timeline::ProgressTimelineSnapshot>,
    // A rebound inactive browser clock has GetDuration's100s normalization
    // even without geometry. Its held time rescales on the first active tick.
    rebound_duration_seconds: Option<f64>,
    /// Clock seconds per public second: a scroll or view timeline's clock
    /// counts device pixels, the public one CSS pixels (RFC 0011).
    clock_scale: f64,
    // The old document adapter stores a numeric anchor while paused/held.
    // Keep logical presence and the authoritative held-start independently so
    // setTimeline cannot confuse a paused hold with a finished start+hold.
    document_start_time_seconds: Option<f64>,
    pub auto_align_start_time: bool,
    pub pending_progress_seek: Option<f64>,
    pub progress_pause_pending: bool,
    pub progress_start_resolved: bool,
    pub start_time_seconds: f64,
    pub offset_seconds: f64,
    pub hold_time_seconds: Option<f64>,
    pub last_sample: Option<EffectSample>,
    pub last_phase: Option<AnimationPhase>,
    pub last_iteration: u64,
    pub last_current_time_seconds: f64,
    // OnValidateSnapshot clears progress previous_current_time_ when a new
    // automatic start is requested. Event elapsed history stays separate.
    previous_progress_time_seconds: Option<f64>,
    pub ended: bool,
    /// Set for the effects of CSS transitions and CSS animations.
    pub css: Option<crate::css_animations::CssEffect>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EffectSample {
    progress: f64,
    before: bool,
}

impl EffectSample {
    pub(crate) fn progress(self) -> f64 {
        self.progress
    }
}

impl AnimationInstance {
    /// An effect on the document timeline whose time is zero at `now`.
    pub(crate) fn on_document_timeline(
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        now: f64,
    ) -> Self {
        Self {
            target,
            keyframes,
            timing_options: options.clone(),
            timing_seconds: AnimationTimingSeconds::from_options(&options),
            normalized_boundary_alignment: (false, false),
            normalized_timing_dirty: false,
            timeline: RetainedAnimationTimeline::Legacy(AnimationTimeline::Document),
            timeline_snapshot: None,
            rebound_duration_seconds: None,
            clock_scale: 1.0,
            document_start_time_seconds: (options.play_state != PlayState::Paused).then_some(now),
            auto_align_start_time: true,
            pending_progress_seek: None,
            progress_pause_pending: false,
            progress_start_resolved: true,
            start_time_seconds: now,
            offset_seconds: 0.0,
            hold_time_seconds: (options.play_state == PlayState::Paused).then_some(0.0),
            last_sample: None,
            last_phase: None,
            last_iteration: 0,
            last_current_time_seconds: 0.0,
            previous_progress_time_seconds: None,
            ended: false,
            css: None,
            options,
        }
    }

    /// The effect of a CSS animation on `timeline`, which is not the document
    /// timeline. Its start aligns with the range at the first look at it.
    pub(crate) fn on_css_timeline(
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        timeline: RetainedAnimationTimeline,
    ) -> Self {
        Self {
            timeline,
            normalized_timing_dirty: true,
            document_start_time_seconds: None,
            progress_start_resolved: false,
            hold_time_seconds: None,
            ..Self::on_document_timeline(target, keyframes, options, 0.0)
        }
    }

    /// This CSS animation with other options or another timeline. On a scroll
    /// timeline it aligns with its range again. One that comes back to time
    /// goes on from the progress it had (Web Animations 2, "Setting the
    /// timeline of an animation").
    pub(crate) fn rebound(
        &self,
        options: AnimationOptions,
        timeline: RetainedAnimationTimeline,
        now: f64,
    ) -> Self {
        let next = if timeline.is_document() {
            let end = AnimationTimingSeconds::from_options(&options).effect_end(options.iterations);
            let old_end = self.timing_seconds.effect_end(self.options.iterations);
            let time = self
                .last_sample
                .map_or(0.0, |_| self.last_current_time_seconds);
            let progress = if old_end > 0.0 && old_end.is_finite() && end.is_finite() {
                time / old_end
            } else {
                0.0
            };
            let mut next = Self::on_document_timeline(
                self.target,
                self.keyframes.clone(),
                options,
                now - progress * end,
            );
            if let Some(held) = &mut next.hold_time_seconds {
                *held = progress * end;
            }
            next
        } else {
            Self::on_css_timeline(self.target, self.keyframes.clone(), options, timeline)
        };
        Self {
            last_sample: self.last_sample,
            last_phase: self.last_phase,
            last_iteration: self.last_iteration,
            css: self.css,
            ..next
        }
    }

    /// Change a document-timeline effect's options and keep its time: a
    /// paused effect holds it, a resumed one goes on from it.
    pub(crate) fn retime(&mut self, options: AnimationOptions, now: f64) {
        let was_paused = self.options.play_state == PlayState::Paused;
        let paused = options.play_state == PlayState::Paused;
        if paused && !was_paused {
            self.hold_time_seconds = Some(self.current_time(now));
        } else if !paused {
            if let (true, Some(held)) = (was_paused, self.hold_time_seconds) {
                self.start_time_seconds = now - held;
            }
            self.hold_time_seconds = None;
        }
        self.timing_seconds = AnimationTimingSeconds::from_options(&options);
        self.timing_options = options.clone();
        self.options = options;
        self.ended = false;
    }

    pub(crate) fn sample_local_time_with_direction(
        &self,
        local_time_seconds: f64,
    ) -> (div_style::AnimationSample, bool) {
        let (start, end) = self.normalized_boundary_alignment;
        self.timing_options
            .sample_local_time_seconds_with_direction_and_boundaries(
                local_time_seconds,
                self.timing_seconds,
                start,
                end,
            )
    }

    fn normalize_progress_timing(&mut self) {
        let Some(timeline) = self.timeline_snapshot else {
            return;
        };
        (self.timing_options, self.timing_seconds) = timeline.normalize(&self.options);
        self.normalized_boundary_alignment = timeline.boundary_alignment(
            &self.timing_options,
            self.timing_seconds,
            self.auto_align_start_time,
        );
        self.normalized_timing_dirty = false;
    }

    // Document running time uses the authoritative start-time expression.
    // Progress timelines retain their separate local-offset adapter; held
    // time is already local and remains independent of the playback rate.
    fn current_time(&self, timeline_time_seconds: f64) -> f64 {
        self.hold_time_seconds
            .unwrap_or_else(|| self.running_time(timeline_time_seconds))
    }

    fn running_time(&self, timeline_time_seconds: f64) -> f64 {
        let running_time =
            (timeline_time_seconds - self.start_time_seconds) * self.options.playback_rate;
        if self.timeline.is_document() {
            running_time
        } else {
            self.offset_seconds + running_time
        }
    }

    fn unlimited_progress_time(&self, timeline_time_seconds: f64) -> f64 {
        // UnlimitedCurrentTime checks the logical play state. A pending pause
        // already reports paused before its ready task clears the stored start.
        if self.options.play_state == PlayState::Paused
            || self.progress_pause_pending
            || !self.progress_start_resolved
        {
            self.current_time(timeline_time_seconds)
        } else {
            self.running_time(timeline_time_seconds)
        }
    }

    fn progress_positive_endpoint(&self, local_time_seconds: f64) -> bool {
        // Pinned .50 GreaterThanOrEqualWithinTimeTolerance compares reflected
        // milliseconds with Animation::kTimeToleranceMs, not phase tolerance.
        let current_ms = local_time_seconds * 1000.0;
        let end_ms = self.timing_seconds.effect_end(self.options.iterations) * 1000.0;
        (current_ms - end_ms).abs() < 0.001 || current_ms > end_ms
    }

    fn reached_endpoint(&self, local_time_seconds: f64) -> bool {
        self.options.play_state == PlayState::Running
            && !self.progress_pause_pending
            && ((self.options.playback_rate > 0.0
                && if self.timeline.is_document() {
                    local_time_seconds >= self.timing_seconds.effect_end(self.options.iterations)
                } else {
                    self.progress_positive_endpoint(local_time_seconds)
                })
                || (self.options.playback_rate < 0.0 && local_time_seconds <= 0.0))
    }

    fn update_progress_finished_hold(&mut self, timeline_time_seconds: f64, did_seek: bool) {
        if self.timeline.is_document()
            || self.timeline_snapshot.is_none()
            || self.options.play_state == PlayState::Paused
            || self.progress_pause_pending
            || !self.progress_start_resolved
            || self.options.playback_rate == 0.0
        {
            return;
        }
        // UpdateFinishedState uses held current time for a discontinuous seek,
        // but CalculateCurrentTime for ticks. Nonmonotonic timelines can then
        // leave a finished boundary even while CurrentTimeInternal is held.
        let unconstrained = if did_seek {
            self.current_time(timeline_time_seconds)
        } else {
            self.running_time(timeline_time_seconds)
        };
        if self.options.playback_rate > 0.0 && self.progress_positive_endpoint(unconstrained) {
            let end = self.timing_seconds.effect_end(self.options.iterations);
            self.hold_time_seconds = Some(if did_seek {
                unconstrained
            } else if self
                .previous_progress_time_seconds
                .is_some_and(|previous| previous > end)
            {
                self.previous_progress_time_seconds
                    .expect("resolved outside progress time")
            } else {
                end
            });
        } else if self.options.playback_rate < 0.0 && unconstrained <= 0.0 {
            let held = if did_seek {
                Some(unconstrained)
            } else if self
                .previous_progress_time_seconds
                .is_none_or(|previous| previous <= 0.0)
            {
                self.previous_progress_time_seconds
            } else {
                Some(0.0)
            };
            // This is TimingCalculations::IsWithinAnimationTimeEpsilon, a
            // distinct two-bit double arithmetic rule, not the 1us phase rule.
            self.hold_time_seconds = held.map(|held| {
                if held.abs() <= 2.0 * f64::EPSILON {
                    0.0
                } else {
                    held
                }
            });
        } else {
            if did_seek {
                if let Some(held) = self.hold_time_seconds {
                    self.start_time_seconds =
                        timeline_time_seconds - held / self.options.playback_rate;
                    self.offset_seconds = 0.0;
                }
            }
            self.hold_time_seconds = None;
        }
    }

    fn seek_progress_time(&mut self, timeline_time_seconds: f64, local_time_seconds: f64) {
        // SetCurrentTimeInternal preserves an existing finished or paused
        // hold. Reanchoring it first would subtract a large cover clock and
        // lose the exact requested outside time before pause/resize.
        if self.hold_time_seconds.is_some()
            || !self.progress_start_resolved
            || self.options.play_state == PlayState::Paused
            || self.options.playback_rate == 0.0
            || self.timeline_snapshot.is_none()
        {
            self.hold_time_seconds = Some(local_time_seconds);
        } else {
            self.reanchor_progress(timeline_time_seconds, local_time_seconds);
        }
        if self.timeline_snapshot.is_none() {
            // SetCurrentTimeInternal clears start_time on an inactive timeline.
            self.progress_start_resolved = false;
        }
        self.update_progress_finished_hold(timeline_time_seconds, true);
        // A later continuous sample retains an explicitly outside time rather
        // than the boundary that was current before this discontinuous seek.
        self.last_current_time_seconds = self.current_time(timeline_time_seconds);
        self.previous_progress_time_seconds = Some(self.last_current_time_seconds);
    }

    fn reanchor_progress(&mut self, timeline_time_seconds: f64, local_time_seconds: f64) {
        self.offset_seconds = 0.0;
        if self.options.play_state == PlayState::Paused
            || self.options.playback_rate == 0.0
            || self.timeline_snapshot.is_none()
        {
            self.hold_time_seconds = Some(local_time_seconds);
            self.start_time_seconds = timeline_time_seconds;
            self.progress_start_resolved = false;
        } else {
            self.progress_start_resolved = true;
            self.hold_time_seconds = None;
            self.start_time_seconds =
                timeline_time_seconds - local_time_seconds / self.options.playback_rate;
        }
    }

    fn refresh_progress_snapshot(
        &mut self,
        next: Option<crate::animation_timeline::ProgressTimelineSnapshot>,
    ) -> bool {
        let previous = self.clone();
        if previous.timeline.is_document() {
            return false;
        }
        let mut resolved_seek = false;
        let instance = self;
        if let Some(next) = next {
            // ScrollSnapshotTimeline passes HasConsistentLayout to
            // OnValidateSnapshot. Current scroll/time alone is not a normalized
            // timing invalidation; genuine cover/view or attachment changes are.
            let geometry_changed = previous.timeline_snapshot.is_none_or(|old| {
                !old.has_consistent_normalized_layout(next)
                    || old.attachment_start_fraction != next.attachment_start_fraction
                    || old.attachment_end_fraction != next.attachment_end_fraction
            });
            if let Some(old_duration) = previous
                .timeline_snapshot
                .map(|old| old.duration_seconds)
                .or(previous.rebound_duration_seconds)
            {
                let duration_changed = old_duration != next.duration_seconds;
                if duration_changed {
                    // OnValidateSnapshot explicitly divides reflected milliseconds;
                    // preserve that operation order only for resize rescaling.
                    if let Some(held) = instance.hold_time_seconds {
                        let progress = (held * 1000.0) / (old_duration * 1000.0);
                        instance.hold_time_seconds = Some(progress * next.duration_seconds);
                    }
                    if instance.progress_start_resolved
                        && !instance.auto_align_start_time
                        && instance.options.playback_rate != 0.0
                    {
                        // Blink replaces the timeline snapshot and rescales
                        // hold before UnlimitedCurrentTime reads the NEW clock
                        // with the previous start and old duration. Pending
                        // pause uses that already rescaled held current time.
                        let progress =
                            (instance.unlimited_progress_time(next.clock_time_seconds()) * 1000.0)
                                / (old_duration * 1000.0);
                        let current = progress * next.duration_seconds;
                        instance.start_time_seconds =
                            next.clock_time_seconds() - current / instance.options.playback_rate;
                    }
                }
            }
            let needs_new_start = if instance.options.play_state == PlayState::Paused
                || instance.progress_pause_pending
            {
                !instance.progress_start_resolved && instance.hold_time_seconds.is_none()
            } else {
                instance.auto_align_start_time
                    && (!instance.progress_start_resolved || geometry_changed)
            };
            if needs_new_start {
                // Pinned OnValidateSnapshot resolves only a missing start or
                // changed layout/range. Merely setting equal range endpoints
                // restores the policy flag without replacing a manual anchor.
                instance.previous_progress_time_seconds = None;
                let previous_start = instance
                    .progress_start_resolved
                    .then_some(instance.start_time_seconds);
                let start = next.automatic_start_time_seconds(instance.options.playback_rate);
                instance.start_time_seconds = start;
                instance.offset_seconds = 0.0;
                instance.progress_start_resolved = true;
                if previous_start != Some(start) {
                    instance.hold_time_seconds = None;
                }
                instance.normalized_timing_dirty = true;
            }
            instance.timeline_snapshot = Some(next);
            instance.rebound_duration_seconds = None;
            instance.clock_scale = next.zoom;
            if instance.normalized_timing_dirty || geometry_changed {
                instance.normalize_progress_timing();
            }
            if let Some(percentage) = instance.pending_progress_seek.take() {
                resolved_seek = true;
                instance.seek_progress_time(
                    next.clock_time_seconds(),
                    next.time_from_percentage(percentage),
                );
            }
            if !instance.progress_start_resolved
                && instance.options.play_state == PlayState::Running
                && instance.options.playback_rate != 0.0
            {
                if let Some(held) = instance.hold_time_seconds {
                    // Resolve the pending running start at an active snapshot,
                    // after converting any retained percentage request.
                    instance.start_time_seconds =
                        next.clock_time_seconds() - held / instance.options.playback_rate;
                    instance.offset_seconds = 0.0;
                    instance.progress_start_resolved = true;
                    resolved_seek = true;
                }
            }
            if matches!(instance.timeline, RetainedAnimationTimeline::Css { .. })
                && instance.options.play_state == PlayState::Paused
                && instance.hold_time_seconds.is_none()
            {
                // A paused animation keeps the place the scroll offset gives
                // it at its first look.
                instance.hold_time_seconds = Some(instance.running_time(next.clock_time_seconds()));
            }
        }
        instance.timeline_snapshot = next;
        resolved_seek
    }

    fn normalize_rebound_timing(&mut self) {
        if self.timeline.is_document() {
            self.timing_options = self.options.clone();
            self.timing_seconds = AnimationTimingSeconds::from_options(&self.options);
            self.normalized_boundary_alignment = (false, false);
            self.normalized_timing_dirty = false;
            self.rebound_duration_seconds = None;
            self.clock_scale = 1.0;
        } else if let Some(snapshot) = self.timeline_snapshot {
            self.rebound_duration_seconds = None;
            self.clock_scale = snapshot.zoom;
            self.normalize_progress_timing();
        } else if let Some((options, seconds)) =
            self.timeline.inactive_browser_timing(&self.options)
        {
            self.timing_options = options;
            self.timing_seconds = seconds;
            self.normalized_boundary_alignment = (false, false);
            self.normalized_timing_dirty = false;
            self.rebound_duration_seconds = Some(100.0);
            self.clock_scale = 1.0;
        } else {
            // Oriented pixel ranges are the existing native extension. Their
            // no-geometry context stays authored until a physical cover exists.
            self.timing_options = self.options.clone();
            self.timing_seconds = AnimationTimingSeconds::from_options(&self.options);
            self.normalized_boundary_alignment = (false, false);
            self.normalized_timing_dirty = true;
            self.rebound_duration_seconds = None;
        }
    }

    fn logical_start_time(&self) -> Option<f64> {
        if self.timeline.is_document() {
            self.document_start_time_seconds
        } else {
            self.progress_start_resolved
                .then_some(self.start_time_seconds)
        }
    }

    fn set_document_current_time_start(&mut self, now: f64, current: f64) {
        // SetCurrentTimeInternal keeps an existing hold's start, including a
        // natural finished hold. Paused and zero-rate setters do not resolve it.
        if self.hold_time_seconds.is_none()
            && self.document_start_time_seconds.is_some()
            && self.options.playback_rate != 0.0
        {
            self.document_start_time_seconds = Some(now - current / self.options.playback_rate);
        }
    }

    fn reanchor(&mut self, timeline_time_seconds: f64, local_time_seconds: f64) {
        // Pinned .50 CalculateStartTime and CommitPendingPlay keep the
        // authoritative start time. An additive local offset is algebraically
        // equivalent, but changes the required IEEE operation order.
        self.offset_seconds = 0.0;
        self.hold_time_seconds = (self.options.play_state == PlayState::Paused
            || self.options.playback_rate == 0.0
            || (self.timeline.is_document() && self.reached_endpoint(local_time_seconds)))
        .then_some(local_time_seconds);
        self.start_time_seconds = if self.hold_time_seconds.is_some() {
            timeline_time_seconds
        } else {
            timeline_time_seconds - local_time_seconds / self.options.playback_rate
        };
    }
}

/// An animated scroll at the time of the latest frame.
#[derive(Clone, Copy)]
pub(crate) struct RunningScroll {
    /// Where it goes, in device pixels.
    pub(crate) to: (f64, f64),
    /// Its speed, in device pixels a millisecond.
    pub(crate) speed: (f64, f64),
}

#[derive(Clone)]
pub(crate) struct ScrollAnimationInstance {
    pub target: NodeHandle,
    /// Both offsets are in the layout's device pixels.
    pub(crate) from: (f64, f64),
    pub(crate) to: (f64, f64),
    start_time_ms: f64,
    duration_ms: f64,
    easing: div_style::Easing,
    /// Started by a script's scroll or a reveal, by `scroll-behavior`.
    pub(crate) by_script: bool,
    /// Its time starts with the next frame, not with the last one.
    awaits_frame: bool,
    /// How long before the frame it awaited it can have started.
    lead_ms: f64,
    /// Whether it has an end to report: not if it goes nowhere.
    has_end: bool,
}

impl Engine {
    pub fn smooth_scroll_to(
        &mut self,
        target: NodeHandle,
        x: f64,
        y: f64,
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<ScrollAnimationId, EngineError> {
        if !x.is_finite() || !y.is_finite() {
            return Err(EngineError::InvalidInput(
                "smooth-scroll coordinates must be finite",
            ));
        }
        let (x, y) = (self.device_px(x), self.device_px(y));
        self.smooth_scroll_to_device(target, x, y, duration_ms, easing)
    }

    /// [`Self::smooth_scroll_to`] with an offset in device pixels.
    pub(crate) fn smooth_scroll_to_device(
        &mut self,
        target: NodeHandle,
        x: f64,
        y: f64,
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<ScrollAnimationId, EngineError> {
        validate_scroll_animation_timing(duration_ms, &easing)?;
        let node = self.resolve(target)?;
        let clamped = self.clamp_scroll_offset(target, x, y)?;
        let clamped = self.resolve_native_scroll_endpoint(target, clamped.0, clamped.1)?;
        let source = self.document.node(node);
        let from = (source.scroll_left as f64, source.scroll_top as f64);
        let to = (clamped.0 as f64, clamped.1 as f64);
        // A scroll that another one replaces has no end of its own.
        let replaced = self.stop_scroll_animation(target);
        let has_end = from != to || replaced;
        let id = ScrollAnimationId(self.next_scroll_animation_id);
        self.next_scroll_animation_id = self.next_scroll_animation_id.wrapping_add(1).max(1);
        if self.reduced_motion || duration_ms == 0.0 {
            if from != to {
                let data = self.document.node_mut(node);
                data.scroll_left = to.0 as f32;
                data.scroll_top = to.1 as f32;
                self.invalidate_scroll(node);
                self.show_overlay_bars(node, (from.0 as f32, from.1 as f32));
            }
            if has_end {
                self.end_scroll(target);
            }
            return Ok(id);
        }
        self.scroll_animations.insert(
            id,
            ScrollAnimationInstance {
                target,
                from,
                to,
                start_time_ms: self.animation_time_ms,
                duration_ms,
                easing,
                by_script: false,
                awaits_frame: false,
                lead_ms: 0.0,
                has_end,
            },
        );
        Ok(id)
    }

    pub fn settle_scroll_snap(
        &mut self,
        target: NodeHandle,
        snap_points_x: &[f64],
        snap_points_y: &[f64],
        duration_ms: f64,
        easing: div_style::Easing,
    ) -> Result<Option<ScrollAnimationId>, EngineError> {
        if snap_points_x
            .iter()
            .chain(snap_points_y)
            .any(|v| !v.is_finite())
        {
            return Err(EngineError::InvalidInput(
                "scroll snap points must be finite",
            ));
        }
        // Validate even when the nearest point already equals the current offset.
        // Invalid inputs must not become successful no-ops or replace a live scroll.
        validate_scroll_animation_timing(duration_ms, &easing)?;
        let (x, y) = self.scroll_offset(target)?;
        let nearest = |current: f64, points: &[f64]| {
            points
                .iter()
                .copied()
                .min_by(|left, right| (left - current).abs().total_cmp(&(right - current).abs()))
        };
        let target_x = nearest(x, snap_points_x).unwrap_or(x);
        let target_y = nearest(y, snap_points_y).unwrap_or(y);
        if (target_x, target_y) == (x, y) {
            return Ok(None);
        }
        self.smooth_scroll_to(target, target_x, target_y, duration_ms, easing)
            .map(Some)
    }

    pub fn cancel_smooth_scroll(
        &mut self,
        animation: ScrollAnimationId,
    ) -> Result<(), EngineError> {
        let canceled = self
            .scroll_animations
            .remove(&animation)
            .ok_or(EngineError::InvalidInput("unknown smooth-scroll animation"))?;
        if canceled.has_end {
            self.end_scroll(canceled.target);
        }
        Ok(())
    }

    pub fn animate(
        &mut self,
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        timeline: AnimationTimeline,
    ) -> Result<AnimationId, EngineError> {
        self.start_animation(
            target,
            keyframes,
            options,
            RetainedAnimationTimeline::Legacy(timeline),
        )
    }

    /// Animate on a typed source with browser attachment/named-range semantics.
    /// The retained Engine owns geometry, controls, events and style sampling.
    pub fn animate_with_attachment_range(
        &mut self,
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        source: AnimationTimelineSource,
        range: AnimationAttachmentRange,
    ) -> Result<AnimationId, EngineError> {
        self.start_animation(
            target,
            keyframes,
            options,
            RetainedAnimationTimeline::Attachment {
                source,
                range,
                offset_reference: target,
            },
        )
    }

    pub fn transition<T>(
        &mut self,
        target: NodeHandle,
        property: StyleProperty,
        to: T,
        options: AnimationOptions,
    ) -> Result<AnimationId, EngineError>
    where
        T: Into<StyleValue>,
    {
        let node = self.resolve(target)?;
        let to = to.into();
        if !div_style::value_matches_property(property, &to) {
            return Err(EngineError::PropertyType { property });
        }
        options.validate().map_err(EngineError::from)?;
        initial_local_time(&options)?;
        let from = value_from_computed(self.document.node(node).computed_style(), property);
        let keyframes =
            PropertyKeyframes::typed(property, Keyframes::from_values(from, to.clone()))
                .map_err(EngineError::from)?;
        // The transition's target is an ordinary source declaration. It
        // shares shorthand ownership/removal with setters, while its first
        // keyframe captures the current presentation before the source changes.
        let candidate = self.staged_authored_property(target, property, to)?;
        let attribute = self.style_attribute_without(target, &[property], &[]);
        let previous = (candidate.is_some() || attribute.is_some()).then(|| {
            let candidate =
                candidate.unwrap_or_else(|| self.slots[target.index as usize].authored.editable());
            self.replace_inline_block(target, candidate, attribute)
        });
        match self.start_animation(
            target,
            keyframes,
            options,
            RetainedAnimationTimeline::Legacy(AnimationTimeline::Document),
        ) {
            Ok(id) => Ok(id),
            Err(error) => {
                if let Some(previous) = previous {
                    self.restore_inline_block(target, previous);
                }
                Err(error)
            }
        }
    }

    fn start_animation(
        &mut self,
        target: NodeHandle,
        keyframes: PropertyKeyframes,
        options: AnimationOptions,
        timeline: RetainedAnimationTimeline,
    ) -> Result<AnimationId, EngineError> {
        let node = self.resolve(target)?;
        options.validate().map_err(EngineError::from)?;
        self.validate_timeline(timeline)?;
        if !timeline.is_document() {
            self.update()?;
        }
        let timeline_snapshot = self.progress_timeline_snapshot(timeline);
        let (timing_options, timing_seconds) = timeline_snapshot.map_or_else(
            || {
                (
                    options.clone(),
                    AnimationTimingSeconds::from_options(&options),
                )
            },
            |snapshot| snapshot.normalize(&options),
        );
        let normalized_boundary_alignment = timeline_snapshot.map_or((false, false), |snapshot| {
            snapshot.boundary_alignment(&timing_options, timing_seconds, true)
        });
        let initial_time = if timeline.is_document() {
            initial_local_time(&options)?
        } else {
            0.0
        };
        let timeline_now = self.timeline_time(timeline, &options)?;
        let start_time_seconds = if timeline.is_document() {
            if options.play_state == PlayState::Paused || options.playback_rate == 0.0 {
                timeline_now
            } else {
                timeline_now - initial_time / options.playback_rate
            }
        } else {
            timeline_snapshot.map_or(0.0, |snapshot| {
                snapshot.automatic_start_time_seconds(options.playback_rate)
            })
        };
        let held = options.play_state == PlayState::Paused
            || (timeline.is_document() && options.playback_rate == 0.0);
        let initial_hold = if timeline.is_document() {
            initial_time
        } else {
            (timeline_now - start_time_seconds) * options.playback_rate
        };
        let progress_start_resolved = timeline.is_document()
            || (timeline_snapshot.is_some() && options.play_state == PlayState::Running);
        let document_start_time_seconds = (timeline.is_document()
            && options.play_state != PlayState::Paused)
            .then_some(start_time_seconds);
        let previous_base = self.slots[target.index as usize]
            .animation_base_style
            .clone();
        let previous_properties = self.slots[target.index as usize]
            .animation_properties
            .clone();
        if previous_base.is_none() {
            let base = self.unanimated_style(node, target.index)?;
            self.slots[target.index as usize].animation_base_style = Some(base);
        }
        let properties = self.slots[target.index as usize]
            .animation_properties
            .get_or_insert_default();
        std::sync::Arc::make_mut(properties).extend(
            keyframes
                .effect_properties()
                .iter()
                .map(|property| *property as u16),
        );
        let id = AnimationId(self.next_animation_id);
        self.next_animation_id = self.next_animation_id.wrapping_add(1).max(1);
        self.animations.insert(
            id,
            AnimationInstance {
                target,
                keyframes,
                options,
                timing_options,
                timing_seconds,
                normalized_boundary_alignment,
                normalized_timing_dirty: !timeline.is_document() && timeline_snapshot.is_none(),
                timeline,
                timeline_snapshot,
                rebound_duration_seconds: None,
                clock_scale: if timeline.is_document() {
                    1.0
                } else {
                    self.document.zoom()
                },
                document_start_time_seconds,
                auto_align_start_time: true,
                pending_progress_seek: None,
                progress_pause_pending: false,
                progress_start_resolved,
                start_time_seconds,
                offset_seconds: 0.0,
                hold_time_seconds: held.then_some(initial_hold),
                last_sample: None,
                last_phase: None,
                last_iteration: 0,
                last_current_time_seconds: initial_time,
                previous_progress_time_seconds: None,
                ended: false,
                css: None,
            },
        );
        // On document timelines sampling does not require a layout update.
        // Do not publish a targeted restyle (which itself applies a pending
        // selector restyle) and then restyle every root as well.
        let pending = self.restyle_pending();
        let refreshed = if !self.animations.has_progress_timelines() {
            let ids = if pending {
                self.animations.keys().copied().collect()
            } else {
                #[cfg(debug_assertions)]
                self.debug_assert_samples_current(id);
                vec![id]
            };
            self.sample_animation_ids(ids, None).and_then(|_| {
                if pending {
                    self.recompute_authored_styles()
                } else {
                    self.refresh_inherited_styles(node)
                }
            })
        } else {
            self.sample_animations().and_then(|()| {
                if self.restyle_pending() {
                    self.recompute_authored_styles()
                } else {
                    self.refresh_inherited_styles(node)
                }
            })
        };
        if let Err(error) = refreshed {
            // No callback runs while the Engine is borrowed. Failed source
            // resolution must not leave a returned-error effect or its events.
            self.animations.remove(&id);
            self.animation_events.retain(|event| event.animation != id);
            let slot = &mut self.slots[target.index as usize];
            slot.animation_base_style = previous_base;
            slot.animation_properties = previous_properties;
            return Err(error);
        }
        Ok(id)
    }

    pub fn pause_animation(&mut self, id: AnimationId) -> Result<(), EngineError> {
        let pending = {
            let instance = self.animation_instance(id)?;
            !instance.timeline.is_document() && instance.options.play_state != PlayState::Paused
        };
        if pending {
            // PauseInternal sets pending_pause before updating finished state.
            // A layout barrier must not replace an explicit tiny-range hold
            // with EffectEnd before the pause commits its requested time.
            self.animations
                .get_mut(&id)
                .expect("live animation")
                .progress_pause_pending = true;
        }
        let update = self.update().map(|_| ());
        if pending {
            if let Some(instance) = self.animations.get_mut(&id) {
                instance.progress_pause_pending = false;
            }
        }
        update?;
        let snapshot = self.animation_instance(id)?.clone();
        if snapshot.options.play_state == PlayState::Paused {
            return Ok(());
        }
        let now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
        let current = snapshot.current_time(now);
        let instance = self.animations.get_mut(&id).expect("live animation");
        instance.options.play_state = PlayState::Paused;
        instance.timing_options.play_state = PlayState::Paused;
        if instance.timeline.is_document() {
            instance.document_start_time_seconds = None;
            instance.reanchor(now, current);
        } else {
            // PauseInternal preserves a resolved automatic start policy. Only
            // an explicit time setter disables it; pausing alone does not
            // invalidate the cached normalized boundary flags either.
            instance.reanchor_progress(now, current);
        }
        self.sample_animations()
    }

    pub fn play_animation(&mut self, id: AnimationId) -> Result<(), EngineError> {
        self.update()?;
        let snapshot = self.animation_instance(id)?.clone();
        let now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
        let mut current = snapshot.current_time(now);
        if !snapshot.timeline.is_document() {
            let instance = self.animations.get_mut(&id).expect("live animation");
            instance.options.play_state = PlayState::Running;
            instance.timing_options.play_state = PlayState::Running;
            instance.auto_align_start_time = true;
            // PlayInternal requests a newly resolved automatic start, which
            // invalidates normalized timing in OnValidateSnapshot.
            instance.normalized_timing_dirty = true;
            // A newer play request supersedes an unresolved percentage seek.
            // Its time will come from the retained range's automatic alignment.
            instance.pending_progress_seek = None;
            instance.offset_seconds = 0.0;
            // PlayInternal holds current time and clears the logical start;
            // OnValidateSnapshot performs automatic resolution and resets the
            // finished-state history before the next continuous sample.
            instance.hold_time_seconds = Some(current);
            instance.progress_start_resolved = false;
            return self.sample_animations();
        }
        if snapshot.timeline.is_document() {
            let end = snapshot
                .timing_seconds
                .effect_end(snapshot.options.iterations);
            let rate = snapshot.options.playback_rate;
            if rate > 0.0 && (current < 0.0 || current >= end) {
                current = 0.0;
            } else if rate < 0.0 && (current <= 0.0 || current > end) {
                if !end.is_finite() {
                    return Err(EngineError::InvalidInput(
                        "cannot start reverse playback at an infinite effect end",
                    ));
                }
                current = end;
            }
        }
        if snapshot.options.play_state == PlayState::Running
            && !snapshot.ended
            && current == snapshot.current_time(now)
        {
            return Ok(());
        }
        let instance = self.animations.get_mut(&id).expect("live animation");
        instance.options.play_state = PlayState::Running;
        instance.timing_options.play_state = PlayState::Running;
        // Native play commits its ready clock here, including rate-zero play.
        instance.document_start_time_seconds = Some(if instance.options.playback_rate == 0.0 {
            now
        } else {
            now - current / instance.options.playback_rate
        });
        instance.reanchor(now, current);
        self.sample_animations()
    }

    pub fn seek_animation(
        &mut self,
        id: AnimationId,
        current_time_ms: f64,
    ) -> Result<(), EngineError> {
        if !current_time_ms.is_finite() {
            return Err(EngineError::InvalidInput(
                "animation seek time must be finite",
            ));
        }
        self.animation_instance(id)?;
        // A new device scale or timeline geometry changes the clock's scale.
        self.update()?;
        let scale = self.animation_instance(id)?.clock_scale;
        self.seek_animation_seconds(id, current_time_ms / 1000.0 * scale)
    }

    fn seek_animation_seconds(
        &mut self,
        id: AnimationId,
        current_time_seconds: f64,
    ) -> Result<(), EngineError> {
        self.update()?;
        let snapshot = self.animation_instance(id)?.clone();
        let now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
        let instance = self.animations.get_mut(&id).expect("live animation");
        // Explicit native local time replaces any earlier unresolved percentage.
        instance.pending_progress_seek = None;
        // Public setCurrentTime clears alignment even on a document clock;
        // a later paused source rebind must retain that authored policy.
        instance.auto_align_start_time = false;
        if instance.timeline.is_document() {
            instance.set_document_current_time_start(now, current_time_seconds);
            instance.reanchor(now, current_time_seconds);
        } else {
            instance.auto_align_start_time = false;
            instance.seek_progress_time(now, current_time_seconds);
        }
        self.sample_animations_for_update(Some(id))
    }

    pub fn set_animation_playback_rate(
        &mut self,
        id: AnimationId,
        playback_rate: f64,
    ) -> Result<(), EngineError> {
        if !playback_rate.is_finite() {
            return Err(EngineError::InvalidInput(
                "animation playback rate must be finite",
            ));
        }
        self.update()?;
        let snapshot = self.animation_instance(id)?.clone();
        let now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
        let current = snapshot.current_time(now);
        let current = if snapshot.timeline.is_document() {
            // Pinned .50 setPlaybackRate preserves through currentTime's
            // millisecond reflection and setCurrentTime's seconds conversion.
            (current * 1000.0) / 1000.0
        } else {
            current
        };
        let instance = self.animations.get_mut(&id).expect("live animation");
        instance.options.playback_rate = playback_rate;
        instance.timing_options.playback_rate = playback_rate;
        if !instance.timeline.is_document() {
            // Both an actual rate change and setting the same rate invalidate
            // normalized timing in pinned .50 setPlaybackRate.
            instance.normalized_timing_dirty = true;
        }
        if instance.timeline.is_document() {
            instance.auto_align_start_time = false;
            instance.set_document_current_time_start(now, current);
            instance.reanchor(now, current);
        } else if (snapshot.options.playback_rate < 0.0) != (playback_rate < 0.0) {
            instance.start_time_seconds = if instance.auto_align_start_time {
                instance.timeline_snapshot.map_or(0.0, |snapshot| {
                    snapshot.automatic_start_time_seconds(playback_rate)
                })
            } else {
                instance
                    .timing_seconds
                    .effect_end(instance.options.iterations)
                    - instance.start_time_seconds
            };
        }
        self.sample_animations()
    }

    pub fn finish_animation(&mut self, id: AnimationId) -> Result<(), EngineError> {
        self.update()?;
        let snapshot = self.animation_instance(id)?.clone();
        let rate = snapshot.options.playback_rate;
        if rate == 0.0 {
            return Err(EngineError::InvalidInput(
                "cannot finish an animation with zero playback rate",
            ));
        }
        let endpoint = if rate < 0.0 {
            0.0
        } else {
            snapshot
                .timing_seconds
                .effect_end(snapshot.options.iterations)
        };
        if !endpoint.is_finite() {
            return Err(EngineError::InvalidInput(
                "cannot finish at an infinite effect end",
            ));
        }
        let now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
        let instance = self.animations.get_mut(&id).expect("live animation");
        // Finishing a paused animation resolves its start time and finished state.
        // The validated endpoint replaces any unresolved percentage seek.
        instance.pending_progress_seek = None;
        instance.options.play_state = PlayState::Running;
        instance.timing_options.play_state = PlayState::Running;
        if instance.timeline.is_document() {
            instance.auto_align_start_time = false;
            instance.set_document_current_time_start(now, endpoint);
            if instance.document_start_time_seconds.is_none() {
                instance.document_start_time_seconds = Some(now - endpoint / rate);
            }
            instance.reanchor(now, endpoint);
        } else {
            instance.auto_align_start_time = false;
            if !snapshot.progress_start_resolved {
                // An unresolved/paused start is distinct from the retained
                // numeric adapter. Finish can resolve it only while active.
                instance.hold_time_seconds = Some(endpoint);
                if instance.timeline_snapshot.is_some() {
                    instance.start_time_seconds = now - endpoint / rate;
                    instance.offset_seconds = 0.0;
                    instance.progress_start_resolved = true;
                }
                instance.update_progress_finished_hold(now, true);
                instance.last_current_time_seconds = instance.current_time(now);
            } else {
                // SetCurrentTimeInternal updates a natural finished hold
                // without replacing its already resolved start. That anchor
                // must survive a later nonmonotonic timeline reentry.
                instance.seek_progress_time(now, endpoint);
            }
            if instance.timeline_snapshot.is_none() {
                // Finish clears the inactive start. With no pending play task,
                // CalculateAnimationPlayState then reports this held effect as
                // paused, whether it was running or paused before finish.
                instance.options.play_state = PlayState::Paused;
                instance.timing_options.play_state = PlayState::Paused;
            }
        }
        self.sample_animations_for_update(Some(id))
    }

    pub fn cancel_animation(&mut self, id: AnimationId) -> Result<(), EngineError> {
        let snapshot = self.animation_instance(id)?.clone();
        let elapsed_time_ms = self.cancel_elapsed_time(&snapshot);
        self.animations.remove(&id);
        let node = self.resolve(snapshot.target)?;
        if let Err(error) = self.refresh_inherited_styles(node) {
            self.animations.insert(id, snapshot);
            return Err(error);
        }
        if snapshot.last_phase.is_some() && snapshot.last_phase != Some(AnimationPhase::After) {
            self.animation_events.push(AnimationEvent {
                animation: id,
                target: snapshot.target,
                property: snapshot.keyframes.property(),
                kind: AnimationEventKind::Cancel,
                elapsed_time_ms,
                iteration: snapshot.last_iteration,
            });
        }
        Ok(())
    }

    /// An owned progress-timeline snapshot, resolved at a native layout barrier.
    /// Document animations use the ordinary millisecond state and return None.
    pub fn animation_timeline_snapshot(
        &mut self,
        id: AnimationId,
    ) -> Result<Option<crate::AnimationTimelineSnapshot>, EngineError> {
        self.animation_instance(id)?;
        self.update()?;
        let instance = self.animation_instance(id)?;
        if instance.timeline.is_document() {
            return Ok(None);
        }
        if let Some(snapshot) = instance.timeline_snapshot {
            return Ok(Some(snapshot.reflection(Some(
                instance.current_time(snapshot.clock_time_seconds()),
            ))));
        }
        // Browser endpoints cannot be resolved while geometry is inactive.
        // Its additive attachment snapshot carries explicit optional bounds.
        let range = instance.timeline.legacy_range().unwrap_or(TimelineRange {
            start: 0.0,
            end: 0.0,
        });
        Ok(Some(crate::AnimationTimelineSnapshot {
            source: None,
            active: false,
            physical_axis: None,
            scroll_offset: None,
            cover_start: None,
            cover_end: None,
            range_start: range.start,
            range_end: range.end,
            duration_ms: None,
            current_time_ms: None,
            current_time_percentage: None,
        }))
    }

    /// Owned attachment/range data. `None` denotes the legacy numeric route.
    pub fn animation_attachment_snapshot(
        &mut self,
        id: AnimationId,
    ) -> Result<Option<crate::AnimationAttachmentSnapshot>, EngineError> {
        self.animation_instance(id)?;
        self.update()?;
        let instance = self.animation_instance(id)?;
        Ok(instance
            .timeline
            .attachment()
            .map(|(range, _)| crate::AnimationAttachmentSnapshot {
                range,
                resolved: instance
                    .timeline_snapshot
                    .map(|snapshot| snapshot.attachment_reflection()),
            }))
    }

    /// Replace an existing animation's native value-bound clock source.
    /// Equivalent checked descriptors are an idle no-op. Attachment policy,
    /// animation identity and effect order survive changes of clock type.
    /// Distinct equivalent browser Timeline objects are not represented here.
    pub fn set_animation_timeline_source(
        &mut self,
        id: AnimationId,
        source: AnimationTimelineSource,
    ) -> Result<(), EngineError> {
        let source = canonical_timeline_source(source);
        let previous = self.animation_instance(id)?;
        self.resolve(previous.target)?;
        let timeline = previous.timeline.with_source(source, previous.target);
        self.validate_timeline(timeline)?;
        if canonical_timeline_source(previous.timeline.source()) == source {
            return Ok(());
        }
        // This barrier services preexisting work before the operation-specific
        // transaction. Invalid sources/equal bindings have already returned.
        self.update()?;
        let previous = self.animation_instance(id)?.clone();
        let mut candidate = previous.clone();
        let old_now = self.timeline_time(previous.timeline, &previous.options)?;
        let inactive_request = !previous.timeline.is_document()
            && previous.timeline_snapshot.is_none()
            && previous.pending_progress_seek.is_some();
        let mut old_current = if previous.hold_time_seconds.is_some()
            || previous.timeline.is_document()
            || previous.timeline_snapshot.is_some()
        {
            Some(previous.current_time(old_now))
        } else {
            None
        };
        let mut old_timing = previous.timing_seconds;
        if inactive_request {
            if let Some((_, timing)) = previous.timeline.inactive_browser_timing(&previous.options)
            {
                // Native deferred percentages represent the inactive browser
                // hold without storing its fallback100s as public current ms.
                old_current = previous
                    .pending_progress_seek
                    .map(|percent| (percent / 100.0) * 100.0);
                old_timing = timing;
            }
        }
        let old_end = old_timing.effect_end(previous.options.iterations);
        let progress = old_current
            .filter(|_| old_end != 0.0 && old_end.is_finite())
            .map(|current| current / old_end);
        let paused = previous.options.play_state == PlayState::Paused || inactive_request;
        let old_start = previous.logical_start_time().or_else(|| {
            // OnValidateSnapshot can align the logical start even when the
            // browser timeline's CurrentTime is unresolved. Keep that optional
            // start separate from the native inactive numeric adapter.
            (!previous.timeline.is_document()
                && previous.timeline_snapshot.is_none()
                && previous.auto_align_start_time
                && !paused)
                .then(|| {
                    previous
                        .timeline
                        .inactive_browser_start(previous.options.playback_rate)
                })
                .flatten()
        });
        candidate.timeline = timeline;
        candidate.timeline_snapshot = self.progress_timeline_snapshot(timeline);
        candidate.rebound_duration_seconds = None;
        candidate.normalized_timing_dirty = true;
        candidate.progress_pause_pending = false;
        candidate.options.play_state = if paused {
            PlayState::Paused
        } else {
            PlayState::Running
        };
        candidate.pending_progress_seek = None;
        candidate.normalize_rebound_timing();
        let new_end = candidate
            .timing_seconds
            .effect_end(candidate.options.iterations);
        if !timeline.is_document() {
            candidate.document_start_time_seconds = None;
            candidate.progress_start_resolved = old_start.is_some();
            if let Some(start) = old_start {
                candidate.start_time_seconds = start;
            }
            if let Some(progress) = progress {
                candidate.hold_time_seconds = Some(progress * new_end);
                candidate.progress_start_resolved = false;
            }
            if !paused {
                // setTimeline invokes PlayInternal(Enabled) for a new finite
                // timeline: retain its temporary hold, then resolve the range's
                // automatic start instead of preserving a manual running seek.
                let current = candidate.hold_time_seconds.or_else(|| {
                    candidate.timeline_snapshot.and_then(|snapshot| {
                        candidate
                            .progress_start_resolved
                            .then(|| candidate.running_time(snapshot.clock_time_seconds()))
                    })
                });
                candidate.hold_time_seconds =
                    current.or_else(|| (candidate.options.playback_rate == 0.0).then_some(0.0));
                if candidate.hold_time_seconds.is_some() {
                    candidate.progress_start_resolved = false;
                }
                candidate.auto_align_start_time = true;
                candidate.normalized_timing_dirty = true;
                if candidate.timeline_snapshot.is_none() {
                    if let Some(start) =
                        timeline.inactive_browser_start(candidate.options.playback_rate)
                    {
                        candidate.start_time_seconds = start;
                        candidate.offset_seconds = 0.0;
                        candidate.progress_start_resolved = true;
                        candidate.hold_time_seconds = None;
                        candidate.previous_progress_time_seconds = None;
                        candidate.normalize_rebound_timing();
                    }
                }
            } else if inactive_request && previous.timeline.legacy_range().is_some() {
                // The legacy oriented pixel extension has no browser fallback
                // range. Its explicit percentage remains pending for geometry.
                candidate.pending_progress_seek = previous.pending_progress_seek;
                candidate.progress_start_resolved = false;
            }
            let next = candidate.timeline_snapshot;
            candidate.refresh_progress_snapshot(next);
        } else {
            candidate.progress_start_resolved = false;
            candidate.document_start_time_seconds = old_start;
            if let Some(progress) = progress {
                let current = progress * new_end;
                if candidate.hold_time_seconds.is_some()
                    || candidate.document_start_time_seconds.is_none()
                    || candidate.options.playback_rate == 0.0
                {
                    candidate.hold_time_seconds = Some(current);
                } else {
                    candidate.document_start_time_seconds = Some(
                        self.animation_time_ms / 1000.0 - current / candidate.options.playback_rate,
                    );
                }
                candidate.previous_progress_time_seconds = None;
            }
            // setTimeline step4 clears a finished hold when its original start
            // survives. It does not clear a paused hold or always reanchor.
            if let Some(start) = candidate.document_start_time_seconds {
                candidate.start_time_seconds = start;
                candidate.offset_seconds = 0.0;
                candidate.hold_time_seconds = None;
            }
        }
        let (candidate, _, events) =
            if !timeline.is_document() && candidate.timeline_snapshot.is_none() {
                self.plan_inactive_animation(id, candidate)
            } else {
                let now = if timeline.is_document() {
                    self.animation_time_ms / 1000.0
                } else {
                    candidate
                        .timeline_snapshot
                        .expect("active rebound")
                        .clock_time_seconds()
                };
                if !timeline.is_document() {
                    candidate.update_progress_finished_hold(now, false);
                }
                self.plan_animation_sample(id, candidate, now)
            };
        self.animation_events
            .try_reserve(events.len())
            .map_err(|_| EngineError::AllocationFailure)?;
        let roots: Vec<_> = self
            .slots
            .iter()
            .filter_map(|slot| slot.node)
            .filter(|node| self.document.node(*node).parent.is_none())
            .collect();
        // A temporary candidate is visible only to the existing pure cascade
        // planner. No callback/public style/event publication occurs here.
        let old = self
            .animations
            .insert(id, candidate)
            .expect("validated live animation");
        let publication = self.prepare_native_cascade_roots(&roots);
        let updates = match publication {
            Ok(updates) => updates,
            Err(error) => {
                self.animations.insert(id, old);
                return Err(error);
            }
        };
        self.publish_prepared_native_cascade(updates);
        self.animation_events.extend(events);
        Ok(())
    }

    /// Set browser-style endpoints on an existing animation, retaining its source
    /// and identity. Document timelines retain the descriptor without changing time.
    pub fn set_animation_attachment_range(
        &mut self,
        id: AnimationId,
        range: AnimationAttachmentRange,
    ) -> Result<(), EngineError> {
        range.validate().map_err(EngineError::from)?;
        self.animation_instance(id)?;
        self.update()?;
        let snapshot = self.animation_instance(id)?.clone();
        let changed = snapshot.timeline.attachment().map(|(previous, _)| previous) != Some(range);
        let instance = self.animations.get_mut(&id).expect("live animation");
        instance.timeline = RetainedAnimationTimeline::Attachment {
            source: snapshot.timeline.source(),
            range,
            offset_reference: snapshot.target,
        };
        instance.auto_align_start_time = true;
        if changed && !instance.timeline.is_document() {
            instance.normalized_timing_dirty = true;
        }
        if !instance.timeline.is_document() && instance.options.play_state == PlayState::Running {
            // SetRange enables automatic alignment even for equal descriptors,
            // but only OnRangeUpdate for changed endpoints requests a new start.
            // An unchanged range retains a resolved manual anchor and any
            // unresolved explicit time request.
            if changed {
                instance.pending_progress_seek = None;
            }
        }
        if changed
            && !instance.timeline.is_document()
            && instance.options.play_state == PlayState::Running
        {
            // Pinned OnRangeUpdate invokes nonmonotonic PlayInternal for running
            // or finished animations; paused effects preserve their hold time.
            instance.hold_time_seconds = None;
            instance.offset_seconds = 0.0;
            instance.progress_start_resolved = false;
        }
        self.sample_animations()
    }

    /// Set a scroll/view animation's current time as a percentage of its
    /// resolved timeline duration. Finite percentages outside 0..100 are valid.
    /// An inactive timeline retains the request until its range resolves.
    pub fn seek_animation_progress(
        &mut self,
        id: AnimationId,
        percentage: f64,
    ) -> Result<(), EngineError> {
        if !percentage.is_finite() {
            return Err(EngineError::InvalidInput(
                "animation progress must be finite",
            ));
        }
        let instance = self.animation_instance(id)?;
        if instance.timeline.is_document() {
            return Err(EngineError::InvalidInput(
                "percentage time requires a scroll or view timeline",
            ));
        }
        self.update()?;
        let snapshot = self.animation_instance(id)?.timeline_snapshot;
        if let Some(snapshot) = snapshot {
            self.seek_animation_seconds(id, snapshot.time_from_percentage(percentage))
        } else {
            let instance = self.animations.get_mut(&id).expect("live animation");
            instance.auto_align_start_time = false;
            instance.pending_progress_seek = Some(percentage);
            Ok(())
        }
    }

    pub fn animation_state(&self, id: AnimationId) -> Result<AnimationState, EngineError> {
        let instance = self.animation_instance(id)?;
        let timeline_now = self.timeline_time(instance.timeline, &instance.options)?;
        let current_time_seconds = instance.current_time(timeline_now);
        let effective = self.effective_elapsed(instance, current_time_seconds);
        let sample = instance.sample_local_time_with_direction(effective).0;
        Ok(AnimationState {
            id,
            target: instance.target,
            property: instance.keyframes.property(),
            play_state: instance.options.play_state,
            current_time_ms: current_time_seconds * 1000.0 / instance.clock_scale,
            iteration: sample.iteration,
            phase: sample.phase,
            finished: instance.ended,
        })
    }

    pub fn is_animating(&self) -> bool {
        self.css_animations.has_events()
            || self.has_moving_bar()
            || (!self.reduced_motion && !self.scroll_animations.is_empty())
            || self.is_flinging()
            || self.scroll_bar_repeats()
            || self.has_changing_scroll_bars()
            || self.animations.values().any(|animation| {
                // Reduced motion reaches CSS effects as a media query only.
                (!self.reduced_motion || animation.css.is_some())
                    && animation.timeline.is_document()
                    && animation.options.play_state == PlayState::Running
                    && animation.options.playback_rate != 0.0
                    && !animation.ended
            })
    }

    pub fn active_animation_count(&self) -> usize {
        self.animations
            .values()
            .filter(|animation| !animation.ended)
            .count()
    }

    pub fn drain_animation_events(&mut self) -> Vec<AnimationEvent> {
        std::mem::take(&mut self.animation_events)
    }

    pub(crate) fn cancel_animations_for_handles(&mut self, handles: &[NodeHandle]) {
        self.forget_css_effects(handles);
        self.scroll_animations
            .retain(|_, animation| !handles.contains(&animation.target));
        let mut canceled = handles
            .iter()
            .flat_map(|target| self.animations.for_target(*target))
            .map(|(id, animation)| (*id, animation.clone(), self.cancel_elapsed_time(animation)))
            .collect::<Vec<_>>();
        canceled.sort_unstable_by_key(|(id, ..)| *id);
        canceled.dedup_by_key(|(id, ..)| *id);
        for (id, instance, elapsed_time_ms) in canceled {
            self.animations.remove(&id);
            if instance.last_phase.is_some() && instance.last_phase != Some(AnimationPhase::After) {
                self.animation_events.push(AnimationEvent {
                    animation: id,
                    target: instance.target,
                    property: instance.keyframes.property(),
                    kind: AnimationEventKind::Cancel,
                    elapsed_time_ms,
                    iteration: instance.last_iteration,
                });
            }
        }
    }

    pub(crate) fn sample_animations(&mut self) -> Result<(), EngineError> {
        self.sample_animations_for_update(None)
    }

    fn sample_animations_for_update(
        &mut self,
        discontinuous: Option<AnimationId>,
    ) -> Result<(), EngineError> {
        if self.animations.has_progress_timelines() {
            self.update_once()?;
        }
        self.sample_animations_at_snapshot(false, discontinuous)
    }

    pub(crate) fn sample_progress_animations_after_layout(&mut self) -> Result<(), EngineError> {
        self.sample_animations_at_snapshot(true, None)
    }

    fn sample_animations_at_snapshot(
        &mut self,
        progress_only: bool,
        discontinuous: Option<AnimationId>,
    ) -> Result<(), EngineError> {
        let ids = if progress_only {
            self.animations.progress_ids().collect()
        } else {
            self.animations.keys().copied().collect()
        };
        let changed = self.sample_animation_ids(ids, discontinuous)?;
        self.refresh_sampled_targets(&changed)
    }

    /// Sample `ids` and return the targets whose effect output changed, in
    /// animation order, without restyling them.
    pub(crate) fn sample_animation_ids(
        &mut self,
        ids: Vec<AnimationId>,
        discontinuous: Option<AnimationId>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        // No style changes until all are sampled.
        self.css_animations
            .scoped_timelines
            .replace(Some(Default::default()));
        let changed = self.sample_each_animation(ids, discontinuous);
        self.css_animations.scoped_timelines.replace(None);
        changed
    }

    fn sample_each_animation(
        &mut self,
        ids: Vec<AnimationId>,
        discontinuous: Option<AnimationId>,
    ) -> Result<Vec<NodeHandle>, EngineError> {
        let mut changed = Vec::new();
        for id in ids {
            let resolved_seek = self.refresh_progress_timeline_snapshot(id);
            let Some(snapshot) = self.animations.get(&id).cloned() else {
                continue;
            };
            if self.resolve(snapshot.target).is_err() {
                self.animations.remove(&id);
                continue;
            }
            if !snapshot.timeline.is_document() && snapshot.timeline_snapshot.is_none() {
                let (next, sample_changed, events) = self.plan_inactive_animation(id, snapshot);
                if sample_changed {
                    changed.push(next.target);
                }
                self.animations.insert(id, next);
                self.publish_effect_events(events);
                continue;
            }
            let timeline_now = self.timeline_time(snapshot.timeline, &snapshot.options)?;
            let snapshot = if !snapshot.timeline.is_document() {
                self.animations
                    .get_mut(&id)
                    .expect("live animation")
                    .update_progress_finished_hold(
                        timeline_now,
                        resolved_seek || discontinuous == Some(id),
                    );
                self.animations.get(&id).expect("live animation").clone()
            } else {
                snapshot
            };
            let (next, sample_changed, events) =
                self.plan_animation_sample(id, snapshot, timeline_now);
            if sample_changed {
                changed.push(next.target);
            }
            self.animations.insert(id, next);
            self.publish_effect_events(events);
        }
        Ok(changed)
    }

    /// Whether a selector, media or font restyle waits for the next
    /// `update()`. A pending selector restyle finds the elements whose state
    /// changed by comparing their state with the state their style was last
    /// resolved with, and restyling a target records its current state, so a
    /// hover change on an animated element would never reach its `~`, `+` or
    /// `:has()` dependents. Sampling then restyles every root, as before
    /// RFC 0006 B, which also applies a pending media or font restyle early.
    pub(crate) fn restyle_pending(&self) -> bool {
        self.state_restyle.is_pending()
            || self.font_collection().generation() != self.font_collection_generation
    }

    /// RFC 0006 B: restyle only the targets whose effect changed and the
    /// descendants that inherit from them, in one style pass, instead of every
    /// root. A changed document element restyles every tree, because every
    /// element's `rem` resolves against it, detached ones included: the
    /// cascade adds them. A pending font restyle restyles every root. A
    /// pending selector restyle runs first, as `update()` would run it: it
    /// compares each element's state with the state its style was last
    /// resolved with, which restyling a target records, so it must see the
    /// targets before they are restyled.
    pub(crate) fn refresh_sampled_targets(
        &mut self,
        targets: &[NodeHandle],
    ) -> Result<(), EngineError> {
        if targets.is_empty() {
            return Ok(());
        }
        if self.font_collection().generation() != self.font_collection_generation {
            return self.recompute_authored_styles();
        }
        self.apply_pending_selector_restyle()?;
        let document_root = self.document.root();
        let mut nodes = Vec::new();
        let mut members = HashSet::new();
        for target in targets {
            let Ok(node) = self.resolve(*target) else {
                continue;
            };
            if self.backdrop_origin(node).is_some() {
                self.mark_backdrops_dirty();
                continue;
            }
            if node == document_root {
                self.recompute_authored_styles()?;
                #[cfg(debug_assertions)]
                self.debug_assert_styles_match_full_cascade();
                return Ok(());
            }
            if members.insert(node) {
                nodes.push(node);
            }
        }
        // A refresh restyles its style descendants, so keep only the outermost
        // targets. A descendant staged before its ancestor would keep the
        // ancestor's old style.
        let roots = nodes
            .iter()
            .copied()
            .filter(|node| {
                let mut seen = HashSet::new();
                let mut current = self.style_parent(*node);
                while !current.is_none() && seen.insert(current) {
                    if members.contains(&current) {
                        return false;
                    }
                    current = self.style_parent(current);
                }
                true
            })
            .collect::<Vec<_>>();
        let updates = self.prepare_native_cascade_roots(&roots)?;
        self.publish_prepared_native_cascade(updates);
        #[cfg(debug_assertions)]
        self.debug_assert_styles_match_full_cascade();
        Ok(())
    }

    /// The node a cascade inherits from: a scroll button's origin, otherwise
    /// the parent, as `prepare_native_cascade_roots` resolves it.
    pub(crate) fn style_parent(&self, node: NodeId) -> NodeId {
        if let Some(origin) = self.backdrop_origin(node) {
            return origin;
        }
        self.node_slots
            .get(&node)
            .and_then(|index| {
                self.scroll_buttons
                    .bindings
                    .get(&self.handle_for_slot(*index))
            })
            .and_then(|binding| self.resolve(binding.origin).ok())
            .unwrap_or(self.document.node(node).parent)
    }

    /// RFC 0006 B gate, in debug builds: after a targeted sample every
    /// element's style, and every effect target's base style, equals a full
    /// cascade of the document. An element outside it keeps the style it had:
    /// `append_child` and `insert_before` cascade it again.
    #[cfg(debug_assertions)]
    fn debug_assert_styles_match_full_cascade(&self) {
        let Ok(updates) = self.prepare_native_cascade_roots(&[self.document.root()]) else {
            return;
        };
        for update in updates {
            assert!(
                update.style == *update.old_style(self),
                "RFC 0006 B: targeted animation sampling left slot {} unequal to a full cascade",
                update.index
            );
            let target = self.handle_for_slot(update.index);
            if self.animations.has_target(target) {
                if let Some(base) = &self.slots[update.index as usize].animation_base_style {
                    assert!(
                        Some(base) == update.base.as_ref(),
                        "RFC 0006 B: targeted animation sampling left slot {}'s base style unequal to a full cascade",
                        update.index
                    );
                }
            }
        }
    }

    /// RFC 0006 B gate, in debug builds: when a start samples only the new
    /// effect, sampling every other effect again would change no output and
    /// emit no event.
    #[cfg(debug_assertions)]
    fn debug_assert_samples_current(&self, new: AnimationId) {
        for (id, instance) in self.animations.iter() {
            if *id == new || self.resolve(instance.target).is_err() {
                continue;
            }
            let Ok(now) = self.timeline_time(instance.timeline, &instance.options) else {
                continue;
            };
            let (_, changed, events) = self.plan_animation_sample(*id, instance.clone(), now);
            assert!(
                !changed && events.is_empty(),
                "RFC 0006 B: animation {id:?} was not sampled at the current time"
            );
        }
    }

    fn plan_inactive_animation(
        &self,
        id: AnimationId,
        mut snapshot: AnimationInstance,
    ) -> (AnimationInstance, bool, Vec<AnimationEvent>) {
        let changed = snapshot.last_sample.is_some();
        let mut events = Vec::new();
        if snapshot.last_phase.is_some() && snapshot.last_phase != Some(AnimationPhase::After) {
            events.push(AnimationEvent {
                animation: id,
                target: snapshot.target,
                property: snapshot.keyframes.property(),
                kind: AnimationEventKind::Cancel,
                elapsed_time_ms: self.cancel_elapsed_time(&snapshot),
                iteration: snapshot.last_iteration,
            });
        }
        snapshot.last_sample = None;
        snapshot.last_phase = None;
        snapshot.last_iteration = 0;
        snapshot.ended = snapshot.progress_start_resolved
            && snapshot
                .hold_time_seconds
                .is_some_and(|held| snapshot.reached_endpoint(held));
        (snapshot, changed, events)
    }

    fn plan_animation_sample(
        &self,
        id: AnimationId,
        mut snapshot: AnimationInstance,
        timeline_now: f64,
    ) -> (AnimationInstance, bool, Vec<AnimationEvent>) {
        let raw_time = snapshot.current_time(timeline_now);
        let current_time = if snapshot.hold_time_seconds.is_none()
            && snapshot.timeline.is_document()
            && snapshot.reached_endpoint(raw_time)
        {
            if snapshot.options.playback_rate < 0.0 {
                0.0
            } else {
                snapshot
                    .timing_seconds
                    .effect_end(snapshot.options.iterations)
            }
        } else {
            raw_time
        };
        let effective = self.effective_elapsed(&snapshot, current_time);
        let (sample, current_direction_is_reversed) =
            snapshot.sample_local_time_with_direction(effective);
        let reduced_motion = self.reduced_motion && snapshot.css.is_none();
        let finished = reduced_motion || snapshot.reached_endpoint(current_time);
        let sampled = sample
            .eased_progress(&snapshot.options.easing, current_direction_is_reversed)
            .map(|progress| EffectSample {
                progress,
                before: sample.phase == AnimationPhase::Before,
            });
        let changed = snapshot.last_sample != sampled
            || (sampled.is_some() && snapshot.last_phase != Some(sample.phase));

        let phase_changed = snapshot.last_phase != Some(sample.phase);
        let was_before =
            snapshot.last_phase.is_none() || snapshot.last_phase == Some(AnimationPhase::Before);
        let was_after = snapshot.last_phase == Some(AnimationPhase::After);
        let interval_start = (-snapshot.timing_seconds.delay)
            .min(
                snapshot
                    .timing_seconds
                    .active_duration(snapshot.options.iterations),
            )
            .max(0.0);
        let interval_end = (snapshot
            .timing_seconds
            .effect_end(snapshot.options.iterations)
            - snapshot.timing_seconds.delay)
            .min(
                snapshot
                    .timing_seconds
                    .active_duration(snapshot.options.iterations),
            )
            .max(0.0);
        let mut events = Vec::new();
        if phase_changed
            && ((was_before && sample.phase != AnimationPhase::Before)
                || (was_after && sample.phase != AnimationPhase::After))
        {
            events.push((
                AnimationEventKind::Start,
                if was_after {
                    interval_end
                } else {
                    interval_start
                },
            ));
        }
        if phase_changed
            && (sample.phase == AnimationPhase::After
                || (sample.phase == AnimationPhase::Before && !was_before))
        {
            events.push((
                AnimationEventKind::End,
                if sample.phase == AnimationPhase::After {
                    interval_end
                } else {
                    interval_start
                },
            ));
        }
        if !phase_changed
            && sample.phase == AnimationPhase::Active
            && sample.iteration != snapshot.last_iteration
        {
            // Chromium emits one event for all skipped iterations, in either direction.
            let boundary = if snapshot.last_iteration > sample.iteration {
                sample.iteration.saturating_add(1)
            } else {
                sample.iteration
            };
            events.push((
                AnimationEventKind::Iteration,
                snapshot.timing_seconds.duration * boundary as f64,
            ));
        }
        let mut planned_events = Vec::new();
        for (kind, elapsed_time_seconds) in events {
            planned_events.push(AnimationEvent {
                animation: id,
                target: snapshot.target,
                property: snapshot.keyframes.property(),
                kind,
                elapsed_time_ms: elapsed_time_seconds * 1000.0 / snapshot.clock_scale,
                iteration: sample.iteration,
            });
        }

        {
            let instance = &mut snapshot;
            if instance.timeline.is_document() && finished {
                if reduced_motion && effective.is_finite() {
                    instance.hold_time_seconds = Some(effective);
                } else if instance.hold_time_seconds.is_none() {
                    instance.hold_time_seconds = Some(current_time);
                }
            }
            instance.last_sample = sampled;
            instance.last_phase = Some(sample.phase);
            instance.last_iteration = sample.iteration;
            instance.last_current_time_seconds = current_time;
            if !instance.timeline.is_document() {
                instance.previous_progress_time_seconds = Some(current_time);
            }
            instance.ended = finished;
        }
        (snapshot, changed, planned_events)
    }

    /// Let a scroll that a script asked for start with the next frame.
    pub(crate) fn start_scroll_at_next_frame(&mut self, id: ScrollAnimationId) {
        if let Some(animation) = self.scroll_animations.get_mut(&id) {
            animation.by_script = true;
            animation.awaits_frame = true;
        }
    }

    /// Let a scroll that a held scroll bar began start now, or `lead_ms`
    /// before the next frame when that is later. Its end is reported when the
    /// pointer lets go of the bar.
    pub(crate) fn hold_scroll_end(&mut self, id: ScrollAnimationId, lead_ms: f64) {
        if let Some(animation) = self.scroll_animations.get_mut(&id) {
            animation.awaits_frame = true;
            animation.lead_ms = lead_ms;
            animation.has_end = false;
        }
    }

    /// Let the running scroll of `target` report its end. Whether one runs.
    pub(crate) fn release_scroll_end(&mut self, target: NodeHandle) -> bool {
        let mut runs = false;
        for animation in self.scroll_animations.values_mut() {
            if animation.target == target {
                animation.has_end = true;
                runs = true;
            }
        }
        runs
    }

    /// Where the animated scroll of `target` goes, and how fast it is.
    pub(crate) fn running_scroll(&self, target: NodeHandle) -> Option<RunningScroll> {
        /// A small part of the way, to measure the pace on.
        const PART: f64 = 1.0 / 1024.0;
        let animation = self
            .scroll_animations
            .values()
            .find(|animation| animation.target == target)?;
        let elapsed = if animation.awaits_frame {
            0.0
        } else {
            self.animation_time_ms - animation.start_time_ms
        };
        let progress = (elapsed / animation.duration_ms).clamp(0.0, 1.0 - PART);
        let pace = (animation.easing.sample(progress + PART) - animation.easing.sample(progress))
            / (PART * animation.duration_ms);
        Some(RunningScroll {
            to: animation.to,
            speed: (
                (animation.to.0 - animation.from.0) * pace,
                (animation.to.1 - animation.from.1) * pace,
            ),
        })
    }

    pub(crate) fn sample_scroll_animations(&mut self) -> Result<(), EngineError> {
        let now = self.animation_time_ms;
        for animation in self.scroll_animations.values_mut() {
            if std::mem::take(&mut animation.awaits_frame) {
                let since = now - animation.start_time_ms;
                animation.start_time_ms = now - since.clamp(0.0, animation.lead_ms);
            }
        }
        let samples = self
            .scroll_animations
            .iter()
            .map(|(id, animation)| {
                let raw_progress =
                    (self.animation_time_ms - animation.start_time_ms) / animation.duration_ms;
                let progress = animation.easing.sample(raw_progress.clamp(0.0, 1.0));
                let x = animation.from.0 + (animation.to.0 - animation.from.0) * progress;
                let y = animation.from.1 + (animation.to.1 - animation.from.1) * progress;
                (*id, animation.target, x, y, raw_progress >= 1.0)
            })
            .collect::<Vec<_>>();
        for (id, target, x, y, finished) in samples {
            let node = self.resolve(target)?;
            let next = self.clamp_scroll_offset(target, x, y)?;
            let data = self.document.node_mut(node);
            let before = (data.scroll_left, data.scroll_top);
            if before != next {
                data.scroll_left = next.0;
                data.scroll_top = next.1;
                self.invalidate_scroll(node);
                self.show_overlay_bars(node, before);
            }
            if finished {
                let ended = self.scroll_animations.remove(&id);
                if ended.is_some_and(|animation| animation.has_end) {
                    self.end_scroll(target);
                }
            }
        }
        Ok(())
    }

    fn effective_elapsed(&self, instance: &AnimationInstance, current_time: f64) -> f64 {
        if self.reduced_motion && instance.css.is_none() {
            if instance.options.playback_rate < 0.0 {
                0.0
            } else if instance
                .timing_seconds
                .effect_end(instance.options.iterations)
                .is_finite()
            {
                instance
                    .timing_seconds
                    .effect_end(instance.options.iterations)
            } else {
                instance.timing_seconds.delay + instance.timing_seconds.duration
            }
        } else {
            current_time
        }
    }

    pub(crate) fn cancel_elapsed_time(&self, instance: &AnimationInstance) -> f64 {
        let current = if !instance.timeline.is_document() && instance.timeline_snapshot.is_none() {
            instance
                .hold_time_seconds
                .unwrap_or(instance.last_current_time_seconds)
        } else {
            self.timeline_time(instance.timeline, &instance.options)
                .map(|time| instance.current_time(time))
                .unwrap_or(instance.last_current_time_seconds)
        };
        (current - instance.timing_seconds.delay)
            .min(
                instance
                    .timing_seconds
                    .active_duration(instance.options.iterations),
            )
            .max(0.0)
            * 1000.0
            / instance.clock_scale
    }

    /// Fold active effects in creation order against the current unanimated
    /// computed environment. Values remain unclamped until the entire property
    /// stack is published, and no application callbacks occur in this method.
    pub(crate) fn animation_values_for_node(
        &self,
        index: u32,
        style: &div_style::ComputedStyle,
        parent: &div_style::ComputedStyle,
        root_font: f32,
        viewport: (f32, f32),
        font_properties: bool,
    ) -> Vec<(StyleProperty, StyleValue)> {
        if self.slots[index as usize].animation_base_style.is_none() {
            return Vec::new();
        }
        // The effects in composite order; `rank` is the place in it.
        let target = self.handle_for_slot(index);
        let mut effects: Vec<_> = self.animations.for_target(target).collect();
        effects.sort_by_key(|(_, instance)| {
            crate::css_animations::CssEffect::composite_order(instance.css)
        });
        let mut values = std::collections::BTreeMap::new();
        // Radius shorthands and independent axes share scalar working stacks.
        // The separate legacy percentage override changes the lower numeric
        // interpretation, while ordered final publication retains its actual
        // flag/raw-clear behavior rather than inventing another declaration.
        let mut radius_underlying: [Option<CompositedStyleValue>; 8] =
            std::array::from_fn(|_| None);
        let legacy_corners = [
            StyleProperty::BorderTopLeftRadius,
            StyleProperty::BorderTopRightRadius,
            StyleProperty::BorderBottomRightRadius,
            StyleProperty::BorderBottomLeftRadius,
        ];
        let mut legacy_pairs: [Option<(AnimationId, (f32, f32))>; 4] = [None; 4];
        // Original renderer pairs preserve the lower percentage flags. Keep
        // overwritten axis publication steps in effect order so a lower calc
        // can publish its non-percent flag before the pair clears raw sources.
        // These already-composed values never feed back into the numeric fold.
        let mut legacy_lower_axes = Vec::new();
        for (rank, (_, instance)) in effects.iter().enumerate() {
            let id = &AnimationId(rank as u64);
            let Some(sample) = instance.last_sample else {
                continue;
            };
            // Paper has no transitions (`print-state-v1`).
            if self.printing.is_some()
                && instance
                    .css
                    .is_some_and(crate::css_animations::CssEffect::is_transition)
            {
                continue;
            }
            for &property in instance.keyframes.effect_properties() {
                let font_property = property.metadata().css_name.starts_with("font")
                    || property == StyleProperty::LineHeight;
                if font_property != font_properties {
                    continue;
                }
                let underlying = property
                    .radius_axis_coordinates()
                    .and_then(|(corner, axis)| radius_underlying[corner * 2 + axis].clone())
                    .or_else(|| {
                        values
                            .get(&(property as u16))
                            .map(|(_, value): &(AnimationId, CompositedStyleValue)| value.clone())
                    })
                    .unwrap_or_else(|| {
                        CompositedStyleValue::from_style_value_for_property(
                            property,
                            value_from_computed(style, property),
                        )
                    });
                let value = instance
                    .keyframes
                    .sample_component_resolved_composited_value_with_before(
                        property,
                        sample.progress,
                        &div_style::Easing::Linear,
                        sample.before,
                        &underlying,
                        instance.options.composite,
                        |value| {
                            // Own color currentcolor is an inherited numeric endpoint;
                            // dependent keywords remain owned working fractions.
                            let value = value.capture_own_current_color(property, parent.color);
                            let metrics = value.depends_on_font_metrics().then(|| {
                                let mut metrics = self.native_font_length_metrics(
                                    if property == StyleProperty::FontSize {
                                        parent
                                    } else {
                                        style
                                    },
                                );
                                if property == StyleProperty::LineHeight {
                                    metrics.lh = self.native_font_length_metrics(parent).lh;
                                }
                                metrics
                            });
                            Self::resolve_native_lengths(
                                property,
                                &value,
                                if property == StyleProperty::FontSize {
                                    parent.em_size()
                                } else {
                                    style.em_size()
                                },
                                if self.slots[index as usize].node == Some(self.rem_root())
                                    && property != StyleProperty::FontSize
                                {
                                    style.em_size()
                                } else {
                                    root_font
                                },
                                viewport,
                                metrics,
                            )
                            .into_owned()
                        },
                    )
                    .expect("owned typed animation component");
                if let Some((corner, axis)) = property.radius_axis_coordinates() {
                    if legacy_corners.contains(&instance.keyframes.property()) {
                        if let Some((lower_id, lower_value)) = values.get(&(property as u16)) {
                            legacy_lower_axes.push((*lower_id, property, lower_value.clone()));
                        }
                    }
                    radius_underlying[corner * 2 + axis] = Some(value.clone());
                } else if property == StyleProperty::BorderRadiusPercent {
                    if let StyleValue::Renderer(
                        div_style::RendererStyleValue::BorderRadiusPercent(flags),
                    ) = value.clone().into_style_value(property)
                    {
                        for (index, axis_property) in
                            div_style::RADIUS_AXIS_PROPERTIES.into_iter().enumerate()
                        {
                            let base = radius_underlying[index].clone().unwrap_or_else(|| {
                                CompositedStyleValue::from_style_value_for_property(
                                    axis_property,
                                    value_from_computed(style, axis_property),
                                )
                            });
                            let flag = if index % 2 == 0 {
                                flags[index / 2].0
                            } else {
                                flags[index / 2].1
                            };
                            radius_underlying[index] = base.with_radius_percentage_flag(flag);
                        }
                    }
                }
                values.insert(property as u16, (*id, value));
            }
            if !font_properties {
                if let Some(corner) = legacy_corners
                    .iter()
                    .position(|property| *property == instance.keyframes.property())
                {
                    let x = radius_underlying[corner * 2]
                        .as_ref()
                        .and_then(CompositedStyleValue::radius_legacy_numeric);
                    let y = radius_underlying[corner * 2 + 1]
                        .as_ref()
                        .and_then(CompositedStyleValue::radius_legacy_numeric);
                    if let (Some(x), Some(y)) = (x, y) {
                        legacy_pairs[corner] = Some((*id, (x, y)));
                    }
                }
            }
        }
        // A surviving old discrete corner effect publishes through its old
        // renderer transport. Its accepted raw numbers/source presence must not
        // acquire the new axis range clamp. Newer axis effects still publish
        // their separately composed component after this original pair.
        for (corner, entry) in legacy_pairs.into_iter().enumerate() {
            let Some((id, pair)) = entry else {
                continue;
            };
            let axes = [
                div_style::RADIUS_AXIS_PROPERTIES[corner * 2],
                div_style::RADIUS_AXIS_PROPERTIES[corner * 2 + 1],
            ];
            let owned = axes.map(|axis| {
                values
                    .get(&(axis as u16))
                    .is_some_and(|(winner, _)| *winner == id)
            });
            if !owned.into_iter().any(|owns| owns) {
                continue;
            }
            for (axis, owns) in axes.into_iter().zip(owned) {
                if owns {
                    values.remove(&(axis as u16));
                }
            }
            use div_style::RendererStyleValue as R;
            let renderer = match corner {
                0 => R::BorderTopLeftRadius(pair),
                1 => R::BorderTopRightRadius(pair),
                2 => R::BorderBottomRightRadius(pair),
                3 => R::BorderBottomLeftRadius(pair),
                _ => unreachable!("physical corner"),
            };
            values.insert(
                legacy_corners[corner] as u16,
                (
                    id,
                    CompositedStyleValue::Style(StyleValue::Renderer(renderer)),
                ),
            );
        }
        let mut ordered = values
            .into_iter()
            .map(|(property, (id, value))| {
                (
                    id,
                    StyleProperty::from_u16(property).expect("animated property"),
                    value,
                )
            })
            .collect::<Vec<_>>();
        ordered.extend(legacy_lower_axes);
        // Color dependencies are resolved from the final ordered effect stacks,
        // independently of animation creation order. Text-decoration currentcolor
        // uses final text fill; the other color properties use final own color.
        ordered.sort_by_key(|(id, property, _)| {
            (
                match property {
                    StyleProperty::Color => 0,
                    StyleProperty::WebkitTextFillColor => 1,
                    _ => 2,
                },
                *id,
            )
        });
        let mut color_style = style.clone();
        ordered
            .into_iter()
            .map(|(_, property, value)| {
                let context = if property == StyleProperty::Color {
                    parent.color
                } else if property == StyleProperty::TextDecorationColor {
                    color_style.effective_text_fill_color()
                } else {
                    color_style.color
                };
                let value = value.into_style_value_with_color_context(property, context);
                if matches!(
                    property,
                    StyleProperty::Color | StyleProperty::WebkitTextFillColor
                ) {
                    apply_to_computed(&mut color_style, property, &value, viewport)
                        .expect("owned typed color effect");
                }
                (property, value)
            })
            .collect()
    }

    fn refresh_progress_timeline_snapshot(&mut self, id: AnimationId) -> bool {
        let Some(previous) = self.animations.get(&id) else {
            return false;
        };
        if previous.timeline.is_document() {
            return false;
        }
        let next = self.progress_timeline_snapshot(previous.timeline);
        self.animations
            .get_mut(&id)
            .expect("live animation")
            .refresh_progress_snapshot(next)
    }

    fn animation_instance(&self, id: AnimationId) -> Result<&AnimationInstance, EngineError> {
        self.animations
            .get(&id)
            .ok_or(EngineError::InvalidInput("unknown animation"))
    }

    fn validate_timeline(&self, timeline: RetainedAnimationTimeline) -> Result<(), EngineError> {
        match timeline.source() {
            AnimationTimelineSource::Document => {}
            AnimationTimelineSource::Scroll { source, .. } => {
                self.resolve(source)?;
            }
            AnimationTimelineSource::View { subject, .. }
            | AnimationTimelineSource::ViewWithInset { subject, .. } => {
                self.resolve(subject)?;
            }
        }
        if let AnimationTimelineSource::ViewWithInset { inset, .. } = timeline.source() {
            inset.validate().map_err(EngineError::from)?;
        }
        if let Some(range) = timeline.legacy_range() {
            range.validate().map_err(EngineError::from)?;
        }
        if let Some((range, reference)) = timeline.attachment() {
            self.resolve(reference)?;
            range.validate().map_err(EngineError::from)?;
        }
        Ok(())
    }

    fn timeline_time(
        &self,
        timeline: RetainedAnimationTimeline,
        options: &AnimationOptions,
    ) -> Result<f64, EngineError> {
        let _ = options;
        Ok(if timeline.is_document() {
            self.animation_time_ms / 1000.0
        } else {
            self.progress_timeline_snapshot(timeline)
                .map_or(0.0, |snapshot| snapshot.clock_time_seconds())
        })
    }
}

fn initial_local_time(options: &AnimationOptions) -> Result<f64, EngineError> {
    if options.playback_rate < 0.0 {
        let end = AnimationTimingSeconds::from_options(options).effect_end(options.iterations);
        if !end.is_finite() {
            return Err(EngineError::InvalidInput(
                "cannot start reverse playback at an infinite effect end",
            ));
        }
        Ok(end)
    } else {
        Ok(0.0)
    }
}

fn validate_scroll_animation_timing(
    duration_ms: f64,
    easing: &div_style::Easing,
) -> Result<(), EngineError> {
    if !duration_ms.is_finite() || duration_ms < 0.0 {
        return Err(EngineError::InvalidInput(
            "smooth-scroll duration must be finite and non-negative",
        ));
    }
    easing.validate().map_err(EngineError::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ViewportMetrics;
    use div_dom::ElementTag;
    use div_style::{Display, FillMode, Keyframe, LengthValue, Overflow};

    fn opacity_frames() -> PropertyKeyframes {
        PropertyKeyframes::typed(
            StyleProperty::Opacity,
            Keyframes::new(vec![
                Keyframe::new(0.0, 0.0_f32),
                Keyframe::new(1.0, 1.0_f32),
            ])
            .unwrap(),
        )
        .unwrap()
    }

    fn options() -> AnimationOptions {
        AnimationOptions {
            duration_ms: 100.0,
            fill: FillMode::Both,
            ..AnimationOptions::default()
        }
    }

    #[test]
    fn manual_clock_samples_and_emits_lifecycle_events() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let id = engine
            .animate(
                node,
                opacity_frames(),
                options(),
                AnimationTimeline::Document,
            )
            .unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.0);
        engine.set_animation_time(50.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.5);
        engine.set_animation_time(100.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 1.0);
        let events = engine.drain_animation_events();
        assert_eq!(events[0].kind, AnimationEventKind::Start);
        assert!(events
            .iter()
            .any(|event| event.kind == AnimationEventKind::End));
        assert!(engine.animation_state(id).unwrap().finished);
        assert!(!engine.is_animating());
    }

    #[test]
    fn pause_seek_reverse_and_cancel_are_deterministic() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Opacity, StyleValue::Number(0.75))
            .unwrap();
        let id = engine
            .animate(
                node,
                opacity_frames(),
                options(),
                AnimationTimeline::Document,
            )
            .unwrap();
        engine.set_animation_time(25.0).unwrap();
        engine.pause_animation(id).unwrap();
        engine.set_animation_time(75.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.25);
        engine.seek_animation(id, 80.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.8);
        engine.set_animation_playback_rate(id, -1.0).unwrap();
        engine.play_animation(id).unwrap();
        engine.set_animation_time(85.0).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.7);
        // Pinned double-seconds start/current arithmetic reflects one ULP below
        // 70ms; wallclock TimeDelta inputs do not quantize animation local time.
        assert_eq!(
            engine
                .animation_state(id)
                .unwrap()
                .current_time_ms
                .to_bits(),
            0x4051_7fff_ffff_ffff
        );
        engine.cancel_animation(id).unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 0.75);
        assert_eq!(
            engine.drain_animation_events().last().unwrap().kind,
            AnimationEventKind::Cancel
        );
    }

    #[test]
    fn transition_keeps_its_authored_target_after_completion() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine
            .set_property(node, StyleProperty::Opacity, StyleValue::Number(0.2))
            .unwrap();
        engine
            .transition(node, StyleProperty::Opacity, 0.8_f32, options())
            .unwrap();
        engine.set_animation_time(100.0).unwrap();
        assert!((engine.computed_style(node).unwrap().opacity - 0.8).abs() < 1e-6);
    }

    #[test]
    fn reduced_motion_finishes_finite_animations() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        engine.set_prefers_reduced_motion(true);
        engine
            .animate(
                node,
                opacity_frames(),
                options(),
                AnimationTimeline::Document,
            )
            .unwrap();
        assert_eq!(engine.computed_style(node).unwrap().opacity, 1.0);
        assert!(!engine.is_animating());
    }

    #[test]
    fn smooth_scroll_and_snap_use_the_manual_clock() {
        let mut engine =
            Engine::new(ViewportMetrics::from_logical_size(100.0, 100.0, 1.0).unwrap()).unwrap();
        let node = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(engine.root(), node).unwrap();
        let content = engine.create_element(ElementTag::Div).unwrap();
        engine.append_child(node, content).unwrap();
        for (target, property, value) in [
            (node, StyleProperty::Display, Display::Block.into()),
            (node, StyleProperty::Width, LengthValue::px(100.0).into()),
            (node, StyleProperty::Height, LengthValue::px(80.0).into()),
            (node, StyleProperty::Overflow, Overflow::Hidden.into()),
            (content, StyleProperty::Display, Display::Block.into()),
            (content, StyleProperty::Width, LengthValue::px(300.0).into()),
            (
                content,
                StyleProperty::Height,
                LengthValue::px(240.0).into(),
            ),
        ] {
            engine.set_property(target, property, value).unwrap();
        }
        engine
            .smooth_scroll_to(node, 100.0, 40.0, 100.0, div_style::Easing::Linear)
            .unwrap();
        engine.set_animation_time(50.0).unwrap();
        assert_eq!(engine.scroll_offset(node).unwrap(), (50.0, 20.0));
        engine.set_animation_time(100.0).unwrap();
        assert_eq!(engine.scroll_offset(node).unwrap(), (100.0, 40.0));
        assert!(!engine.is_animating());
        let snap = engine
            .settle_scroll_snap(
                node,
                &[0.0, 80.0, 160.0],
                &[0.0, 50.0],
                50.0,
                div_style::Easing::Linear,
            )
            .unwrap();
        assert!(snap.is_some());
        engine.set_animation_time(150.0).unwrap();
        assert_eq!(engine.scroll_offset(node).unwrap(), (80.0, 50.0));
    }
}
