use super::motion::{Interpolate, Keyframes};
use std::{num::NonZeroU32, time::Duration};

/// The direction in which a [`Timeline`] advances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimelineDirection {
    /// Move toward the end of the timeline.
    Forward,
    /// Move toward the start of the timeline.
    Backward,
}

/// A playhead for one or more keyframe tracks, driven by the caller's clock.
///
/// A timeline starts paused. Sample tracks at its current position to preview
/// them together, and pass elapsed time to [`Self::advance`] during playback.
/// The caller can use [`Self::is_playing`] to request frames only while needed.
/// Playheads never read a clock, allocate, or request their own frames.
///
/// ```
/// use glide_ui::animation::{Timeline, TimelineDirection, motion::{Keyframe, Keyframes}};
/// use std::time::Duration;
///
/// let opacity = Keyframes::try_new([Keyframe::new(0., 0_f32), Keyframe::new(1., 1.)])
///     .unwrap();
/// let mut timeline = Timeline::new(Duration::from_secs(1));
/// timeline.play(TimelineDirection::Forward);
/// timeline.advance(Duration::from_millis(250));
/// assert_eq!(timeline.sample(&opacity), 0.25);
///
/// // Reverse without restarting or discontinuously changing the sample.
/// timeline.play(TimelineDirection::Backward);
/// timeline.advance(Duration::from_millis(250));
/// assert_eq!(timeline.sample(&opacity), 0.);
/// assert!(!timeline.is_playing());
/// ```
#[derive(Clone, Debug)]
pub struct Timeline {
    duration: Duration,
    position: Duration,
    direction: Option<TimelineDirection>,
}

impl Timeline {
    /// Create a paused playhead at the beginning.
    ///
    /// A zero-duration timeline always samples its final keyframe.
    pub fn new(duration: Duration) -> Self {
        Self {
            duration,
            position: Duration::ZERO,
            direction: None,
        }
    }

    /// Total playback duration.
    pub fn duration(&self) -> Duration {
        self.duration
    }

    /// Change the duration, keeping the elapsed position where possible.
    pub fn set_duration(&mut self, duration: Duration) {
        self.duration = duration;
        self.seek(self.position);
    }

    /// The current time from the beginning of the timeline.
    pub fn position(&self) -> Duration {
        self.position
    }

    /// Move to a time, clamping at the end and stopping if the active endpoint is reached.
    pub fn seek(&mut self, position: Duration) {
        self.position = position.min(self.duration);
        if let Some(direction) = self.direction {
            self.play(direction);
        }
    }

    /// Start, resume, or change direction at the current position.
    ///
    /// Playback stays paused if the playhead is at the requested endpoint.
    /// Use [`Self::seek`] explicitly to restart.
    pub fn play(&mut self, direction: TimelineDirection) {
        let endpoint = match direction {
            TimelineDirection::Forward => self.duration,
            TimelineDirection::Backward => Duration::ZERO,
        };
        self.direction = (self.position != endpoint).then_some(direction);
    }

    /// Pause at the current position.
    pub fn pause(&mut self) {
        self.direction = None;
    }

    /// Whether advancing time can still move the playhead.
    pub fn is_playing(&self) -> bool {
        self.direction.is_some()
    }

    /// Advance by the caller's elapsed time. Returns whether the position changed.
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let previous = self.position;
        let next = match self.direction {
            Some(TimelineDirection::Forward) => previous.saturating_add(elapsed),
            Some(TimelineDirection::Backward) => previous.saturating_sub(elapsed),
            None => return false,
        };
        self.seek(next);
        self.position != previous
    }

    /// The playhead's normalized position in the range `0.0..=1.0`.
    pub fn progress(&self) -> f32 {
        self.normalized_position() as f32
    }

    fn normalized_position(&self) -> f64 {
        if self.duration.is_zero() {
            return 1.;
        }
        self.position.as_secs_f64() / self.duration.as_secs_f64()
    }

    /// Sample a keyframe track at the current position without advancing time.
    pub fn sample<T: Interpolate>(&self, track: &Keyframes<T>) -> T {
        track.sample(self.progress())
    }

    /// Sample evenly spaced values, interpolating between adjacent samples.
    ///
    /// Use with [`bake_keyframes`] when a track's easing is expensive to
    /// evaluate per frame. This returns `None` for an empty slice. A single
    /// sample is constant throughout playback.
    pub fn sample_baked<T: Interpolate>(&self, samples: &[T]) -> Option<T> {
        let last = samples.len().checked_sub(1)?;
        let index = self.normalized_position() * last as f64;
        let lower = (index as usize).min(last);
        match samples.get(lower + 1) {
            Some(next) => Some(samples[lower].interpolate(next, index.fract() as f32)),
            None => Some(samples[lower].clone()),
        }
    }
}

/// Precompute evenly spaced samples of a keyframe track.
///
/// `intervals` is the number of intervals between samples. The returned
/// sequence contains both endpoints and has `intervals + 1` values. This
/// explicitly allocates the full sequence; use live sampling for long
/// timelines or when the track changes every frame.
///
/// ```
/// use glide_ui::animation::{Timeline, bake_keyframes, motion::{Keyframe, Keyframes}};
/// use std::num::NonZeroU32;
/// use std::time::Duration;
///
/// let track = Keyframes::try_new([Keyframe::new(0., 12_f32), Keyframe::new(1., 20.)]).unwrap();
/// let samples = bake_keyframes(&track, NonZeroU32::new(4).unwrap());
/// assert_eq!(samples, [12., 14., 16., 18., 20.]);
/// let mut timeline = Timeline::new(Duration::from_secs(1));
/// timeline.seek(Duration::from_millis(125));
/// assert_eq!(timeline.sample_baked(&samples), Some(13.));
/// ```
pub fn bake_keyframes<T: Interpolate>(track: &Keyframes<T>, intervals: NonZeroU32) -> Vec<T> {
    let intervals = intervals.get();
    (0..=intervals)
        .map(|index| track.sample((f64::from(index) / f64::from(intervals)) as f32))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::motion::Keyframe;

    #[test]
    fn a_shortened_timeline_stops_and_can_reverse() {
        let mut timeline = Timeline::new(Duration::from_secs(4));
        timeline.play(TimelineDirection::Forward);
        assert!(timeline.advance(Duration::from_secs(3)));
        timeline.set_duration(Duration::from_secs(2));
        assert!(!timeline.is_playing());
        assert!(!timeline.advance(Duration::MAX));

        timeline.play(TimelineDirection::Backward);
        assert!(timeline.advance(Duration::MAX));
        assert_eq!(timeline.position(), Duration::ZERO);
        assert!(!timeline.is_playing());
    }

    #[test]
    fn instant_tracks_sample_the_end_without_requesting_more_time() {
        let mut timeline = Timeline::new(Duration::ZERO);
        timeline.play(TimelineDirection::Forward);
        assert!(!timeline.advance(Duration::from_secs(1)));
        assert_eq!(timeline.progress(), 1.);
    }

    #[test]
    fn baked_samples_include_endpoints() {
        let track = Keyframes::try_new([Keyframe::new(0., 0_f32), Keyframe::new(1., 1.)]).unwrap();
        assert_eq!(
            bake_keyframes(&track, NonZeroU32::new(4).unwrap()),
            [0., 0.25, 0.5, 0.75, 1.]
        );
    }
}
