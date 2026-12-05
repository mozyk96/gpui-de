use super::liquid_glass::{
    BlurBinding, LensBlur, LensParameters, LensPipeline, LiquidGlassStyle, lens_uniform,
};
use crate::shaders::preview::wgpu;
use gpui_kit::{
    Bounds, DevicePixels, PaintSurface, Pixels, Result, ScaledPixels, SurfaceSource, Window, size,
};
use std::{
    error::Error,
    fmt,
    sync::{Arc, Mutex, OnceLock},
};

/// Extra device pixels copied around a backdrop pass that does not declare
/// its own sampling reach.
const DEFAULT_BACKDROP_PADDING: u32 = 64;

type BackdropEncoder = Box<
    dyn Fn(
            &wgpu::Device,
            &wgpu::Queue,
            u64,
            &mut wgpu::CommandEncoder,
            &wgpu::TextureView,
            &wgpu::TextureView,
            &PaintSurface,
            bool,
        ) + Send
        + Sync,
>;

pub(crate) struct SceneBackdropPass {
    pub(crate) encode: BackdropEncoder,
    /// Pixels copied around the clipped effect bounds for sampling.
    pub(crate) padding: u32,
    pub(crate) inherit_backdrop: bool,
}

/// The part of a backdrop snapshot copied for one scene pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct BackdropCopyRegion {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Compute the clipped copy rectangle for a backdrop pass.
///
/// The copy covers `bounds` plus `padding` device pixels on each side,
/// clamped to the render target. Returns `None` for an empty or invalid
/// region.
pub(crate) fn backdrop_copy_region(
    bounds: Bounds<ScaledPixels>,
    padding: u32,
    texture: [u32; 2],
) -> Option<BackdropCopyRegion> {
    let x = f64::from(bounds.origin.x.0);
    let y = f64::from(bounds.origin.y.0);
    let width = f64::from(bounds.size.width.0);
    let height = f64::from(bounds.size.height.0);
    if !(x.is_finite() && y.is_finite() && width.is_finite() && height.is_finite())
        || width <= 0.
        || height <= 0.
    {
        return None;
    }
    let padding = f64::from(padding);
    let target_width = f64::from(texture[0]);
    let target_height = f64::from(texture[1]);
    let left = (x.floor() - padding).clamp(0., target_width) as u32;
    let top = (y.floor() - padding).clamp(0., target_height) as u32;
    let right = ((x + width).ceil() + padding).clamp(0., target_width) as u32;
    let bottom = ((y + height).ceil() + padding).clamp(0., target_height) as u32;
    (left < right && top < bottom).then_some(BackdropCopyRegion {
        x: left,
        y: top,
        width: right - left,
        height: bottom - top,
    })
}

/// A window cannot currently encode a Glide backdrop pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SceneBackdropError {
    /// The window was created without Glide's WGPU backend.
    UnsupportedBackend,
    /// The window's GPU device has been lost; try again after recovery.
    DeviceLost,
}

impl fmt::Display for SceneBackdropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnsupportedBackend => {
                "scene backdrop requires a window from glide_ui::application"
            }
            Self::DeviceLost => "the window's GPU device was lost",
        })
    }
}

impl Error for SceneBackdropError {}

/// Encode a shader pass against the backdrop already painted in this layer.
///
/// Use a window from [`crate::application`] (or [`crate::run`]) on Linux and
/// FreeBSD. Call during GPUI's paint phase. An upstream, headless or otherwise
/// unsupported window returns an error without affecting the scene.
/// The two texture views are distinct, have the same native format and size,
/// and use the renderer's premultiplied-alpha convention. The effect must clip
/// its writes to `surface.bounds` and `surface.content_mask.bounds`. Load the
/// destination to preserve pixels outside the effect, and encode commands into
/// the supplied encoder so they run in scene order. The renderer copies only
/// the clipped effect bounds plus a small margin into the backdrop snapshot,
/// so sample the backdrop near `surface.bounds` rather than arbitrary pixels.
/// The backdrop is reused by the renderer; do not retain it for work submitted
/// outside the callback. Inside an isolated filter group the backdrop is local
/// to that group.
pub fn paint_scene_backdrop(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    encode: impl Fn(
        &wgpu::Device,
        &mut wgpu::CommandEncoder,
        &wgpu::TextureView,
        &wgpu::TextureView,
        &PaintSurface,
    ) + Send
    + Sync
    + 'static,
) -> std::result::Result<(), SceneBackdropError> {
    paint_scene_backdrop_with_queue(
        window,
        bounds,
        DEFAULT_BACKDROP_PADDING,
        false,
        move |device, _queue, _frame, encoder, backdrop, target, surface, _inherited| {
            encode(device, encoder, backdrop, target, surface);
        },
    )
}

