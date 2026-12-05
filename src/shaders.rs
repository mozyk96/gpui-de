//! WGSL validation and source inspection for shader tools and editors.
//!
//! [`ShaderSource`] validates source text and exposes entry points and declared
//! resource bindings and pipeline constants without creating a graphics
//! device. [`ShaderFile`] can reload on demand, such as after an editor save
//! or a file watcher event.
//! On native platforms, `preview` renders these sources to images usable by
//! GPUI. Device features and binding layouts are validated by that renderer.
//!
//! ```
//! use glide_ui::shaders::{BindingKind, ShaderSource, ShaderStage};
//!
//! let shader = ShaderSource::parse(r#"
//! @group(0) @binding(1) var<uniform> tint: vec4<f32>;
//! override intensity: f32 = 1.0;
//! @fragment fn main() -> @location(0) vec4<f32> {
//!     return tint * intensity;
//! }
//! "#)?;
//! assert_eq!(shader.entry_points()[0].stage, ShaderStage::Fragment);
//! assert_eq!(shader.bindings()[0].kind, BindingKind::UniformBuffer);
//! assert!(shader.constants()[0].has_default);
//! # Ok::<(), glide_ui::shaders::ShaderDiagnostic>(())
//! ```

use naga::valid::{Capabilities, ValidationFlags, Validator};
use naga::{AddressSpace, ImageClass, StorageAccess, TypeInner};
use std::{error::Error, fmt, sync::Arc};

mod file;
#[cfg(not(target_family = "wasm"))]
pub mod preview;
pub use file::{ShaderFile, ShaderFileError};

/// Successfully parsed and validated WGSL source with its declared interface.
///
/// Clones share immutable data. This is a CPU-side representation; validating
/// or cloning a shader does not allocate GPU resources.
#[derive(Clone, Debug)]
pub struct ShaderSource(Arc<Source>);

#[derive(Debug)]
struct Source {
    wgsl: Box<str>,
    entry_points: Box<[EntryPoint]>,
    bindings: Box<[ResourceBinding]>,
    constants: Box<[PipelineConstant]>,
}

impl ShaderSource {
    /// Check the WGSL syntax and semantics with Naga's default capabilities.
    ///
    /// Use this on editor buffers as well as files. For large or deeply nested
    /// inputs, use a worker with sufficient stack space: the WGSL parser is
    /// recursive. A valid module may still need device-specific pipeline
    /// validation, and does not necessarily declare an entry point.
    pub fn parse(wgsl: &str) -> Result<Self, ShaderDiagnostic> {
        let module = naga::front::wgsl::parse_str(wgsl).map_err(|error| ShaderDiagnostic {
            phase: DiagnosticPhase::Parse,
            location: error.location(wgsl).map(ShaderLocation::from_naga),
            message: error.emit_to_string(wgsl),
        })?;
        Validator::new(ValidationFlags::all(), Capabilities::default())
            .validate(&module)
            .map_err(|error| ShaderDiagnostic {
                phase: DiagnosticPhase::Validation,
                location: error.location(wgsl).map(ShaderLocation::from_naga),
                message: error.emit_to_string(wgsl),
            })?;

        let entry_points = module
            .entry_points
            .into_iter()
            .map(|entry| EntryPoint {
                name: entry.name.into_boxed_str(),
                stage: match entry.stage {
                    naga::ShaderStage::Vertex => ShaderStage::Vertex,
                    naga::ShaderStage::Fragment => ShaderStage::Fragment,
                    naga::ShaderStage::Compute => ShaderStage::Compute,
                    _ => ShaderStage::Other,
                },
            })
            .collect();
        let mut bindings: Vec<_> = module
            .global_variables
            .iter()
            .filter_map(|(_, variable)| {
                let location = variable.binding?;
                let ty = &module.types[variable.ty].inner;
                let kind = match variable.space {
                    AddressSpace::Uniform => BindingKind::UniformBuffer,
                    AddressSpace::Storage { access } => BindingKind::StorageBuffer {
                        read_only: !access.intersects(StorageAccess::STORE | StorageAccess::ATOMIC),
                    },
                    AddressSpace::Handle => match ty {
                        TypeInner::Image {
                            class: ImageClass::Storage { .. },
                            ..
                        } => BindingKind::StorageTexture,
                        TypeInner::Image { .. } => BindingKind::Texture,
                        TypeInner::Sampler { comparison } => BindingKind::Sampler {
                            comparison: *comparison,
                        },
                        _ => BindingKind::Other,
                    },
                    _ => BindingKind::Other,
                };
                Some(ResourceBinding {
                    name: variable.name.as_deref().map(Into::into),
                    group: location.group,
                    binding: location.binding,
                    kind,
                })
            })
            .collect();
        bindings.sort_by_key(|binding| (binding.group, binding.binding));
        let constants = module
            .overrides
            .iter()
            .map(|(_, constant)| PipelineConstant {
                name: constant.name.as_deref().map(Into::into),
                id: constant.id,
                has_default: constant.init.is_some(),
            })
            .collect();

        Ok(Self(Arc::new(Source {
            wgsl: wgsl.into(),
            entry_points,
            bindings: bindings.into_boxed_slice(),
            constants,
        })))
    }

