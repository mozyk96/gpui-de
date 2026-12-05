use super::{Inertia, InertiaConfig, InertiaError};
use std::time::{Duration, Instant};

/// Tracks a drag along one axis or another scalar parameter.
///
/// Record samples in the same units as the animated value, for example
/// logical pixels. Use two trackers for a two-dimensional gesture.
///
/// ```
/// use glide_ui::animation::{InertiaConfig, MotionGesture};
/// use std::time::{Duration, Instant};
///
/// let start = Instant::now();
/// let mut gesture = MotionGesture::new(80., start)?;
/// let sample = start + Duration::from_millis(20);
/// gesture.record(84., sample);
/// let mut inertia = gesture.release(sample, Duration::from_millis(100), InertiaConfig::default())?;
/// inertia.advance(Duration::from_millis(16));
/// assert!(inertia.sample().position > 84.);
/// # Ok::<(), glide_ui::animation::InertiaError>(())
/// ```
#[derive(Debug)]
pub struct MotionGesture {
    origin: f64,
    position: f64,
    velocity: f64,
    sampled_at: Instant,
}

impl MotionGesture {
    /// Start a gesture with a finite scalar position and a monotonic timestamp.
    pub fn new(position: f64, now: Instant) -> Result<Self, InertiaError> {
        if !position.is_finite() {
            return Err(InertiaError::InvalidState);
        }
        Ok(Self {
            origin: position,
            position,
            velocity: 0.,
            sampled_at: now,
        })
    }

    /// Record movement and estimate velocity in units per second.
    ///
    /// Returns `false` without changing the tracker for invalid or out-of-order samples.
    pub fn record(&mut self, position: f64, now: Instant) -> bool {
        let Some(elapsed) = now.checked_duration_since(self.sampled_at) else {
            return false;
        };
        let velocity = (position - self.position) / elapsed.as_secs_f64();
        if !velocity.is_finite() || !(position - self.origin).is_finite() {
            return false;
        }
        self.position = position;
        self.velocity = velocity;
        self.sampled_at = now;
        true
    }

    /// Current position.
    pub fn position(&self) -> f64 {
        self.position
    }

    /// Signed displacement from the start of the gesture.
    pub fn displacement(&self) -> f64 {
        self.position - self.origin
    }

    /// Last measured velocity in units per second, or zero after the input goes stale.
    pub fn velocity(&self, now: Instant, max_age: Duration) -> f64 {
        if now
            .checked_duration_since(self.sampled_at)
            .is_some_and(|age| age <= max_age)
        {
            self.velocity
        } else {
            0.
        }
    }

    /// End the gesture and transfer its current position and recent velocity to inertia.
    pub fn release(
        self,
        now: Instant,
        max_age: Duration,
        config: InertiaConfig,
    ) -> Result<Inertia, InertiaError> {
        Inertia::with_config(self.position, self.velocity(now, max_age), config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stale_or_invalid_drag_events_cannot_launch_a_fling() {
        let start = Instant::now();
        let interval = Duration::from_millis(10);
        let mut drag = MotionGesture::new(0., start).unwrap();
        assert!(drag.record(4., start + interval));
        assert!(!drag.record(12., start));
        assert!(!drag.record(f64::NAN, start + interval * 2));
        assert_eq!(drag.displacement(), 4.);
        assert_eq!(drag.velocity(start + interval, interval), 400.);
        let inertia = drag
            .release(start + interval * 3, interval, InertiaConfig::default())
            .unwrap();
        assert!(!inertia.is_active());
        assert_eq!(inertia.sample().position, 4.);
    }
}
