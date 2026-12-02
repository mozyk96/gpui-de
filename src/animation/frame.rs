use super::{Inertia, InertiaSample, Timeline};
use gpui_kit::Window;
use std::time::{Duration, Instant};

/// Drives one motion from the GPUI view that renders it.
///
/// Call a `render_*` method during `Render::render`. The next frame is
/// requested only while the motion is active. Playback starts on the first
/// render; call [`Self::reset`] when replacing or restarting motion between
/// renders so elapsed time from the old motion is discarded.
#[derive(Debug, Default)]
pub struct FrameClock {
    last_frame: Option<Instant>,
}

impl FrameClock {
    /// Discard the time accumulated since the last rendered frame.
    pub fn reset(&mut self) {
        self.last_frame = None;
    }

    /// Advance a timeline, schedule another frame if needed, and return its position.
    ///
    /// ```no_run
    /// use gpui_de::animation::{AnimationClip, FrameClock, Timeline};
    /// use gpui_de::prelude::*;
    /// use std::time::Duration;
    ///
    /// fn render_opacity(
    ///     window: &Window, clock: &mut FrameClock, timeline: &mut Timeline,
    ///     fade: &AnimationClip<f32>,
    /// ) -> Div {
    ///     let time = clock.render_timeline(window, timeline);
    ///     div().opacity(fade.sample_at(time, Duration::ZERO))
    /// }
    /// ```
    pub fn render_timeline(&mut self, window: &Window, timeline: &mut Timeline) -> Duration {
        self.tick(
            Instant::now(),
            timeline.is_playing(),
            |elapsed| {
                timeline.advance(elapsed);
                timeline.is_playing()
            },
            || window.request_animation_frame(),
        );
        timeline.position()
    }

    /// Advance inertial motion, schedule another frame if needed, and sample it.
    pub fn render_inertia(&mut self, window: &Window, inertia: &mut Inertia) -> InertiaSample {
        self.tick(
            Instant::now(),
            inertia.is_active(),
            |elapsed| {
                inertia.advance(elapsed);
                inertia.is_active()
            },
            || window.request_animation_frame(),
        );
        inertia.sample()
    }

    fn tick(
        &mut self,
        now: Instant,
        active: bool,
        advance: impl FnOnce(Duration) -> bool,
        request_frame: impl FnOnce(),
    ) {
        if active {
            let elapsed = self
                .last_frame
                .map_or(Duration::ZERO, |last| now.saturating_duration_since(last));
            if advance(elapsed) {
                self.last_frame = Some(now);
                request_frame();
                return;
            }
        }
        self.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::animation::TimelineDirection;

    #[test]
    fn requests_no_frame_after_the_terminal_sample_or_during_idle() {
        let start = Instant::now();
        let span = Duration::from_millis(50);
        let mut timeline = Timeline::new(span);
        let mut clock = FrameClock::default();
        let mut requests = 0;

        let mut tick = |timeline: &mut Timeline, now| {
            clock.tick(
                now,
                timeline.is_playing(),
                |elapsed| {
                    timeline.advance(elapsed);
                    timeline.is_playing()
                },
                || requests += 1,
            );
        };
        timeline.play(TimelineDirection::Forward);
        tick(&mut timeline, start);
        tick(&mut timeline, start + span);
        assert_eq!(timeline.position(), span);
        tick(&mut timeline, start + span * 4);
        timeline.play(TimelineDirection::Backward);
        tick(&mut timeline, start + span * 6);
        assert_eq!(timeline.position(), span);
        assert_eq!(requests, 2);
    }
}
