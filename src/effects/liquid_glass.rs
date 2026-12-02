use crate::shaders::{
    ShaderSource,
    preview::{PreviewBinding, PreviewRenderer, PreviewTarget, wgpu},
};
use anyhow::ensure;
use gpui_kit::{Bounds, DevicePixels, Result};

pub(super) const SHADER: &str = include_str!("liquid_glass.wgsl");
pub(super) const UNIFORM_SIZE: u64 = 64;

pub(super) fn lens_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("GPUI-DE liquid glass sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// Optical settings for [`LiquidGlass`].
#[derive(Clone, Copy, Debug)]
pub struct LiquidGlassStyle {
    /// Corner radius in device pixels.
    pub radius: f32,
    /// Approximate blur radius in device pixels, or zero to skip blur.
    pub blur: f32,
    /// Refraction displacement at the rim in device pixels. Negative values
    /// reverse the direction of the displacement.
    pub refraction: f32,
    /// Strength of the directional rim highlight, from `0` to `1`.
    pub highlight: f32,
    /// Linear RGBA tint. Alpha controls how much tint is mixed into the glass.
    pub tint: [f32; 4],
}

impl Default for LiquidGlassStyle {
    fn default() -> Self {
        Self {
            radius: 16.,
            blur: 4.,
            refraction: 8.,
            highlight: 0.25,
            tint: [0.82, 0.88, 1., 0.07],
        }
    }
}

impl LiquidGlassStyle {
    pub(super) fn validate(self) -> Result<()> {
        ensure!(
            self.radius.is_finite()
                && self.radius >= 0.
                && self.blur.is_finite()
                && self.blur >= 0.
                && self.refraction.is_finite()
                && (0. ..=1.).contains(&self.highlight)
                && self.tint.iter().all(|channel| (0. ..=1.).contains(channel)),
            "invalid liquid glass style"
        );
        Ok(())
    }

    pub(super) fn parameters(
        self,
        bounds: [f32; 4],
        target: [f32; 2],
        encode_tint: bool,
    ) -> [[u8; 4]; 16] {
        let [x, y, width, height] = bounds;
        let [target_width, target_height] = target;
        [
            x,
            y,
            width,
            height,
            self.radius,
            self.blur,
            self.refraction,
            self.highlight,
            self.tint[0],
            self.tint[1],
            self.tint[2],
            self.tint[3],
            target_width,
            target_height,
            if encode_tint { 1. } else { 0. },
            0.,
        ]
        .map(f32::to_le_bytes)
    }
}

/// A rounded glass lens with refraction, backdrop blur, tint, and a lit rim.
///
/// The lens composites a caller-supplied offscreen input into a separate
/// output target. Its background is the input image, so it works in previews
/// and texture pipelines without sampling the desktop or the GPUI scene.
/// Use [`crate::Glass`] for fluent in-window backdrop blur.
///
/// ```no_run
/// use gpui_de::effects::{LiquidGlass, LiquidGlassStyle};
/// use gpui_de::gpui::{Bounds, DevicePixels, Result, point, size};
/// use gpui_de::shaders::preview::{PreviewRenderer, PreviewTarget};
///
/// async fn draw_glass(
///     renderer: &PreviewRenderer,
///     backdrop: &PreviewTarget,
///     output: &PreviewTarget,
/// ) -> Result<()> {
///     let mut glass = LiquidGlass::new(renderer).await?;
///     let bounds = Bounds::new(
///         point(DevicePixels(16), DevicePixels(16)),
///         size(DevicePixels(160), DevicePixels(64)),
///     );
///     glass.draw(renderer, backdrop, output, bounds, LiquidGlassStyle::default()).await
/// }
/// ```
#[derive(Debug)]
pub struct LiquidGlass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    backdrop_binding: Option<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl LiquidGlass {
    /// Compile the lens pipeline and allocate its reusable GPU parameters.
    pub async fn new(renderer: &PreviewRenderer) -> Result<Self> {
        let source = ShaderSource::parse(SHADER)?;
        let pipeline = renderer.compile(&source, "liquid_glass").await?;
        let device = renderer.device();
        Ok(renderer
            .checked(|| {
                let layout = pipeline.get_bind_group_layout(0);
                let sampler = lens_sampler(device);
                let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("GPUI-DE liquid glass parameters"),
                    size: UNIFORM_SIZE,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                Self {
                    pipeline,
                    layout,
                    sampler,
                    uniform,
                    backdrop_binding: None,
                }
            })
            .await?)
    }

    /// Draw the supplied backdrop and lens to the output.
    ///
    /// Bounds are in device pixels relative to the output's top-left corner.
    /// Input and output must be different targets of the same dimensions,
    /// created by the renderer used in [`Self::new`]. Outside the lens the
    /// pass preserves the backdrop. Resources can be reused when the lens is
    /// resized, recolored, or animated. This retains the last input texture
    /// for use in subsequent draws until the input changes or the lens is dropped.
    pub async fn draw(
        &mut self,
        renderer: &PreviewRenderer,
        backdrop: &PreviewTarget,
        output: &PreviewTarget,
        bounds: Bounds<DevicePixels>,
        style: LiquidGlassStyle,
    ) -> Result<()> {
        ensure!(
            !std::ptr::eq(backdrop, output) && backdrop.dimensions() == output.dimensions(),
            "liquid glass needs separate input and output targets of the same size"
        );
        ensure!(
            bounds.size.width.0 > 0 && bounds.size.height.0 > 0,
            "liquid glass bounds must have a positive width and height"
        );
        style.validate()?;
        let (width, height) = output.dimensions();
        let parameters = style.parameters(
            [
                bounds.origin.x.0 as f32,
                bounds.origin.y.0 as f32,
                bounds.size.width.0 as f32,
                bounds.size.height.0 as f32,
            ],
            [width as f32, height as f32],
            false,
        );

        let view = backdrop.view();
        if !self
            .backdrop_binding
            .as_ref()
            .is_some_and(|(bound_view, _)| bound_view == view)
        {
            let group = renderer
                .checked(|| {
                    renderer
                        .device()
                        .create_bind_group(&wgpu::BindGroupDescriptor {
                            label: Some("GPUI-DE liquid glass resources"),
                            layout: &self.layout,
                            entries: &[
                                wgpu::BindGroupEntry {
                                    binding: 0,
                                    resource: wgpu::BindingResource::TextureView(view),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 1,
                                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                                },
                                wgpu::BindGroupEntry {
                                    binding: 2,
                                    resource: self.uniform.as_entire_binding(),
                                },
                            ],
                        })
                })
                .await?;
            self.backdrop_binding = Some((view.clone(), group));
        }
        let (_, group) = self.backdrop_binding.as_ref().expect("backdrop bound");
        renderer
            .checked(|| {
                renderer
                    .queue()
                    .write_buffer(&self.uniform, 0, parameters.as_flattened());
            })
            .await?;
        renderer
            .draw(&self.pipeline, &[PreviewBinding::new(0, group)], output)
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{point, size};

    #[test]
    fn bundled_lens_has_the_expected_wgsl_interface() {
        let source = ShaderSource::parse(SHADER).unwrap();
        assert_eq!(source.entry_points()[0].name.as_ref(), "liquid_glass");
        assert_eq!(source.bindings().len(), 3);
    }

    #[test]
    #[ignore = "requires a native GPU adapter; run explicitly without a window"]
    fn lens_refracts_the_backdrop_and_preserves_pixels_outside() {
        pollster::block_on(async {
            let renderer = PreviewRenderer::new().await.unwrap();
            let scene = ShaderSource::parse(
                "@fragment fn scene(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
                    if pos.x < 8.0 { return vec4<f32>(1.0, 0.0, 0.0, 1.0); }
                    return vec4<f32>(0.0, 1.0, 0.0, 1.0);
                }",
            )
            .unwrap();
            let pipeline = renderer.compile(&scene, "scene").await.unwrap();
            let backdrop = renderer.create_target(16, 8).await.unwrap();
            renderer.draw(&pipeline, &[], &backdrop).await.unwrap();
            let mut output = renderer.create_target(16, 8).await.unwrap();
            let mut glass = LiquidGlass::new(&renderer).await.unwrap();
            let bounds = Bounds::new(
                point(DevicePixels(4), DevicePixels(2)),
                size(DevicePixels(8), DevicePixels(4)),
            );
            let style = LiquidGlassStyle {
                radius: 0.,
                blur: 0.,
                refraction: 7.,
                highlight: 0.,
                tint: [0.; 4],
            };
            glass
                .draw(&renderer, &backdrop, &output, bounds, style)
                .await
                .unwrap();
            let first_group = glass.backdrop_binding.as_ref().unwrap().1.clone();
            glass
                .draw(&renderer, &backdrop, &output, bounds, style)
                .await
                .unwrap();
            assert_eq!(glass.backdrop_binding.as_ref().unwrap().1, first_group);
            let image = renderer.snapshot(&mut output).await.unwrap();
            let row = &image.as_bytes(0).unwrap()[3 * 16 * 4..4 * 16 * 4];
            assert_eq!(&row[3 * 4..4 * 4], &[0, 0, 255, 255]);
            assert_eq!(&row[4 * 4..5 * 4], &[0, 255, 0, 255]);

            let replacement = renderer.create_target(16, 8).await.unwrap();
            glass
                .draw(&renderer, &replacement, &output, bounds, style)
                .await
                .unwrap();
            assert_ne!(glass.backdrop_binding.as_ref().unwrap().1, first_group);
        });
    }
}
