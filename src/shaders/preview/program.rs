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
/// This uses inferred bind group layouts. When a change is accepted, build
/// bind groups against the replacement pipeline before drawing. Editors
/// with shared explicit layouts can use [`PreviewRenderer::compile_with_layout`].
#[derive(Debug)]
pub struct PreviewProgram {
    source: ShaderSource,
    entry: String,
    pipeline: wgpu::RenderPipeline,
}

impl PreviewProgram {
    /// Validate and compile the initial preview text.
    pub async fn new(
        renderer: &PreviewRenderer,
        text: &str,
        fragment_entry: impl Into<String>,
    ) -> Result<Self, PreviewProgramError> {
        let entry = fragment_entry.into();
        let source = ShaderSource::parse(text).map_err(PreviewProgramError::Source)?;
        let pipeline = renderer
            .compile(&source, &entry)
            .await
            .map_err(PreviewProgramError::Pipeline)?;
        Ok(Self {
            source,
            entry,
            pipeline,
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

    /// Validate and compile an edit, returning `false` if text and entry are unchanged.
    ///
    /// Parsing and device pipeline compilation are both required before the
    /// update replaces the previous source and pipeline.
    pub async fn update(
        &mut self,
        renderer: &PreviewRenderer,
        text: &str,
        fragment_entry: &str,
    ) -> Result<bool, PreviewProgramError> {
        if self.source.wgsl() == text && self.entry == fragment_entry {
            return Ok(false);
        }
        *self = Self::new(renderer, text, fragment_entry).await?;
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
        if self.source.wgsl() == text {
            return Ok(false);
        }
        *self = Self::new(renderer, &text, self.entry.as_str()).await?;
        Ok(true)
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
}
