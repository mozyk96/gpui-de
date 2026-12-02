use super::{PreviewBinding, PreviewError, PreviewRenderer, PreviewTarget, ShaderSource, wgpu};
use gpui_kit::{DevicePixels, Surface, SurfaceSource, Window, size, surface};
use std::{error::Error, fmt, sync::Arc};

impl PreviewRenderer {
    /// Share the WGPU device and queue of a Linux or FreeBSD GPUI window.
    ///
    /// Targets allocated by this renderer can be shown through
    /// [`WindowPreview`] without GPU readback or uploading an image.
    /// If GPUI recovers from device loss, recreate the renderer, pipelines,
    /// bindings and targets from the window's new device.
    pub fn from_window(window: &Window) -> Result<Self, WindowPreviewError> {
        let (device, queue) = window_device(window)?;
        Ok(Self::from_device((*device).clone(), (*queue).clone()))
    }

    /// Check that the window still has this renderer's GPU device.
    ///
    /// Use this before scheduling more GPU work after a device-loss event.
    pub fn check_window(&self, window: &Window) -> Result<(), WindowPreviewError> {
        check_device(window, &self.device)
    }
}

const PRESENT: &str = "
    @group(0) @binding(0) var source: texture_2d<f32>;

    @fragment fn main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
        let color = textureLoad(source, vec2<i32>(position.xy), 0);
        let srgb = select(
            1.055 * pow(color.rgb, vec3<f32>(1.0 / 2.4)) - 0.055,
            12.92 * color.rgb,
            color.rgb <= vec3<f32>(0.0031308)
        );
        return vec4<f32>(srgb * color.a, color.a);
    }
";

/// A reusable GPU presentation pass for a Linux or FreeBSD GPUI window.
///
/// The input is a preview target with straight alpha. The pass converts its
/// colors to the premultiplied sRGB values used by the GPUI texture compositor.
/// The source and presentation textures stay on the GPU. Recreate this pass
/// when replacing the source target, for example when the preview is resized.
#[derive(Debug)]
pub struct WindowPreview {
    target: PreviewTarget,
    pipeline: wgpu::RenderPipeline,
    binding: wgpu::BindGroup,
}

impl WindowPreview {
    /// Prepare the pass for a target allocated by `renderer`.
    ///
    /// Use a renderer from [`PreviewRenderer::from_window`] to display the
    /// output in that window. Call [`Self::update`] before displaying it.
    pub async fn new(
        renderer: &PreviewRenderer,
        source: &PreviewTarget,
    ) -> Result<Self, PreviewError> {
        // Built-in WGSL is verified by the presentation test.
        let shader = ShaderSource::parse(PRESENT).expect("valid preview presentation shader");
        let format = wgpu::TextureFormat::Bgra8Unorm;
        let pipeline = renderer
            .compile_for_format(&shader, "main", None, Default::default(), format)
            .await?;
        let binding = renderer
            .checked(|| {
                renderer
                    .device()
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("GPUI-DE preview presentation input"),
                        layout: &pipeline.get_bind_group_layout(0),
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(source.view()),
                        }],
                    })
            })
            .await?;
        let (width, height) = source.dimensions();
        let target = renderer
            .create_target_with_format(width, height, format)
            .await?;
        Ok(Self {
            target,
            pipeline,
            binding,
        })
    }

    /// Present the latest contents of the input texture.
    ///
    /// Call after drawing into the source target. Use the same renderer as
    /// in [`Self::new`]. GPUI can reuse the surface on later frames.
    pub async fn update(&self, renderer: &PreviewRenderer) -> Result<(), PreviewError> {
        renderer
            .draw(
                &self.pipeline,
                &[PreviewBinding::new(0, &self.binding)],
                &self.target,
            )
            .await
    }

    /// Display the most recently presented frame as a fluent GPUI surface.
    ///
    /// A window on another GPU device, including one that has recovered
    /// from device loss, cannot import the texture. Use
    /// [`PreviewRenderer::snapshot`] on your original target to produce a
    /// portable GPUI image.
    /// ```no_run
    /// use gpui_de::{gpui::{Styled, Surface, Window}, shaders::preview::{WindowPreview, WindowPreviewError}};
    ///
    /// fn shader_view(window: &Window, preview: &WindowPreview) -> Result<Surface, WindowPreviewError> {
    ///     Ok(preview.surface(window)?.size_full())
    /// }
    /// ```
    pub fn surface(&self, window: &Window) -> Result<Surface, WindowPreviewError> {
        check_device(window, &self.target.device)?;
        let (width, height) = self.target.dimensions();
        Ok(surface(SurfaceSource::Texture {
            texture: Arc::clone(&self.target.texture) as _,
            size: size(DevicePixels(width as i32), DevicePixels(height as i32)),
        }))
    }
}

fn window_device(
    window: &Window,
) -> Result<(Arc<wgpu::Device>, Arc<wgpu::Queue>), WindowPreviewError> {
    if window.gpu_device_lost() == Some(true) {
        return Err(WindowPreviewError::DeviceLost);
    }
    let context = window
        .gpu_context()
        .ok_or(WindowPreviewError::Unavailable)?;
    context
        .downcast::<(Arc<wgpu::Device>, Arc<wgpu::Queue>)>()
        .map(|context| *context)
        .map_err(|_| WindowPreviewError::Unavailable)
}

fn check_device(window: &Window, expected: &wgpu::Device) -> Result<(), WindowPreviewError> {
    let (device, _) = window_device(window)?;
    if device.as_ref() == expected {
        Ok(())
    } else {
        Err(WindowPreviewError::DifferentDevice)
    }
}

/// A GPUI window cannot import this shader preview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowPreviewError {
    /// The GPUI backend did not expose a compatible WGPU device.
    Unavailable,
    /// The window is recovering from GPU device loss.
    DeviceLost,
    /// The resource belongs to another device, including a device lost earlier.
    DifferentDevice,
}

impl fmt::Display for WindowPreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Unavailable => "the window does not expose a compatible WGPU device",
            Self::DeviceLost => "the window is recovering from GPU device loss",
            Self::DifferentDevice => "the preview and window use different GPU devices",
        })
    }
}

impl Error for WindowPreviewError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "requires a native GPU adapter; does not create a window"]
    fn presentation_encodes_midtones_and_premultiplies_alpha() {
        pollster::block_on(async {
            let renderer = PreviewRenderer::new().await.unwrap();
            let source = ShaderSource::parse(
                "@fragment fn main() -> @location(0) vec4<f32> {
                    return vec4<f32>(0.25, 0.0, 1.0, 0.5);
                }",
            )
            .unwrap();
            let pipeline = renderer.compile(&source, "main").await.unwrap();
            let target = renderer.create_target(2, 1).await.unwrap();
            let mut preview = WindowPreview::new(&renderer, &target).await.unwrap();
            renderer.draw(&pipeline, &[], &target).await.unwrap();
            preview.update(&renderer).await.unwrap();

            let pixels = renderer.snapshot(&mut preview.target).await.unwrap();
            for pixel in pixels.as_bytes(0).unwrap().as_chunks::<4>().0 {
                for (&actual, expected) in pixel.iter().zip([128, 0, 68, 128]) {
                    assert!(actual.abs_diff(expected) <= 1, "{pixel:?}");
                }
            }
        });
    }
}
