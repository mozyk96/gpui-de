use super::{PreviewError, PreviewRenderer, ShaderSource, wgpu};
use crate::shaders::ShaderDiagnostic;
use std::{
    error::Error,
    fmt, fs, io,
    path::{Path, PathBuf},
};

/// A live editor preview with the last successfully compiled source and pipeline.
///
/// Failed edits leave the current preview drawable. Start another compile
/// with [`Self::update`] for unsaved editor text, or with [`Self::reload`]
/// after a filesystem notification.
///
/// With inferred layouts, rebuild bind groups against the replacement pipeline
/// after each accepted edit. Use [`Self::with_layout`] to keep existing bind
/// groups across edits that use the same resource interface.
#[derive(Debug)]
pub struct PreviewProgram {
    source: ShaderSource,
    entry: String,
    pipeline: wgpu::RenderPipeline,
    device: wgpu::Device,
    layout: Option<wgpu::PipelineLayout>,
}

impl PreviewProgram {
    /// Validate and compile the initial preview text.
    pub async fn new(
        renderer: &PreviewRenderer,
        text: &str,
        fragment_entry: impl Into<String>,
    ) -> Result<Self, PreviewProgramError> {
        Self::build(renderer, text, fragment_entry.into(), None).await
    }

    /// Compile a program whose bind group layouts stay fixed across edits.
    ///
    /// The layout must belong to `renderer`. Updates that are incompatible
    /// with the layout return an error and leave the previous pipeline intact.
    /// After GPU device loss, build a new program with a layout on the new device.
    pub async fn with_layout(
        renderer: &PreviewRenderer,
        text: &str,
        fragment_entry: impl Into<String>,
        layout: &wgpu::PipelineLayout,
    ) -> Result<Self, PreviewProgramError> {
        Self::build(renderer, text, fragment_entry.into(), Some(layout.clone())).await
    }

    async fn build(
        renderer: &PreviewRenderer,
        text: &str,
        entry: String,
        layout: Option<wgpu::PipelineLayout>,
    ) -> Result<Self, PreviewProgramError> {
        let source = ShaderSource::parse(text).map_err(PreviewProgramError::Source)?;
        let pipeline = renderer
            .compile_with_layout(&source, &entry, layout.as_ref(), Default::default())
            .await
            .map_err(PreviewProgramError::Pipeline)?;
        Ok(Self {
            source,
            entry,
            pipeline,
            device: renderer.device().clone(),
            layout,
        })
    }

    /// The source corresponding to the currently accepted pipeline.
    pub fn source(&self) -> &ShaderSource {
        &self.source
    }

    /// The last successfully compiled render pipeline.
    pub fn pipeline(&self) -> &wgpu::RenderPipeline {
        &self.pipeline
    }

    /// Validate and compile an edit, returning `false` if text, entry and device are unchanged.
    ///
    /// Parsing and device pipeline compilation are both required before the
    /// update replaces the previous source and pipeline.
    pub async fn update(
        &mut self,
        renderer: &PreviewRenderer,
        text: &str,
        fragment_entry: &str,
    ) -> Result<bool, PreviewProgramError> {
        if self.source.wgsl() == text
            && self.entry == fragment_entry
            && renderer.device() == &self.device
        {
            return Ok(false);
        }
        *self = Self::build(renderer, text, fragment_entry.into(), self.layout.clone()).await?;
        Ok(true)
    }

    /// Reload a UTF-8 file using the current fragment entry point.
    ///
    /// Call on an editor worker after a save or file notification.
    pub async fn reload(
        &mut self,
        renderer: &PreviewRenderer,
        path: impl AsRef<Path>,
    ) -> Result<bool, PreviewProgramError> {
        let path = path.as_ref();
        let text = fs::read_to_string(path).map_err(|error| PreviewProgramError::Read {
            path: path.to_owned(),
            error,
        })?;
        let entry = self.entry.clone();
        self.update(renderer, &text, &entry).await
    }
}

