use crate::shaders::{
    ShaderSource,
    preview::{PreviewBinding, PreviewRenderer, PreviewTarget, wgpu},
};
use anyhow::ensure;
use gpui_kit::{Bounds, DevicePixels, Result};

pub(super) const SHADER: &str = include_str!("liquid_glass.wgsl");
/// Seven `vec4<f32>` fields, in the order declared by `Lens` in the shader.
pub(super) const UNIFORM_SIZE: u64 = 7 * 16;
pub(super) type LensParameters = [[u8; 4]; 28];

pub(super) fn lens_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("Glide liquid glass sampler"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// Optical settings for [`LiquidGlass`] and [`super::SceneLiquidGlass`].
///
/// The defaults describe a thin, frosted pane of glass. Lengths are in device
/// pixels. Every field is intentionally public so a material can be tuned at
/// runtime, animated per frame, or shared between widgets.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidGlassStyle {
    /// Corner radius in device pixels.
    pub radius: f32,
    /// Approximate backdrop blur radius in device pixels, or zero to skip blur.
    pub blur: f32,
    /// Refraction displacement at the rim in device pixels. Negative values
    /// reverse the direction of the displacement.
    pub refraction: f32,
    /// Strength of the directional rim highlight, from `0` to `1`.
    pub highlight: f32,
    /// Linear RGBA tint. Alpha controls how much tint is mixed into the glass.
    pub tint: [f32; 4],
    /// Apparent thickness of the pane, from `0` to `2`. Thicker glass bends
    /// more of the backdrop and darkens its side wall.
    pub thickness: f32,
    /// Width of the curved rim in device pixels. Controls how much of the
    /// surface reads as an edge rather than a flat pane.
    pub edge_width: f32,
    /// Split between the red and blue channels at the rim, from `0` to `1`.
    /// Small values read as polished glass; larger values as a prism.
    pub dispersion: f32,
    /// Backdrop saturation multiplier. `1.0` preserves the colors behind the
    /// glass and values below `1.0` frost them toward luminance.
    pub saturation: f32,
    /// Intensity of the tight specular glint, typically `0.0` to `1.5`.
    pub specular: f32,
    /// Strength of the shaded side of the rim, from `0` to `1`.
    pub inner_shadow: f32,
    /// Grain mixed into the tint, from `0` to `1`.
    pub frost: f32,
    /// Backdrop contrast multiplier. `1.0` preserves the backdrop.
    pub contrast: f32,
    /// Additive backdrop brightness, where `0.0` preserves the backdrop.
    pub brightness: f32,
    /// How strongly the tint adapts to the backdrop luminance, from `0` to
    /// `1`. `0` keeps the authored tint at every position.
    pub adaptive: f32,
    /// Direction the key light arrives from, in scene space. The default comes
    /// from the upper left. Animate this to make the highlight move.
    pub light: [f32; 2],
}

impl Default for LiquidGlassStyle {
    fn default() -> Self {
        Self {
            radius: 16.,
            blur: 4.,
            refraction: 8.,
            highlight: 0.25,
            tint: [0.82, 0.88, 1., 0.07],
            thickness: 1.,
            edge_width: 18.,
            dispersion: 0.25,
            saturation: 1.05,
            specular: 0.6,
            inner_shadow: 0.35,
            frost: 0.,
            contrast: 1.,
            brightness: 0.,
            adaptive: 0.,
            light: [-0.6, -0.8],
        }
    }
}

impl LiquidGlassStyle {
    /// A barely frosted, very transparent pane.
    pub fn clear() -> Self {
        Self {
            blur: 1.,
            refraction: 4.,
            tint: [1., 1., 1., 0.03],
            thickness: 0.5,
            edge_width: 10.,
            dispersion: 0.1,
            specular: 0.5,
            inner_shadow: 0.2,
            ..Self::default()
        }
    }