pub(crate) fn paint_scene_backdrop_with_queue(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    padding: u32,
    inherit_backdrop: bool,
    encode: impl Fn(
        &wgpu::Device,
        &wgpu::Queue,
        u64,
        &mut wgpu::CommandEncoder,
        &wgpu::TextureView,
        &wgpu::TextureView,
        &PaintSurface,
        bool,
    ) + Send
    + Sync
    + 'static,
) -> std::result::Result<(), SceneBackdropError> {
    if window.gpu_device_lost() == Some(true) {
        return Err(SceneBackdropError::DeviceLost);
    }
    if !window
        .gpu_context_info()
        .is_some_and(|info| info.is::<crate::native::renderer::WgpuContextHandle>())
    {
        return Err(SceneBackdropError::UnsupportedBackend);
    }
    window.paint_surface(
        bounds,
        SurfaceSource::Texture {
            texture: Arc::new(SceneBackdropPass {
                encode: Box::new(encode),
                padding,
                inherit_backdrop,
            }),
            // The pass uses actual scene bounds instead of intrinsic sizing.
            size: size(DevicePixels(1), DevicePixels(1)),
        },
    );
    Ok(())
}

/// A reusable refractive lens drawn over earlier GPUI primitives.
///
/// Paint after the content being refracted and before the lens's foreground
/// labels and controls. Style lengths are in device pixels, like
/// [`LiquidGlassStyle`].
///
/// ```
/// use glide_ui::{
///     effects::{LiquidGlassStyle, SceneLiquidGlass},
///     gpui::{IntoElement, Styled, canvas, px},
/// };
///
/// fn lens(glass: SceneLiquidGlass) -> impl IntoElement {
///     canvas(
///         |_, _, _| {},
///         move |bounds, _, window, _| {
///             glass.paint(window, bounds, LiquidGlassStyle::default())
///                 .expect("window opened by glide_ui::application");
///         },
///     )
///     .w(px(180.))
///     .h(px(96.))
/// }
/// ```
#[derive(Clone, Copy, Debug, Default)]
pub struct SceneLiquidGlass;

impl SceneLiquidGlass {
    /// Create a lens handle. Pipelines are cached per device and render target
    /// format, so constructing a handle every frame is cheap.
    pub fn new() -> Self {
        Self
    }

    /// Paint this lens into the current layer and respect GPUI's content mask.
    ///
    /// Returns an error for invalid optical parameters or when the window
    /// cannot encode a backdrop pass. The normal GPUI rendering order
    /// applies: later primitives are not refracted. Opacity groups sample their
    /// parent backdrop, while content-filter groups start a new backdrop.
    pub fn paint(
        &self,
        window: &mut Window,
        bounds: Bounds<Pixels>,
        style: LiquidGlassStyle,
    ) -> Result<()> {
        style.validate()?;
        paint_scene_backdrop_with_queue(
            window,
            bounds,
            style.backdrop_padding(),
            true,
            move |device, queue, frame, encoder, backdrop, target, surface, inherited| {
                let texture = target.texture();
                let extent = [texture.width(), texture.height()];
                let bounds = surface.bounds;
                let clip = bounds.intersect(&surface.content_mask.bounds);
                let Some(rect) = backdrop_copy_region(clip, 0, extent) else {
                    return;
                };

                let format = texture.format();
                let mut parameters = style.parameters(
                    [
                        bounds.origin.x.0,
                        bounds.origin.y.0,
                        bounds.size.width.0,
                        bounds.size.height.0,
                    ],
                    [texture.width() as f32, texture.height() as f32],
                    !format.is_srgb(),
                    true,
                );
                let crop = (style.blur > 0.).then(|| {
                    let horizontal = backdrop_copy_region(clip, style.backdrop_padding(), extent)
                        .expect("nonempty lens clip");
                    let vertical = backdrop_copy_region(clip, style.optics_padding(), extent)
                        .expect("nonempty lens clip");
                    parameters[28..].copy_from_slice(
                        &[
                            horizontal.x,
                            horizontal.y,
                            horizontal.width,
                            horizontal.height,
                        ]
                        .map(|value| (value as f32).to_le_bytes()),
                    );
                    [
                        [0, 0, horizontal.width, horizontal.height],
                        [
                            vertical.x - horizontal.x,
                            vertical.y - horizontal.y,
                            vertical.width,
                            vertical.height,
                        ],
                    ]
                });
                with_pipeline(device, format, inherited, |state| {
                    let frosted = if let Some([horizontal, _]) = crop {
                        state
                            .blur
                            .prepare(device, format, [horizontal[2], horizontal[3]])
                    } else {
                        backdrop.clone()
                    };
                    let slot = state.bind_backdrop(queue, frame, backdrop, &frosted, parameters);
                    let binding = &mut state.bindings[slot];
                    if let Some(blur_rects) = crop {
                        state.blur.draw(
                            device,
                            encoder,
                            backdrop,
                            &binding.uniform,
                            &mut binding.blur,
                            blur_rects,
                        );
                    }
                    state.pipeline.draw(
                        encoder,
                        target,
                        &binding.group,
                        [rect.x, rect.y, rect.width, rect.height],
                        wgpu::LoadOp::Load,
                    );
                });
            },
        )?;
        Ok(())
    }
}