/// The stage at which a live preview edit failed.
#[derive(Debug)]
#[non_exhaustive]
pub enum PreviewProgramError {
    /// Failed to read the edited file.
    Read {
        /// The requested file.
        path: PathBuf,
        /// The filesystem or UTF-8 failure.
        error: io::Error,
    },
    /// WGSL was rejected during source validation.
    Source(ShaderDiagnostic),
    /// The renderer rejected the pipeline or entry point.
    Pipeline(PreviewError),
}

impl fmt::Display for PreviewProgramError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, error } => write!(f, "read {}: {error}", path.display()),
            Self::Source(error) => error.fmt(f),
            Self::Pipeline(error) => error.fmt(f),
        }
    }
}

impl Error for PreviewProgramError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(match self {
            Self::Read { error, .. } => error,
            Self::Source(error) => error,
            Self::Pipeline(error) => error,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::preview::PreviewBinding;
    use wgpu::util::DeviceExt;

    #[test]
    #[ignore = "requires a native GPU adapter; does not create a window"]
    fn keeps_output_after_a_valid_module_fails_pipeline_compilation() {
        pollster::block_on(async {
            const RED: &str =
                "@fragment fn main() -> @location(0) vec4<f32> { return vec4<f32>(1.,0.,0.,1.); }";
            const BLUE: &str =
                "@fragment fn main() -> @location(0) vec4<f32> { return vec4<f32>(0.,0.,1.,1.); }";
            let renderer = PreviewRenderer::new().await.unwrap();
            let mut target = renderer.create_target(1, 1).await.unwrap();
            let mut program = PreviewProgram::new(&renderer, RED, "main").await.unwrap();
            assert!(matches!(
                program.update(&renderer, BLUE, "missing").await,
                Err(PreviewProgramError::Pipeline(_))
            ));
            assert_eq!(program.source().wgsl(), RED);
            renderer
                .draw(program.pipeline(), &[], &target)
                .await
                .unwrap();
            assert_eq!(
                renderer.snapshot(&mut target).await.unwrap().as_bytes(0),
                Some([0, 0, 255, 255].as_slice())
            );
            assert!(program.update(&renderer, BLUE, "main").await.unwrap());
            renderer
                .draw(program.pipeline(), &[], &target)
                .await
                .unwrap();
            assert_eq!(
                renderer.snapshot(&mut target).await.unwrap().as_bytes(0),
                Some([255, 0, 0, 255].as_slice())
            );
        });
    }

    #[test]
    #[ignore = "requires a native GPU adapter; does not create a window"]
    fn accepts_edits_without_recreating_a_uniform_bind_group() {
        pollster::block_on(async {
            let renderer = PreviewRenderer::new().await.unwrap();
            let device = renderer.device();
            let group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[Some(&group_layout)],
                immediate_size: 0,
            });
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: &[1_f32, 0., 0., 1.].map(f32::to_le_bytes).as_flattened(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &group_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            let shader = |swizzle| {
                format!(
                    "@group(0) @binding(0) var<uniform> tint: vec4<f32>;
                     @fragment fn main() -> @location(0) vec4<f32> {{ return tint.{swizzle}; }}"
                )
            };
            let mut program =
                PreviewProgram::with_layout(&renderer, &shader("rgba"), "main", &layout)
                    .await
                    .unwrap();
            let mut target = renderer.create_target(1, 1).await.unwrap();
            for (swizzle, expected) in [("rgba", [0, 0, 255, 255]), ("bgra", [255, 0, 0, 255])] {
                assert_eq!(
                    program
                        .update(&renderer, &shader(swizzle), "main")
                        .await
                        .unwrap(),
                    swizzle == "bgra"
                );
                renderer
                    .draw(
                        program.pipeline(),
                        &[PreviewBinding::new(0, &group)],
                        &target,
                    )
                    .await
                    .unwrap();
                assert_eq!(
                    renderer.snapshot(&mut target).await.unwrap().as_bytes(0),
                    Some(expected.as_slice())
                );
            }
        });
    }
}