    /// A soft, heavily frosted panel for menus and settings surfaces.
    pub fn frosted() -> Self {
        Self {
            blur: 14.,
            refraction: 10.,
            tint: [0.92, 0.95, 1., 0.16],
            thickness: 1.3,
            edge_width: 26.,
            dispersion: 0.2,
            saturation: 0.85,
            specular: 0.45,
            inner_shadow: 0.4,
            frost: 0.35,
            contrast: 0.95,
            brightness: 0.01,
            adaptive: 0.5,
            ..Self::default()
        }
    }

    /// A thick, strongly refractive lens for hero surfaces.
    pub fn thick() -> Self {
        Self {
            blur: 6.,
            refraction: 18.,
            tint: [0.78, 0.86, 1., 0.1],
            thickness: 1.9,
            edge_width: 34.,
            dispersion: 0.55,
            saturation: 1.15,
            highlight: 0.45,
            specular: 0.9,
            inner_shadow: 0.55,
            adaptive: 0.25,
            ..Self::default()
        }
    }

    /// A dark, smoky pane for overlays on bright content.
    pub fn smoked() -> Self {
        Self {
            blur: 18.,
            refraction: 6.,
            tint: [0.05, 0.06, 0.08, 0.42],
            thickness: 1.1,
            edge_width: 20.,
            dispersion: 0.15,
            saturation: 0.7,
            specular: 0.35,
            inner_shadow: 0.5,
            contrast: 1.05,
            adaptive: 0.35,
            ..Self::default()
        }
    }

    /// A thin pane that makes text and controls easy to read.
    pub fn readable() -> Self {
        Self {
            blur: 20.,
            refraction: 4.,
            tint: [1., 1., 1., 0.55],
            thickness: 0.8,
            edge_width: 14.,
            dispersion: 0.08,
            saturation: 0.9,
            specular: 0.25,
            inner_shadow: 0.25,
            frost: 0.1,
            contrast: 0.95,
            adaptive: 0.6,
            ..Self::default()
        }
    }

    /// Set the corner radius in device pixels.
    pub fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Set the backdrop blur radius in device pixels.
    pub fn blur(mut self, blur: f32) -> Self {
        self.blur = blur;
        self
    }

    /// Set the rim refraction in device pixels.
    pub fn refraction(mut self, refraction: f32) -> Self {
        self.refraction = refraction;
        self
    }

    /// Set the tint and its opacity.
    pub fn tint(mut self, tint: [f32; 4]) -> Self {
        self.tint = tint;
        self
    }

    /// Set the apparent pane thickness.
    pub fn thickness(mut self, thickness: f32) -> Self {
        self.thickness = thickness;
        self
    }

    /// Set the curved rim width in device pixels.
    pub fn edge_width(mut self, edge_width: f32) -> Self {
        self.edge_width = edge_width;
        self
    }

    /// Set the strength of rim dispersion.
    pub fn dispersion(mut self, dispersion: f32) -> Self {
        self.dispersion = dispersion;
        self
    }

    /// Set the backdrop saturation multiplier.
    pub fn saturation(mut self, saturation: f32) -> Self {
        self.saturation = saturation;
        self
    }

    /// Set the specular glint intensity.
    pub fn specular(mut self, specular: f32) -> Self {
        self.specular = specular;
        self
    }

    /// Set how strongly the tint adapts to the backdrop.
    pub fn adaptive(mut self, adaptive: f32) -> Self {
        self.adaptive = adaptive;
        self
    }

    /// Set the light direction. It is normalized by the shader.
    pub fn light(mut self, light: [f32; 2]) -> Self {
        self.light = light;
        self
    }

    /// Convert logical-pixel lengths to device pixels.
    ///
    /// Apply this with [`gpui::Window::scale_factor`] so a lens keeps the same
    /// visual size on HiDPI displays.
    pub fn scaled(mut self, factor: f32) -> Self {
        self.radius *= factor;
        self.blur *= factor;
        self.refraction *= factor;
        self.edge_width *= factor;
        self
    }

