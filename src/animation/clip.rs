use super::{
    Timeline,
    motion::{Easing, EasingError, Interpolate, Keyframe, KeyframeError, Keyframes},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{error::Error, fmt, fs, io, path::Path, path::PathBuf, time::Duration};

const FORMAT_VERSION: u32 = 1;

/// An editable, serializable keyframe clip.
///
/// `T` is the value controlled by the clip (for example, `f32` for opacity).
/// Compile to [`AnimationClip`] to validate frame offsets and easing settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipDefinition<T> {
    version: u32,
    /// Playback duration in milliseconds. Zero samples the final keyframe.
    pub duration_ms: u64,
    /// Keyframes ordered by normalized time, starting at `0` and ending at `1`.
    pub keyframes: Vec<ClipKeyframe<T>>,
}

impl<T> ClipDefinition<T> {
    /// Create an editable definition in the current file format.
    pub fn new(duration_ms: u64, keyframes: Vec<ClipKeyframe<T>>) -> Self {
        Self {
            version: FORMAT_VERSION,
            duration_ms,
            keyframes,
        }
    }
}

impl<T: Interpolate> ClipDefinition<T> {
    /// Validate and compile the definition using Kit's keyframe interpolator.
    pub fn compile(self) -> Result<AnimationClip<T>, ClipError> {
        if self.version != FORMAT_VERSION {
            return Err(ClipError::UnsupportedVersion(self.version));
        }
        let frames = self
            .keyframes
            .iter()
            .enumerate()
            .map(|(index, frame)| {
                let easing = frame
                    .easing
                    .compile()
                    .map_err(|error| ClipError::InvalidEasing { index, error })?;
                Ok(Keyframe::new(frame.offset, frame.value.clone()).ease(easing))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let track = Keyframes::try_new(frames).map_err(ClipError::InvalidKeyframes)?;
        Ok(AnimationClip {
            definition: self,
            track,
        })
    }
}

/// An editable keyframe in a [`ClipDefinition`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClipKeyframe<T> {
    /// Normalized time in the range `0.0..=1.0`.
    pub offset: f32,
    /// Value at this keyframe.
    pub value: T,
    /// Easing between this keyframe and the next.
    #[serde(default)]
    pub easing: EasingDefinition,
}

/// An easing supported by the version 1 clip format.
///
/// For runtime easing functions, use [`Keyframe`] and [`Easing::Custom`]
/// directly. Closures cannot be serialized as clip files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum EasingDefinition {
    /// Constant rate.
    #[default]
    Linear,
    /// CSS `ease`.
    Ease,
    /// Accelerate into the motion.
    EaseIn,
    /// Decelerate toward the end.
    EaseOut,
    /// Accelerate at the start and decelerate at the end.
    EaseInOut,
    /// A cubic Bézier curve between `(0, 0)` and `(1, 1)`.
    CubicBezier {
        /// First control point's normalized input, from `0` to `1`.
        x1: f32,
        /// First control point's output.
        y1: f32,
        /// Second control point's normalized input, from `0` to `1`.
        x2: f32,
        /// Second control point's output.
        y2: f32,
    },
}

impl EasingDefinition {
    fn compile(self) -> Result<Easing, EasingError> {
        Ok(match self {
            Self::Linear => Easing::Linear,
            Self::Ease => Easing::Ease,
            Self::EaseIn => Easing::EaseIn,
            Self::EaseOut => Easing::EaseOut,
            Self::EaseInOut => Easing::EaseInOut,
            Self::CubicBezier { x1, y1, x2, y2 } => return Easing::cubic_bezier(x1, y1, x2, y2),
        })
    }
}

/// A validated clip with its original editable definition.
///
/// ```
/// use glide_ui::animation::AnimationClip;
/// use std::time::Duration;
///
/// let clip = AnimationClip::<f32>::from_json(r#"{
///     "version": 1,
///     "duration_ms": 250,
///     "keyframes": [
///         { "offset": 0.0, "value": 0.0 },
///         { "offset": 1.0, "value": 1.0 }
///     ]
/// }"#)?;
/// let mut preview = clip.timeline();
/// preview.seek(Duration::from_millis(125));
/// assert_eq!(preview.sample(clip.track()), 0.5);
/// # Ok::<(), glide_ui::animation::ClipError>(())
/// ```
#[derive(Clone, Debug)]
pub struct AnimationClip<T> {
    definition: ClipDefinition<T>,
    track: Keyframes<T>,
}

impl<T: Interpolate> AnimationClip<T> {
    /// Borrow the editable definition. Clone it before making changes.
    pub fn definition(&self) -> &ClipDefinition<T> {
        &self.definition
    }

    /// Borrow the interpolated track for preview, playback or baking.
    pub fn track(&self) -> &Keyframes<T> {
        &self.track
    }

    /// The configured duration in the playhead's time units.
    pub fn duration(&self) -> Duration {
        Duration::from_millis(self.definition.duration_ms)
    }

    /// Create a paused playhead of the appropriate duration.
    pub fn timeline(&self) -> Timeline {
        Timeline::new(self.duration())
    }