    /// The original WGSL text, including whitespace and comments.
    pub fn wgsl(&self) -> &str {
        &self.0.wgsl
    }

    /// The entry points declared by the module.
    pub fn entry_points(&self) -> &[EntryPoint] {
        &self.0.entry_points
    }

    /// The module's resource declarations, sorted by group and binding number.
    ///
    /// This includes declarations unused by a given entry point. It is not a
    /// pipeline layout.
    pub fn bindings(&self) -> &[ResourceBinding] {
        &self.0.bindings
    }

    /// The module's `override` constants, including those not used by an entry point.
    pub fn constants(&self) -> &[PipelineConstant] {
        &self.0.constants
    }
}

/// A named shader entry point.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct EntryPoint {
    /// The WGSL function name.
    pub name: Box<str>,
    /// The pipeline stage of the function.
    pub stage: ShaderStage,
}

/// The pipeline stage associated with an entry point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ShaderStage {
    /// Vertex processing.
    Vertex,
    /// Fragment processing.
    Fragment,
    /// Compute dispatch.
    Compute,
    /// A stage outside the portable graphics and compute stages.
    Other,
}

/// A declared WGSL resource binding.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ResourceBinding {
    /// The name in the source, if provided.
    pub name: Option<Box<str>>,
    /// The `@group` index.
    pub group: u32,
    /// The `@binding` index within the group.
    pub binding: u32,
    /// The resource category.
    pub kind: BindingKind,
}

/// The broad category of a WGSL resource.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum BindingKind {
    /// A uniform buffer.
    UniformBuffer,
    /// A storage buffer.
    StorageBuffer {
        /// Whether the shader only has read access.
        read_only: bool,
    },
    /// A sampled, multisampled, depth, or external texture.
    Texture,
    /// A storage texture.
    StorageTexture,
    /// A texture sampler.
    Sampler {
        /// Whether this is a depth comparison sampler.
        comparison: bool,
    },
    /// A resource outside the categories above, such as a binding array.
    Other,
}

/// A WGSL constant whose value can be supplied at pipeline creation.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PipelineConstant {
    /// The name in the source, if provided.
    pub name: Option<Box<str>>,
    /// The explicit `@id` used to identify the constant, if declared.
    pub id: Option<u16>,
    /// Whether the declaration includes an initializer.
    pub has_default: bool,
}

/// The processing stage that reported a WGSL diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DiagnosticPhase {
    /// Parsing and lowering WGSL.
    Parse,
    /// Validating the parsed shader module.
    Validation,
}

/// A span in the original WGSL source, measured in UTF-8 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShaderLocation {
    /// One-based source line.
    pub line: u32,
    /// One-based byte column in the source line.
    pub column: u32,
    /// Zero-based byte offset in the complete source.
    pub offset: u32,
    /// Span length in bytes.
    pub length: u32,
}

impl ShaderLocation {
    fn from_naga(location: naga::SourceLocation) -> Self {
        Self {
            line: location.line_number,
            column: location.line_position,
            offset: location.offset,
            length: location.length,
        }
    }
}

/// A WGSL diagnostic for display in an editor or log.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ShaderDiagnostic {
    /// The stage that reported the error.
    pub phase: DiagnosticPhase,
    /// The primary span, when available.
    pub location: Option<ShaderLocation>,
    /// A formatted diagnostic with excerpts and labels where available.
    pub message: String,
}

impl fmt::Display for ShaderDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message.trim_end())
    }
}

impl Error for ShaderDiagnostic {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_reports_the_phase_and_location() {
        let source = "\n@fragment fn fs() { return missing; }";
        let parse_error = ShaderSource::parse(source).unwrap_err();
        assert_eq!(parse_error.phase, DiagnosticPhase::Parse);
        assert_eq!(parse_error.location.unwrap().line, 2);
        assert!(parse_error.to_string().contains("missing"));

        let duplicate_locations = "
            struct Output { @location(0) a: f32, @location(0) b: f32 }
            @fragment fn fs() -> Output { return Output(1.0, 0.0); }
        ";
        let validation_error = ShaderSource::parse(duplicate_locations).unwrap_err();
        assert_eq!(validation_error.phase, DiagnosticPhase::Validation);
    }
}
