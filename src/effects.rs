//! Composable glass surfaces using GPUI's backdrop filter.
//!
//! Apply additional effects with GPUI's fluent styling methods. Use
//! [`Styled::blur`] for the element and its children, and
//! [`Styled::backdrop_blur`] for the pixels already painted behind it.
use gpui_kit::{Div, Hsla, Pixels, Styled, div, hsla, px};

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod effect;
#[cfg(not(target_family = "wasm"))]
mod liquid_glass;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod scene_backdrop;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use effect::{EFFECT_PRELUDE, EffectInput, SceneEffect, SceneEffectError};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) use liquid_glass::linear_glass_tint;
#[cfg(not(target_family = "wasm"))]
pub use liquid_glass::{LiquidGlass, LiquidGlassStyle};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use scene_backdrop::{SceneBackdropError, SceneLiquidGlass, paint_scene_backdrop};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) use scene_backdrop::{SceneBackdropPass, backdrop_copy_region};

/// Preset glass tint.
#[derive(Clone, Copy, Debug, Default)]
pub enum GlassTint {
    /// A dark translucent surface.
    #[default]
    Dark,
    /// A light translucent surface.
    Light,
    /// An application-supplied color.
    Custom(Hsla),
}

/// Configures a rounded, translucent panel.
///
/// The filter blurs content already painted behind the panel **inside the
/// window**. Platform compositor blur of the desktop is separate. Set
/// `blur` to zero for a low-cost translucent fallback.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    /// Surface tint.
    pub tint: GlassTint,
    /// Backdrop blur radius in logical pixels.
    pub blur: Pixels,
    /// Corner radius.
    pub radius: Pixels,
}

impl Default for Glass {
    fn default() -> Self {
        Self {
            tint: GlassTint::Dark,
            blur: px(16.),
            radius: px(16.),
        }
    }
}

impl Glass {
    /// Dark glass preset.
    pub fn dark() -> Self {
        Self::default()
    }
    /// Light glass preset.
    pub fn light() -> Self {
        Self {
            tint: GlassTint::Light,
            ..Self::default()
        }
    }
    /// Set the blur radius.
    pub fn blur(mut self, radius: Pixels) -> Self {
        self.blur = radius;
        self
    }
    /// Set the corner radius.
    pub fn radius(mut self, radius: Pixels) -> Self {
        self.radius = radius;
        self
    }
    /// Set a custom translucent tint.
    pub fn tint(mut self, tint: Hsla) -> Self {
        self.tint = GlassTint::Custom(tint);
        self
    }
    /// Build an ordinary GPUI `Div` so callers can add layout and children.
    ///
    /// This uses GPUI's backdrop filter, which works on every backend but
    /// cannot bend the backdrop. Use [`Self::build_liquid`] for the full
    /// refractive material on Linux and FreeBSD.
    pub fn build(self) -> Div {
        let (tint, border) = match self.tint {
            GlassTint::Dark => (hsla(0.62, 0.18, 0.12, 0.72), hsla(0., 0., 1., 0.18)),
            GlassTint::Light => (hsla(0., 0., 1., 0.68), hsla(0., 0., 1., 0.7)),
            GlassTint::Custom(tint) => (tint, hsla(0., 0., 1., 0.2)),
        };
        let surface = div()
            .rounded(self.radius)
            .border_1()
            .border_color(border)
            .bg(tint)
            .shadow_lg();
        if self.blur > px(0.) {
            surface.backdrop_blur(self.blur)
        } else {
            surface
        }
    }

    /// Build a refractive Liquid Glass surface.
    ///
    /// On Linux and FreeBSD the returned `Div` paints the scene lens, so the
    /// panel bends, blurs, and lights the content behind it. Other platforms
    /// transparently use [`Self::build`]; check [`crate::renderer`] docs for
    /// which backends expose the scene pass.
    ///
    /// Add children normally. The lens is an absolutely positioned background
    /// layer, so it covers the element without affecting layout.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn build_liquid(self) -> Div {
        use gpui_kit::{ParentElement, canvas};

        let tint = match self.tint {
            GlassTint::Dark => hsla(0.62, 0.18, 0.12, 0.48),
            GlassTint::Light => hsla(0., 0., 1., 0.46),
            GlassTint::Custom(tint) => tint,
        };
        let style = LiquidGlassStyle::default()
            .radius(f32::from(self.radius))
            .blur(f32::from(self.blur))
            .tint(linear_glass_tint(tint));
        let lens = SceneLiquidGlass::new();
        div().relative().rounded(self.radius).shadow_lg().child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    if let Err(error) =
                        lens.paint(window, bounds, style.scaled(window.scale_factor()))
                    {
                        report_paint_error("paint Liquid Glass", &error);
                    }
                },
            )
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .size_full(),
        )
    }

    /// Portable fallback when the scene renderer is unavailable.
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    pub fn build_liquid(self) -> Div {
        self.build()
    }
}

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(crate) fn report_paint_error(operation: &'static str, error: &dyn std::fmt::Display) {
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
        time::{Duration, Instant},
    };

    static REPORTED: OnceLock<Mutex<HashMap<&'static str, Instant>>> = OnceLock::new();
    let now = Instant::now();
    {
        let mut reported = REPORTED
            .get_or_init(Mutex::default)
            .lock()
            .expect("paint diagnostics lock");
        if reported
            .get(operation)
            .is_some_and(|last| now.duration_since(*last) < Duration::from_secs(5))
        {
            return;
        }
        reported.insert(operation, now);
    }
    if log::log_enabled!(log::Level::Warn) {
        log::warn!("{operation}: {error}");
    } else {
        eprintln!("{operation}: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::Filter;

    #[test]
    fn glass_configures_a_real_backdrop_filter() {
        let mut panel = Glass::light().blur(px(12.)).build();
        let filters = panel.style().backdrop_filter.as_ref().unwrap();
        assert!(matches!(filters.as_slice(), [Filter::Blur(radius)] if *radius == px(12.)));
        assert!(panel.style().background.is_some());
    }

    #[test]
    fn zero_blur_is_an_explicit_fallback() {
        let mut panel = Glass::dark().blur(px(0.)).build();
        assert!(panel.style().backdrop_filter.is_none());
        assert!(panel.style().background.is_some());
    }
}
