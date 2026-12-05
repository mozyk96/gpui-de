//! Fluent element animations, motion primitives and clock-independent playback.
use gpui_kit::{
    Animation, AnimationElement, AnimationExt, ElementId, IntoElement, Pixels, Styled, px,
};
use std::time::Duration;

mod clip;
mod frame;
mod gesture;
mod inertia;
mod timeline;
pub use clip::{AnimationClip, ClipDefinition, ClipError, ClipKeyframe, EasingDefinition};
pub use frame::FrameClock;
pub use gesture::MotionGesture;
pub use inertia::{Inertia, InertiaConfig, InertiaError, InertiaSample};
pub use timeline::{Timeline, TimelineDirection, bake_keyframes};

/// Animate an element's opacity and vertical offset on entry.
///
/// `id` must be stable across frames and unique among sibling animations.
pub fn fade_in<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
    duration: Duration,
) -> AnimationElement<E> {
    fade_in_with_opacity(element, id, duration, 1.)
}

pub(crate) fn fade_in_with_opacity<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
    duration: Duration,
    opacity: f32,
) -> AnimationElement<E> {
    element.with_animation(
        id,
        Animation::new(duration).with_easing(ease_out_cubic),
        move |element, t| element.opacity(t * opacity).mt(px(8. * (1. - t))),
    )
}

/// Animate an element between two explicit sizes and opacity values.
/// This changes layout size rather than applying a GPU transform.
pub fn grow_in<E: IntoElement + Styled + 'static>(
    element: E,
    id: impl Into<ElementId>,
    duration: Duration,
    width: Pixels,
    height: Pixels,
    from_scale: f32,
) -> AnimationElement<E> {
    let from_scale = from_scale.clamp(0., 1.);
    element.with_animation(
        id,
        Animation::new(duration).with_easing(ease_out_cubic),
        move |element, t| {
            let scale = from_scale + (1. - from_scale) * t;
            element.w(width * scale).h(height * scale).opacity(t)
        },
    )
}

/// GPUI Kit's ready-made fade, slide and size transitions and easing functions.
pub use gpui_kit::base::animation::{
    EffectTransition, ease_in_cubic, ease_in_out_cubic, ease_out_cubic,
};
/// Value-based transitions and motion primitives.
pub use gpui_kit::base::motion;