/// Pipelines are shared by every lens in the process. Keying by device and
/// format keeps several windows and preview renderers independent while
/// avoiding a fresh pipeline for each rebuilt element.
fn with_pipeline<T>(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    inherited: bool,
    f: impl FnOnce(&mut Pipeline) -> T,
) -> T {
    static PIPELINES: OnceLock<Mutex<Vec<Pipeline>>> = OnceLock::new();
    let mut pipelines = PIPELINES
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
        .expect("scene lens pipeline lock poisoned");
    let pipeline = match pipelines.iter().position(|item| {
        &item.device == device && item.format == format && item.inherited == inherited
    }) {
        Some(index) => pipelines.remove(index),
        None => {
            // A lost device leaves its pipeline behind. Reclaim old entries
            // instead of growing without bound across recoveries.
            if pipelines.len() == 8 {
                pipelines.remove(0);
            }
            Pipeline::new(device, format, inherited)
        }
    };
    pipelines.push(pipeline);
    f(pipelines.last_mut().expect("pipeline inserted"))
}

struct Pipeline {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    inherited: bool,
    pipeline: LensPipeline,
    blur: LensBlur,
    /// One reusable slot per lens drawn in a frame.
    bindings: Vec<LensBinding>,
    frame: u64,
    cursor: usize,
}

struct LensBinding {
    backdrop: wgpu::TextureView,
    frosted: wgpu::TextureView,
    parameters: LensParameters,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
    blur: Option<BlurBinding>,
}

