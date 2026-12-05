use super::{Inertia, InertiaSample, Timeline};
use gpui_kit::Window;
use std::time::{Duration, Instant};

/// Drives one motion from the GPUI view that renders it.
///
/// Call a `render_*` method during `Render::render`. The next frame is
/// requested only while the motion is active. Playback starts on the first
/// render; call [`Self::reset`] when replacing or restarting motion between
/// renders so elapsed time from the old motion is discarded.
/// For decorative animations, consult `App::reduce_motion()` and seek to
/// the intended resting state before rendering if reduced motion is enabled.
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
    /// use glide_ui::animation::{AnimationClip, FrameClock, Timeline};
    /// use glide_ui::prelude::*;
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

    #[cfg(feature = "test-support")]
    #[test]
    fn an_active_view_requests_a_gpui_frame_and_a_settled_view_stops() {
        use gpui_kit::{Context, IntoElement, Render, TestApp, div};

        struct Motion {
            clock: FrameClock,
            playhead: Timeline,
        }

        impl Render for Motion {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                self.clock.render_timeline(window, &mut self.playhead);
                div()
            }
        }

        let mut app = TestApp::new();
        let span = Duration::from_secs(10);
        let mut window = app.open_window(|_, _| {
            let mut playhead = Timeline::new(span);
            playhead.play(TimelineDirection::Forward);
            Motion {
                clock: FrameClock::default(),
                playhead,
            }
        });
        window.draw();
        window.update(|view, window, cx| {
            assert!(window.simulate_next_frame(cx) > 0);
            // Make the next render hit the endpoint without a wall-clock sleep.
            view.clock.last_frame = Some(Instant::now() - span);
            cx.notify();
        });
        window.draw();
        window.update(|view, window, cx| {
            assert_eq!(view.playhead.position(), span);
            assert_eq!(window.simulate_next_frame(cx), 0);
        });
    }
}