    /// Sample this clip on a shared timeline, starting at `offset`.
    ///
    /// The first sample is held before the clip starts and the final sample
    /// after it ends. Zero-duration clips switch to their final sample at
    /// `offset`. Use distinct offsets to sequence or overlap clips.
    pub fn sample_at(&self, position: Duration, offset: Duration) -> T {
        if position < offset {
            return self.track.sample(0.);
        }
        let mut timeline = self.timeline();
        timeline.seek(position - offset);
        timeline.sample(self.track())
    }

    /// Apply an edit after validation, preserving this clip if the edit is invalid.
    ///
    /// Existing playheads are independent. Call [`Timeline::set_duration`]
    /// after replacing a clip to keep a preview at the same elapsed time.
    pub fn replace(&mut self, definition: ClipDefinition<T>) -> Result<(), ClipError> {
        *self = definition.compile()?;
        Ok(())
    }
}

impl<T: DeserializeOwned + Interpolate> AnimationClip<T> {
    /// Deserialize and compile a versioned JSON definition.
    pub fn from_json(json: &str) -> Result<Self, ClipError> {
        let definition: ClipDefinition<T> = serde_json::from_str(json).map_err(ClipError::Json)?;
        definition.compile()
    }

    /// Read a UTF-8 JSON file and validate the clip.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, ClipError> {
        let path = path.as_ref();
        let json = fs::read_to_string(path).map_err(|error| ClipError::Read {
            path: path.to_owned(),
            error,
        })?;
        Self::from_json(&json)
    }

    /// Reread the file after an editor save or watcher event.
    ///
    /// Failed reads and invalid edits leave the current clip in place.
    pub fn reload(&mut self, path: impl AsRef<Path>) -> Result<(), ClipError> {
        *self = Self::load(path)?;
        Ok(())
    }
}

/// A failed clip load, edit or compilation.
#[derive(Debug)]
#[non_exhaustive]
pub enum ClipError {
    /// Reading a UTF-8 definition failed.
    Read {
        /// The filename passed to the filesystem.
        path: PathBuf,
        /// The underlying filesystem or UTF-8 error.
        error: io::Error,
    },
    /// The JSON did not match the clip format.
    Json(serde_json::Error),
    /// The JSON declared a version this build does not recognize.
    UnsupportedVersion(u32),
    /// One keyframe declared an invalid easing.
    InvalidEasing {
        /// Zero-based index in the keyframe array.
        index: usize,
        /// The specific easing validation error from Kit.
        error: EasingError,
    },
    /// The track did not meet Kit's keyframe offset requirements.
    InvalidKeyframes(KeyframeError),
}

impl fmt::Display for ClipError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "read {}: {error}", path.display()),
            Self::Json(error) => write!(f, "parse animation clip: {error}"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported clip version {version}"),
            Self::InvalidEasing { index, error } => write!(f, "keyframe {index}: {error}"),
            Self::InvalidKeyframes(error) => write!(f, "invalid animation keyframes: {error:?}"),
        }
    }
}

impl Error for ClipError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Read { error, .. } => Some(error),
            Self::Json(error) => Some(error),
            Self::InvalidEasing { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINEAR: &str = r#"{"version":1,"duration_ms":500,"keyframes":[
        {"offset":0,"value":0},
        {"offset":1,"value":10}
    ]}"#;

    #[test]
    fn clip_round_trips_and_validates_edits_before_replacing_the_track() {
        let mut clip = AnimationClip::<f32>::from_json(LINEAR).unwrap();
        assert_eq!(clip.track().sample(0.5), 5.);

        let mut edit = clip.definition().clone();
        edit.keyframes[1].offset = 0.75;
        assert!(matches!(
            clip.replace(edit.clone()),
            Err(ClipError::InvalidKeyframes(KeyframeError::MissingEndpoint))
        ));
        assert_eq!(clip.track().sample(1.), 10.);

        edit.keyframes[1].offset = 1.;
        edit.keyframes[1].value = 20.;
        clip.replace(edit).unwrap();
        let json = serde_json::to_string(clip.definition()).unwrap();
        let reloaded = AnimationClip::<f32>::from_json(&json).unwrap();
        assert_eq!(reloaded.track().sample(0.5), 10.);
    }

    #[test]
    fn failed_file_reload_keeps_the_preview_track() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("fade.json");
        fs::write(&path, LINEAR).unwrap();
        let mut clip = AnimationClip::<f32>::load(&path).unwrap();
        fs::write(&path, LINEAR.replace("\"version\":1", "\"version\":2")).unwrap();
        assert!(matches!(
            clip.reload(&path),
            Err(ClipError::UnsupportedVersion(2))
        ));
        assert_eq!(clip.duration(), Duration::from_millis(500));

        fs::write(
            &path,
            LINEAR.replace("\"duration_ms\":500", "\"duration_ms\":250"),
        )
        .unwrap();
        clip.reload(&path).unwrap();
        assert_eq!(clip.duration(), Duration::from_millis(250));
    }
}
