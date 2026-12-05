//! Linux Wayland surface roles.
//!
//! Layer Shell is an optional `zwlr_layer_shell_v1` compositor protocol.
//! Use [`open_layer_window`] to verify the protocol before creating a raw
//! layer window, or [`layer_shell_version`] to inspect the compositor before
//! choosing your surface roles.
//!
//! Use [`App::open_window`] when you want to paint the entire surface yourself,
//! including its alpha channel. The styled Kit root installed by
//! [`crate::open_window_with`] paints the theme background. Output selection
//! uses [`WindowOptions::display_id`] with IDs from [`App::displays`].
//!
//! ```
//! use glide_ui::desktop::wayland::{PanelEdge, panel_options};
//! use glide_ui::gpui::{WindowKind, px};
//!
//! let options = panel_options("my-panel", PanelEdge::Top, px(36.)).unwrap();
//! let WindowKind::LayerShell(layer) = options.kind else { unreachable!() };
//! assert_eq!(layer.exclusive_zone, Some(px(36.)));
//! assert!(!options.focus);
//! ```

use gpui_kit::{
    App, Bounds, Entity, LinuxWindowBackground, Pixels, Render, Size, Window, WindowBounds,
    WindowHandle, WindowKind, WindowOptions, point, px, size,
};
use std::fmt;
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::wl_registry,
};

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

/// Query the Layer Shell version advertised by the environment's Wayland server.
///
/// Returns `Ok(None)` if the server does not advertise Layer Shell, or an
/// error if the registry could not be read. This performs a round trip on a
/// separate connection and does not create a surface. Use it before starting
/// an [`App`]; [`open_layer_window`] reads the version from the application's
/// active connection instead.
pub fn layer_shell_version() -> gpui_kit::Result<Option<u32>> {
    let connection = Connection::connect_to_env()?;
    let (globals, _) = registry_queue_init::<RegistryProbe>(&connection)?;
    Ok(globals.contents().with_list(|globals| {
        globals
            .iter()
            .filter(|global| global.interface == "zwlr_layer_shell_v1")
            .map(|global| global.version)
            .max()
    }))
}

struct RegistryProbe;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for RegistryProbe {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Open a raw layer window on the active Wayland backend.
///
/// Use options from [`panel_options`], [`wallpaper_options`], or
/// [`layer_surface_options`]. `OnDemand` is rejected before opening a window
/// if the compositor only advertises versions 1 through 3. This matters
/// because sending that keyboard mode to an older compositor can disconnect
/// the application. The capability check reuses the application's active
/// Wayland connection, so it also works with a connection inherited through
/// `WAYLAND_SOCKET` when `WAYLAND_DISPLAY` names no reachable socket. It does
/// not open a second connection.
///
/// The builder returns the raw GPUI root, including its background and alpha.
/// For a pointer-transparent wallpaper, call `window.set_input_region(Some(&[]))`
/// in the builder. Set `options.display_id` before opening to select an output.
///
/// ```no_run
/// use glide_ui::{ColorMode, application, initialize};
/// use glide_ui::desktop::wayland::{open_layer_window, wallpaper_options};
/// use glide_ui::prelude::*;
///
/// struct Wallpaper;
/// impl Render for Wallpaper {
///     fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
///         div().size_full().bg(rgb(0x162036))
///     }
/// }
///
/// application().run(|cx| {
///     initialize(cx, ColorMode::System);
///     open_layer_window(wallpaper_options("example-wallpaper"), cx, |window, cx| {
///         window.set_input_region(Some(&[]));
///         cx.new(|_| Wallpaper)
///     })
///     .expect("open a Wayland wallpaper");
/// });
/// ```
pub fn open_layer_window<V: Render>(
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V>,
) -> gpui_kit::Result<WindowHandle<V>> {
    anyhow::ensure!(is_wayland(cx), "layer windows require the Wayland backend");
    let WindowKind::LayerShell(layer) = &options.kind else {
        anyhow::bail!("expected Layer Shell window options");
    };
    let version = match crate::native::platform::active_layer_shell_version() {
        Some(version) => version,
        // The application may be using an upstream GPUI platform instead of
        // the embedded backend, which owns the only connection we can observe.
        None => layer_shell_version()?,
    }
    .ok_or(LayerShellNotSupportedError)?;
    validate_layer_protocol(layer, version)?;
    cx.open_window(options, build)
}

fn validate_layer_protocol(layer: &LayerShellOptions, version: u32) -> gpui_kit::Result<()> {
    anyhow::ensure!(
        !layer.namespace.contains('\0'),
        "layer namespace contains a null byte"
    );
    anyhow::ensure!(
        layer.keyboard_interactivity != KeyboardInteractivity::OnDemand || version >= 4,
        "on-demand keyboard interactivity needs Layer Shell version 4 or later (compositor advertises {version})"
    );
    Ok(())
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

    #[test]
    fn gates_on_demand_keyboard_input_at_protocol_version_four() {
        let layer =
            LayerShellOptions::default().keyboard_interactivity(KeyboardInteractivity::OnDemand);
        assert!(validate_layer_protocol(&layer, 3).is_err());
        assert!(validate_layer_protocol(&layer, 4).is_ok());
    }

    #[test]
    #[ignore = "requires a Wayland server; creates no surfaces"]
    fn reads_layer_shell_version_without_creating_a_surface() {
        if let Some(version) = layer_shell_version().unwrap() {
            assert!(version > 0);
            eprintln!("compositor advertises Layer Shell version {version}");
        }
    }
}