    pub(super) fn validate(self) -> Result<()> {
        ensure!(
            self.radius.is_finite()
                && self.radius >= 0.
                && self.blur.is_finite()
                && self.blur >= 0.
                && self.refraction.is_finite()
                && (0. ..=1.).contains(&self.highlight)
                && self.tint.iter().all(|channel| (0. ..=1.).contains(channel))
                && (0. ..=2.).contains(&self.thickness)
                && self.edge_width.is_finite()
                && self.edge_width > 0.
                && (0. ..=1.).contains(&self.dispersion)
                && self.saturation.is_finite()
                && self.saturation >= 0.
                && self.specular.is_finite()
                && self.specular >= 0.
                && (0. ..=1.).contains(&self.inner_shadow)
                && (0. ..=1.).contains(&self.frost)
                && self.contrast.is_finite()
                && self.contrast >= 0.
                && self.brightness.is_finite()
                && (0. ..=1.).contains(&self.adaptive)
                && self.light.iter().all(|channel| channel.is_finite()),
            "invalid liquid glass style"
        );
        Ok(())
    }

    /// How far outside its bounds the lens samples the backdrop.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub(super) fn backdrop_padding(self) -> u32 {
        let reach = 2. * f64::from(self.blur)
            + f64::from(self.refraction.abs()) * (0.55 + 0.45 * f64::from(self.thickness))
            + 7. * f64::from(self.dispersion);
        (reach.ceil() as u32).saturating_add(1)
    }

    pub(super) fn parameters(
        self,
        bounds: [f32; 4],
        target: [f32; 2],
        encode_tint: bool,
    ) -> LensParameters {
        let [x, y, width, height] = bounds;
        let [target_width, target_height] = target;
        [
            // bounds
            x,
            y,
            width,
            height,
            // optics
            self.radius,
            self.blur,
            self.refraction,
            self.highlight,
            // tint
            self.tint[0],
            self.tint[1],
            self.tint[2],
            self.tint[3],
            // target
            target_width,
            target_height,
            if encode_tint { 1. } else { 0. },
            0.,
            // material
            self.thickness,
            self.edge_width,
            self.dispersion,
            self.saturation,
            // light
            self.light[0],
            self.light[1],
            self.specular,
            self.inner_shadow,
            // extras
            self.frost,
            self.contrast,
            self.brightness,
            self.adaptive,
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
/// use glide_ui::effects::{LiquidGlass, LiquidGlassStyle};
/// use glide_ui::gpui::{Bounds, DevicePixels, Result, point, size};
/// use glide_ui::shaders::preview::{PreviewRenderer, PreviewTarget};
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
                    label: Some("Glide liquid glass parameters"),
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
                            label: Some("Glide liquid glass resources"),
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
    fn presets_are_valid_and_distinct() {
        let styles = [
            LiquidGlassStyle::clear(),
            LiquidGlassStyle::frosted(),
            LiquidGlassStyle::thick(),
            LiquidGlassStyle::smoked(),
            LiquidGlassStyle::readable(),
        ];
        for style in styles {
            style.validate().unwrap();
        }
        assert_ne!(
            LiquidGlassStyle::clear().parameters([0.; 4], [1.; 2], false),
            LiquidGlassStyle::thick().parameters([0.; 4], [1.; 2], false)
        );
    }

    #[test]
    fn parameters_cover_every_uniform_field() {
        let style = LiquidGlassStyle::default();
        let parameters = style.parameters([1., 2., 3., 4.], [5., 6.], true);
        assert_eq!(parameters.as_flattened().len() as u64, UNIFORM_SIZE);
        let value = |index: usize| f32::from_le_bytes(parameters[index]);
        assert_eq!(&[value(0), value(1), value(2), value(3)], &[1., 2., 3., 4.]);
        assert_eq!(value(14), 1.);
        assert_eq!(value(16), style.thickness);
        assert_eq!(value(27), style.adaptive);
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
                refraction: 12.,
                highlight: 0.,
                tint: [0.; 4],
                thickness: 0.,
                edge_width: 4.,
                dispersion: 0.,
                specular: 0.,
                inner_shadow: 0.,
                ..LiquidGlassStyle::default()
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