impl Pipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat, inherited: bool) -> Self {
        let (entry, blend) = if inherited {
            (
                "grouped_liquid_glass",
                Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
            )
        } else {
            ("scene_liquid_glass", None)
        };
        Self {
            device: device.clone(),
            format,
            inherited,
            pipeline: LensPipeline::new(device, format, entry, blend),
            blur: LensBlur::new(device, format),
            bindings: Vec::new(),
            frame: u64::MAX,
            cursor: 0,
        }
    }

    fn bind_backdrop(
        &mut self,
        queue: &wgpu::Queue,
        frame: u64,
        backdrop: &wgpu::TextureView,
        frosted: &wgpu::TextureView,
        parameters: LensParameters,
    ) -> usize {
        if self.frame != frame {
            self.frame = frame;
            self.cursor = 0;
        }
        if self.cursor < self.bindings.len() {
            let index = self.cursor;
            self.cursor += 1;
            let binding = &mut self.bindings[index];
            let recreate = &binding.backdrop != backdrop || &binding.frosted != frosted;
            if recreate {
                binding.group =
                    self.pipeline
                        .bind(&self.device, backdrop, &binding.uniform, Some(frosted));
                binding.backdrop = backdrop.clone();
                binding.frosted = frosted.clone();
            }
            if binding.parameters != parameters {
                binding.parameters = parameters;
                queue.write_buffer(&binding.uniform, 0, parameters.as_flattened());
            }
            return index;
        }

        let uniform = lens_uniform(&self.device);
        queue.write_buffer(&uniform, 0, parameters.as_flattened());
        let group = self
            .pipeline
            .bind(&self.device, backdrop, &uniform, Some(frosted));
        self.bindings.push(LensBinding {
            backdrop: backdrop.clone(),
            frosted: frosted.clone(),
            parameters,
            uniform,
            group,
            blur: None,
        });
        self.cursor = self.bindings.len();
        self.bindings.len() - 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{
        Context, IntoElement, Render, ScaledPixels, TestApp, div, point, px, size as px_size,
    };

    #[test]
    fn copies_only_the_clipped_bounds_and_padding() {
        let bounds = Bounds::new(
            point(ScaledPixels(10.), ScaledPixels(20.)),
            px_size(ScaledPixels(30.), ScaledPixels(40.)),
        );
        assert_eq!(
            backdrop_copy_region(bounds, 4, [100, 200]),
            Some(BackdropCopyRegion {
                x: 6,
                y: 16,
                width: 38,
                height: 48,
            })
        );
        assert_eq!(
            backdrop_copy_region(bounds, 512, [100, 200]),
            Some(BackdropCopyRegion {
                x: 0,
                y: 0,
                width: 100,
                height: 200,
            })
        );
        assert_eq!(
            backdrop_copy_region(
                Bounds::new(
                    point(ScaledPixels(-512.), ScaledPixels(-512.)),
                    px_size(ScaledPixels(1.), ScaledPixels(1.)),
                ),
                4,
                [100, 200],
            ),
            None
        );
    }

    #[test]
    #[ignore = "requires a native GPU adapter; run explicitly without a window"]
    fn reuses_the_bind_group_when_only_lens_parameters_change() {
        pollster::block_on(async {
            let renderer = crate::shaders::preview::PreviewRenderer::new()
                .await
                .unwrap();
            let first = renderer.create_target(8, 8).await.unwrap();
            let second = renderer.create_target(8, 8).await.unwrap();
            let mut pipeline = Pipeline::new(
                renderer.device(),
                crate::shaders::preview::PREVIEW_FORMAT,
                false,
            );
            let parameters =
                LiquidGlassStyle::default().parameters([0., 0., 8., 8.], [8., 8.], false, true);
            let slot =
                pipeline.bind_backdrop(renderer.queue(), 0, first.view(), first.view(), parameters);
            let group = pipeline.bindings[slot].group.clone();
            let changed = LiquidGlassStyle {
                radius: 4.,
                ..LiquidGlassStyle::default()
            }
            .parameters([0., 0., 8., 8.], [8., 8.], false, true);
            // A later frame with the same backdrop and a changed parameter set
            // must reuse the slot and its bind group.
            let slot =
                pipeline.bind_backdrop(renderer.queue(), 1, first.view(), first.view(), changed);
            assert_eq!(pipeline.bindings[slot].group, group);
            // A different backdrop must recreate the bind group.
            let slot =
                pipeline.bind_backdrop(renderer.queue(), 2, second.view(), second.view(), changed);
            assert_ne!(pipeline.bindings[slot].group, group);
        });
    }

    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn reuses_recent_lens_pipelines_across_format_and_group_combinations() {
        let renderer = pollster::block_on(crate::shaders::preview::PreviewRenderer::new()).unwrap();
        let device = renderer.device();
        let formats = [
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureFormat::Bgra8Unorm,
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::Bgra8UnormSrgb,
            wgpu::TextureFormat::Rgba16Float,
        ];
        with_pipeline(device, formats[0], false, |pipeline| pipeline.frame = 42);
        for format in formats {
            with_pipeline(device, format, true, |_| {});
            if format != formats[0] {
                with_pipeline(device, format, false, |_| {});
            }
            assert_eq!(
                with_pipeline(device, formats[0], false, |pipeline| pipeline.frame),
                42
            );
        }
    }

    #[test]
    fn rejects_a_window_without_the_scene_renderer() {
        struct View;

        impl Render for View {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
            }
        }

        let mut app = TestApp::new();
        let mut window = app.open_window(|_, _| View);
        window.update(|_, window, _| {
            let bounds = Bounds::new(point(px(0.), px(0.)), size(px(20.), px(20.)));
            let err = paint_scene_backdrop(window, bounds, |_, _, _, _, _| {
                panic!("the unsupported renderer must not receive a backdrop pass");
            });
            assert_eq!(err, Err(SceneBackdropError::UnsupportedBackend));
        });
    }
}
