use std::{error::Error, fmt, time::Duration};

/// Settings for exponentially damped momentum in caller-defined units.
#[derive(Clone, Copy, Debug)]
pub struct InertiaConfig {
    /// Velocity decay rate per second, which must be positive and finite.
    pub friction: f64,
    /// Absolute velocity in units per second below which the motion stops.
    pub settle_speed: f64,
}

impl Default for InertiaConfig {
    fn default() -> Self {
        Self {
            friction: 8.,
            settle_speed: 0.001,
        }
    }
}

/// One position and velocity sampled from an [`Inertia`] motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InertiaSample {
    /// Position in caller-defined units.
    pub position: f64,
    /// Velocity in those units per second; zero when the motion has stopped.
    pub velocity: f64,
}

/// Caller-driven momentum for a gesture or arbitrary scalar parameter.
///
/// During a drag, use the input position directly. On release, construct
/// `Inertia` from that position and the measured velocity, then call
/// [`Self::advance`] with elapsed frame time. Samples are analytic: a long
/// frame does not require additional integration steps. Use [`Self::is_active`]
/// to stop requesting frames once motion settles.
///
/// ```
/// use glide_ui::animation::{Inertia, InertiaConfig};
/// use std::time::Duration;
///
/// let mut scroll = Inertia::with_config(120., 400., InertiaConfig {
///     settle_speed: 1., // pixel per second
///     ..InertiaConfig::default()
/// })?;
/// scroll.advance(Duration::from_millis(16));
/// assert!(scroll.sample().position > 120.);
/// assert!(scroll.sample().velocity < 400.);
/// # Ok::<(), glide_ui::animation::InertiaError>(())
/// ```
#[derive(Clone, Debug)]
pub struct Inertia {
    config: InertiaConfig,
    origin: f64,
    initial_velocity: f64,
    travel_limit: f64,
    elapsed: Duration,
    stop_at: Duration,
}

impl Inertia {
    /// Start with the default friction and settling speed.
    pub fn new(position: f64, velocity: f64) -> Result<Self, InertiaError> {
        Self::with_config(position, velocity, InertiaConfig::default())
    }

    /// Start with custom friction and a settling speed in the same velocity units.
    pub fn with_config(
        position: f64,
        velocity: f64,
        config: InertiaConfig,
    ) -> Result<Self, InertiaError> {
        if !config.friction.is_finite()
            || config.friction <= 0.
            || !config.settle_speed.is_finite()
            || config.settle_speed <= 0.
        {
            return Err(InertiaError::InvalidConfig);
        }
        if !position.is_finite() || !velocity.is_finite() {
            return Err(InertiaError::InvalidState);
        }
        let speed = velocity.abs();
        let (stop_at, travel_limit) = if speed <= config.settle_speed {
            (Duration::ZERO, 0.)
        } else {
            let seconds = (speed.ln() - config.settle_speed.ln()) / config.friction;
            let stop_at =
                Duration::try_from_secs_f64(seconds).map_err(|_| InertiaError::OutOfRange)?;
            let travel_limit = velocity / config.friction;
            if !(position + travel_limit).is_finite() {
                return Err(InertiaError::OutOfRange);
            }
            (stop_at, travel_limit)
        };
        Ok(Self {
            config,
            origin: position,
            initial_velocity: velocity,
            travel_limit,
            elapsed: Duration::ZERO,
            stop_at,
        })
    }

    /// Whether the motion still moves when time advances.
    pub fn is_active(&self) -> bool {
        self.elapsed < self.stop_at
    }

    /// Advance toward rest and return whether the sample time changed.
    pub fn advance(&mut self, elapsed: Duration) -> bool {
        let next = self.elapsed.saturating_add(elapsed).min(self.stop_at);
        let changed = next != self.elapsed;
        self.elapsed = next;
        changed
    }

    /// Stop immediately at the current position.
    pub fn stop(&mut self) {
        self.stop_at = self.elapsed;
    }

    /// Sample the current position and velocity.
    pub fn sample(&self) -> InertiaSample {
        let exponent = -self.config.friction * self.elapsed.as_secs_f64();
        InertiaSample {
            position: (-exponent.exp_m1()).mul_add(self.travel_limit, self.origin),
            velocity: if self.is_active() {
                self.initial_velocity * exponent.exp()
            } else {
                0.
            },
        }
    }

    /// Reflect the current velocity at a collision position.
    ///
    /// Call after determining a collision with the application's geometry.
    /// A restitution of `0` absorbs the impact, and `1` preserves the speed
    /// in the opposite direction. Values between them dissipate momentum.
    /// Invalid inputs leave the motion unchanged.
    pub fn bounce_at(&mut self, position: f64, restitution: f64) -> Result<(), InertiaError> {
        if !(0. ..=1.).contains(&restitution) {
            return Err(InertiaError::InvalidRestitution);
        }
        let velocity = -self.sample().velocity * restitution;
        *self = Self::with_config(position, velocity, self.config)?;
        Ok(())
    }
}

/// Invalid parameters for inertial motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InertiaError {
    /// Friction and settling speed must be positive and finite.
    InvalidConfig,
    /// Position and velocity must be finite.
    InvalidState,
    /// The terminal travel or time cannot be represented.
    OutOfRange,
    /// Restitution must be within `0.0..=1.0`.
    InvalidRestitution,
}

impl fmt::Display for InertiaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidConfig => "friction and settling speed must be positive and finite",
            Self::InvalidState => "position and velocity must be finite",
            Self::OutOfRange => "inertial motion time or travel is out of range",
            Self::InvalidRestitution => "restitution must be within 0.0..=1.0",
        })
    }
}

impl Error for InertiaError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uneven_frames_give_the_same_sample_and_stop_at_the_same_position() {
        let mut one_frame = Inertia::new(0., 500.).unwrap();
        let mut two_frames = one_frame.clone();
        one_frame.advance(Duration::from_millis(21));
        two_frames.advance(Duration::from_millis(5));
        two_frames.advance(Duration::from_millis(16));
        assert_eq!(one_frame.sample(), two_frames.sample());

        assert!(one_frame.advance(Duration::MAX));
        assert_eq!(one_frame.sample().velocity, 0.);
        assert!(!one_frame.is_active());
        assert!(!one_frame.advance(Duration::from_millis(16)));
    }

    #[test]
    fn bounce_preserves_position_and_reflects_momentum() {
        let mut motion = Inertia::new(0., 20.).unwrap();
        motion.advance(Duration::from_millis(10));
        let contact = motion.sample();
        motion.bounce_at(contact.position, 0.5).unwrap();
        assert_eq!(motion.sample().position, contact.position);
        assert_eq!(motion.sample().velocity, -contact.velocity / 2.);
        motion.advance(Duration::from_millis(10));
        assert!(motion.sample().position < contact.position);
        let interrupted = motion.sample().position;
        motion.stop();
        assert_eq!(motion.sample().position, interrupted);
        assert_eq!(motion.sample().velocity, 0.);
    }
}
