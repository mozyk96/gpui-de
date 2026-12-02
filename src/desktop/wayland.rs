//! Linux Wayland surface roles.
//!
//! Layer Shell is an optional `zwlr_layer_shell_v1` compositor protocol.
//! Check [`is_wayland`] before opening a layer window. A Wayland compositor
//! that does not advertise Layer Shell returns [`LayerShellNotSupportedError`]
//! from the window-opening call.
//!
//! Use [`App::open_window`] when you want to paint the entire surface yourself,
//! including its alpha channel. The styled Kit root installed by
//! [`crate::open_window_with`] paints the theme background. Output selection
//! uses [`WindowOptions::display_id`] with IDs from [`App::displays`].
//!
//! ```
//! use gpui_de::desktop::wayland::{PanelEdge, panel_options};
//! use gpui_de::gpui::{WindowKind, px};
//!
//! let options = panel_options("my-panel", PanelEdge::Top, px(36.)).unwrap();
//! let WindowKind::LayerShell(layer) = options.kind else { unreachable!() };
//! assert_eq!(layer.exclusive_zone, Some(px(36.)));
//! assert!(!options.focus);
//! ```

use gpui_kit::{App, Bounds, LinuxWindowBackground, Pixels, Size, WindowBounds, WindowKind};
use gpui_kit::{WindowOptions, point, px, size};
use std::fmt;

pub mod workspaces;

pub use gpui_kit::layer_shell::{
    Anchor, KeyboardInteractivity, Layer, LayerShellNotSupportedError, LayerShellOptions,
};

/// Whether this application is using the Wayland backend.
///
/// This identifies the active backend, even when the same environment also
/// has an X11 display. It does not test whether Layer Shell is advertised.
pub fn is_wayland(cx: &App) -> bool {
    cx.compositor_name() == "Wayland"
}

/// An output edge that a panel spans and reserves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelEdge {
    /// Along the top edge of the output.
    Top,
    /// Along the right edge of the output.
    Right,
    /// Along the bottom edge of the output.
    Bottom,
    /// Along the left edge of the output.
    Left,
}

/// The requested layer size cannot be represented by the Wayland backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidLayerSize;

impl fmt::Display for InvalidLayerSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "layer dimensions must be finite nonnegative whole pixels in the signed 32-bit range; \
             zero is allowed only with both opposing anchors",
        )
    }
}

impl std::error::Error for InvalidLayerSize {}

/// Create native window options for a layer surface.
///
/// Dimensions are in whole logical pixels. A zero width requests a
/// compositor-assigned width and requires both horizontal anchors; a zero
/// height requires both vertical anchors. Use this for custom docks,
/// launchers, and overlays, choosing keyboard interactivity explicitly.
/// `OnDemand` requires Layer Shell protocol version 4 or later.
pub fn layer_surface_options(
    layer: LayerShellOptions,
    dimensions: Size<Pixels>,
) -> Result<WindowOptions, InvalidLayerSize> {
    if !valid_axis(
        dimensions.width,
        layer.anchor.contains(Anchor::LEFT | Anchor::RIGHT),
    ) || !valid_axis(
        dimensions.height,
        layer.anchor.contains(Anchor::TOP | Anchor::BOTTOM),
    ) {
        return Err(InvalidLayerSize);
    }
    Ok(native_options(layer, dimensions))
}

/// Configure a non-keyboard-interactive panel that spans an output edge.
///
/// Thickness is a positive whole number of logical pixels. The panel
/// reserves its thickness on that edge and receives pointer input normally.
pub fn panel_options(
    namespace: impl Into<String>,
    edge: PanelEdge,
    thickness: Pixels,
) -> Result<WindowOptions, InvalidLayerSize> {
    let (anchor, dimensions) = match edge {
        PanelEdge::Top => (
            Anchor::TOP | Anchor::LEFT | Anchor::RIGHT,
            size(px(0.), thickness),
        ),
        PanelEdge::Bottom => (
            Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT,
            size(px(0.), thickness),
        ),
        PanelEdge::Left => (
            Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM,
            size(thickness, px(0.)),
        ),
        PanelEdge::Right => (
            Anchor::RIGHT | Anchor::TOP | Anchor::BOTTOM,
            size(thickness, px(0.)),
        ),
    };
    layer_surface_options(
        LayerShellOptions::default()
            .namespace(namespace)
            .layer(Layer::Top)
            .anchor(anchor)
            .exclusive_zone(thickness)
            .keyboard_interactivity(KeyboardInteractivity::None),
        dimensions,
    )
}

/// Configure a background surface that covers an output, including reserved areas.
///
/// To let pointer and touch input pass through, call
/// [`Window::set_input_region`](gpui_kit::Window::set_input_region) with
/// `Some(&[])` in the window builder. Keyboard input is disabled by default.
pub fn wallpaper_options(namespace: impl Into<String>) -> WindowOptions {
    native_options(
        LayerShellOptions::default()
            .namespace(namespace)
            .layer(Layer::Background)
            .anchor(Anchor::all())
            .exclusive_zone(px(-1.))
            .keyboard_interactivity(KeyboardInteractivity::None),
        size(px(0.), px(0.)),
    )
}

fn valid_axis(pixels: Pixels, both_anchors: bool) -> bool {
    let pixels = f64::from(f32::from(pixels));
    if pixels == 0. {
        return both_anchors;
    }
    (1. ..=f64::from(i32::MAX)).contains(&pixels) && pixels.fract() == 0.
}

fn native_options(layer: LayerShellOptions, dimensions: Size<Pixels>) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            point(px(0.), px(0.)),
            dimensions,
        ))),
        titlebar: None,
        focus: layer.keyboard_interactivity == KeyboardInteractivity::Exclusive,
        kind: WindowKind::LayerShell(layer),
        is_resizable: false,
        is_minimizable: false,
        linux_window_background: LinuxWindowBackground::Transparent,
        ..WindowOptions::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_panel_requests_compositor_height_and_reserves_width() {
        let options = panel_options("side", PanelEdge::Left, px(44.)).unwrap();
        let WindowKind::LayerShell(layer) = options.kind else {
            panic!("expected a layer surface");
        };
        assert_eq!(layer.anchor, Anchor::LEFT | Anchor::TOP | Anchor::BOTTOM);
        assert_eq!(layer.exclusive_zone, Some(px(44.)));
        assert_eq!(layer.keyboard_interactivity, KeyboardInteractivity::None);
        assert_eq!(
            options.window_bounds.unwrap().get_bounds().size,
            size(px(44.), px(0.))
        );
    }

    #[test]
    fn rejects_dimensions_that_would_create_invalid_layer_requests() {
        for thickness in [0., -1., 0.5, f32::NAN, f32::INFINITY, 2_147_483_648.] {
            assert!(panel_options("invalid", PanelEdge::Top, px(thickness)).is_err());
        }
        let unanchored = LayerShellOptions::default();
        assert!(layer_surface_options(unanchored, size(px(0.), px(40.))).is_err());
    }
}
