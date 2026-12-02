use super::liquid_glass::{LiquidGlassStyle, SHADER};
use crate::shaders::preview::{FULLSCREEN_VERTEX, wgpu};
use gpui_kit::{Bounds, DevicePixels, PaintSurface, Pixels, Result, SurfaceSource, Window, size};
use std::{
    error::Error,
    fmt,
    sync::{Arc, Mutex},
};
use wgpu::util::DeviceExt;

type BackdropEncoder = Box<
    dyn Fn(
            &wgpu::Device,
            &mut wgpu::CommandEncoder,
            &wgpu::TextureView,
            &wgpu::TextureView,
            &PaintSurface,
        ) + Send
        + Sync,
>;

pub(crate) struct SceneBackdropPass(pub(crate) BackdropEncoder);

/// A window cannot currently encode a GPUI-DE backdrop pass.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum SceneBackdropError {
    /// The window was created without GPUI-DE's WGPU backend.
    UnsupportedBackend,
    /// The window's GPU device has been lost; try again after recovery.
    DeviceLost,
}

impl fmt::Display for SceneBackdropError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnsupportedBackend => {
                "scene backdrop requires a window from gpui_de::application"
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
/// the supplied encoder so they run in scene order. The backdrop is reused by
/// the renderer; do not retain it for work submitted outside the callback.
/// Inside an isolated filter group the backdrop is local to that group.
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
            texture: Arc::new(SceneBackdropPass(Box::new(encode))),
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
/// use gpui_de::{
///     effects::{LiquidGlassStyle, SceneLiquidGlass},
///     gpui::{IntoElement, Styled, canvas, px},
/// };
///
/// fn lens(glass: SceneLiquidGlass) -> impl IntoElement {
///     canvas(
///         |_, _, _| {},
///         move |bounds, _, window, _| {
///             glass.paint(window, bounds, LiquidGlassStyle::default())
///                 .expect("window opened by gpui_de::application");
///         },
///     )
///     .w(px(180.))
///     .h(px(96.))
/// }
/// ```
#[derive(Clone, Default)]
pub struct SceneLiquidGlass(Arc<Mutex<Option<Pipeline>>>);

impl SceneLiquidGlass {
    /// Create a lens without allocating GPU resources.
    pub fn new() -> Self {
        Self::default()
    }

    /// Paint this lens into the current layer and respect GPUI's content mask.
    ///
    /// Returns an error for invalid optical parameters or when the window
    /// cannot encode a backdrop pass. The normal GPUI rendering order
    /// applies: later primitives are not refracted.
    pub fn paint(
        &self,
        window: &mut Window,
        bounds: Bounds<Pixels>,
        style: LiquidGlassStyle,
    ) -> Result<()> {
        style.validate()?;
        let shared = Arc::clone(&self.0);
        paint_scene_backdrop(
            window,
            bounds,
            move |device, encoder, backdrop, target, surface| {
                let texture = target.texture();
                let bounds = surface.bounds;
                let clip = bounds.intersect(&surface.content_mask.bounds);
                let left = clip.origin.x.0.floor().max(0.) as u32;
                let top = clip.origin.y.0.floor().max(0.) as u32;
                let right =
                    ((clip.origin.x.0 + clip.size.width.0).ceil() as u32).min(texture.width());
                let bottom =
                    ((clip.origin.y.0 + clip.size.height.0).ceil() as u32).min(texture.height());
                if left >= right || top >= bottom {
                    return;
                }

                let format = texture.format();
                let mut cached = shared.lock().expect("scene lens pipeline lock poisoned");
                if !cached
                    .as_ref()
                    .is_some_and(|item| &item.device == device && item.format == format)
                {
                    *cached = Some(Pipeline::new(device, format));
                }
                let state = cached.as_mut().expect("scene lens pipeline prepared");
                let parameters = style.parameters(
                    [
                        bounds.origin.x.0,
                        bounds.origin.y.0,
                        bounds.size.width.0,
                        bounds.size.height.0,
                    ],
                    [texture.width() as f32, texture.height() as f32],
                    !format.is_srgb(),
                );
                state.bind_backdrop(backdrop, parameters);
                let group = &state
                    .binding
                    .as_ref()
                    .expect("scene lens binding prepared")
                    .group;
                let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("GPUI-DE scene liquid glass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                render.set_pipeline(&state.pipeline);
                render.set_bind_group(0, group, &[]);
                render.set_scissor_rect(left, top, right - left, bottom - top);
                render.draw(0..3, 0..1);
            },
        )?;
        Ok(())
    }
}

struct Pipeline {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    binding: Option<LensBinding>,
}

struct LensBinding {
    backdrop: wgpu::TextureView,
    parameters: [[u8; 4]; 16],
    group: wgpu::BindGroup,
}

impl Pipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GPUI-DE fullscreen scene vertex"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_VERTEX.into()),
        });
        let lens = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GPUI-DE scene lens"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("GPUI-DE scene lens"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &vertex,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &lens,
                entry_point: Some("scene_liquid_glass"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            device: device.clone(),
            format,
            layout: pipeline.get_bind_group_layout(0),
            pipeline,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            binding: None,
        }
    }

    fn bind_backdrop(&mut self, backdrop: &wgpu::TextureView, parameters: [[u8; 4]; 16]) {
        if self.binding.as_ref().is_some_and(|binding| {
            &binding.backdrop == backdrop && binding.parameters == parameters
        }) {
            return;
        }
        let uniform = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("GPUI-DE scene lens parameters"),
                contents: parameters.as_flattened(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("GPUI-DE scene lens backdrop"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(backdrop),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        self.binding = Some(LensBinding {
            backdrop: backdrop.clone(),
            parameters,
            group,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Context, IntoElement, Render, TestApp, div, point, px};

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
